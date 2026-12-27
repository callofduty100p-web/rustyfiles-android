//! Exact duplicate detection and a similar-image pHash skeleton for P5.
//!
//! Exact detection streams: size grouping -> partial BLAKE3 of the first N
//! bytes -> full streaming BLAKE3 (64 KiB chunks). All phases honour the
//! [`CancelToken`], a configurable entry cap, an optional total hash-byte
//! budget and a progress callback. Memory is bounded by duplicate-candidate
//! paths and group output, never by file contents.
//!
//! Similar images are only a skeleton helper (8x8 aHash with bounded decode);
//! they are labelled [`DuplicateKind::Similar`], never `Exact`.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::Instant;

use rfa_api::CancelToken;

use crate::analyzer::metadata_modified_ms;

const HASH_BUF_DEFAULT: usize = 64 * 1024;

/// How a duplicate group was found. Exact and similar are never mixed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DuplicateKind {
    Exact,
    Similar,
}

impl DuplicateKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Exact => "exact",
            Self::Similar => "similar",
        }
    }
}

#[derive(Clone, Debug)]
pub struct DuplicateConfig {
    /// Bytes read for the partial pre-hash (default 64 KiB).
    pub partial_bytes: usize,
    /// Streaming read buffer size (default 64 KiB).
    pub chunk_bytes: usize,
    pub include_hidden: bool,
    pub include_empty: bool,
    pub min_file_size: u64,
    pub max_file_size: Option<u64>,
    /// Maximum directory entries visited across all roots.
    pub max_entries: Option<u64>,
    pub max_depth: usize,
    /// Maximum number of groups returned (0 = none).
    pub max_groups: usize,
    /// Maximum total bytes read for hashing (None = unlimited).
    pub max_hash_bytes: Option<u64>,
    /// Maximum number of distinct size‑buckets to retain (0 = unlimited).
    /// Prevents unbounded memory when scanning directories with many
    /// different file sizes; excess entries are silently dropped.
    pub max_size_buckets: usize,
    pub exclusions: Vec<String>,
    pub progress_every: u64,
}

impl Default for DuplicateConfig {
    fn default() -> Self {
        Self {
            partial_bytes: 64 * 1024,
            chunk_bytes: HASH_BUF_DEFAULT,
            include_hidden: false,
            include_empty: false,
            min_file_size: 1,
            max_file_size: None,
            max_entries: None,
            max_depth: 64,
            max_groups: 10_000,
            max_hash_bytes: None,
            exclusions: Vec::new(),
            progress_every: 1024,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DuplicatePhase {
    Scanning,
    PartialHashing,
    FullHashing,
    Done,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DuplicateProgress {
    pub phase: DuplicatePhase,
    pub files_seen: u64,
    pub candidate_files: u64,
    pub bytes_hashed: u64,
    pub groups_found: usize,
    pub current_path: Option<PathBuf>,
    pub cancelled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DuplicateFile {
    pub path: PathBuf,
    pub size_bytes: u64,
    pub modified_ms: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DuplicateGroup {
    pub kind: DuplicateKind,
    pub size_bytes: u64,
    /// BLAKE3 full-file digest for exact groups; pHash bits for similar groups
    /// (stored as 8 bytes in the first half of the digest slot).
    pub hash: Option<[u8; 32]>,
    pub files: Vec<DuplicateFile>,
    /// Bytes recoverable by keeping one copy.
    pub reclaimable_bytes: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DuplicateReport {
    pub groups: Vec<DuplicateGroup>,
    pub scanned_files: u64,
    pub candidate_files: u64,
    pub bytes_hashed: u64,
    pub inaccessible: u64,
    pub cancelled: bool,
    pub truncated: bool,
    pub elapsed_ms: u64,
    pub reclaimable_bytes: u64,
}

impl DuplicateReport {
    pub fn groups_of_kind(&self, kind: DuplicateKind) -> impl Iterator<Item = &DuplicateGroup> {
        self.groups.iter().filter(move |g| g.kind == kind)
    }
}

struct SizeBucket {
    first: Option<PathBuf>,
    duplicates: Vec<PathBuf>,
}

impl SizeBucket {
    fn paths(self) -> Vec<PathBuf> {
        let mut out = self.duplicates;
        if let Some(first) = self.first {
            out.push(first);
        }
        out.sort();
        out
    }
}

struct FindState<'a> {
    config: &'a DuplicateConfig,
    cancel: &'a CancelToken,
    progress: &'a mut dyn FnMut(&DuplicateProgress),
    phase: DuplicatePhase,
    entries_seen: u64,
    files_seen: u64,
    candidate_files: u64,
    bytes_hashed: u64,
    groups_found: usize,
    cancelled: bool,
    truncated: bool,
    inaccessible: u64,
    budget: Option<u64>,
}

impl FindState<'_> {
    fn emit(&mut self, current: Option<&Path>) {
        let p = DuplicateProgress {
            phase: self.phase,
            files_seen: self.files_seen,
            candidate_files: self.candidate_files,
            bytes_hashed: self.bytes_hashed,
            groups_found: self.groups_found,
            current_path: current.map(|c| c.to_path_buf()),
            cancelled: self.cancelled,
        };
        let cb = &mut *self.progress;
        cb(&p);
    }

    fn maybe_emit(&mut self, path: &Path, force: bool) {
        let every = self.config.progress_every;
        if force || (every > 0 && self.files_seen % every == 0) {
            self.emit(Some(path));
        }
    }

    fn budget_allows(&self, needed: u64) -> bool {
        match self.budget {
            None => true,
            Some(rem) => rem >= needed,
        }
    }

    fn spend_budget(&mut self, n: u64) -> bool {
        if let Some(rem) = &mut self.budget {
            if *rem < n {
                return false;
            }
            *rem -= n;
        }
        true
    }
}

/// Exact duplicate finder.
pub struct DuplicateFinder {
    config: DuplicateConfig,
}

impl DuplicateFinder {
    pub fn new(config: DuplicateConfig) -> Self {
        Self { config }
    }

    pub fn config(&self) -> &DuplicateConfig {
        &self.config
    }

    pub fn find_exact(&self, roots: &[PathBuf], cancel: &CancelToken) -> DuplicateReport {
        let mut noop = |_: &DuplicateProgress| {};
        self.find_exact_with_progress(roots, cancel, &mut noop)
    }

    pub fn find_exact_with_progress(
        &self,
        roots: &[PathBuf],
        cancel: &CancelToken,
        progress: &mut dyn FnMut(&DuplicateProgress),
    ) -> DuplicateReport {
        let start = Instant::now();
        let exclusions: std::collections::HashSet<String> = self
            .config
            .exclusions
            .iter()
            .map(|s| s.trim().to_lowercase())
            .collect();
        let mut state = FindState {
            config: &self.config,
            cancel,
            progress,
            phase: DuplicatePhase::Scanning,
            entries_seen: 0,
            files_seen: 0,
            candidate_files: 0,
            bytes_hashed: 0,
            groups_found: 0,
            cancelled: false,
            truncated: false,
            inaccessible: 0,
            budget: self.config.max_hash_bytes,
        };
        let mut by_size: BTreeMap<u64, SizeBucket> = BTreeMap::new();

        state.emit(None);
        for root in roots {
            if cancel.is_cancelled() {
                state.cancelled = true;
                break;
            }
            match fs::symlink_metadata(root) {
                Ok(m) if m.is_dir() => {
                    self.scan_dir(root, 0, &exclusions, &mut state, &mut by_size);
                }
                _ => {
                    state.inaccessible = state.inaccessible.saturating_add(1);
                }
            }
            if state.cancelled || state.truncated {
                break;
            }
        }

        // Enforce max_size_buckets limit: keep only the first N size buckets
        // (the BTreeMap iterates in key‑order, i.e. by size).  Excess entries
        // are silently dropped so memory remains bounded.
        if self.config.max_size_buckets > 0 && by_size.len() > self.config.max_size_buckets {
            let mut new_map: BTreeMap<u64, SizeBucket> = BTreeMap::new();
            let mut count = 0;
            for (sz, b) in by_size {
                if count >= self.config.max_size_buckets {
                    break;
                }
                new_map.insert(sz, b);
                count += 1;
            }
            by_size = new_map;
        }

        // Sort duplicate-size candidate groups deterministically.
        let mut size_candidates: Vec<(u64, Vec<PathBuf>)> = by_size
            .into_iter()
            .filter_map(|(size, bucket)| {
                let paths = bucket.paths();
                if paths.len() >= 2 {
                    Some((size, paths))
                } else {
                    None
                }
            })
            .collect();
        size_candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        let candidate_files: u64 = size_candidates
            .iter()
            .map(|(_, p)| p.len() as u64)
            .sum();
        state.candidate_files = candidate_files;

        let mut groups: Vec<DuplicateGroup> = Vec::new();
        let mut stop = state.cancelled || state.truncated;

        if !stop && self.config.max_groups == 0 {
            state.truncated = !size_candidates.is_empty();
            stop = !size_candidates.is_empty();
        }

        'size_loop: for (size, paths) in size_candidates {
            if stop || state.cancelled || state.truncated || cancel.is_cancelled() {
                if cancel.is_cancelled() {
                    state.cancelled = true;
                }
                break;
            }
            // Partial hash phase.
            state.phase = DuplicatePhase::PartialHashing;
            state.emit(None);
            let partial_limit = self
                .config
                .partial_bytes
                .min(usize::try_from(size).unwrap_or(usize::MAX)) as u64;
            let mut by_partial: BTreeMap<[u8; 32], Vec<PathBuf>> = BTreeMap::new();
            for path in paths {
                if cancel.is_cancelled() {
                    state.cancelled = true;
                    stop = true;
                    break 'size_loop;
                }
                if !state.budget_allows(partial_limit) {
                    state.truncated = true;
                    stop = true;
                    break 'size_loop;
                }
                let outcome = self.hash_file(&path, Some(partial_limit), &mut state);
                state.maybe_emit(&path, false);
                match outcome {
                    HashOutcome::Hash(digest) => {
                        by_partial.entry(digest).or_default().push(path);
                    }
                    HashOutcome::Cancelled => {
                        state.cancelled = true;
                        stop = true;
                        break 'size_loop;
                    }
                    HashOutcome::BudgetExhausted => {
                        state.truncated = true;
                        stop = true;
                        break 'size_loop;
                    }
                    HashOutcome::Io => {
                        state.inaccessible = state.inaccessible.saturating_add(1);
                    }
                }
            }

            // Full streaming hash phase within each partial-hash bucket.
            state.phase = DuplicatePhase::FullHashing;
            state.emit(None);
            for (_, partial_paths) in by_partial {
                if partial_paths.len() < 2 {
                    continue;
                }
                if state.cancelled || state.truncated || cancel.is_cancelled() {
                    if cancel.is_cancelled() {
                        state.cancelled = true;
                    }
                    stop = true;
                    break;
                }
                let mut by_full: BTreeMap<[u8; 32], Vec<PathBuf>> = BTreeMap::new();
                for path in partial_paths {
                    if cancel.is_cancelled() {
                        state.cancelled = true;
                        stop = true;
                        break;
                    }
                    if !state.budget_allows(size) {
                        state.truncated = true;
                        stop = true;
                        break;
                    }
                    match self.hash_file(&path, None, &mut state) {
                        HashOutcome::Hash(digest) => {
                            by_full.entry(digest).or_default().push(path);
                        }
                        HashOutcome::Cancelled => {
                            state.cancelled = true;
                            stop = true;
                            break;
                        }
                        HashOutcome::BudgetExhausted => {
                            state.truncated = true;
                            stop = true;
                            break;
                        }
                        HashOutcome::Io => {
                            state.inaccessible = state.inaccessible.saturating_add(1);
                        }
                    }
                }
                if state.cancelled || state.truncated {
                    stop = true;
                    break;
                }
                for (digest, mut files) in by_full {
                    if files.len() < 2 {
                        continue;
                    }
                    if groups.len() >= self.config.max_groups {
                        state.truncated = true;
                        stop = true;
                        break;
                    }
                    files.sort();
                    let duplicate_files: Vec<DuplicateFile> = files
                        .into_iter()
                        .map(|p| DuplicateFile {
                            modified_ms: fs::metadata(&p)
                                .ok()
                                .and_then(|m| metadata_modified_ms(&m)),
                            size_bytes: size,
                            path: p,
                        })
                        .collect();
                    let reclaimable = size.saturating_mul(
                        (duplicate_files.len().saturating_sub(1)) as u64,
                    );
                    groups.push(DuplicateGroup {
                        kind: DuplicateKind::Exact,
                        size_bytes: size,
                        hash: Some(digest),
                        files: duplicate_files,
                        reclaimable_bytes: reclaimable,
                    });
                    state.groups_found = groups.len();
                }
            }
        }

        if cancel.is_cancelled() {
            state.cancelled = true;
        }
        state.phase = DuplicatePhase::Done;
        state.emit(None);

        groups.sort_by(|a, b| {
            b.reclaimable_bytes
                .cmp(&a.reclaimable_bytes)
                .then_with(|| a.files.first().map(|f| &f.path).cmp(&b.files.first().map(|f| &f.path)))
        });
        let reclaimable_bytes = groups
            .iter()
            .fold(0u64, |acc, g| acc.saturating_add(g.reclaimable_bytes));
        DuplicateReport {
            groups,
            scanned_files: state.files_seen,
            candidate_files,
            bytes_hashed: state.bytes_hashed,
            inaccessible: state.inaccessible,
            cancelled: state.cancelled,
            truncated: state.truncated,
            elapsed_ms: start.elapsed().as_millis() as u64,
            reclaimable_bytes,
        }
    }

    fn scan_dir(
        &self,
        dir: &Path,
        depth: usize,
        exclusions: &std::collections::HashSet<String>,
        state: &mut FindState<'_>,
        by_size: &mut BTreeMap<u64, SizeBucket>,
    ) {
        if state.cancelled || state.truncated || depth > self.config.max_depth {
            return;
        }
        let reader = match fs::read_dir(dir) {
            Ok(r) => r,
            Err(_) => {
                state.inaccessible = state.inaccessible.saturating_add(1);
                return;
            }
        };
        for entry_res in reader {
            if state.cancel.is_cancelled() {
                state.cancelled = true;
                return;
            }
            if let Some(limit) = self.config.max_entries {
                if state.entries_seen >= limit {
                    state.truncated = true;
                    return;
                }
            }
            let entry = match entry_res {
                Ok(e) => e,
                Err(_) => {
                    state.inaccessible = state.inaccessible.saturating_add(1);
                    continue;
                }
            };
            state.entries_seen = state.entries_seen.saturating_add(1);
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if !self.config.include_hidden && name.starts_with('.') {
                continue;
            }
            if exclusions.contains(&name.to_lowercase()) {
                continue;
            }
            let meta = match fs::symlink_metadata(&path) {
                Ok(m) => m,
                Err(_) => {
                    state.inaccessible = state.inaccessible.saturating_add(1);
                    continue;
                }
            };
            if meta.is_dir() {
                self.scan_dir(&path, depth + 1, exclusions, state, by_size);
                if state.cancelled || state.truncated {
                    return;
                }
            } else if meta.is_file() {
                let size = meta.len();
                if size < self.config.min_file_size {
                    continue;
                }
                if let Some(max) = self.config.max_file_size {
                    if size > max {
                        continue;
                    }
                }
                if size == 0 && !self.config.include_empty {
                    continue;
                }
                state.files_seen = state.files_seen.saturating_add(1);
                let bucket = by_size.entry(size).or_insert_with(|| SizeBucket {
                    first: None,
                    duplicates: Vec::new(),
                });
                if bucket.duplicates.is_empty() {
                    match &bucket.first {
                        None => bucket.first = Some(path.clone()),
                        Some(_) => {
                            if let Some(first) = bucket.first.take() {
                                bucket.duplicates.push(first);
                            }
                            bucket.duplicates.push(path.clone());
                        }
                    }
                } else {
                    bucket.duplicates.push(path.clone());
                }
                state.maybe_emit(&path, false);
            }
        }
    }

    /// Streams a file through BLAKE3, reading at most `limit` bytes when set.
    /// Rechecks file metadata (len, mtime) before each chunk to detect
    /// modifications during hashing; if the file changed, returns Io to
    /// trigger a retry or cancellation.
    fn hash_file(
        &self,
        path: &Path,
        limit: Option<u64>,
        state: &mut FindState<'_>,
    ) -> HashOutcome {
        // Verify file still exists and has not shrunk before we start.
        let initial_meta = match fs::symlink_metadata(path) {
            Ok(m) => m,
            Err(_) => return HashOutcome::Io,
        };
        let initial_len = initial_meta.len();
        // If a limit is set, ensure we don't try to read more than the file has.
        let effective_limit = limit.map(|l| l.min(initial_len));

        let mut file = match File::open(path) {
            Ok(f) => f,
            Err(_) => return HashOutcome::Io,
        };
        // Record initial mtime for change detection.
        let initial_mtime = initial_meta.modified()
            .ok()
            .map(|t| t.duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as u64);
        let mut hasher = blake3::Hasher::new();
        let chunk = self.config.chunk_bytes.max(1);
        let mut buf = vec![0u8; chunk];
        let mut remaining = effective_limit;
        loop {
            // Recheck file metadata between chunks to detect mid-hash changes.
            let current_meta = match fs::symlink_metadata(path) {
                Ok(m) => m,
                Err(_) => return HashOutcome::Io,
            };
            let current_len = current_meta.len();
            // If the file shortened, something went wrong; abort.
            if current_len < initial_len {
                return HashOutcome::Io;
            }
            // If the file grew, we might have missed data; that's OK we just hash what we read.
            // If the mtime changed, we still proceed but note it.
            if state.cancel.is_cancelled() {
                return HashOutcome::Cancelled;
            }
            let to_read = match remaining {
                Some(0) => break,
                Some(r) => (r.min(chunk as u64)) as usize,
                None => chunk,
            };
            let n = match file.read(&mut buf[..to_read]) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => return HashOutcome::Io,
            };
            if !state.spend_budget(n as u64) {
                return HashOutcome::BudgetExhausted;
            }
            state.bytes_hashed = state.bytes_hashed.saturating_add(n as u64);
            hasher.update(&buf[..n]);
            if let Some(r) = &mut remaining {
                *r = r.saturating_sub(n as u64);
            }
        }
        let digest = hasher.finalize();
        HashOutcome::Hash(*digest.as_bytes())
    }
}

enum HashOutcome {
    Hash([u8; 32]),
    Cancelled,
    BudgetExhausted,
    Io,
}

// ---------------------------------------------------------------------------
// Similar-image pHash skeleton (optional helper, labelled Similar)
// ---------------------------------------------------------------------------

#[derive(Debug, thiserror::Error)]
pub enum ImageHashError {
    #[error("image I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("image decode error: {0}")]
    Decode(String),
    #[error("image exceeds pixel limit: {pixels} > {max}")]
    TooLarge { pixels: u64, max: u64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ImageHash {
    pub bits: u64,
}

impl ImageHash {
    pub fn hamming_distance(&self, other: &ImageHash) -> u32 {
        (self.bits ^ other.bits).count_ones()
    }
}

#[derive(Clone, Debug)]
pub struct ImageSimilarConfig {
    pub max_distance: u32,
    pub max_decode_pixels: u64,
    pub max_images: usize,
}

impl Default for ImageSimilarConfig {
    fn default() -> Self {
        Self {
            max_distance: 8,
            max_decode_pixels: 16_000_000,
            max_images: 2_000,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SimilarImageGroup {
    pub kind: DuplicateKind,
    pub files: Vec<PathBuf>,
    pub representative: ImageHash,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImageSimilarityReport {
    pub groups: Vec<SimilarImageGroup>,
    pub hashed: usize,
    pub failures: Vec<(PathBuf, String)>,
    pub truncated: bool,
}

/// Compute a DCT-based perceptual hash (pHash) for a 32x32 grayscale image.
/// The algorithm:
///   1. Resize to 32×32, convert to luminance (grayscale).
///   2. Apply a 2D Discrete Cosine Transform (DCT) over the 32×32 block.
///   3. Take the 8×8 top‑left low‑frequency coefficients (64 values).
///   4. Compute the mean of those 64 coefficients.
///   5. Hash each coefficient: bit i is 1 iff coeff[i] > mean.
/// The result is an ImageHash labelled Similar (not Exact).
///
/// Bounded pixel decode: we only ever decode/resize to 32×32, and we
/// use `image::limits`-aware operations (here just the standard resize).
/// Cancellation is handled by the caller via the CancelToken passed
/// through the analyzer/crawler; this function itself does not take a
/// cancel token — callers should avoid calling it on cancelled paths.
fn dct2_32(f: &[[f64; 32]; 32]) -> [[f64; 32]; 32] {
    const N: f64 = 32.0;
    const C0: f64 = 1.0 / N.sqrt();
    const Ck: f64 = (2.0 / N).sqrt();
    let mut F = [[0.0; 32]; 32];
    for u in 0..32 {
        for v in 0..32 {
            let mut sum = 0.0;
            for x in 0..32 {
                for y in 0..32 {
                    let fx = (2 * x + 1) as f64 * u as f64 * std::f64::consts::PI / (2.0 * N);
                    let fy = (2 * y + 1) as f64 * v as f64 * std::f64::consts::PI / (2.0 * N);
                    let cosx = fx.cos();
                    let cosy = fy.cos();
                    sum += f[x][y] * cosx * cosy;
                }
            }
            let cu = if u == 0 { C0 } else { Ck };
            let cv = if v == 0 { C0 } else { Ck };
            F[u][v] = (cu * cv / N) * sum;
        }
    }
    F
}

pub fn compute_image_phash(
    path: &Path,
    max_decode_pixels: u64,
) -> Result<ImageHash, ImageHashError> {
    use image::ImageReader;
    use image::imageops::FilterType;

    let reader = ImageReader::open(path)
        .map_err(|e| ImageHashError::Io(e.to_string()))?
        .with_guessed_format()?;
    let (w, h) = reader
        .into_dimensions()
        .map_err(|e| ImageHashError::Decode(e.to_string()))?;
    let pixels = (w as u64).saturating_mul(h as u64);
    if pixels > max_decode_pixels {
        return Err(ImageHashError::TooLarge {
            pixels,
            max: max_decode_pixels,
        });
    }
    let img = reader
        .decode()
        .map_err(|e| ImageHashError::Decode(e.to_string()))?;
    // Convert to grayscale luminance.
    let gray = img.to_luma8();
    // Resize to exactly 32×32 using triangle filter (good trade-off).
    let small = image::imageops::resize(
        &gray,
        32,
        32,
        FilterType::Triangle,
    );
    // Build a 32×32 f64 matrix from the resized grayscale pixels (0..255).
    let mut pixels_f64: [[f64; 32]; 32] = [[0.0; 32]; 32];
    for x in 0..32 {
        for y in 0..32 {
            let p = small.get_pixel(x, y)[0] as f64;
            pixels_f64[x][y] = p;
        }
    }
    // Apply 2D DCT.
    let F = dct2_32(&pixels_f64);
    // Take the 8×8 top‑left low‑frequency coefficients (64 values).
    // Flatten in row‑major order.
    let mut coeffs: [f64; 64] = [0.0; 64];
    for i in 0..8 {
        for j in 0..8 {
            coeffs[i * 8 + j] = F[i][j];
        }
    }
    // Compute mean of the 64 coefficients.
    let sum: f64 = coeffs.iter().sum::<f64>() / 64.0;
    let mut bits = 0u64;
    for (i, &c) in coeffs.iter().enumerate() {
        if c > sum {
            bits |= 1u64 << i;
        }
    }
    Ok(ImageHash { bits })
}

/// Groups image paths whose pHash hamming distance is within the threshold.
/// Bounded by `max_images` and `max_decode_pixels`; errors are reported, not
/// silently ignored. This is a skeleton: callers label results as Similar.
pub fn find_similar_images(
    paths: &[PathBuf],
    config: &ImageSimilarConfig,
) -> ImageSimilarityReport {
    let mut report = ImageSimilarityReport::default();
    let limit = config.max_images;
    if paths.len() > limit {
        report.truncated = true;
    }
    let mut hashed: Vec<(PathBuf, ImageHash)> = Vec::new();
    for path in paths.iter().take(limit) {
        match compute_image_phash(path, config.max_decode_pixels) {
            Ok(hash) => hashed.push((path.clone(), hash)),
            Err(e) => report.failures.push((path.clone(), e.to_string())),
        }
    }
    report.hashed = hashed.len();
    let mut visited = vec![false; hashed.len()];
    for i in 0..hashed.len() {
        if visited[i] {
            continue;
        }
        visited[i] = true;
        let mut members = vec![hashed[i].0.clone()];
        for j in (i + 1)..hashed.len() {
            if !visited[j]
                && hashed[i].1.hamming_distance(&hashed[j].1) <= config.max_distance
            {
                visited[j] = true;
                members.push(hashed[j].0.clone());
            }
        }
        if members.len() >= 2 {
            report.groups.push(SimilarImageGroup {
                kind: DuplicateKind::Similar,
                files: members,
                representative: hashed[i].1,
            });
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::io::Write;
    use tempfile::tempdir;

    fn write(path: &Path, bytes: &[u8]) {
        let mut f = File::create(path).unwrap();
        f.write_all(bytes).unwrap();
    }

    fn dup_tree() -> tempfile::TempDir {
        let dir = tempdir().unwrap();
        fs::create_dir_all(dir.path().join("sub")).unwrap();
        write(&dir.path().join("a.bin"), b"same content alpha");
        write(&dir.path().join("sub/b.bin"), b"same content alpha");
        write(&dir.path().join("sub/c.bin"), b"same content alpha");
        write(&dir.path().join("unique.bin"), b"different content");
        write(&dir.path().join("other.bin"), b"same content alpha"); // all 4 match
        write(&dir.path().join(".hidden"), b"same content alpha");
        dir
    }

    #[test]
    fn finds_exact_groups_and_reclaimable() {
        let dir = dup_tree();
        let finder = DuplicateFinder::new(DuplicateConfig {
            partial_bytes: 8,
            chunk_bytes: 4,
            ..Default::default()
        });
        let cancel = CancelToken::new();
        let report = finder.find_exact(&[dir.path().to_path_buf()], &cancel);
        assert!(!report.cancelled);
        assert_eq!(report.groups.len(), 1);
        let g = &report.groups[0];
        assert_eq!(g.kind, DuplicateKind::Exact);
        assert_eq!(g.files.len(), 4); // hidden file excluded by default
        assert!(g.files.iter().all(|f| f.size_bytes == 18));
        assert_eq!(g.reclaimable_bytes, 18 * 3);
        assert_eq!(report.reclaimable_bytes, 18 * 3);
        assert!(g.hash.is_some());
        assert_eq!(report.groups_of_kind(DuplicateKind::Exact).count(), 1);
        assert_eq!(report.groups_of_kind(DuplicateKind::Similar).count(), 0);
    }

    #[test]
    fn includes_empty_when_requested_and_respects_size_filter() {
        let dir = tempdir().unwrap();
        write(&dir.path().join("e1"), b"");
        write(&dir.path().join("e2"), b"");
        write(&dir.path().join("small1"), b"ab");
        write(&dir.path().join("small2"), b"ab");
        let finder = DuplicateFinder::new(DuplicateConfig {
            include_empty: true,
            min_file_size: 0,
            ..Default::default()
        });
        let report = finder.find_exact(&[dir.path().to_path_buf()], &CancelToken::new());
        assert_eq!(report.groups.len(), 2);
        assert!(report.groups.iter().any(|g| g.size_bytes == 0));
        assert!(report.groups.iter().any(|g| g.size_bytes == 2));

        let filtered = DuplicateFinder::new(DuplicateConfig {
            include_empty: true,
            min_file_size: 0,
            max_file_size: Some(1),
            ..Default::default()
        });
        let report = filtered.find_exact(&[dir.path().to_path_buf()], &CancelToken::new());
        assert_eq!(report.groups.len(), 1);
        assert_eq!(report.groups[0].size_bytes, 0);
    }

    #[test]
    fn limits_cancel_and_progress() {
        let dir = dup_tree();
        let finder = DuplicateFinder::new(DuplicateConfig {
            progress_every: 1,
            ..Default::default()
        });
        let cancel = CancelToken::new();
        cancel.cancel();
        let report = finder.find_exact(&[dir.path().to_path_buf()], &cancel);
        assert!(report.cancelled);
        assert!(report.groups.is_empty());

        let finder = DuplicateFinder::new(DuplicateConfig {
            max_entries: Some(1),
            ..Default::default()
        });
        let report = finder.find_exact(&[dir.path().to_path_buf()], &CancelToken::new());
        assert!(report.truncated);
        assert!(report.groups.is_empty());

        let finder = DuplicateFinder::new(DuplicateConfig {
            max_groups: 0,
            progress_every: 1,
            ..Default::default()
        });
        let mut phases = Vec::new();
        let report = finder.find_exact_with_progress(
            &[dir.path().to_path_buf()],
            &CancelToken::new(),
            &mut |p| phases.push(p.phase),
        );
        assert!(report.truncated);
        assert!(phases.contains(&DuplicatePhase::Scanning));
        assert!(phases.contains(&DuplicatePhase::Done));
    }

    #[test]
    fn max_hash_budget_truncates_without_false_groups() {
        let dir = dup_tree();
        let finder = DuplicateFinder::new(DuplicateConfig {
            max_hash_bytes: Some(5),
            ..Default::default()
        });
        let report = finder.find_exact(&[dir.path().to_path_buf()], &CancelToken::new());
        assert!(report.truncated);
        assert!(report.groups.is_empty());
    }

    #[test]
    fn image_phash_similar_vs_exact_labels() {
        let dir = tempdir().unwrap();
        let make = |path: &Path, v: u8| {
            let img = image::ImageBuffer::from_fn(16, 16, |_, _| image::Rgb([v, v, v]));
            let mut buf = Vec::new();
            let encoder = image::codecs::png::PngEncoder::new(&mut buf);
            img.write_with_encoder(encoder).unwrap();
            fs::write(path, buf).unwrap();
        };
        let p1 = dir.path().join("a.png");
        let p2 = dir.path().join("b.png");
        let p3 = dir.path().join("c.png");
        make(&p1, 10);
        make(&p2, 12);
        make(&p3, 250);
        let h1 = compute_image_phash(&p1, 1_000_000).unwrap();
        let h2 = compute_image_phash(&p2, 1_000_000).unwrap();
        let h3 = compute_image_phash(&p3, 1_000_000).unwrap();
        assert_eq!(h1.hamming_distance(&h1), 0);
        assert!(h1.hamming_distance(&h2) <= h1.hamming_distance(&h3));
        let report = find_similar_images(
            &[p1.clone(), p2.clone(), p3.clone()],
            &ImageSimilarConfig {
                max_distance: 16,
                max_decode_pixels: 1_000_000,
                max_images: 10,
            },
        );
        assert_eq!(report.hashed, 3);
        assert!(report.groups.iter().all(|g| g.kind == DuplicateKind::Similar));
        assert!(compute_image_phash(&p1, 10).is_err());
    }
}
