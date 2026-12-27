//! Rule-based cleanup scanner and preview plan for P5.
//!
//! Scans generated/user storage read-only, classifies matches as `Safe`,
//! `Review` or `Protected`, skips exclusions and protected app/system
//! locations, and produces a confirmable [`CleanupPlan`]. This module contains
//! no delete/trash operation: nothing is removed automatically, ever.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use rfa_api::CancelToken;
use serde::{Deserialize, Serialize};

use crate::analyzer::{file_extension_lower, metadata_modified_ms};

/// Safety class for a cleanup suggestion.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum CleanupClass {
    Safe,
    Review,
    Protected,
}

impl CleanupClass {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Safe => "safe",
            Self::Review => "review",
            Self::Protected => "protected",
        }
    }

    /// Only Safe/Review candidates may enter a cleanup preview plan.
    pub fn is_actionable(self) -> bool {
        !matches!(self, Self::Protected)
    }
}

/// Rule that produced a candidate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum CleanupRuleKind {
    LargeFile,
    OldApk,
    OldArchive,
    EmptyFolder,
    ZeroByteFile,
    OldScreenshot,
    OldDownloads,
    LargeVideo,
    TempOrLeftover,
    ThumbnailCache,
    ProtectedLocation,
}

impl CleanupRuleKind {
    pub fn class(self) -> CleanupClass {
        match self {
            Self::TempOrLeftover | Self::ThumbnailCache => CleanupClass::Safe,
            Self::ProtectedLocation => CleanupClass::Protected,
            _ => CleanupClass::Review,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::LargeFile => "large_file",
            Self::OldApk => "old_apk",
            Self::OldArchive => "old_archive",
            Self::EmptyFolder => "empty_folder",
            Self::ZeroByteFile => "zero_byte_file",
            Self::OldScreenshot => "old_screenshot",
            Self::OldDownloads => "old_downloads",
            Self::LargeVideo => "large_video",
            Self::TempOrLeftover => "temp_leftover",
            Self::ThumbnailCache => "thumbnail_cache",
            Self::ProtectedLocation => "protected_location",
        }
    }
}

#[derive(Clone, Debug)]
pub struct CleanupConfig {
    pub large_file_bytes: u64,
    pub large_video_bytes: u64,
    pub old_apk_days: u32,
    pub old_archive_days: u32,
    pub old_screenshot_days: u32,
    pub old_downloads_days: u32,
    pub temp_older_than_days: u32,
    pub include_hidden: bool,
    /// Maximum directory entries visited.
    pub max_entries: Option<u64>,
    /// Bounded candidate list; reaching it stops the scan and marks truncated.
    pub max_candidates: usize,
    /// Progress callback cadence in scanned entries.
    pub progress_every: u64,
    /// Case-insensitive exact file/folder name exclusions.
    pub excluded_names: Vec<String>,
    /// Case-insensitive substrings matched against root-relative paths.
    pub excluded_path_substrings: Vec<String>,
    /// Case-insensitive extensions excluded from rules.
    pub excluded_extensions: Vec<String>,
    /// Directory component names that are never scanned or suggested.
    pub protected_dir_names: Vec<String>,
    /// Root-relative path fragments that are protected.
    pub protected_path_fragments: Vec<String>,
    /// Fixed "now" for deterministic age rules.
    pub now_ms: Option<i64>,
}

impl Default for CleanupConfig {
    fn default() -> Self {
        Self {
            large_file_bytes: 100 * 1024 * 1024,
            large_video_bytes: 500 * 1024 * 1024,
            old_apk_days: 90,
            old_archive_days: 180,
            old_screenshot_days: 30,
            old_downloads_days: 30,
            temp_older_than_days: 1,
            include_hidden: true,
            max_entries: None,
            max_candidates: 10_000,
            progress_every: 1024,
            excluded_names: Vec::new(),
            excluded_path_substrings: Vec::new(),
            excluded_extensions: Vec::new(),
            protected_dir_names: vec![
                "Android".into(),
                "lost+found".into(),
                ".Trash".into(),
                ".Trash-1000".into(),
            ],
            protected_path_fragments: vec![
                "android/data".into(),
                "android/obb".into(),
                "android/media".into(),
            ],
            now_ms: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CleanupCandidate {
    pub path: PathBuf,
    pub size_bytes: u64,
    pub modified_ms: Option<i64>,
    pub is_dir: bool,
    pub rule: CleanupRuleKind,
    pub class: CleanupClass,
    pub reason: String,
    pub extension: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CleanupProgress {
    pub root: PathBuf,
    pub scanned_entries: u64,
    pub candidates_found: usize,
    pub current_path: Option<PathBuf>,
    pub done: bool,
    pub cancelled: bool,
    pub truncated: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CleanupReport {
    pub candidates: Vec<CleanupCandidate>,
    pub scanned_entries: u64,
    pub scanned_dirs: u64,
    pub inaccessible: u64,
    pub cancelled: bool,
    pub truncated: bool,
    /// Reclaimable bytes from Safe + Review candidates (excludes Protected).
    pub total_candidate_bytes: u64,
    pub safe_bytes: u64,
    pub review_bytes: u64,
    pub protected_entries: u64,
    pub elapsed_ms: u64,
}

impl CleanupReport {
    pub fn actionable_bytes(&self) -> u64 {
        self.safe_bytes.saturating_add(self.review_bytes)
    }

    pub fn by_class(&self) -> BTreeMap<CleanupClass, u64> {
        let mut out = BTreeMap::new();
        out.insert(CleanupClass::Safe, self.safe_bytes);
        out.insert(CleanupClass::Review, self.review_bytes);
        out.insert(CleanupClass::Protected, 0);
        out
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CleanupPlanItem {
    pub path: PathBuf,
    pub size_bytes: u64,
    pub class: CleanupClass,
    pub rule: CleanupRuleKind,
    pub reason: String,
}

/// Preview only. Contains no destructive operation; the UI must confirm every
/// item and route any deletion through `rfa-ops` trash.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CleanupPlan {
    pub items: Vec<CleanupPlanItem>,
    pub protected_skipped: usize,
    pub estimated_reclaimable_bytes: u64,
    pub safe_bytes: u64,
    pub review_bytes: u64,
    pub by_rule: BTreeMap<CleanupRuleKind, u64>,
    pub requires_confirmation: bool,
    pub auto_delete: bool,
    pub created_ms: i64,
}

impl CleanupPlan {
    pub fn from_report(report: &CleanupReport, created_ms: i64) -> Self {
        let mut items = Vec::new();
        let mut protected_skipped = 0usize;
        let mut safe_bytes = 0u64;
        let mut review_bytes = 0u64;
        let mut by_rule: BTreeMap<CleanupRuleKind, u64> = BTreeMap::new();
        for c in &report.candidates {
            if !c.class.is_actionable() {
                protected_skipped += 1;
                continue;
            }
            match c.class {
                CleanupClass::Safe => safe_bytes = safe_bytes.saturating_add(c.size_bytes),
                CleanupClass::Review => review_bytes = review_bytes.saturating_add(c.size_bytes),
                CleanupClass::Protected => {}
            }
            let entry = by_rule.entry(c.rule).or_insert(0);
            *entry = entry.saturating_add(c.size_bytes);
            items.push(CleanupPlanItem {
                path: c.path.clone(),
                size_bytes: c.size_bytes,
                class: c.class,
                rule: c.rule,
                reason: c.reason.clone(),
            });
        }
        items.sort_by(|a, b| {
            a.class
                .cmp(&b.class)
                .then_with(|| b.size_bytes.cmp(&a.size_bytes))
                .then_with(|| a.path.cmp(&b.path))
        });
        Self {
            items,
            protected_skipped,
            estimated_reclaimable_bytes: safe_bytes.saturating_add(review_bytes),
            safe_bytes,
            review_bytes,
            by_rule,
            requires_confirmation: true,
            auto_delete: false,
            created_ms,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

struct CleanupState<'a> {
    scanner: &'a CleanupScanner,
    cancel: &'a CancelToken,
    progress: &'a mut dyn FnMut(&CleanupProgress),
    root: PathBuf,
    report: CleanupReport,
    stopped: bool,
}

impl CleanupState<'_> {
    fn emit(&mut self, current: Option<&Path>, done: bool) {
        let p = CleanupProgress {
            root: self.root.clone(),
            scanned_entries: self.report.scanned_entries,
            candidates_found: self.report.candidates.len(),
            current_path: current.map(|c| c.to_path_buf()),
            done,
            cancelled: self.report.cancelled,
            truncated: self.report.truncated,
        };
        let cb = &mut *self.progress;
        cb(&p);
    }

    fn maybe_emit(&mut self, current: &Path) {
        let every = self.scanner.config.progress_every;
        if every > 0 && self.report.scanned_entries % every == 0 {
            self.emit(Some(current), false);
        }
    }
}

/// Rule-based cleanup scanner (read-only; never deletes).
pub struct CleanupScanner {
    config: CleanupConfig,
    now_ms: i64,
    excluded_names: HashSet<String>,
    excluded_path_substrings: Vec<String>,
    excluded_extensions: HashSet<String>,
    protected_dir_names: HashSet<String>,
    protected_path_fragments: Vec<String>,
}

impl CleanupScanner {
    pub fn new(config: CleanupConfig) -> Self {
        let now_ms = config.now_ms.unwrap_or_else(crate::current_time_ms);
        let excluded_names = config
            .excluded_names
            .iter()
            .map(|s| s.trim().to_lowercase())
            .collect();
        let excluded_path_substrings = config
            .excluded_path_substrings
            .iter()
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        let excluded_extensions: HashSet<String> = config
            .excluded_extensions
            .iter()
            .map(|s| s.trim().trim_start_matches('.').to_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        let protected_dir_names = config
            .protected_dir_names
            .iter()
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        let protected_path_fragments = config
            .protected_path_fragments
            .iter()
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        Self {
            config,
            now_ms,
            excluded_names,
            excluded_path_substrings,
            excluded_extensions,
            protected_dir_names,
            protected_path_fragments,
        }
    }

    pub fn config(&self) -> &CleanupConfig {
        &self.config
    }

    pub fn scan(&self, roots: &[PathBuf], cancel: &CancelToken) -> CleanupReport {
        let mut noop = |_: &CleanupProgress| {};
        self.scan_with_progress(roots, cancel, &mut noop)
    }

    pub fn scan_with_progress(
        &self,
        roots: &[PathBuf],
        cancel: &CancelToken,
        progress: &mut dyn FnMut(&CleanupProgress),
    ) -> CleanupReport {
        let start = Instant::now();
        let mut state = CleanupState {
            scanner: self,
            cancel,
            progress,
            root: PathBuf::new(),
            report: CleanupReport::default(),
            stopped: false,
        };
        state.emit(None, false);

        for root in roots {
            if cancel.is_cancelled() {
                state.report.cancelled = true;
                state.stopped = true;
                break;
            }
            if state.stopped {
                break;
            }
            state.root = root.clone();
            let root_meta = match fs::symlink_metadata(root) {
                Ok(m) if m.is_dir() => m,
                _ => {
                    state.report.inaccessible = state.report.inaccessible.saturating_add(1);
                    continue;
                }
            };
            // A root that is itself a protected directory is reported but not walked.
            let root_name_lower = root
                .file_name()
                .map(|n| n.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            if !root_name_lower.is_empty()
                && self.protected_dir_names.contains(&root_name_lower)
            {
                let reason = format!(
                    "protected location: {}",
                    root.file_name().unwrap_or_default().to_string_lossy()
                );
                self.push_candidate(
                    &mut state,
                    CleanupCandidate {
                        path: root.clone(),
                        size_bytes: 0,
                        modified_ms: metadata_modified_ms(&root_meta),
                        is_dir: true,
                        rule: CleanupRuleKind::ProtectedLocation,
                        class: CleanupClass::Protected,
                        reason,
                        extension: None,
                    },
                );
                continue;
            }
            self.scan_dir(root, 0, &mut state);
        }

        if cancel.is_cancelled() {
            state.report.cancelled = true;
        }
        state.report.elapsed_ms = start.elapsed().as_millis() as u64;
        state.emit(None, true);
        state.report
    }

    fn push_candidate(&self, state: &mut CleanupState<'_>, candidate: CleanupCandidate) -> bool {
        if state.report.candidates.len() >= self.config.max_candidates {
            state.report.truncated = true;
            state.stopped = true;
            return false;
        }
        match candidate.class {
            CleanupClass::Safe => {
                state.report.safe_bytes = state
                    .report
                    .safe_bytes
                    .saturating_add(candidate.size_bytes);
            }
            CleanupClass::Review => {
                state.report.review_bytes = state
                    .report
                    .review_bytes
                    .saturating_add(candidate.size_bytes);
            }
            CleanupClass::Protected => {
                state.report.protected_entries =
                    state.report.protected_entries.saturating_add(1);
            }
        }
        state.report.total_candidate_bytes = state
            .report
            .safe_bytes
            .saturating_add(state.report.review_bytes);
        state.report.candidates.push(candidate);
        true
    }

    fn is_excluded_rel(&self, rel: &Path, name_lower: &str) -> bool {
        if self.excluded_names.contains(name_lower) {
            return true;
        }
        if !self.excluded_path_substrings.is_empty() {
            let rel_lower = rel.to_string_lossy().to_lowercase();
            if self
                .excluded_path_substrings
                .iter()
                .any(|s| rel_lower.contains(s.as_str()))
            {
                return true;
            }
        }
        false
    }

    fn is_protected_rel(&self, rel: &Path, name_lower: &str) -> bool {
        if self.protected_dir_names.contains(name_lower) {
            return true;
        }
        for comp in rel.components() {
            let c = comp.as_os_str().to_string_lossy().to_lowercase();
            if self.protected_dir_names.contains(&c) {
                return true;
            }
        }
        if !self.protected_path_fragments.is_empty() {
            let rel_lower = rel.to_string_lossy().to_lowercase();
            if self
                .protected_path_fragments
                .iter()
                .any(|f| rel_lower.contains(f.as_str()))
            {
                return true;
            }
        }
        false
    }

    fn scan_dir(&self, root: &Path, dir: &Path, depth: usize, state: &mut CleanupState<'_>) {
        if state.stopped || state.cancel.is_cancelled() || depth > 64 {
            if state.cancel.is_cancelled() {
                state.report.cancelled = true;
            }
            return;
        }
        let dir_meta = match fs::symlink_metadata(dir) {
            Ok(m) => m,
            Err(_) => {
                state.report.inaccessible = state.report.inaccessible.saturating_add(1);
                return;
            }
        };
        let reader = match fs::read_dir(dir) {
            Ok(r) => r,
            Err(_) => {
                state.report.inaccessible = state.report.inaccessible.saturating_add(1);
                return;
            }
        };
        state.report.scanned_dirs = state.report.scanned_dirs.saturating_add(1);
        let mut had_entries = false;
        for entry_res in reader {
            if state.stopped || state.cancel.is_cancelled() {
                if state.cancel.is_cancelled() {
                    state.report.cancelled = true;
                }
                state.stopped = true;
                return;
            }
            if let Some(limit) = self.config.max_entries {
                if state.report.scanned_entries >= limit {
                    state.report.truncated = true;
                    state.stopped = true;
                    return;
                }
            }
            let entry = match entry_res {
                Ok(e) => e,
                Err(_) => {
                    state.report.inaccessible = state.report.inaccessible.saturating_add(1);
                    continue;
                }
            };
            had_entries = true;
            state.report.scanned_entries = state.report.scanned_entries.saturating_add(1);
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let name_lower = name.to_lowercase();
            if !self.config.include_hidden && name.starts_with('.') {
                state.maybe_emit(&path);
                continue;
            }
            let rel = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
            if self.is_excluded_rel(&rel, &name_lower) {
                state.maybe_emit(&path);
                continue;
            }
            let meta = match fs::symlink_metadata(&path) {
                Ok(m) => m,
                Err(_) => {
                    state.report.inaccessible = state.report.inaccessible.saturating_add(1);
                    state.maybe_emit(&path);
                    continue;
                }
            };
            if meta.file_type().is_symlink() {
                // Never follow symlinks; they cannot be suggested for cleanup.
                state.maybe_emit(&path);
                continue;
            }
            if meta.is_dir() {
                if self.is_protected_rel(&rel, &name_lower) {
                    let reason = format!("protected location: {}", rel.display());
                    self.push_candidate(
                        state,
                        CleanupCandidate {
                            path: path.clone(),
                            size_bytes: 0,
                            modified_ms: metadata_modified_ms(&meta),
                            is_dir: true,
                            rule: CleanupRuleKind::ProtectedLocation,
                            class: CleanupClass::Protected,
                            reason,
                            extension: None,
                        },
                    );
                    if state.stopped {
                        return;
                    }
                    state.maybe_emit(&path);
                    continue;
                }
                self.scan_dir(root, &path, depth + 1, state);
                if state.stopped {
                    return;
                }
            } else if meta.is_file() {
                self.evaluate_file(&path, &rel, &name, &name_lower, &meta, state);
                if state.stopped {
                    return;
                }
            }
            state.maybe_emit(&path);
        }

        // Empty folder: only complete, physically empty, non-root folders.
        if !had_entries && depth > 0 && !state.stopped && !state.report.cancelled {
            let reason = "empty folder".to_string();
            self.push_candidate(
                state,
                CleanupCandidate {
                    path: dir.to_path_buf(),
                    size_bytes: 0,
                    modified_ms: metadata_modified_ms(&dir_meta),
                    is_dir: true,
                    rule: CleanupRuleKind::EmptyFolder,
                    class: CleanupClass::Review,
                    reason,
                    extension: None,
                },
            );
        }
    }

    fn evaluate_file(
        &self,
        path: &Path,
        rel: &Path,
        name: &str,
        name_lower: &str,
        meta: &fs::Metadata,
        state: &mut CleanupState<'_>,
    ) {
        let size = meta.len();
        let modified_ms = metadata_modified_ms(meta);
        let ext = file_extension_lower(name);
        if let Some(e) = &ext {
            if self.excluded_extensions.contains(e) {
                return;
            }
        }
        let ext_lower = ext.as_deref().unwrap_or("");
        let is_download = rel
            .parent()
            .map(|p| {
                p.components().any(|c| {
                    c.as_os_str()
                        .to_string_lossy()
                        .eq_ignore_ascii_case("download")
                        || c.as_os_str()
                            .to_string_lossy()
                            .eq_ignore_ascii_case("downloads")
                })
            })
            .unwrap_or(false);
        let is_thumb_cache = rel.components().any(|c| {
            c.as_os_str()
                .to_string_lossy()
                .eq_ignore_ascii_case(".thumbnails")
        }) || name_lower.starts_with("thumbdata");

        let matched: Option<(CleanupRuleKind, CleanupClass, String)> =
            if is_thumb_cache && self.is_older_than(modified_ms, self.config.temp_older_than_days) {
                Some((
                    CleanupRuleKind::ThumbnailCache,
                    CleanupClass::Safe,
                    "thumbnail cache file".into(),
                ))
            } else if self.is_temp_name(name_lower, ext_lower)
                && self.is_older_than(modified_ms, self.config.temp_older_than_days)
            {
                Some((
                    CleanupRuleKind::TempOrLeftover,
                    CleanupClass::Safe,
                    "temporary/leftover file".into(),
                ))
            } else if size == 0 {
                Some((
                    CleanupRuleKind::ZeroByteFile,
                    CleanupClass::Review,
                    "zero-byte file".into(),
                ))
            } else if matches!(ext_lower, "apk" | "apks" | "xapk")
                && self.is_older_than(modified_ms, self.config.old_apk_days)
            {
                Some((
                    CleanupRuleKind::OldApk,
                    CleanupClass::Review,
                    format!(
                        "old APK ({} days+)",
                        self.config.old_apk_days
                    ),
                ))
            } else if is_archive_ext(ext_lower)
                && self.is_older_than(modified_ms, self.config.old_archive_days)
            {
                Some((
                    CleanupRuleKind::OldArchive,
                    CleanupClass::Review,
                    format!(
                        "old archive ({} days+)",
                        self.config.old_archive_days
                    ),
                ))
            } else if is_screenshot_name(name_lower)
                && is_image_ext(ext_lower)
                && self.is_older_than(modified_ms, self.config.old_screenshot_days)
            {
                Some((
                    CleanupRuleKind::OldScreenshot,
                    CleanupClass::Review,
                    format!(
                        "old screenshot ({} days+)",
                        self.config.old_screenshot_days
                    ),
                ))
            } else if is_download
                && self.is_older_than(modified_ms, self.config.old_downloads_days)
            {
                Some((
                    CleanupRuleKind::OldDownloads,
                    CleanupClass::Review,
                    format!(
                        "old download ({} days+)",
                        self.config.old_downloads_days
                    ),
                ))
            } else if is_video_ext(ext_lower) && size >= self.config.large_video_bytes {
                Some((
                    CleanupRuleKind::LargeVideo,
                    CleanupClass::Review,
                    format!("large video ({} bytes)", size),
                ))
            } else if size >= self.config.large_file_bytes {
                Some((
                    CleanupRuleKind::LargeFile,
                    CleanupClass::Review,
                    format!("large file ({} bytes)", size),
                ))
            } else {
                None
            };

        if let Some((rule, class, reason)) = matched {
            self.push_candidate(
                state,
                CleanupCandidate {
                    path: path.to_path_buf(),
                    size_bytes: size,
                    modified_ms,
                    is_dir: false,
                    rule,
                    class,
                    reason,
                    extension: ext,
                },
            );
        }
    }

    fn is_older_than(&self, modified_ms: Option<i64>, days: u32) -> bool {
        let Some(modified) = modified_ms else {
            return false;
        };
        let age = self.now_ms.saturating_sub(modified);
        let threshold = (days as i64).saturating_mul(86_400_000);
        age >= 0 && age >= threshold
    }

    fn is_temp_name(&self, name_lower: &str, ext_lower: &str) -> bool {
        if matches!(
            ext_lower,
            "tmp" | "temp" | "part" | "partial" | "crdownload" | "download" | "trash"
                | "swp" | "swo"
        ) {
            return true;
        }
        if name_lower.ends_with('~') {
            return true;
        }
        matches!(name_lower, ".ds_store" | "thumbs.db" | "desktop.ini")
    }
}

fn is_archive_ext(ext: &str) -> bool {
    matches!(
        ext,
        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" | "zst" | "tgz" | "iso"
    )
}

fn is_image_ext(ext: &str) -> bool {
    matches!(ext, "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "heic" | "heif")
}

fn is_video_ext(ext: &str) -> bool {
    matches!(
        ext,
        "mp4" | "mkv" | "mov" | "avi" | "webm" | "3gp" | "m4v" | "flv" | "wmv"
    )
}

fn is_screenshot_name(name_lower: &str) -> bool {
    name_lower.contains("screenshot") || name_lower.contains("screen_shot")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::io::Write;
    use tempfile::tempdir;

    fn write(path: &Path, bytes: &[u8]) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        let mut f = File::create(path).unwrap();
        f.write_all(bytes).unwrap();
    }

    /// `now` far enough in the future that files created during the test are "old".
    fn future_now() -> i64 {
        crate::current_time_ms().saturating_add(400 * 86_400_000)
    }

    fn build_tree() -> tempfile::TempDir {
        let dir = tempdir().unwrap();
        let root = dir.path();
        write(&root.join("big.mkv"), &vec![0u8; 64]);
        write(&root.join("big.bin"), &vec![0u8; 32]);
        write(&root.join("empty.txt"), b"");
        write(&root.join("junk.tmp"), b"tmp");
        write(&root.join("Download/old-download.pdf"), b"download");
        write(&root.join("Screenshots/Screenshot_2020-01-01.png"), b"png");
        write(&root.join("old.zip"), b"zipdata");
        write(&root.join("app.apk"), b"apkdata");
        write(&root.join(".thumbnails/cache.jpg"), b"thumb");
        fs::create_dir_all(root.join("emptydir")).unwrap();
        fs::create_dir_all(root.join("Android/data/com.example")).unwrap();
        write(&root.join("Android/data/com.example/cache.tmp"), b"ignore");
        write(&root.join("skipme/old.tmp"), b"skip");
        dir
    }

    fn config_for(now: i64) -> CleanupConfig {
        CleanupConfig {
            large_file_bytes: 32,
            large_video_bytes: 32,
            old_apk_days: 30,
            old_archive_days: 30,
            old_screenshot_days: 30,
            old_downloads_days: 30,
            temp_older_than_days: 1,
            excluded_names: vec!["skipme".into()],
            excluded_extensions: vec!["bin".into()],
            now_ms: Some(now),
            ..Default::default()
        }
    }

    #[test]
    fn classifies_rules_and_exclusions() {
        let dir = build_tree();
        let scanner = CleanupScanner::new(config_for(future_now()));
        let report = scanner.scan(&[dir.path().to_path_buf()], &CancelToken::new());
        assert!(!report.cancelled);
        let by_name = |needle: &str| {
            report
                .candidates
                .iter()
                .find(|c| c.path.to_string_lossy().contains(needle))
        };
        assert_eq!(by_name("junk.tmp").unwrap().class, CleanupClass::Safe);
        assert_eq!(by_name("junk.tmp").unwrap().rule, CleanupRuleKind::TempOrLeftover);
        assert_eq!(by_name("empty.txt").unwrap().rule, CleanupRuleKind::ZeroByteFile);
        assert_eq!(by_name("app.apk").unwrap().rule, CleanupRuleKind::OldApk);
        assert_eq!(by_name("old.zip").unwrap().rule, CleanupRuleKind::OldArchive);
        assert_eq!(
            by_name("Screenshot_2020-01-01.png").unwrap().rule,
            CleanupRuleKind::OldScreenshot
        );
        assert_eq!(
            by_name("old-download.pdf").unwrap().rule,
            CleanupRuleKind::OldDownloads
        );
        assert_eq!(by_name("big.mkv").unwrap().rule, CleanupRuleKind::LargeVideo);
        assert_eq!(by_name("emptydir").unwrap().rule, CleanupRuleKind::EmptyFolder);
        assert_eq!(
            by_name(".thumbnails").unwrap().rule,
            CleanupRuleKind::ThumbnailCache
        );
        assert_eq!(by_name(".thumbnails").unwrap().class, CleanupClass::Safe);
        // excluded extension and excluded directory produce no candidates
        assert!(by_name("big.bin").is_none());
        assert!(by_name("skipme").is_none());
        // protected directory is reported as Protected and not descended into
        let protected = by_name("Android").unwrap();
        assert_eq!(protected.class, CleanupClass::Protected);
        assert_eq!(protected.rule, CleanupRuleKind::ProtectedLocation);
        assert!(by_name("com.example/cache.tmp").is_none());
        // totals: safe + review only, protected not counted
        assert_eq!(report.safe_bytes, 3 + 4);
        assert_eq!(report.total_candidate_bytes, report.safe_bytes + report.review_bytes);
        assert_eq!(report.protected_entries, 1);
    }

    #[test]
    fn preview_plan_lists_actionable_only_and_never_auto_deletes() {
        let dir = build_tree();
        let scanner = CleanupScanner::new(config_for(future_now()));
        let report = scanner.scan(&[dir.path().to_path_buf()], &CancelToken::new());
        let plan = CleanupPlan::from_report(&report, 1234);
        assert!(plan.requires_confirmation);
        assert!(!plan.auto_delete);
        assert_eq!(plan.created_ms, 1234);
        assert!(plan.items.iter().all(|i| i.class != CleanupClass::Protected));
        assert!(plan
            .items
            .iter()
            .all(|i| !i.path.to_string_lossy().contains("Android")));
        assert_eq!(plan.protected_skipped, 1);
        assert_eq!(plan.estimated_reclaimable_bytes, report.total_candidate_bytes);
        assert_eq!(plan.safe_bytes, report.safe_bytes);
        assert_eq!(plan.review_bytes, report.review_bytes);
        assert_eq!(
            plan.items
                .first()
                .map(|i| i.class),
            Some(CleanupClass::Safe)
        );
        let mut plan2 = plan.clone();
        plan2.items.clear();
        assert!(plan2.is_empty());
    }

    #[test]
    fn cancellation_and_limits() {
        let dir = build_tree();
        let now = future_now();
        let canceled = CancelToken::new();
        canceled.cancel();
        let scanner = CleanupScanner::new(config_for(now));
        let report = scanner.scan(&[dir.path().to_path_buf()], &canceled);
        assert!(report.cancelled);
        assert!(report.candidates.is_empty());

        let limited = CleanupScanner::new(CleanupConfig {
            max_entries: Some(1),
            ..config_for(now)
        });
        let report = limited.scan(&[dir.path().to_path_buf()], &CancelToken::new());
        assert!(report.truncated);
        assert!(report.scanned_entries <= 1);

        let capped = CleanupScanner::new(CleanupConfig {
            max_candidates: 1,
            progress_every: 1,
            ..config_for(now)
        });
        let mut calls = 0u64;
        let report = capped.scan_with_progress(
            &[dir.path().to_path_buf()],
            &CancelToken::new(),
            &mut |p| {
                if p.done {
                    calls += 1;
                }
            },
        );
        assert!(report.truncated);
        assert_eq!(report.candidates.len(), 1);
        assert_eq!(calls, 1);
    }

    #[test]
    fn hidden_toggle_and_missing_root() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        write(&root.join(".hidden.tmp"), b"x");
        let with_hidden = CleanupScanner::new(CleanupConfig {
            now_ms: Some(future_now()),
            ..Default::default()
        });
        let report = with_hidden.scan(&[root.to_path_buf()], &CancelToken::new());
        assert!(report.candidates.iter().any(|c| c.path.ends_with(".hidden.tmp")));
        let without_hidden = CleanupScanner::new(CleanupConfig {
            include_hidden: false,
            now_ms: Some(future_now()),
            ..Default::default()
        });
        let report = without_hidden.scan(&[root.to_path_buf()], &CancelToken::new());
        assert!(!report.candidates.iter().any(|c| c.path.ends_with(".hidden.tmp")));
        let missing = root.join("missing");
        let report = with_hidden.scan(&[missing], &CancelToken::new());
        assert_eq!(report.inaccessible, 1);
        assert!(report.candidates.is_empty());
    }
}
