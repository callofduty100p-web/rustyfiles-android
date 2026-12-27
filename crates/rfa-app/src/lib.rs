//! `rfa-app` — application and storage layer shared by the Android and desktop
//! shells.
//!
//! This crate is platform-neutral: it owns real filesystem access (listing,
//! bounded text previews, volume statistics) and a background worker service,
//! and never imports Slint, JNI or Android types. All blocking I/O runs on the
//! `rfa-real-io` worker thread; the UI thread only sends requests and polls
//! responses.
//!
//! Safety rules for real storage:
//! - Every path is canonicalised and must stay inside the configured root.
//! - Symlinks are never followed for reads and are skipped in listings.
//! - Listings and previews are bounded in entries/bytes.
//! - Real mode is read-only in this build: mutations are gated by the UI layer
//!   and no demo mutation path is ever applied to real nodes.

#![deny(unsafe_code)]

use std::collections::VecDeque;
use std::fmt;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};

use rfa_api::{BackendId, CancelToken, FsBackend, Kind, ListingSink, Location, Meta, RawEntry};
use rfa_fs::{DIRECT_BACKEND_ID, DirectFs, VolumeStats};

pub use rfa_fs::VolumeStats as StorageStats;

/// Maximum number of entries returned for one real directory listing.
pub const MAX_LIST_ENTRIES: usize = 5000;
/// Default maximum bytes read for a text preview.
pub const MAX_PREVIEW_BYTES: usize = 64 * 1024;
/// Maximum directory entries examined by one recursive search.
pub const MAX_SEARCH_VISITED: usize = 50_000;
/// Maximum matches returned by one recursive search.
pub const MAX_SEARCH_RESULTS: usize = 1_000;
/// Maximum directory depth descended into by one recursive search (entries
/// directly inside the search root are at depth 1).
pub const MAX_SEARCH_DEPTH: usize = 32;

/// Errors surfaced by the real storage layer (kept small and UI-friendly).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AppError {
    /// The path is outside the configured root or escapes via `..`/symlink.
    OutsideRoot,
    /// The path does not exist.
    NotFound,
    /// The path is not a directory / file as required.
    WrongKind(String),
    /// Permission denied by the OS.
    PermissionDenied,
    /// The operation is not supported in this build (for example mutations).
    Unsupported(&'static str),
    /// Any other I/O or platform error.
    Other(String),
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AppError::OutsideRoot => f.write_str("path is outside the shared storage root"),
            AppError::NotFound => f.write_str("file or folder not found"),
            AppError::WrongKind(msg) => write!(f, "{msg}"),
            AppError::PermissionDenied => f.write_str("permission denied"),
            AppError::Unsupported(msg) => f.write_str(msg),
            AppError::Other(msg) => f.write_str(msg),
        }
    }
}

impl std::error::Error for AppError {}

impl From<std::io::Error> for AppError {
    fn from(error: std::io::Error) -> Self {
        use std::io::ErrorKind;
        match error.kind() {
            ErrorKind::NotFound => AppError::NotFound,
            ErrorKind::PermissionDenied => AppError::PermissionDenied,
            _ => AppError::Other(error.to_string()),
        }
    }
}

/// One entry of a real directory listing, ready for the UI model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RealEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub size: u64,
    pub modified_ms: i64,
    pub mime: Option<String>,
    pub hidden: bool,
}

/// Result of listing one real directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RealListing {
    pub path: PathBuf,
    pub entries: Vec<RealEntry>,
    /// True when the directory had more than [`MAX_LIST_ENTRIES`] entries.
    pub truncated: bool,
}

/// Result of recursively searching real file and folder names under a path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RealSearch {
    /// Canonical search root that was walked.
    pub root: PathBuf,
    /// The query exactly as supplied.
    pub query: String,
    /// Matching entries, sorted directories-first, then by lowercased name and
    /// path. At most `max_search_results` entries.
    pub entries: Vec<RealEntry>,
    /// Number of directory entries examined (including skipped symlinks,
    /// special files and non-matching names).
    pub visited: usize,
    /// True when a visited-entry, result or depth limit stopped the walk.
    pub truncated: bool,
    /// True when cancellation was observed; `entries` holds the matches found
    /// up to that point.
    pub cancelled: bool,
}

/// A bounded text preview read from a real file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RealPreview {
    /// UTF-8 text (lossy) for text-like files; `None` for binary content.
    pub text: Option<String>,
    /// True when the file was larger than the read limit.
    pub truncated: bool,
    pub bytes_read: usize,
}

/// Real filesystem facade rooted at one shared-storage directory.
#[derive(Clone)]
pub struct RealFs {
    root: PathBuf,
    max_entries: usize,
    max_search_visited: usize,
    max_search_results: usize,
    max_search_depth: usize,
}

impl RealFs {
    /// Creates a real-storage facade. `root` must exist and be a directory.
    pub fn new(root: impl AsRef<Path>) -> Result<Self, AppError> {
        let root = std::fs::canonicalize(root.as_ref()).map_err(AppError::from)?;
        let meta = std::fs::metadata(&root).map_err(AppError::from)?;
        if !meta.is_dir() {
            return Err(AppError::WrongKind(
                "storage root is not a directory".into(),
            ));
        }
        Ok(Self {
            root,
            max_entries: MAX_LIST_ENTRIES,
            max_search_visited: MAX_SEARCH_VISITED,
            max_search_results: MAX_SEARCH_RESULTS,
            max_search_depth: MAX_SEARCH_DEPTH,
        })
    }

    /// Overrides the entry cap (used by tests; clamped to at least 1).
    pub fn with_max_entries(mut self, max_entries: usize) -> Self {
        self.max_entries = max_entries.max(1);
        self
    }

    /// Overrides the recursive-search bounds (used by tests; each is clamped
    /// to at least 1).
    pub fn with_search_limits(
        mut self,
        max_visited: usize,
        max_results: usize,
        max_depth: usize,
    ) -> Self {
        self.max_search_visited = max_visited.max(1);
        self.max_search_results = max_results.max(1);
        self.max_search_depth = max_depth.max(1);
        self
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Canonicalises `path` and rejects anything outside the configured root.
    pub fn resolve_existing(&self, path: &Path) -> Result<PathBuf, AppError> {
        if !path.is_absolute() {
            return Err(AppError::OutsideRoot);
        }
        let canonical = std::fs::canonicalize(path).map_err(AppError::from)?;
        if !canonical.starts_with(&self.root) {
            return Err(AppError::OutsideRoot);
        }
        Ok(canonical)
    }

    /// Volume capacity/free/available statistics for the configured root's
    /// filesystem (uses `statvfs` on Unix).
    pub fn volume_stats(&self) -> Result<VolumeStats, AppError> {
        rfa_fs::volume_stats(&self.root).map_err(|err| AppError::Other(err.to_string()))
    }

    /// Lists one directory. Symlinks and special files are skipped; regular
    /// files and directories are returned (bounded to `max_entries`).
    pub fn list(&self, path: &Path) -> Result<RealListing, AppError> {
        let dir = self.resolve_existing(path)?;
        let meta = std::fs::metadata(&dir).map_err(AppError::from)?;
        if !meta.is_dir() {
            return Err(AppError::WrongKind("path is not a directory".into()));
        }

        let direct = DirectFs::new(DIRECT_BACKEND_ID)
            .with_batch_size(256)
            .with_metadata(false);
        let location = Location::new(BackendId(DIRECT_BACKEND_ID.0), dir.as_os_str());
        let mut collector = NameCollector::default();
        let cancel = CancelToken::new();
        direct
            .list(&location, &mut collector, &cancel)
            .map_err(|err| AppError::Other(err.to_string()))?;

        let total_paths = collector.entries.len();
        let truncated = total_paths > self.max_entries;
        let mut entries = Vec::with_capacity(total_paths.min(self.max_entries));
        for (name, kind) in collector.entries.into_iter().take(self.max_entries) {
            // Skip symlinks/special files: never follow links out of the root.
            if !matches!(kind, Kind::File | Kind::Dir) {
                continue;
            }
            let child = dir.join(&name);
            let child_meta = match std::fs::symlink_metadata(&child) {
                Ok(meta) => meta,
                Err(_) => continue,
            };
            if child_meta.file_type().is_symlink() {
                continue;
            }
            let is_dir = child_meta.is_dir();
            let name_text = name.to_string_lossy().into_owned();
            let modified_ms = child_meta
                .modified()
                .ok()
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0);
            entries.push(RealEntry {
                hidden: name_text.starts_with('.'),
                name: name_text,
                path: child,
                is_dir,
                size: if is_dir { 0 } else { child_meta.len() },
                modified_ms,
                mime: None,
            });
        }
        entries.sort_by(|a, b| {
            b.is_dir
                .cmp(&a.is_dir)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        Ok(RealListing {
            path: dir,
            entries,
            truncated,
        })
    }

    /// Recursively searches `root_path` for files and folders whose name
    /// contains `query`, case-insensitively (Unicode lowercase).
    ///
    /// - `root_path` must resolve inside the configured storage root and must
    ///   not itself be a symlink; otherwise an error is returned.
    /// - Symlinks and special files (FIFOs, sockets, devices) are skipped and
    ///   never followed. Unreadable subdirectories are skipped.
    /// - Hidden entries (names starting with `.`) are included, matching
    ///   [`RealFs::list`]; each match carries `hidden`.
    /// - An empty query returns an empty result (with `visited == 0`).
    /// - Work is bounded by the configured visited-entry, result and depth
    ///   limits. Hitting the visited or result limit stops the walk and sets
    ///   `truncated`; a directory at the depth limit is not descended into and
    ///   also sets `truncated`.
    /// - Cancellation is checked before every directory and every entry; a
    ///   cancelled search returns matches found so far with `cancelled = true`.
    ///
    /// Results are sorted directories-first, then by lowercased name, then by
    /// path. Within each directory entries are examined in name order, so a
    /// complete walk is deterministic and independent of filesystem order.
    pub fn search(
        &self,
        root_path: &Path,
        query: &str,
        cancel: &CancelToken,
    ) -> Result<RealSearch, AppError> {
        if !root_path.is_absolute() {
            return Err(AppError::OutsideRoot);
        }
        let link_meta = std::fs::symlink_metadata(root_path).map_err(AppError::from)?;
        if link_meta.file_type().is_symlink() {
            return Err(AppError::Unsupported("symlinks are not searched"));
        }
        let start = self.resolve_existing(root_path)?;
        let meta = std::fs::metadata(&start).map_err(AppError::from)?;
        if !meta.is_dir() {
            return Err(AppError::WrongKind("path is not a directory".into()));
        }

        let mut result = RealSearch {
            root: start.clone(),
            query: query.to_string(),
            entries: Vec::new(),
            visited: 0,
            truncated: false,
            cancelled: false,
        };
        if cancel.is_cancelled() {
            result.cancelled = true;
            return Ok(result);
        }
        if query.is_empty() {
            return Ok(result);
        }
        let needle = query.to_lowercase();
        let max_visited = self.max_search_visited.max(1);
        let max_results = self.max_search_results.max(1);
        let max_depth = self.max_search_depth.max(1);

        // Explicit DFS stack of (directory, depth); root itself is depth 0.
        let mut stack: Vec<(PathBuf, usize)> = vec![(start, 0)];
        'walk: while let Some((dir, depth)) = stack.pop() {
            if cancel.is_cancelled() {
                result.cancelled = true;
                break;
            }
            if result.visited >= max_visited {
                result.truncated = true;
                break;
            }

            // Collect at most the remaining visit budget (plus one entry to
            // detect truncation), keeping memory bounded per directory.
            let remaining = max_visited - result.visited;
            let mut children = Vec::new();
            let mut visited_cap_hit = false;
            let reader = match std::fs::read_dir(&dir) {
                Ok(reader) => reader,
                Err(_) => continue,
            };
            for child in reader {
                if cancel.is_cancelled() {
                    result.cancelled = true;
                    break 'walk;
                }
                let child = match child {
                    Ok(child) => child,
                    Err(_) => continue,
                };
                children.push(child.file_name());
                if children.len() > remaining {
                    result.truncated = true;
                    visited_cap_hit = true;
                    children.truncate(remaining);
                    break;
                }
            }
            children.sort();

            for name in children {
                if cancel.is_cancelled() {
                    result.cancelled = true;
                    break 'walk;
                }
                result.visited += 1;
                let child_path = dir.join(&name);
                let child_meta = match std::fs::symlink_metadata(&child_path) {
                    Ok(meta) => meta,
                    Err(_) => continue,
                };
                let file_type = child_meta.file_type();
                if file_type.is_symlink() {
                    continue;
                }
                let is_dir = file_type.is_dir();
                if !is_dir && !file_type.is_file() {
                    // Skip special files (FIFO, socket, device, ...).
                    continue;
                }
                let name_text = name.to_string_lossy().into_owned();
                if name_text.to_lowercase().contains(&needle) {
                    if result.entries.len() >= max_results {
                        result.truncated = true;
                        break 'walk;
                    }
                    let modified_ms = child_meta
                        .modified()
                        .ok()
                        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|d| d.as_millis() as i64)
                        .unwrap_or(0);
                    result.entries.push(RealEntry {
                        hidden: name_text.starts_with('.'),
                        name: name_text,
                        path: child_path.clone(),
                        is_dir,
                        size: if is_dir { 0 } else { child_meta.len() },
                        modified_ms,
                        mime: None,
                    });
                }
                if is_dir {
                    let child_depth = depth + 1;
                    if child_depth >= max_depth {
                        // Do not descend past the depth limit.
                        result.truncated = true;
                    } else {
                        stack.push((child_path, child_depth));
                    }
                }
            }
            if visited_cap_hit {
                break;
            }
        }

        result.entries.sort_by(|a, b| {
            b.is_dir
                .cmp(&a.is_dir)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                .then_with(|| a.path.cmp(&b.path))
        });
        Ok(result)
    }

    /// Reads a bounded text preview. Returns `text: None` for binary content
    /// (NUL bytes or mostly non-UTF-8), and never follows symlinks.
    pub fn read_preview(&self, path: &Path, max_bytes: usize) -> Result<RealPreview, AppError> {
        let link_meta = std::fs::symlink_metadata(path).map_err(AppError::from)?;
        if link_meta.file_type().is_symlink() {
            return Err(AppError::Unsupported("symlinks are not previewed"));
        }
        let file_path = self.resolve_existing(path)?;
        let meta = std::fs::metadata(&file_path).map_err(AppError::from)?;
        if !meta.is_file() {
            return Err(AppError::WrongKind("path is not a regular file".into()));
        }
        let limit = max_bytes.max(1);
        let file = File::open(&file_path).map_err(AppError::from)?;
        let mut buffer = Vec::with_capacity(limit.min(meta.len() as usize).min(64 * 1024));
        file.take(limit as u64)
            .read_to_end(&mut buffer)
            .map_err(AppError::from)?;
        let bytes_read = buffer.len();
        let truncated = meta.len() > limit as u64;
        if buffer.iter().take(8192).any(|&b| b == 0) {
            return Ok(RealPreview {
                text: None,
                truncated,
                bytes_read,
            });
        }
        // Heuristic: if the first chunk contains many control bytes it is binary.
        let sample = &buffer[..buffer.len().min(4096)];
        let control = sample
            .iter()
            .filter(|&&b| b < 0x09 || (b > 0x0d && b < 0x20))
            .count();
        if !sample.is_empty() && control * 10 > sample.len() {
            return Ok(RealPreview {
                text: None,
                truncated,
                bytes_read,
            });
        }
        // Lossy UTF-8 keeps the preview usable for files in legacy encodings.
        let text = String::from_utf8_lossy(&buffer).into_owned();
        Ok(RealPreview {
            text: Some(text),
            truncated,
            bytes_read,
        })
    }
}

/// Minimal `ListingSink` collecting names and kinds (metadata pass disabled).
#[derive(Default)]
struct NameCollector {
    entries: Vec<(std::ffi::OsString, Kind)>,
}

impl ListingSink for NameCollector {
    fn batch(&mut self, raw: &[RawEntry<'_>]) {
        for entry in raw {
            self.entries.push((entry.name.to_os_string(), entry.kind));
        }
    }

    fn metadata(&mut self, _index: u32, _meta: &Meta) {}
}

// ============================================================================
// Background worker service (all real I/O off the UI thread)
// ============================================================================

/// Request sent from the UI thread to the `rfa-real-io` worker.
#[derive(Clone, Debug)]
pub enum Request {
    List {
        tag: String,
        path: PathBuf,
    },
    Stats,
    Preview {
        tag: String,
        path: PathBuf,
    },
    Search {
        tag: String,
        path: PathBuf,
        query: String,
    },
}

/// Response delivered back to the UI thread.
#[derive(Clone, Debug)]
pub enum Response {
    Listed {
        tag: String,
        listing: Result<RealListing, AppError>,
    },
    Stats {
        stats: Result<StorageStats, AppError>,
    },
    Preview {
        tag: String,
        preview: Result<RealPreview, AppError>,
    },
    Searched {
        tag: String,
        result: Result<RealSearch, AppError>,
    },
}

/// Cancellation tokens for queued and currently running searches.
#[derive(Default)]
struct SearchCancels {
    pending: VecDeque<CancelToken>,
    active: Option<CancelToken>,
}

impl SearchCancels {
    fn cancel_all(&mut self) {
        for token in self.pending.drain(..) {
            token.cancel();
        }
        if let Some(token) = self.active.take() {
            token.cancel();
        }
    }

    fn push_new(&mut self) {
        self.cancel_all();
        self.pending.push_back(CancelToken::new());
    }

    fn next_token(&mut self) -> CancelToken {
        let token = self.pending.pop_front().unwrap_or_default();
        self.active = Some(token.clone());
        token
    }
}

fn lock_cancels(state: &Mutex<SearchCancels>) -> MutexGuard<'_, SearchCancels> {
    state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn execute(fs: &RealFs, request: Request, cancels: &Mutex<SearchCancels>) -> Response {
    match request {
        Request::List { tag, path } => Response::Listed {
            tag,
            listing: fs.list(&path),
        },
        Request::Stats => Response::Stats {
            stats: fs.volume_stats(),
        },
        Request::Preview { tag, path } => Response::Preview {
            tag,
            preview: fs.read_preview(&path, MAX_PREVIEW_BYTES),
        },
        Request::Search { tag, path, query } => {
            let cancel = lock_cancels(cancels).next_token();
            Response::Searched {
                tag,
                result: fs.search(&path, &query, &cancel),
            }
        }
    }
}

/// Owns the real-I/O worker thread and its channels. Every request is executed
/// off the UI thread; `try_recv` never blocks.
pub struct RealService {
    fs: Arc<RealFs>,
    requests: Sender<Request>,
    responses: Receiver<Response>,
    search_cancels: Arc<Mutex<SearchCancels>>,
}

impl RealService {
    /// Spawns the worker thread. The thread exits when the service is dropped
    /// (its request channel disconnects).
    pub fn spawn(fs: RealFs) -> Result<Self, AppError> {
        let fs = Arc::new(fs);
        let (request_tx, request_rx) = mpsc::channel::<Request>();
        let (response_tx, response_rx) = mpsc::channel::<Response>();
        let search_cancels = Arc::new(Mutex::new(SearchCancels::default()));
        let worker_fs = Arc::clone(&fs);
        let worker_cancels = Arc::clone(&search_cancels);
        std::thread::Builder::new()
            .name("rfa-real-io".into())
            .spawn(move || {
                for request in request_rx {
                    let response = execute(&worker_fs, request, &worker_cancels);
                    if response_tx.send(response).is_err() {
                        break;
                    }
                }
            })
            .map_err(|err| AppError::Other(format!("failed to start real I/O worker: {err}")))?;
        Ok(Self {
            fs,
            requests: request_tx,
            responses: response_rx,
            search_cancels,
        })
    }

    pub fn fs(&self) -> &Arc<RealFs> {
        &self.fs
    }

    pub fn request_list(&self, tag: impl Into<String>, path: PathBuf) -> bool {
        self.requests
            .send(Request::List {
                tag: tag.into(),
                path,
            })
            .is_ok()
    }

    pub fn request_stats(&self) -> bool {
        self.requests.send(Request::Stats).is_ok()
    }

    pub fn request_preview(&self, tag: impl Into<String>, path: PathBuf) -> bool {
        self.requests
            .send(Request::Preview {
                tag: tag.into(),
                path,
            })
            .is_ok()
    }

    /// Queues a recursive name search off the UI thread. Any previous search
    /// (pending or running) is cancelled first; the result arrives as
    /// [`Response::Searched`] with the same `tag`.
    pub fn request_search(
        &self,
        tag: impl Into<String>,
        path: PathBuf,
        query: impl Into<String>,
    ) -> bool {
        lock_cancels(&self.search_cancels).push_new();
        self.requests
            .send(Request::Search {
                tag: tag.into(),
                path,
                query: query.into(),
            })
            .is_ok()
    }

    /// Cancels the queued and currently running search. Its
    /// [`Response::Searched`] reports `cancelled = true`.
    pub fn cancel_search(&self) {
        lock_cancels(&self.search_cancels).cancel_all();
    }

    /// Non-blocking poll for the next response, if any.
    pub fn try_recv(&self) -> Option<Response> {
        self.responses.try_recv().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{Duration, Instant};
    use tempfile::tempdir;

    fn setup() -> (tempfile::TempDir, RealFs) {
        let dir = tempdir().unwrap();
        fs::create_dir(dir.path().join("Docs")).unwrap();
        fs::write(dir.path().join("hello.txt"), b"hello world").unwrap();
        fs::write(dir.path().join(".hidden"), b"secret").unwrap();
        fs::write(dir.path().join("Docs").join("note.md"), b"# note").unwrap();
        let fs = RealFs::new(dir.path()).unwrap();
        (dir, fs)
    }

    #[test]
    fn list_returns_dirs_first_with_metadata_and_hidden_flag() {
        let (dir, fs) = setup();
        let listing = fs.list(dir.path()).unwrap();
        assert!(!listing.truncated);
        let names: Vec<&str> = listing.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names[0], "Docs");
        assert!(names.contains(&"hello.txt"));
        assert!(names.contains(&".hidden"));
        let docs = listing.entries.iter().find(|e| e.name == "Docs").unwrap();
        assert!(docs.is_dir);
        assert_eq!(docs.size, 0);
        let hello = listing
            .entries
            .iter()
            .find(|e| e.name == "hello.txt")
            .unwrap();
        assert!(!hello.is_dir);
        assert_eq!(hello.size, 11);
        assert!(hello.modified_ms > 0);
        let hidden = listing
            .entries
            .iter()
            .find(|e| e.name == ".hidden")
            .unwrap();
        assert!(hidden.hidden);
    }

    #[test]
    fn listing_is_capped_and_flagged_truncated() {
        let dir = tempdir().unwrap();
        for i in 0..20 {
            fs::write(dir.path().join(format!("f{i:02}.txt")), b"x").unwrap();
        }
        let fs = RealFs::new(dir.path()).unwrap().with_max_entries(5);
        let listing = fs.list(dir.path()).unwrap();
        assert_eq!(listing.entries.len(), 5);
        assert!(listing.truncated);
    }

    #[test]
    fn paths_outside_root_are_rejected() {
        let (_dir, fs) = setup();
        let outside = tempdir().unwrap();
        fs::write(outside.path().join("secret.txt"), b"nope").unwrap();
        assert_eq!(fs.list(outside.path()).unwrap_err(), AppError::OutsideRoot);
        assert_eq!(
            fs.read_preview(&outside.path().join("secret.txt"), 1024)
                .unwrap_err(),
            AppError::OutsideRoot
        );
        let relative = Path::new("hello.txt");
        assert_eq!(fs.list(relative).unwrap_err(), AppError::OutsideRoot);
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_are_skipped_and_not_previewed() {
        use std::os::unix::fs::symlink;
        let (dir, fs) = setup();
        let outside = tempdir().unwrap();
        fs::write(outside.path().join("secret.txt"), b"top secret").unwrap();
        symlink(
            outside.path().join("secret.txt"),
            dir.path().join("escape.txt"),
        )
        .unwrap();
        symlink(
            dir.path().join("hello.txt"),
            dir.path().join("inside-link.txt"),
        )
        .unwrap();

        let listing = fs.list(dir.path()).unwrap();
        assert!(!listing.entries.iter().any(|e| e.name == "escape.txt"));
        assert!(!listing.entries.iter().any(|e| e.name == "inside-link.txt"));
        assert_eq!(
            fs.read_preview(&dir.path().join("escape.txt"), 1024)
                .unwrap_err(),
            AppError::Unsupported("symlinks are not previewed")
        );
    }

    #[test]
    fn preview_reads_text_binary_and_truncates() {
        let (dir, fs) = setup();
        let preview = fs
            .read_preview(&dir.path().join("hello.txt"), 1024)
            .unwrap();
        assert_eq!(preview.text.as_deref(), Some("hello world"));
        assert!(!preview.truncated);

        let small = fs.read_preview(&dir.path().join("hello.txt"), 5).unwrap();
        assert_eq!(small.text.as_deref(), Some("hello"));
        assert!(small.truncated);
        assert_eq!(small.bytes_read, 5);

        fs::write(dir.path().join("blob.bin"), [0u8, 1, 2, 3, 0, 255]).unwrap();
        let binary = fs.read_preview(&dir.path().join("blob.bin"), 1024).unwrap();
        assert!(binary.text.is_none());

        assert_eq!(
            fs.read_preview(dir.path(), 1024).unwrap_err(),
            AppError::WrongKind("path is not a regular file".into())
        );
    }

    #[test]
    fn volume_stats_are_available_for_root() {
        let (_dir, fs) = setup();
        let stats = fs.volume_stats().unwrap();
        assert!(stats.total_bytes > 0);
        assert!(stats.available_bytes <= stats.total_bytes);
    }

    #[test]
    fn worker_service_lists_and_previews_off_thread() {
        let (dir, fs) = setup();
        let service = RealService::spawn(fs).unwrap();
        assert!(service.request_stats());
        assert!(service.request_list("root", dir.path().to_path_buf()));
        assert!(service.request_preview("p1", dir.path().join("hello.txt")));
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut got_list = false;
        let mut got_preview = false;
        let mut got_stats = false;
        while !(got_list && got_preview && got_stats) {
            assert!(Instant::now() < deadline, "worker responses timed out");
            match service.try_recv() {
                Some(Response::Listed { tag, listing }) => {
                    assert_eq!(tag, "root");
                    let listing = listing.unwrap();
                    assert!(listing.entries.iter().any(|e| e.name == "hello.txt"));
                    got_list = true;
                }
                Some(Response::Preview { tag, preview }) => {
                    assert_eq!(tag, "p1");
                    assert_eq!(preview.unwrap().text.as_deref(), Some("hello world"));
                    got_preview = true;
                }
                Some(Response::Stats { stats }) => {
                    assert!(stats.unwrap().total_bytes > 0);
                    got_stats = true;
                }
                Some(Response::Searched { .. }) => {}
                None => std::thread::sleep(Duration::from_millis(5)),
            }
        }
    }

    #[test]
    fn search_finds_nested_files_and_dirs_case_insensitively() {
        let dir = tempdir().unwrap();
        fs::create_dir_all(dir.path().join("Docs/Reports/Sub")).unwrap();
        fs::write(dir.path().join("Docs/Reports/report-final.txt"), b"abc").unwrap();
        fs::write(dir.path().join("Docs/Reports/Sub/report.md"), b"xy").unwrap();
        fs::write(dir.path().join("Docs/other.txt"), b"z").unwrap();
        fs::write(dir.path().join(".report-hidden"), b"h").unwrap();
        fs::write(dir.path().join("README.md"), b"r").unwrap();
        let real = RealFs::new(dir.path()).unwrap();
        let cancel = CancelToken::new();

        let found = real.search(dir.path(), "report", &cancel).unwrap();
        assert!(!found.cancelled);
        assert!(!found.truncated);
        assert_eq!(found.root, real.root());
        assert_eq!(found.query, "report");
        let names: Vec<&str> = found.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["Reports", ".report-hidden", "report-final.txt", "report.md"]
        );

        let reports = found.entries.iter().find(|e| e.name == "Reports").unwrap();
        assert!(reports.is_dir);
        assert_eq!(reports.size, 0);
        assert_eq!(reports.path, real.root().join("Docs/Reports"));
        assert!(reports.modified_ms > 0);

        let md = found
            .entries
            .iter()
            .find(|e| e.name == "report.md")
            .unwrap();
        assert!(!md.is_dir);
        assert_eq!(md.size, 2);
        assert!(md.modified_ms > 0);
        assert!(!md.hidden);
        assert_eq!(md.path, real.root().join("Docs/Reports/Sub/report.md"));

        let hidden = found
            .entries
            .iter()
            .find(|e| e.name == ".report-hidden")
            .unwrap();
        assert!(hidden.hidden);

        // Empty query returns an empty result without walking.
        let empty = real.search(dir.path(), "", &cancel).unwrap();
        assert!(empty.entries.is_empty());
        assert_eq!(empty.visited, 0);
        assert!(!empty.truncated);
        assert!(!empty.cancelled);
    }

    #[test]
    fn search_matches_unicode_names_case_insensitively() {
        let dir = tempdir().unwrap();
        fs::create_dir(dir.path().join("Überblick")).unwrap();
        fs::write(dir.path().join("Überblick/ÄPFEL.TXT"), b"a").unwrap();
        fs::write(dir.path().join("Notizen.txt"), b"n").unwrap();
        let real = RealFs::new(dir.path()).unwrap();
        let cancel = CancelToken::new();

        let umlaut = real.search(dir.path(), "über", &cancel).unwrap();
        let names: Vec<&str> = umlaut.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["Überblick"]);

        let apple = real.search(dir.path(), "äPFEL", &cancel).unwrap();
        let names: Vec<&str> = apple.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["ÄPFEL.TXT"]);

        let upper = real.search(dir.path(), "NOTIZEN", &cancel).unwrap();
        let names: Vec<&str> = upper.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["Notizen.txt"]);
    }

    #[cfg(unix)]
    #[test]
    fn search_skips_symlinks_and_special_files() {
        use std::os::unix::fs::symlink;
        let dir = tempdir().unwrap();
        let outside = tempdir().unwrap();
        fs::write(outside.path().join("secret-report.txt"), b"secret").unwrap();
        fs::write(dir.path().join("report-real.txt"), b"ok").unwrap();
        symlink(outside.path(), dir.path().join("report-escape-dir")).unwrap();
        symlink(
            outside.path().join("secret-report.txt"),
            dir.path().join("report-escape.txt"),
        )
        .unwrap();
        symlink(dir.path(), dir.path().join("report-loop")).unwrap();
        let _socket =
            std::os::unix::net::UnixListener::bind(dir.path().join("report-socket")).unwrap();
        let real = RealFs::new(dir.path()).unwrap();
        let cancel = CancelToken::new();

        let found = real.search(dir.path(), "report", &cancel).unwrap();
        let names: Vec<&str> = found.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["report-real.txt"]);
        assert!(!found.cancelled);
        assert!(!found.truncated);

        // A symlink as the search root is rejected, not followed.
        assert_eq!(
            real.search(&dir.path().join("report-loop"), "report", &cancel)
                .unwrap_err(),
            AppError::Unsupported("symlinks are not searched")
        );
    }

    #[test]
    fn search_rejects_paths_outside_root_and_non_directories() {
        let (_dir, real) = setup();
        let outside = tempdir().unwrap();
        fs::write(outside.path().join("hello.txt"), b"x").unwrap();
        let cancel = CancelToken::new();
        assert_eq!(
            real.search(outside.path(), "hello", &cancel).unwrap_err(),
            AppError::OutsideRoot
        );
        assert_eq!(
            real.search(Path::new("relative"), "hello", &cancel)
                .unwrap_err(),
            AppError::OutsideRoot
        );
        let file = real.root().join("hello.txt");
        assert_eq!(
            real.search(&file, "hello", &cancel).unwrap_err(),
            AppError::WrongKind("path is not a directory".into())
        );
        assert_eq!(
            real.search(&real.root().join("missing"), "hello", &cancel)
                .unwrap_err(),
            AppError::NotFound
        );
    }

    #[test]
    fn search_caps_results_visited_and_depth() {
        let dir = tempdir().unwrap();
        for i in 0..10 {
            fs::write(dir.path().join(format!("match-{i:02}.txt")), b"x").unwrap();
        }
        let cancel = CancelToken::new();

        // Result cap stops the walk once the next match is seen.
        let real = RealFs::new(dir.path())
            .unwrap()
            .with_search_limits(100, 3, 8);
        let found = real.search(dir.path(), "match", &cancel).unwrap();
        assert_eq!(found.entries.len(), 3);
        assert!(found.truncated);
        let names: Vec<&str> = found.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["match-00.txt", "match-01.txt", "match-02.txt"]);
        assert_eq!(found.visited, 4);

        // Visited cap counts every examined entry.
        let real = RealFs::new(dir.path())
            .unwrap()
            .with_search_limits(4, 100, 8);
        let found = real.search(dir.path(), "match", &cancel).unwrap();
        assert_eq!(found.visited, 4);
        assert_eq!(found.entries.len(), 4);
        assert!(found.truncated);

        // Depth cap stops descent and flags truncation.
        let deep = tempdir().unwrap();
        fs::create_dir_all(deep.path().join("a/b/c")).unwrap();
        fs::write(deep.path().join("target-root.txt"), b"r").unwrap();
        fs::write(deep.path().join("a/b/c/target-deep.txt"), b"d").unwrap();

        let real = RealFs::new(deep.path())
            .unwrap()
            .with_search_limits(100, 100, 2);
        let found = real.search(deep.path(), "target", &cancel).unwrap();
        let names: Vec<&str> = found.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["target-root.txt"]);
        assert!(found.truncated);

        let real = RealFs::new(deep.path())
            .unwrap()
            .with_search_limits(100, 100, 5);
        let found = real.search(deep.path(), "target", &cancel).unwrap();
        assert!(!found.truncated);
        assert_eq!(found.entries.len(), 2);
    }

    #[test]
    fn search_cancellation_is_prompt_and_reports_cancelled() {
        let dir = tempdir().unwrap();
        fs::create_dir(dir.path().join("Docs")).unwrap();
        for i in 0..20 {
            fs::write(
                dir.path().join("Docs").join(format!("match-{i:02}.txt")),
                b"x",
            )
            .unwrap();
        }
        let real = RealFs::new(dir.path()).unwrap();

        // Pre-cancelled token returns immediately without walking.
        let pre = CancelToken::new();
        pre.cancel();
        let started = Instant::now();
        let found = real.search(dir.path(), "match", &pre).unwrap();
        assert!(found.cancelled);
        assert!(found.entries.is_empty());
        assert_eq!(found.visited, 0);
        assert!(started.elapsed() < Duration::from_secs(1));

        // Cancel a running search on a larger generated tree.
        let big = tempdir().unwrap();
        for d in 0..10 {
            let sub = big.path().join(format!("dir{d:02}"));
            fs::create_dir(&sub).unwrap();
            for i in 0..50 {
                fs::write(sub.join(format!("match-{i:03}.txt")), b"x").unwrap();
            }
        }
        let big_real = RealFs::new(big.path()).unwrap();
        let token = CancelToken::new();
        let worker_token = token.clone();
        let root = big.path().to_path_buf();
        let handle = std::thread::spawn(move || big_real.search(&root, "match", &worker_token));
        token.cancel();
        let found = handle.join().unwrap().unwrap();
        assert!(found.cancelled);
        assert!(found.entries.len() <= MAX_SEARCH_RESULTS);
        assert!(!found.truncated);
    }

    #[test]
    fn worker_service_searches_off_thread() {
        let (dir, fs) = setup();
        let service = RealService::spawn(fs).unwrap();
        assert!(service.request_search("s1", dir.path().to_path_buf(), "NOTE"));
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            assert!(Instant::now() < deadline, "search response timed out");
            match service.try_recv() {
                Some(Response::Searched { tag, result }) => {
                    assert_eq!(tag, "s1");
                    let result = result.unwrap();
                    assert!(!result.cancelled);
                    let names: Vec<&str> = result.entries.iter().map(|e| e.name.as_str()).collect();
                    assert_eq!(names, vec!["note.md"]);
                    break;
                }
                Some(_) => {}
                None => std::thread::sleep(Duration::from_millis(5)),
            }
        }

        // Cancelling a queued or running search still delivers a response.
        assert!(service.request_search("s2", dir.path().to_path_buf(), "hello"));
        service.cancel_search();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            assert!(
                Instant::now() < deadline,
                "cancelled search response timed out"
            );
            match service.try_recv() {
                Some(Response::Searched { tag, result }) if tag == "s2" => {
                    let result = result.unwrap();
                    assert!(
                        result.cancelled || result.entries.iter().any(|e| e.name == "hello.txt")
                    );
                    break;
                }
                Some(_) => {}
                None => std::thread::sleep(Duration::from_millis(5)),
            }
        }
    }
}
