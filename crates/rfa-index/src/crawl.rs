//! Incremental background crawler for the name index.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use crossbeam_channel::Sender;

use rfa_api::{CancelToken, FsBackend, FsError, Location, RawEntry};
use rfa_fs::{WatchBatch, WatchGuard, watch};

use crate::index::NameIndex;
use crate::types::{IndexFlags, IndexLocation, NodeId, ROOT_NODE_ID, RootConfig};

/// Configuration for the crawler.
#[derive(Clone, Debug)]
pub struct CrawlConfig {
    /// Roots to crawl.
    pub roots: Vec<RootConfig>,
    /// Exclusion patterns.
    pub exclusions: ExclusionSet,
    /// Debounce duration for watcher events.
    pub watch_debounce: Duration,
    /// Maximum time per crawl batch (yields to other work).
    pub batch_time_ms: u64,
    /// Maximum entries per batch.
    pub batch_size: usize,
    /// Whether to crawl hidden directories.
    pub crawl_hidden: bool,
    /// Whether to crawl system directories.
    pub crawl_system: bool,
    /// Low priority: sleep between batches.
    pub yield_interval_ms: u64,
}

impl Default for CrawlConfig {
    fn default() -> Self {
        Self {
            roots: Vec::new(),
            exclusions: ExclusionSet::default(),
            watch_debounce: Duration::from_millis(500),
            batch_time_ms: 50,
            batch_size: 1000,
            crawl_hidden: false,
            crawl_system: false,
            yield_interval_ms: 10,
        }
    }
}

/// Statistics about a crawl operation.
#[derive(Clone, Debug, Default)]
pub struct CrawlStats {
    pub entries_scanned: u64,
    pub entries_added: u64,
    pub entries_updated: u64,
    pub entries_removed: u64,
    pub dirs_scanned: u64,
    pub elapsed_ms: u64,
    pub errors: u64,
}

/// Exclusion set for skipping unwanted directories.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct ExclusionSet {
    /// Exact directory names to exclude.
    pub exact: HashSet<String>,
    /// Prefixes to exclude (e.g., "." for dotfiles).
    pub prefixes: Vec<String>,
    /// Suffixes to exclude.
    pub suffixes: Vec<String>,
}

impl ExclusionSet {
    /// Creates a default exclusion set for Android.
    pub fn default_android() -> Self {
        let mut exact = HashSet::new();
        exact.insert("node_modules".to_string());
        exact.insert(".git".to_string());
        exact.insert(".gradle".to_string());
        exact.insert("build".to_string());
        exact.insert(".idea".to_string());
        exact.insert(".vscode".to_string());
        exact.insert("__pycache__".to_string());
        exact.insert(".pytest_cache".to_string());
        exact.insert("target".to_string()); // Rust build dir
        exact.insert("dist".to_string());
        exact.insert(".next".to_string());
        exact.insert(".nuxt".to_string());
        exact.insert("coverage".to_string());
        exact.insert(".turbo".to_string());
        exact.insert("cache".to_string());

        Self {
            exact,
            prefixes: vec![".".to_string()], // hidden dirs
            suffixes: vec![
                ".cache".to_string(),
                ".tmp".to_string(),
                ".temp".to_string(),
            ],
        }
    }

    /// Checks if a directory name should be excluded.
    pub fn matches(&self, name: &str) -> bool {
        if self.exact.contains(name) {
            return true;
        }
        for prefix in &self.prefixes {
            if name.starts_with(prefix) {
                return true;
            }
        }
        for suffix in &self.suffixes {
            if name.ends_with(suffix) {
                return true;
            }
        }
        false
    }
}

/// Progress update from the crawler.
#[derive(Clone, Debug)]
pub enum CrawlProgress {
    Started {
        root: IndexLocation,
    },
    BatchScanned {
        entries: u64,
        dirs: u64,
    },
    RootCompleted {
        root: IndexLocation,
        stats: CrawlStats,
    },
    RootError {
        root: IndexLocation,
        error: String,
    },
    WatcherEvent {
        root: IndexLocation,
        batch: WatchBatch,
    },
    Finished {
        total_stats: CrawlStats,
    },
}

/// The incremental crawler.
pub struct Crawler {
    config: CrawlConfig,
    index: Arc<parking_lot::RwLock<NameIndex>>,
    backend: Arc<dyn FsBackend>,
    cancel: Arc<AtomicBool>,
    pause: Arc<AtomicBool>,
    progress_tx: Sender<CrawlProgress>,
    stats: Arc<parking_lot::Mutex<CrawlStats>>,
    watchers: Arc<parking_lot::Mutex<Vec<WatchGuard>>>,
}

impl Crawler {
    /// Creates a new crawler.
    pub fn new(
        config: CrawlConfig,
        index: Arc<parking_lot::RwLock<NameIndex>>,
        backend: Arc<dyn FsBackend>,
        progress_tx: Sender<CrawlProgress>,
    ) -> Self {
        Self {
            config,
            index,
            backend,
            cancel: Arc::new(AtomicBool::new(false)),
            pause: Arc::new(AtomicBool::new(false)),
            progress_tx,
            stats: Arc::new(parking_lot::Mutex::new(CrawlStats::default())),
            watchers: Arc::new(parking_lot::Mutex::new(Vec::new())),
        }
    }

    /// Starts the crawler in a background thread.
    /// Returns a handle to control the crawler.
    pub fn spawn(self) -> CrawlerHandle {
        let cancel = Arc::clone(&self.cancel);
        let pause = Arc::clone(&self.pause);
        let index = Arc::clone(&self.index);
        let backend = Arc::clone(&self.backend);
        let config = self.config.clone();
        let progress_tx = self.progress_tx.clone();
        let stats = Arc::clone(&self.stats);
        let watchers = Arc::clone(&self.watchers);

        // Clone for the thread
        let cancel_for_thread = Arc::clone(&cancel);
        let pause_for_thread = Arc::clone(&pause);
        let stats_for_thread = Arc::clone(&stats);

        let handle = thread::Builder::new()
            .name("rfa-crawl".into())
            .spawn(move || {
                Self::run_crawler(
                    config,
                    index,
                    backend,
                    cancel_for_thread,
                    pause_for_thread,
                    progress_tx,
                    stats_for_thread,
                    watchers,
                );
            })
            .expect("Failed to spawn crawler thread");

        CrawlerHandle {
            handle: Some(handle),
            cancel,
            pause,
            stats,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn run_crawler(
        config: CrawlConfig,
        index: Arc<parking_lot::RwLock<NameIndex>>,
        backend: Arc<dyn FsBackend>,
        cancel: Arc<AtomicBool>,
        pause: Arc<AtomicBool>,
        progress_tx: Sender<CrawlProgress>,
        stats: Arc<parking_lot::Mutex<CrawlStats>>,
        watchers: Arc<parking_lot::Mutex<Vec<WatchGuard>>>,
    ) {
        let start_time = Instant::now();
        let mut total_stats = CrawlStats::default();

        // Start watchers for all roots
        for root in &config.roots {
            if !root.enabled {
                continue;
            }
            let path = root.location.path.clone();
            let debounce = config.watch_debounce;
            let root_loc = root.location.clone();
            let root_loc_for_error = root.location.clone();
            let progress_tx_watcher = progress_tx.clone();

            match watch(&path, debounce, move |batch| {
                let _ = progress_tx_watcher.send(CrawlProgress::WatcherEvent {
                    root: root_loc.clone(),
                    batch,
                });
            }) {
                Ok(guard) => {
                    watchers.lock().push(guard);
                }
                Err(e) => {
                    let _ = progress_tx.send(CrawlProgress::RootError {
                        root: root_loc_for_error,
                        error: format!("Failed to start watcher: {e}"),
                    });
                }
            }
        }

        // Crawl each root
        for root in &config.roots {
            if cancel.load(Ordering::Acquire) {
                break;
            }
            if !root.enabled {
                continue;
            }

            let _ = progress_tx.send(CrawlProgress::Started {
                root: root.location.clone(),
            });

            let root_stats = Self::crawl_root(
                &config,
                &index,
                &backend,
                &cancel,
                &pause,
                &progress_tx,
                &root.location,
            );

            total_stats.entries_scanned += root_stats.entries_scanned;
            total_stats.entries_added += root_stats.entries_added;
            total_stats.entries_updated += root_stats.entries_updated;
            total_stats.entries_removed += root_stats.entries_removed;
            total_stats.dirs_scanned += root_stats.dirs_scanned;
            total_stats.errors += root_stats.errors;

            let _ = progress_tx.send(CrawlProgress::RootCompleted {
                root: root.location.clone(),
                stats: root_stats,
            });
        }

        total_stats.elapsed_ms = start_time.elapsed().as_millis() as u64;
        *stats.lock() = total_stats.clone();

        let _ = progress_tx.send(CrawlProgress::Finished { total_stats });

        // Keep watchers alive until crawler is dropped
        loop {
            if cancel.load(Ordering::Acquire) {
                break;
            }
            thread::sleep(Duration::from_secs(1));
        }
    }

    fn crawl_root(
        config: &CrawlConfig,
        index: &Arc<parking_lot::RwLock<NameIndex>>,
        backend: &Arc<dyn FsBackend>,
        cancel: &Arc<AtomicBool>,
        pause: &Arc<AtomicBool>,
        progress_tx: &Sender<CrawlProgress>,
        root: &IndexLocation,
    ) -> CrawlStats {
        let mut stats = CrawlStats::default();
        let location = root.to_location();
        let cancel_token = CancelToken::new();

        // Stack for iterative DFS: (path, parent_node_id)
        let mut stack = vec![(root.path.clone(), ROOT_NODE_ID)];
        let mut batch_entries = 0;
        let mut batch_start = Instant::now();

        while let Some((current_path, parent_node)) = stack.pop() {
            if cancel.load(Ordering::Acquire) {
                break;
            }

            // Handle pause
            while pause.load(Ordering::Acquire) {
                if cancel.load(Ordering::Acquire) {
                    break;
                }
                thread::sleep(Duration::from_millis(100));
            }

            // Check batch time limit
            if batch_start.elapsed().as_millis() >= config.batch_time_ms as u128
                || batch_entries >= config.batch_size
            {
                // Yield
                thread::sleep(Duration::from_millis(config.yield_interval_ms));
                batch_start = Instant::now();
                batch_entries = 0;

                let _ = progress_tx.send(CrawlProgress::BatchScanned {
                    entries: stats.entries_scanned,
                    dirs: stats.dirs_scanned,
                });
            }

            // Check exclusions
            let dir_name = current_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            if config.exclusions.matches(dir_name) && current_path != root.path {
                continue;
            }

            // Read directory
            let mut sink = CrawlSink::new(index.clone(), parent_node, config.clone());
            if let Err(_e) = backend.list(&location, &mut sink, &cancel_token) {
                stats.errors += 1;
                continue;
            }

            stats.entries_scanned += sink.entries_processed as u64;
            stats.entries_added += sink.entries_added as u64;
            stats.entries_updated += sink.entries_updated as u64;
            stats.dirs_scanned += 1;

            // Push subdirectories to stack
            for (path, node_id) in sink.subdirs {
                stack.push((path, node_id));
            }

            batch_entries += sink.entries_processed;
        }

        stats
    }
}

/// Sink for collecting entries during crawl.
struct CrawlSink {
    index: Arc<parking_lot::RwLock<NameIndex>>,
    parent_node: NodeId,
    config: CrawlConfig,
    entries_processed: usize,
    entries_added: usize,
    entries_updated: usize,
    subdirs: Vec<(PathBuf, NodeId)>,
}

impl CrawlSink {
    fn new(
        index: Arc<parking_lot::RwLock<NameIndex>>,
        parent_node: NodeId,
        config: CrawlConfig,
    ) -> Self {
        Self {
            index,
            parent_node,
            config,
            entries_processed: 0,
            entries_added: 0,
            entries_updated: 0,
            subdirs: Vec::new(),
        }
    }
}

impl rfa_api::ListingSink for CrawlSink {
    fn batch(&mut self, raw: &[RawEntry<'_>]) {
        let mut index = self.index.write();

        for entry in raw {
            self.entries_processed += 1;

            let name = entry.name.to_string_lossy();
            if name == "." || name == ".." {
                continue;
            }

            // Check exclusions for files too
            if self.config.exclusions.matches(&name) {
                continue;
            }

            let name_id = index.intern_name(&name);
            let mut flags = IndexFlags::default();
            flags.set_dir(entry.kind == rfa_api::Kind::Dir);
            // Hidden/system detection would come from metadata

            // Check if entry already exists
            let existing = index.find_child(self.parent_node, &name);

            if let Some(node) = existing {
                // Update existing
                let mut old_flags = index.flags(node).unwrap();
                old_flags.set_dir(entry.kind == rfa_api::Kind::Dir);
                index.update_flags(node, old_flags);
                self.entries_updated += 1;

                if entry.kind == rfa_api::Kind::Dir {
                    let parent_path = index.path(self.parent_node).unwrap_or_default();
                    self.subdirs
                        .push((PathBuf::from(parent_path).join(name.as_ref()), node));
                }
            } else {
                // Add new
                let node = index.add_node(self.parent_node, name_id, flags);
                self.entries_added += 1;

                if entry.kind == rfa_api::Kind::Dir {
                    let parent_path = index.path(self.parent_node).unwrap_or_default();
                    self.subdirs
                        .push((PathBuf::from(parent_path).join(name.as_ref()), node));
                }
            }
        }
    }

    fn metadata(&mut self, _index: u32, _meta: &rfa_api::Meta) {
        // Metadata handled separately if needed
    }
}

/// Handle to control a running crawler.
pub struct CrawlerHandle {
    handle: Option<thread::JoinHandle<()>>,
    cancel: Arc<AtomicBool>,
    pause: Arc<AtomicBool>,
    stats: Arc<parking_lot::Mutex<CrawlStats>>,
}

impl CrawlerHandle {
    /// Requests the crawler to stop.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Release);
    }

    /// Pauses the crawler.
    pub fn pause(&self) {
        self.pause.store(true, Ordering::Release);
    }

    /// Resumes the crawler.
    pub fn resume(&self) {
        self.pause.store(false, Ordering::Release);
    }

    /// Returns current crawl statistics.
    pub fn stats(&self) -> CrawlStats {
        self.stats.lock().clone()
    }

    /// Waits for the crawler to finish.
    pub fn join(mut self) -> thread::Result<()> {
        if let Some(handle) = self.handle.take() {
            handle.join()
        } else {
            Ok(())
        }
    }
}

impl Drop for CrawlerHandle {
    fn drop(&mut self) {
        self.cancel();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

/// Incremental index builder for adding/updating entries from a listing.
pub struct IndexBuilder {
    index: NameIndex,
    config: IndexBuildConfig,
}

#[derive(Clone, Debug)]
pub struct IndexBuildConfig {
    pub include_hidden: bool,
    pub include_system: bool,
    pub set_parent_suppressed: bool,
}

impl Default for IndexBuildConfig {
    fn default() -> Self {
        Self {
            include_hidden: false,
            include_system: false,
            set_parent_suppressed: true,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct BuildProgress {
    pub entries_processed: u64,
    pub entries_added: u64,
    pub entries_updated: u64,
    pub dirs_processed: u64,
}

impl IndexBuilder {
    pub fn new(config: IndexBuildConfig) -> Self {
        Self {
            index: NameIndex::new(),
            config,
        }
    }

    pub fn from_index(index: NameIndex, config: IndexBuildConfig) -> Self {
        Self { index, config }
    }

    pub fn index(&self) -> &NameIndex {
        &self.index
    }

    pub fn into_index(self) -> NameIndex {
        self.index
    }

    /// Adds entries from a backend listing.
    pub fn add_listing(
        &mut self,
        backend: &dyn FsBackend,
        location: &Location,
        cancel: &CancelToken,
        progress: &mut BuildProgress,
    ) -> Result<(), FsError> {
        let mut sink = BuilderSink::new(&mut self.index, self.config.clone());
        backend.list(location, &mut sink, cancel)?;
        progress.entries_processed += sink.entries_processed as u64;
        progress.entries_added += sink.entries_added as u64;
        progress.entries_updated += sink.entries_updated as u64;
        progress.dirs_processed += sink.dirs_processed as u64;
        Ok(())
    }

    /// Refreshes a specific directory (for incremental updates).
    pub fn refresh_dir(
        &mut self,
        backend: &dyn FsBackend,
        location: &Location,
        parent_node: NodeId,
        cancel: &CancelToken,
    ) -> Result<u64, FsError> {
        let mut sink = RefreshSink::new(&mut self.index, parent_node, self.config.clone());
        backend.list(location, &mut sink, cancel)?;
        Ok(sink.changes as u64)
    }
}

pub struct BuilderSink<'a> {
    index: &'a mut NameIndex,
    #[allow(dead_code)]
    config: IndexBuildConfig,
    entries_processed: usize,
    entries_added: usize,
    entries_updated: usize,
    dirs_processed: usize,
    current_parent: NodeId,
    subdirs: Vec<(NodeId, String)>,
}

impl<'a> BuilderSink<'a> {
    pub fn new(index: &'a mut NameIndex, config: IndexBuildConfig) -> Self {
        Self {
            index,
            config,
            entries_processed: 0,
            entries_added: 0,
            entries_updated: 0,
            dirs_processed: 0,
            current_parent: ROOT_NODE_ID,
            subdirs: Vec::new(),
        }
    }
}

impl rfa_api::ListingSink for BuilderSink<'_> {
    fn batch(&mut self, raw: &[RawEntry<'_>]) {
        for entry in raw {
            self.entries_processed += 1;

            let name = entry.name.to_string_lossy();
            if name == "." || name == ".." {
                continue;
            }

            let name_id = self.index.intern_name(&name);
            let mut flags = IndexFlags::default();
            flags.set_dir(entry.kind == rfa_api::Kind::Dir);

            let existing = self.index.find_child(self.current_parent, &name);

            if let Some(node) = existing {
                self.index.update_flags(node, flags);
                self.entries_updated += 1;
            } else {
                self.index.add_node(self.current_parent, name_id, flags);
                self.entries_added += 1;
            }

            if entry.kind == rfa_api::Kind::Dir {
                self.subdirs.push((self.current_parent, name.to_string()));
                self.dirs_processed += 1;
            }
        }
    }

    fn metadata(&mut self, _index: u32, _meta: &rfa_api::Meta) {
        // Not used in builder
    }
}

struct RefreshSink<'a> {
    index: &'a mut NameIndex,
    #[allow(dead_code)]
    config: IndexBuildConfig,
    parent_node: NodeId,
    changes: usize,
    seen_names: HashSet<String>,
}

impl<'a> RefreshSink<'a> {
    fn new(index: &'a mut NameIndex, parent_node: NodeId, config: IndexBuildConfig) -> Self {
        Self {
            index,
            config,
            parent_node,
            changes: 0,
            seen_names: HashSet::new(),
        }
    }
}

impl rfa_api::ListingSink for RefreshSink<'_> {
    fn batch(&mut self, raw: &[RawEntry<'_>]) {
        for entry in raw {
            let name = entry.name.to_string_lossy().to_string();
            if name == "." || name == ".." {
                continue;
            }
            self.seen_names.insert(name.clone());

            let name_id = self.index.intern_name(&name);
            let mut flags = IndexFlags::default();
            flags.set_dir(entry.kind == rfa_api::Kind::Dir);

            let existing = self.index.find_child(self.parent_node, &name);

            if let Some(node) = existing {
                let old_flags = self.index.flags(node).unwrap();
                if old_flags != flags {
                    self.index.update_flags(node, flags);
                    self.changes += 1;
                }
            } else {
                self.index.add_node(self.parent_node, name_id, flags);
                self.changes += 1;
            }
        }

        // Mark removed entries
        // We'd need to iterate existing children and compare with seen_names
        // For now, this is a simplified version
    }

    fn metadata(&mut self, _index: u32, _meta: &rfa_api::Meta) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exclusion_set_default() {
        let excl = ExclusionSet::default_android();
        assert!(excl.matches("node_modules"));
        assert!(excl.matches(".git"));
        assert!(excl.matches(".gradle"));
        assert!(excl.matches(".hidden"));
        assert!(excl.matches("cache"));
        assert!(!excl.matches("Documents"));
        assert!(!excl.matches("Pictures"));
    }

    #[test]
    fn exclusion_set_custom() {
        let mut excl = ExclusionSet::default();
        excl.exact.insert("custom".to_string());
        assert!(excl.matches("custom"));
        assert!(!excl.matches("other"));
    }
}
