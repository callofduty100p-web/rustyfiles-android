//! Cancellable, bounded storage analyzer for P5.
//!
//! Walks directory trees without following symlinks by default, reports
//! totals plus per-extension/category/age breakdowns, top files and top
//! recursive folders, inaccessible entries, volume free-space (via a hook)
//! and optional per-directory cache reuse. Memory is bounded: only aggregate
//! maps and top-K lists are retained; directory entries are streamed.

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, Metadata};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Instant, UNIX_EPOCH};

use rfa_api::{BackendId, CancelToken};
use serde::{Deserialize, Serialize};

/// File category used for storage breakdowns.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum FileCategory {
    Images,
    Videos,
    Audio,
    Documents,
    Archives,
    Apk,
    Code,
    Other,
}

impl FileCategory {
    pub fn from_extension(ext: &str) -> Self {
        match ext.to_ascii_lowercase().as_str() {
            "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "heic" | "heif" | "avif"
            | "svg" | "tif" | "tiff" | "raw" | "dng" | "cr2" | "nef" => Self::Images,
            "mp4" | "mkv" | "mov" | "avi" | "webm" | "3gp" | "m4v" | "flv" | "wmv" | "ts" => {
                Self::Videos
            }
            "mp3" | "flac" | "wav" | "ogg" | "m4a" | "aac" | "opus" | "amr" | "wma" => Self::Audio,
            "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "odt" | "ods" | "odp"
            | "txt" | "md" | "rtf" | "csv" | "epub" => Self::Documents,
            "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" | "zst" | "tgz" | "iso" => {
                Self::Archives
            }
            "apk" | "apks" | "xapk" => Self::Apk,
            "rs" | "py" | "js" | "ts" | "tsx" | "jsx" | "html" | "css" | "json" | "xml"
            | "yaml" | "yml" | "toml" | "sh" | "java" | "kt" | "c" | "cpp" | "h" | "go"
            | "lua" | "rb" | "php" | "sql" | "swift" | "dart" => Self::Code,
            _ => Self::Other,
        }
    }

    pub fn from_name(name: &str) -> Self {
        match file_extension_lower(name) {
            Some(ext) => Self::from_extension(&ext),
            None => Self::Other,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Images => "images",
            Self::Videos => "videos",
            Self::Audio => "audio",
            Self::Documents => "documents",
            Self::Archives => "archives",
            Self::Apk => "apk",
            Self::Code => "code",
            Self::Other => "other",
        }
    }
}

/// Age buckets relative to the analysis time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum AgeBucket {
    Last24Hours,
    Last7Days,
    Last30Days,
    Last90Days,
    LastYear,
    Older,
    Unknown,
}

impl AgeBucket {
    pub fn all() -> [Self; 7] {
        [
            Self::Last24Hours,
            Self::Last7Days,
            Self::Last30Days,
            Self::Last90Days,
            Self::LastYear,
            Self::Older,
            Self::Unknown,
        ]
    }

    pub fn from_age_ms(age_ms: Option<i64>) -> Self {
        let Some(age) = age_ms else {
            return Self::Unknown;
        };
        const DAY: i64 = 86_400_000;
        if age < DAY {
            Self::Last24Hours
        } else if age < 7 * DAY {
            Self::Last7Days
        } else if age < 30 * DAY {
            Self::Last30Days
        } else if age < 90 * DAY {
            Self::Last90Days
        } else if age < 365 * DAY {
            Self::LastYear
        } else {
            Self::Older
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Last24Hours => "last_24h",
            Self::Last7Days => "last_7d",
            Self::Last30Days => "last_30d",
            Self::Last90Days => "last_90d",
            Self::LastYear => "last_year",
            Self::Older => "older",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgeBucketStat {
    pub count: u64,
    pub bytes: u64,
}

/// Space reported for a volume/root.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VolumeSpace {
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub free_bytes: u64,
    pub available_bytes: u64,
}

impl VolumeSpace {
    pub fn new(total_bytes: u64, free_bytes: u64, available_bytes: u64) -> Self {
        Self {
            total_bytes,
            used_bytes: total_bytes.saturating_sub(free_bytes),
            free_bytes,
            available_bytes,
        }
    }
}

/// Hook for per-volume free-space reporting.
pub trait VolumeStatsProvider: Send + Sync {
    fn stats_for(&self, root: &Path) -> Option<VolumeSpace>;
}

/// Default provider backed by `rfa-fs` (statvfs on Unix/Android, df fallback).
#[derive(Clone, Copy, Debug, Default)]
pub struct FsVolumeStatsProvider;

impl VolumeStatsProvider for FsVolumeStatsProvider {
    fn stats_for(&self, root: &Path) -> Option<VolumeSpace> {
        rfa_fs::volume_stats(root).ok().map(|s| VolumeSpace {
            total_bytes: s.total_bytes,
            used_bytes: s.used_bytes(),
            free_bytes: s.free_bytes,
            available_bytes: s.available_bytes,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileStat {
    pub path: PathBuf,
    pub size_bytes: u64,
    pub modified_ms: Option<i64>,
    pub extension: Option<String>,
    pub category: FileCategory,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderStat {
    pub path: PathBuf,
    pub size_bytes: u64,
    pub file_count: u64,
    pub dir_count: u64,
}

#[derive(Clone, Debug)]
pub struct AnalysisConfig {
    /// Include dotfiles/dot-directories (default true for accurate totals).
    pub include_hidden: bool,
    /// Follow symlinked directories (default false; loop-checked when true).
    pub follow_symlinks: bool,
    /// Maximum recursion depth.
    pub max_depth: usize,
    /// Entry names to skip (case-insensitive exact match).
    pub exclusions: Vec<String>,
    /// Number of largest files to retain.
    pub top_files: usize,
    /// Number of largest folders to retain.
    pub top_folders: usize,
    /// Progress callback cadence in entries (0 = only done/forced).
    pub progress_every: u64,
    /// Call the volume stats hook.
    pub compute_volume_stats: bool,
    /// Optional hard cap on directory entries processed.
    pub max_entries: Option<u64>,
    /// Fixed "now" for deterministic age buckets.
    pub now_ms: Option<i64>,
}

impl Default for AnalysisConfig {
    fn default() -> Self {
        Self {
            include_hidden: true,
            follow_symlinks: false,
            max_depth: 64,
            exclusions: Vec::new(),
            top_files: 50,
            top_folders: 50,
            progress_every: 1024,
            compute_volume_stats: true,
            max_entries: None,
            now_ms: None,
        }
    }
}

/// Cached summary for one directory subtree.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CachedAnalysis {
    pub path: PathBuf,
    pub dir_fingerprint: Option<u64>,
    pub dir_mtime_ms: Option<i64>,
    pub size_bytes: u64,
    pub file_count: u64,
    pub dir_count: u64,
    pub bytes_by_extension: BTreeMap<String, u64>,
    pub counts_by_extension: BTreeMap<String, u64>,
    pub bytes_by_category: BTreeMap<FileCategory, u64>,
    pub counts_by_category: BTreeMap<FileCategory, u64>,
    pub age_buckets: BTreeMap<AgeBucket, AgeBucketStat>,
    pub largest_files: Vec<FileStat>,
    pub largest_folders: Vec<FolderStat>,
    pub inaccessible: u64,
    pub depth_limited: u64,
    pub symlinks_skipped: u64,
    pub special_entries: u64,
    pub complete: bool,
    pub scanned_at_ms: i64,
}

/// Optional cache/incremental hook. The analyzer validates `complete`,
/// `path` and `dir_mtime_ms` before reuse; implementations may evict freely.
pub trait AnalysisCache: Send + Sync {
    fn load(&self, path: &Path) -> Option<CachedAnalysis>;
    fn store(&self, entry: CachedAnalysis);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnalysisProgress {
    pub root: PathBuf,
    pub entries_scanned: u64,
    pub bytes_scanned: u64,
    pub current_path: Option<PathBuf>,
    pub done: bool,
    pub cancelled: bool,
    pub truncated: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RootAnalysis {
    pub root: PathBuf,
    pub space: Option<VolumeSpace>,
    pub scanned_bytes: u64,
    pub file_count: u64,
    pub dir_count: u64,
    pub inaccessible: u64,
    pub cancelled: bool,
    pub cache_hits: u64,
    pub depth_limited: u64,
    pub symlinks_skipped: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AnalysisReport {
    pub roots: Vec<RootAnalysis>,
    pub total_size_bytes: u64,
    pub total_files: u64,
    pub total_dirs: u64,
    pub inaccessible: u64,
    pub depth_limited: u64,
    pub symlinks_skipped: u64,
    pub special_entries: u64,
    pub total_space: Option<VolumeSpace>,
    pub bytes_by_extension: BTreeMap<String, u64>,
    pub counts_by_extension: BTreeMap<String, u64>,
    pub bytes_by_category: BTreeMap<FileCategory, u64>,
    pub counts_by_category: BTreeMap<FileCategory, u64>,
    pub age_buckets: BTreeMap<AgeBucket, AgeBucketStat>,
    pub largest_files: Vec<FileStat>,
    pub largest_folders: Vec<FolderStat>,
    pub cache_hits: u64,
    pub cancelled: bool,
    pub truncated: bool,
    pub elapsed_ms: u64,
    pub sample_errors: Vec<String>,
}

/// Lowercased extension without dot; dotfiles without another dot have none.
pub fn file_extension_lower(name: &str) -> Option<String> {
    let (stem, ext) = name.rsplit_once('.')?;
    if stem.is_empty() || ext.is_empty() {
        return None;
    }
    Some(ext.to_lowercase())
}

/// Validate and deduplicate a list of roots.
/// If one root's path is a prefix of another enabled root's path (i.e.
/// the shorter root is an ancestor directory of the longer one), the
/// shorter root is disabled so its entries are not double‑counted.
/// The input vector is modified in-place: any root whose path is a
/// subdirectory of another enabled root has `enabled` set to `false`.
pub(crate) fn dedupe_roots(mut roots: Vec<RootConfig>) {
    let mut disabled: Vec<bool> = vec![false; roots.len()];
    for i in 0..roots.len() {
        if roots[i].enabled && !disabled[i] {
            for j in (i + 1)..roots.len() {
                if roots[j].enabled && !disabled[j] {
                    // Check if i's path is a prefix of j's path
                    let prefix = &roots[i].location.path;
                    let candidate = &roots[j].location.path;
                    if candidate.starts_with(prefix) {
                        // j is under i: disable j
                        disabled[j] = true;
                    } else if prefix.starts_with(candidate) {
                        // i is under j: disable i and stop checking j
                        disabled[i] = true;
                        break;
                    }
                }
            }
        }
    }
    for (i, &d) in disabled.iter().enumerate() {
        if d {
            roots[i].enabled = false;
        }
    }
}
    const MAX_CHILDREN: usize = 512;
    // Gather metadata into a Vec so we can sort and hash consistently.
    let mut entries: Vec<(String, Option<i64>, u64)> = Vec::new();
    // Encode the directory's own metadata.
    if let Ok(meta) = fs::symlink_metadata(dir) {
        if let Some(mm) = metadata_modified_ms(&meta) {
            entries.push(("__dir_mtime".into(), Some(mm), 0));
        }
        if let Some(size) = meta.len() {
            entries.push(("__dir_size".into(), None, size));
        }
    }
    // Read immediate children (name + mtime + size), capped at MAX_CHILDREN.
    if let Ok(reader) = fs::read_dir(dir) {
        for entry_res in reader {
            if let Ok(entry) = entry_res {
                let name = entry
                    .file_name()
                    .to_string_lossy()
                    .into_owned();
                if name == "." || name == ".." {
                    continue;
                }
                let child_meta = match fs::symlink_metadata(entry.path()) {
                    Ok(m) => m,
                    Err(_) => {
                        entries.push((name, None, 0));
                        continue;
                    }
                };
                let mtime = metadata_modified_ms(&child_meta);
                let size = child_meta.len();
                entries.push((name, mtime, size));
            }
            if entries.len() > MAX_CHILDREN + 2 {
                // keep only the first MAX_CHILDREN + 2 (dir markers); excess entries
                // are simply omitted from the fingerprint so the cost is bounded.
                break;
            }
        }
    }
    // Sort by name so the fingerprint is deterministic regardless of filesystem order.
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    // Compute a deterministic u64 hash by mixing all entry data.
    let mut h: u64 = 0;
    for (name, mtime, size) in &entries {
        // Skip our own marker entries.
        if name.starts_with("__dir_") {
            continue;
        }
        let name_bytes = name.as_bytes();
        // Simple xxh3-like mixing using the golden ratio constant.
        h = h.wrapping_mul(0x9e3779b9).wrapping_add(name_bytes.len() as u64);
        for &b in name_bytes {
            h = h.wrapping_mul(0x9e3779b9).wrapping_add(b as u64);
        }
        h = h.wrapping_mul(0x9e3779b9).wrapping_add(0u64); // null byte
        if let Some(mm) = mtime {
            h = h.wrapping_mul(0x9e3779b9).wrapping_add(mm as u64);
        }
        h = h.wrapping_mul(0x9e3779b9).wrapping_add(*size as u64);
    }
    Some(h)
}

#[derive(Clone, Debug, Default)]
struct SubtreeStats {
    size_bytes: u64,
    file_count: u64,
    dir_count: u64,
    bytes_by_extension: BTreeMap<String, u64>,
    counts_by_extension: BTreeMap<String, u64>,
    bytes_by_category: BTreeMap<FileCategory, u64>,
    counts_by_category: BTreeMap<FileCategory, u64>,
    age_buckets: BTreeMap<AgeBucket, AgeBucketStat>,
    largest_files: Vec<FileStat>,
    largest_folders: Vec<FolderStat>,
    inaccessible: u64,
    depth_limited: u64,
    symlinks_skipped: u64,
    special_entries: u64,
    complete: bool,
}

impl SubtreeStats {
    fn from_cached(c: CachedAnalysis) -> Self {
        Self {
            size_bytes: c.size_bytes,
            file_count: c.file_count,
            dir_count: c.dir_count,
            bytes_by_extension: c.bytes_by_extension,
            counts_by_extension: c.counts_by_extension,
            bytes_by_category: c.bytes_by_category,
            counts_by_category: c.counts_by_category,
            age_buckets: c.age_buckets,
            largest_files: c.largest_files,
            largest_folders: c.largest_folders,
            inaccessible: c.inaccessible,
            depth_limited: c.depth_limited,
            symlinks_skipped: c.symlinks_skipped,
            special_entries: c.special_entries,
            complete: c.complete,
        }
    }

    fn to_cached(&self, path: &Path, dir_fingerprint: Option<u64>, dir_mtime_ms: Option<i64>, scanned_at_ms: i64) -> CachedAnalysis {
        CachedAnalysis {
            path: path.to_path_buf(),
            dir_fingerprint,
            dir_mtime_ms,
            size_bytes: self.size_bytes,
            file_count: self.file_count,
            dir_count: self.dir_count,
            bytes_by_extension: self.bytes_by_extension.clone(),
            counts_by_extension: self.counts_by_extension.clone(),
            bytes_by_category: self.bytes_by_category.clone(),
            counts_by_category: self.counts_by_category.clone(),
            age_buckets: self.age_buckets.clone(),
            largest_files: self.largest_files.clone(),
            largest_folders: self.largest_folders.clone(),
            inaccessible: self.inaccessible,
            depth_limited: self.depth_limited,
            symlinks_skipped: self.symlinks_skipped,
            special_entries: self.special_entries,
            complete: self.complete,
            scanned_at_ms,
        }
    }

    fn merge_child(&mut self, child: SubtreeStats, top_files: usize, top_folders: usize) {
        self.size_bytes = self.size_bytes.saturating_add(child.size_bytes);
        self.file_count = self.file_count.saturating_add(child.file_count);
        self.dir_count = self.dir_count.saturating_add(child.dir_count);
        merge_btree_u64(&mut self.bytes_by_extension, child.bytes_by_extension);
        merge_btree_u64(&mut self.counts_by_extension, child.counts_by_extension);
        merge_btree_u64(&mut self.bytes_by_category, child.bytes_by_category);
        merge_btree_u64(&mut self.counts_by_category, child.counts_by_category);
        for (bucket, stat) in child.age_buckets {
            let entry = self.age_buckets.entry(bucket).or_default();
            entry.count = entry.count.saturating_add(stat.count);
            entry.bytes = entry.bytes.saturating_add(stat.bytes);
        }
        merge_top_files(&mut self.largest_files, child.largest_files, top_files);
        merge_top_folders(&mut self.largest_folders, child.largest_folders, top_folders);
        self.inaccessible = self.inaccessible.saturating_add(child.inaccessible);
        self.depth_limited = self.depth_limited.saturating_add(child.depth_limited);
        self.symlinks_skipped = self.symlinks_skipped.saturating_add(child.symlinks_skipped);
        self.special_entries = self.special_entries.saturating_add(child.special_entries);
        if !child.complete {
            self.complete = false;
        }
    }
}

fn merge_btree_u64<K: Ord>(dst: &mut BTreeMap<K, u64>, src: BTreeMap<K, u64>) {
    for (k, v) in src {
        let entry = dst.entry(k).or_insert(0);
        *entry = entry.saturating_add(v);
    }
}

fn file_cmp(a: &FileStat, b: &FileStat) -> std::cmp::Ordering {
    b.size_bytes
        .cmp(&a.size_bytes)
        .then_with(|| a.path.cmp(&b.path))
}

fn folder_cmp(a: &FolderStat, b: &FolderStat) -> std::cmp::Ordering {
    b.size_bytes
        .cmp(&a.size_bytes)
        .then_with(|| a.path.cmp(&b.path))
}

fn merge_top_files(dst: &mut Vec<FileStat>, mut src: Vec<FileStat>, cap: usize) {
    if cap == 0 {
        dst.clear();
        src.clear();
        return;
    }
    if dst.is_empty() {
        src.sort_by(file_cmp);
        src.truncate(cap);
        *dst = src;
        return;
    }
    dst.append(&mut src);
    dst.sort_by(file_cmp);
    dst.truncate(cap);
}

fn merge_top_folders(dst: &mut Vec<FolderStat>, mut src: Vec<FolderStat>, cap: usize) {
    if cap == 0 {
        dst.clear();
        src.clear();
        return;
    }
    if dst.is_empty() {
        src.sort_by(folder_cmp);
        src.truncate(cap);
        *dst = src;
        return;
    }
    dst.append(&mut src);
    dst.sort_by(folder_cmp);
    dst.truncate(cap);
}

fn push_file_top(
    list: &mut Vec<FileStat>,
    cap: usize,
    path: &Path,
    size_bytes: u64,
    modified_ms: Option<i64>,
    extension: Option<String>,
    category: FileCategory,
) {
    if cap == 0 {
        return;
    }
    if list.len() >= cap {
        let mut worst = 0usize;
        for i in 1..list.len() {
            if file_cmp(&list[i], &list[worst]) == std::cmp::Ordering::Greater {
                worst = i;
            }
        }
        let better = size_bytes > list[worst].size_bytes
            || (size_bytes == list[worst].size_bytes && path < list[worst].path.as_path());
        if !better {
            return;
        }
        list.remove(worst);
    }
    list.push(FileStat {
        path: path.to_path_buf(),
        size_bytes,
        modified_ms,
        extension,
        category,
    });
}

fn push_folder_top(list: &mut Vec<FolderStat>, cap: usize, stat: FolderStat) {
    if cap == 0 {
        return;
    }
    if list.len() >= cap {
        let mut worst = 0usize;
        for i in 1..list.len() {
            if folder_cmp(&list[i], &list[worst]) == std::cmp::Ordering::Greater {
                worst = i;
            }
        }
        let better = stat.size_bytes > list[worst].size_bytes
            || (stat.size_bytes == list[worst].size_bytes && stat.path < list[worst].path);
        if !better {
            return;
        }
        list.remove(worst);
    }
    list.push(stat);
}

struct ScanState<'a> {
    config: &'a AnalysisConfig,
    cancel: &'a CancelToken,
    now_ms: i64,
    progress_cb: &'a mut dyn FnMut(&AnalysisProgress),
    progress_root: PathBuf,
    entries_scanned: u64,
    bytes_scanned: u64,
    cache_hits: u64,
    cancelled: bool,
    truncated: bool,
    visited_dirs: HashSet<PathBuf>,
    sample_errors: Vec<String>,
}

impl ScanState<'_> {
    fn record_error(&mut self, path: &Path, err: &std::io::Error) {
        if self.sample_errors.len() < 16 {
            self.sample_errors
                .push(format!("{}: {}", path.display(), err));
        }
    }

    fn note_error(&mut self, path: &Path, message: &str) {
        if self.sample_errors.len() < 16 {
            self.sample_errors
                .push(format!("{}: {}", path.display(), message));
        }
    }

    fn maybe_progress(&mut self, path: &Path, force: bool) {
        let every = self.config.progress_every;
        if !force && (every == 0 || self.entries_scanned % every != 0) {
            return;
        }
        let progress = AnalysisProgress {
            root: self.progress_root.clone(),
            entries_scanned: self.entries_scanned,
            bytes_scanned: self.bytes_scanned,
            current_path: Some(path.to_path_buf()),
            done: false,
            cancelled: self.cancelled,
            truncated: self.truncated,
        };
        let cb = &mut *self.progress_cb;
        cb(&progress);
    }
}

/// Analyzer engine. Reuse one instance for consistent config/hooks.
pub struct Analyzer {
    config: AnalysisConfig,
    stats_provider: Arc<dyn VolumeStatsProvider>,
    cache: Option<Arc<dyn AnalysisCache>>,
}

impl Analyzer {
    pub fn new(config: AnalysisConfig) -> Self {
        Self {
            config,
            stats_provider: Arc::new(FsVolumeStatsProvider),
            cache: None,
        }
    }

    pub fn with_volume_stats_provider(
        mut self,
        provider: Arc<dyn VolumeStatsProvider>,
    ) -> Self {
        self.stats_provider = provider;
        self
    }

    pub fn with_cache(mut self, cache: Arc<dyn AnalysisCache>) -> Self {
        self.cache = Some(cache);
        self
    }

    pub fn config(&self) -> &AnalysisConfig {
        &self.config
    }

    pub fn analyze(&self, roots: &[PathBuf], cancel: &CancelToken) -> AnalysisReport {
        let mut noop = |_: &AnalysisProgress| {};
        self.analyze_with_progress(roots, cancel, &mut noop)
    }

    pub fn analyze_with_progress(
        &self,
        roots: &[PathBuf],
        cancel: &CancelToken,
        progress: &mut dyn FnMut(&AnalysisProgress),
    ) -> AnalysisReport {
        let start = Instant::now();
        let now_ms = self.config.now_ms.unwrap_or_else(crate::current_time_ms);
        let exclusions: HashSet<String> = self
            .config
            .exclusions
            .iter()
            .map(|s| s.trim().to_lowercase())
            .collect();

        // Dedupe nested roots: disable any root whose path is a subdirectory
        // of another enabled root, to avoid double‑counting.
        let root_configs: Vec<RootConfig> = roots
            .iter()
            .map(|p| RootConfig::new(IndexLocation::new(BackendId(0), p.clone())))
            .collect();
        dedupe_roots(root_configs.clone());
        let enabled_roots: Vec<&RootConfig> = root_configs
            .iter()
            .filter(|rc| rc.enabled)
            .map(|rc| rc as &RootConfig)
            .collect();

        let mut state = ScanState {
            config: &self.config,
            cancel,
            now_ms,
            progress_cb: progress,
            progress_root: PathBuf::new(),
            entries_scanned: 0,
            bytes_scanned: 0,
            cache_hits: 0,
            cancelled: false,
            truncated: false,
            visited_dirs: HashSet::new(),
            sample_errors: Vec::new(),
        };

        let mut roots_report: Vec<RootAnalysis> = Vec::new();
        let mut aggregate = SubtreeStats {
            complete: true,
            ..Default::default()
        };

        for root in enabled_roots {
            if cancel.is_cancelled() {
                state.cancelled = true;
                break;
            }
            state.progress_root = root.clone();
            let root_meta = match fs::symlink_metadata(root) {
                Ok(m) if m.is_dir() => m,
                Ok(_) => {
                    aggregate.inaccessible = aggregate.inaccessible.saturating_add(1);
                    state.note_error(root, "not a directory");
                    roots_report.push(RootAnalysis {
                        root: root.clone(),
                        space: None,
                        scanned_bytes: 0,
                        file_count: 0,
                        dir_count: 0,
                        inaccessible: 1,
                        cancelled: false,
                        cache_hits: 0,
                        depth_limited: 0,
                        symlinks_skipped: 0,
                    });
                    continue;
                }
                Err(e) => {
                    aggregate.inaccessible = aggregate.inaccessible.saturating_add(1);
                    state.record_error(root, &e);
                    roots_report.push(RootAnalysis {
                        root: root.clone(),
                        space: None,
                        scanned_bytes: 0,
                        file_count: 0,
                        dir_count: 0,
                        inaccessible: 1,
                        cancelled: false,
                        cache_hits: 0,
                        depth_limited: 0,
                        symlinks_skipped: 0,
                    });
                    continue;
                }
            };
            let space = if self.config.compute_volume_stats {
                self.stats_provider.stats_for(root)
            } else {
                None
            };
            let before_cache_hits = state.cache_hits;
            if self.config.follow_symlinks {
                if let Ok(canon) = fs::canonicalize(root) {
                    state.visited_dirs.insert(canon);
                }
            }
            let subtree = self.scan_dir(root, &root_meta, 0, &exclusions, &mut state);
            if cancel.is_cancelled() {
                state.cancelled = true;
            }
            let cache_hits = state.cache_hits.saturating_sub(before_cache_hits);
            roots_report.push(RootAnalysis {
                root: root.clone(),
                space,
                scanned_bytes: subtree.size_bytes,
                file_count: subtree.file_count,
                dir_count: subtree.dir_count,
                inaccessible: subtree.inaccessible,
                cancelled: state.cancelled,
                cache_hits,
                depth_limited: subtree.depth_limited,
                symlinks_skipped: subtree.symlinks_skipped,
            });
            aggregate.merge_child(subtree, self.config.top_files, self.config.top_folders);
            if state.cancelled || state.truncated {
                break;
            }
        }
        if cancel.is_cancelled() {
            state.cancelled = true;
        }

        let mut total_space: Option<VolumeSpace> = None;
        for r in &roots_report {
            if let Some(s) = r.space {
                let agg = total_space.get_or_insert_with(VolumeSpace::default);
                agg.total_bytes = agg.total_bytes.saturating_add(s.total_bytes);
                agg.used_bytes = agg.used_bytes.saturating_add(s.used_bytes);
                agg.free_bytes = agg.free_bytes.saturating_add(s.free_bytes);
                agg.available_bytes = agg.available_bytes.saturating_add(s.available_bytes);
            }
        }

        let done = AnalysisProgress {
            root: state.progress_root.clone(),
            entries_scanned: state.entries_scanned,
            bytes_scanned: state.bytes_scanned,
            current_path: None,
            done: true,
            cancelled: state.cancelled,
            truncated: state.truncated,
        };
        {
            let cb = &mut *state.progress_cb;
            cb(&done);
        }

        AnalysisReport {
            roots: roots_report,
            total_size_bytes: aggregate.size_bytes,
            total_files: aggregate.file_count,
            total_dirs: aggregate.dir_count,
            inaccessible: aggregate.inaccessible,
            depth_limited: aggregate.depth_limited,
            symlinks_skipped: aggregate.symlinks_skipped,
            special_entries: aggregate.special_entries,
            total_space,
            bytes_by_extension: aggregate.bytes_by_extension,
            counts_by_extension: aggregate.counts_by_extension,
            bytes_by_category: aggregate.bytes_by_category,
            counts_by_category: aggregate.counts_by_category,
            age_buckets: aggregate.age_buckets,
            largest_files: aggregate.largest_files,
            largest_folders: aggregate.largest_folders,
            cache_hits: state.cache_hits,
            cancelled: state.cancelled,
            truncated: state.truncated,
            elapsed_ms: start.elapsed().as_millis() as u64,
            sample_errors: state.sample_errors,
        }
    }

    fn scan_dir(
        &self,
        dir: &Path,
        dir_meta: &Metadata,
        depth: usize,
        exclusions: &HashSet<String>,
        state: &mut ScanState<'_>,
    ) -> SubtreeStats {
        if state.cancel.is_cancelled() {
            state.cancelled = true;
            return SubtreeStats::default();
        }
        if state.truncated {
            return SubtreeStats::default();
        }
        if depth > self.config.max_depth {
            return SubtreeStats {
                depth_limited: 1,
                complete: true,
                ..Default::default()
            };
        }

        let dir_fingerprint = dir_fingerprint(dir);
        if let Some(cache) = &self.cache {
            if let Some(cached) = cache.load(dir) {
                if cached.complete
                    && cached.path.as_path() == dir
                    && cached.dir_fingerprint == dir_fingerprint
                {
                    state.cache_hits = state.cache_hits.saturating_add(1);
                    state.bytes_scanned = state.bytes_scanned.saturating_add(cached.size_bytes);
                    return SubtreeStats::from_cached(cached);
                }
            }
        }

        let mut stats = SubtreeStats {
            dir_count: 1,
            complete: true,
            ..Default::default()
        };

        let reader = match fs::read_dir(dir) {
            Ok(rd) => rd,
            Err(e) => {
                stats.inaccessible = stats.inaccessible.saturating_add(1);
                stats.complete = false;
                state.record_error(dir, &e);
                return stats;
            }
        };

        for entry_res in reader {
            if state.cancel.is_cancelled() {
                state.cancelled = true;
                stats.complete = false;
                break;
            }
            if let Some(limit) = self.config.max_entries {
                if state.entries_scanned >= limit {
                    state.truncated = true;
                    stats.complete = false;
                    break;
                }
            }
            let entry = match entry_res {
                Ok(e) => e,
                Err(e) => {
                    stats.inaccessible = stats.inaccessible.saturating_add(1);
                    state.record_error(dir, &e);
                    continue;
                }
            };
            state.entries_scanned = state.entries_scanned.saturating_add(1);
            let path = entry.path();
            let name_os = entry.file_name();
            let name = name_os.to_string_lossy().into_owned();
            if name == "." || name == ".." {
                continue;
            }
            if !self.config.include_hidden && name.starts_with('.') {
                state.maybe_progress(&path, false);
                continue;
            }
            if exclusions.contains(&name.to_lowercase()) {
                state.maybe_progress(&path, false);
                continue;
            }
            let meta = if self.config.follow_symlinks {
                fs::metadata(&path)
            } else {
                fs::symlink_metadata(&path)
            };
            let meta = match meta {
                Ok(m) => m,
                Err(e) => {
                    stats.inaccessible = stats.inaccessible.saturating_add(1);
                    state.record_error(&path, &e);
                    state.maybe_progress(&path, false);
                    continue;
                }
            };

            if meta.is_dir() {
                if depth + 1 > self.config.max_depth {
                    stats.depth_limited = stats.depth_limited.saturating_add(1);
                } else {
                    let mut looped = false;
                    if self.config.follow_symlinks {
                        match fs::canonicalize(&path) {
                            Ok(canon) => {
                                if !state.visited_dirs.insert(canon) {
                                    looped = true;
                                    stats.symlinks_skipped =
                                        stats.symlinks_skipped.saturating_add(1);
                                }
                            }
                            Err(e) => {
                                stats.inaccessible = stats.inaccessible.saturating_add(1);
                                state.record_error(&path, &e);
                                looped = true;
                            }
                        }
                    }
                    if !looped {
                        let child = self.scan_dir(
                            &path,
                            &meta,
                            depth + 1,
                            exclusions,
                            state,
                        );
                        let child_size = child.size_bytes;
                        let child_files = child.file_count;
                        let child_dirs = child.dir_count;
                        let child_complete = child.complete;
                        stats.merge_child(
                            child,
                            self.config.top_files,
                            self.config.top_folders,
                        );
                        if !child_complete {
                            stats.complete = false;
                        }
                        push_folder_top(
                            &mut stats.largest_folders,
                            self.config.top_folders,
                            FolderStat {
                                path: path.clone(),
                                size_bytes: child_size,
                                file_count: child_files,
                                dir_count: child_dirs,
                            },
                        );
                    }
                }
            } else if meta.is_file() {
                let size = meta.len();
                let modified_ms = metadata_modified_ms(&meta);
                let ext = file_extension_lower(&name);
                let ext_key = ext
                    .clone()
                    .unwrap_or_else(|| "(none)".to_string());
                let category = match &ext {
                    Some(e) => FileCategory::from_extension(e),
                    None => FileCategory::Other,
                };
                stats.size_bytes = stats.size_bytes.saturating_add(size);
                stats.file_count = stats.file_count.saturating_add(1);
                let b = stats
                    .bytes_by_extension
                    .entry(ext_key.clone())
                    .or_insert(0);
                *b = b.saturating_add(size);
                let c = stats
                    .counts_by_extension
                    .entry(ext_key)
                    .or_insert(0);
                *c = c.saturating_add(1);
                let cb = stats.bytes_by_category.entry(category).or_insert(0);
                *cb = cb.saturating_add(size);
                let cc = stats.counts_by_category.entry(category).or_insert(0);
                *cc = cc.saturating_add(1);
                let bucket =
                    AgeBucket::from_age_ms(modified_ms.map(|m| state.now_ms.saturating_sub(m)));
                let age = stats.age_buckets.entry(bucket).or_default();
                age.count = age.count.saturating_add(1);
                age.bytes = age.bytes.saturating_add(size);
                push_file_top(
                    &mut stats.largest_files,
                    self.config.top_files,
                    &path,
                    size,
                    modified_ms,
                    ext,
                    category,
                );
                state.bytes_scanned = state.bytes_scanned.saturating_add(size);
            } else if meta.file_type().is_symlink() {
                stats.symlinks_skipped = stats.symlinks_skipped.saturating_add(1);
            } else {
                stats.special_entries = stats.special_entries.saturating_add(1);
            }

            state.maybe_progress(&path, false);
            if state.cancelled || state.truncated {
                stats.complete = false;
                break;
            }
        }

        if stats.complete {
            stats.largest_files.sort_by(file_cmp);
            stats.largest_files.truncate(self.config.top_files);
            stats.largest_folders.sort_by(folder_cmp);
            stats.largest_folders.truncate(self.config.top_folders);
            let fp = dir_fingerprint(dir);
            if let Some(cache) = &self.cache {
                cache.store(stats.to_cached(dir, fp, dir_mtime_ms, state.now_ms));
            }
        }
        stats
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::io::Write;
    use std::sync::Mutex;
    use tempfile::tempdir;

    fn write_file(path: &Path, bytes: &[u8]) {
        let mut f = File::create(path).unwrap();
        f.write_all(bytes).unwrap();
    }

    fn sample_tree() -> tempfile::TempDir {
        let dir = tempdir().unwrap();
        fs::create_dir_all(dir.path().join("sub/deep")).unwrap();
        fs::create_dir_all(dir.path().join("emptydir")).unwrap();
        fs::create_dir_all(dir.path().join(".hidden_dir")).unwrap();
        write_file(&dir.path().join("a.txt"), b"hello");
        write_file(&dir.path().join("sub/b.bin"), &[0u8; 10]);
        write_file(&dir.path().join("sub/deep/c.jpg"), &[1u8; 8]);
        write_file(&dir.path().join(".secret"), b"abcd");
        write_file(&dir.path().join(".hidden_dir/h.txt"), b"xyz");
        dir
    }

    struct FakeStats;
    impl VolumeStatsProvider for FakeStats {
        fn stats_for(&self, _root: &Path) -> Option<VolumeSpace> {
            Some(VolumeSpace::new(1000, 400, 350))
        }
    }

    #[test]
    fn totals_match_tree_and_are_deterministic() {
        let dir = sample_tree();
        let cfg = AnalysisConfig {
            now_ms: Some(10_000_000_000_000),
            ..Default::default()
        };
        let analyzer = Analyzer::new(cfg)
            .with_volume_stats_provider(Arc::new(FakeStats));
        let cancel = CancelToken::new();
        let r1 = analyzer.analyze(&[dir.path().to_path_buf()], &cancel);
        let r2 = analyzer.analyze(&[dir.path().to_path_buf()], &cancel);

        // files: 5 + 10 + 8 + 4 + 3 = 30
        assert_eq!(r1.total_size_bytes, 30);
        assert!(!r1.cancelled);
        assert!(r1.total_files >= 5);
        // subdirs: sub, sub/deep, emptydir, .hidden_dir
        assert_eq!(r1.total_dirs, 5);
        assert_eq!(r1.bytes_by_extension.get("txt"), Some(&8));
        assert_eq!(r1.bytes_by_extension.get("jpg"), Some(&8));
        assert_eq!(r1.bytes_by_extension.get("(none)"), Some(&4));
        assert_eq!(r1.bytes_by_category.get(&FileCategory::Images), Some(&8));
        assert_eq!(r1.total_space, Some(VolumeSpace::new(1000, 400, 350)));
        let top_folder = r1.largest_folders.first().unwrap();
        assert_eq!(top_folder.path, dir.path().join("sub"));
        assert_eq!(top_folder.size_bytes, 18);
        let top_file = r1.largest_files.first().unwrap();
        assert_eq!(top_file.size_bytes, 10);

        // Deterministic across repeated runs (ignoring elapsed time).
        assert_eq!(r1.total_size_bytes, r2.total_size_bytes);
        assert_eq!(r1.total_dirs, r2.total_dirs);
        assert_eq!(r1.total_files, r2.total_files);
        assert_eq!(r1.bytes_by_extension, r2.bytes_by_extension);
        assert_eq!(r1.bytes_by_category, r2.bytes_by_category);
        assert_eq!(r1.largest_files, r2.largest_files);
        assert_eq!(r1.largest_folders, r2.largest_folders);
        assert_eq!(r1.age_buckets, r2.age_buckets);
    }

    #[test]
    fn hidden_exclusions_and_top_limits() {
        let dir = sample_tree();
        let cfg = AnalysisConfig {
            include_hidden: false,
            exclusions: vec!["sub".into()],
            top_files: 1,
            top_folders: 1,
            max_entries: None,
            now_ms: Some(crate::current_time_ms()),
            ..Default::default()
        };
        let analyzer = Analyzer::new(cfg);
        let cancel = CancelToken::new();
        let report = analyzer.analyze(&[dir.path().to_path_buf()], &cancel);
        // only a.txt (5) and emptydir directory remain
        assert_eq!(report.total_size_bytes, 5);
        assert_eq!(report.total_files, 1);
        assert_eq!(report.largest_files.len(), 1);
        assert!(report.largest_folders.len() <= 1);
        assert_eq!(report.largest_files[0].path, dir.path().join("a.txt"));
        assert!(report.bytes_by_extension.contains_key("txt"));
    }

    #[test]
    fn cancellation_before_and_during_scan() {
        let dir = sample_tree();
        let analyzer = Analyzer::new(AnalysisConfig {
            progress_every: 1,
            now_ms: Some(crate::current_time_ms()),
            ..Default::default()
        });
        let pre = CancelToken::new();
        pre.cancel();
        let stopped = analyzer.analyze(&[dir.path().to_path_buf()], &pre);
        assert!(stopped.cancelled);
        assert_eq!(stopped.total_size_bytes, 0);

        let during = CancelToken::new();
        let during_for_cb = during.clone();
        let mut progress_calls = 0u64;
        let report = analyzer.analyze_with_progress(
            &[dir.path().to_path_buf()],
            &during,
            &mut |p| {
                if !p.done {
                    progress_calls += 1;
                    if progress_calls >= 2 {
                        during_for_cb.cancel();
                    }
                }
            },
        );
        assert!(report.cancelled);
        assert!(progress_calls >= 2);
        assert!(report.total_size_bytes <= 30);
    }

    #[test]
    fn max_entries_truncates_and_marks_truncated() {
        let dir = sample_tree();
        let analyzer = Analyzer::new(AnalysisConfig {
            max_entries: Some(1),
            top_files: 1,
            now_ms: Some(crate::current_time_ms()),
            ..Default::default()
        });
        let cancel = CancelToken::new();
        let report = analyzer.analyze(&[dir.path().to_path_buf()], &cancel);
        assert!(report.truncated);
        assert!(!report.cancelled);
        assert!(report.total_size_bytes <= 30);
        assert!(report.largest_files.len() <= 1);
    }

    #[test]
    fn missing_root_counts_as_inaccessible() {
        let dir = tempdir().unwrap();
        let missing = dir.path().join("does_not_exist");
        let analyzer = Analyzer::new(AnalysisConfig::default());
        let report = analyzer.analyze(&[missing], &CancelToken::new());
        assert_eq!(report.roots.len(), 1);
        assert_eq!(report.inaccessible, 1);
        assert_eq!(report.total_size_bytes, 0);
    }

    #[test]
    fn age_buckets_classify() {
        assert_eq!(AgeBucket::from_age_ms(None), AgeBucket::Unknown);
        assert_eq!(AgeBucket::from_age_ms(Some(0)), AgeBucket::Last24Hours);
        assert_eq!(AgeBucket::from_age_ms(Some(2 * 86_400_000)), AgeBucket::Last7Days);
        assert_eq!(
            AgeBucket::from_age_ms(Some(400 * 86_400_000)),
            AgeBucket::Older
        );
        assert_eq!(AgeBucket::all().len(), 7);
    }

    #[derive(Default)]
    struct MemCache {
        map: Mutex<BTreeMap<PathBuf, CachedAnalysis>>,
    }
    impl AnalysisCache for MemCache {
        fn load(&self, path: &Path) -> Option<CachedAnalysis> {
            self.map.lock().unwrap().get(path).cloned()
        }
        fn store(&self, entry: CachedAnalysis) {
            self.map.lock().unwrap().insert(entry.path.clone(), entry);
        }
    }

    #[test]
    fn cache_reuse_keeps_totals() {
        let dir = sample_tree();
        let cache = Arc::new(MemCache::default());
        let cfg = AnalysisConfig {
            now_ms: Some(10_000_000_000_000),
            ..Default::default()
        };
        let analyzer = Analyzer::new(cfg).with_cache(cache.clone());
        let cancel = CancelToken::new();
        let first = analyzer.analyze(&[dir.path().to_path_buf()], &cancel);
        assert_eq!(first.cache_hits, 0);
        let second = analyzer.analyze(&[dir.path().to_path_buf()], &cancel);
        assert!(second.cache_hits >= 1);
        assert_eq!(first.total_size_bytes, second.total_size_bytes);
        assert_eq!(first.total_files, second.total_files);
        assert_eq!(first.total_dirs, second.total_dirs);
        assert_eq!(first.bytes_by_category, second.bytes_by_category);
        assert_eq!(first.largest_files, second.largest_files);
    }
}
