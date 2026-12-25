//! Index builder for creating and updating the name index.

use std::sync::atomic::{AtomicBool, Ordering};

use rfa_api::{CancelToken, FsBackend};

use crate::crawl::{BuilderSink, CrawlConfig, Crawler, CrawlerHandle, IndexBuildConfig};
use crate::index::NameIndex;
use crate::persist::PersistError;
use crate::types::IndexLocation;
use crate::watcher::{IndexWatcher, WatcherConfig, WatcherHandle};

/// Progress information during index build.
#[derive(Clone, Debug, Default)]
pub struct BuildProgress {
    pub roots_completed: usize,
    pub total_roots: usize,
    pub entries_scanned: u64,
    pub entries_added: u64,
    pub current_root: Option<String>,
}

/// Main entry point for building and maintaining a name index.
pub struct IndexManager {
    index: Arc<parking_lot::RwLock<NameIndex>>,
    backend: Arc<dyn FsBackend>,
    crawl_config: CrawlConfig,
    watcher_config: WatcherConfig,
    build_config: IndexBuildConfig,
    cancel: Arc<AtomicBool>,
}

impl IndexManager {
    /// Creates a new index manager.
    pub fn new(
        backend: Arc<dyn FsBackend>,
        crawl_config: CrawlConfig,
        watcher_config: WatcherConfig,
        build_config: IndexBuildConfig,
    ) -> Self {
        let index = Arc::new(parking_lot::RwLock::new(NameIndex::new()));
        Self {
            index,
            backend,
            crawl_config,
            watcher_config,
            build_config,
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Gets a read-only reference to the index.
    pub fn index(&self) -> Arc<parking_lot::RwLock<NameIndex>> {
        Arc::clone(&self.index)
    }

    /// Builds the index from scratch for all configured roots.
    /// This is a blocking operation that runs on the current thread.
    pub fn build_full(
        &self,
        progress_tx: Option<crossbeam_channel::Sender<BuildProgress>>,
    ) -> Result<(), String> {
        let total_roots = self.crawl_config.roots.len();
        let mut completed = 0;

        for root in &self.crawl_config.roots {
            if self.cancel.load(Ordering::Acquire) {
                return Err("Cancelled".into());
            }
            if !root.enabled {
                continue;
            }

            if let Some(ref tx) = progress_tx {
                let _ = tx.send(BuildProgress {
                    roots_completed: completed,
                    total_roots,
                    entries_scanned: 0,
                    entries_added: 0,
                    current_root: Some(root.location.path.to_string_lossy().to_string()),
                });
            }

            self.build_root(&root.location)?;

            completed += 1;
        }

        if let Some(tx) = progress_tx {
            let _ = tx.send(BuildProgress {
                roots_completed: completed,
                total_roots,
                entries_scanned: 0,
                entries_added: 0,
                current_root: None,
            });
        }

        Ok(())
    }

    fn build_root(&self, root: &IndexLocation) -> Result<(), String> {
        let location = root.to_location();
        let cancel_token = CancelToken::new();
        let mut index = self.index.write();

        let mut sink = BuilderSink::new(&mut index, self.build_config.clone());
        self.backend
            .list(&location, &mut sink, &cancel_token)
            .map_err(|e| e.to_string())?;

        Ok(())
    }

    /// Starts incremental background crawling and watching.
    /// Returns handles to control the crawler and watcher.
    pub fn start_incremental(&self) -> (CrawlerHandle, WatcherHandle) {
        let (crawl_tx, _crawl_rx) = crossbeam_channel::unbounded();
        let (watch_tx, _watch_rx) = crossbeam_channel::unbounded();

        let crawler = Crawler::new(
            self.crawl_config.clone(),
            Arc::clone(&self.index),
            Arc::clone(&self.backend),
            crawl_tx,
        );
        let crawler_handle = crawler.spawn();

        let watcher = Arc::new(IndexWatcher::new(
            self.watcher_config.clone(),
            Arc::clone(&self.index),
            watch_tx,
        ));
        watcher.start().ok();
        let watcher_handle = WatcherHandle::new(watcher);

        (crawler_handle, watcher_handle)
    }

    /// Requests cancellation of any ongoing build/crawl.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Release);
    }

    /// Saves the index to disk.
    pub fn save(&self, path: &std::path::Path) -> Result<(), PersistError> {
        let index = self.index.read();
        index.save(path)
    }

    /// Loads the index from disk.
    pub fn load(&self, path: &std::path::Path) -> Result<(), PersistError> {
        let loaded = NameIndex::load(path)?;
        *self.index.write() = loaded;
        Ok(())
    }

    /// Loads the index from disk into owned memory.
    pub fn load_owned(
        &self,
        path: &std::path::Path,
    ) -> Result<crate::index::OwnedNameIndex, PersistError> {
        crate::index::OwnedNameIndex::load(path)
    }
}

use std::sync::Arc;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{IndexLocation, RootConfig};
    use rfa_api::{BackendId, FsBackend, FsError, Kind, ListingSink, Location, Meta, RawEntry};
    use std::sync::Arc;

    struct TestBackend {
        entries: Vec<(String, Kind)>,
    }

    impl FsBackend for TestBackend {
        fn list(
            &self,
            _at: &Location,
            sink: &mut dyn ListingSink,
            _cancel: &CancelToken,
        ) -> Result<(), FsError> {
            let raw: Vec<RawEntry> = self
                .entries
                .iter()
                .map(|(name, kind)| RawEntry {
                    name: std::ffi::OsStr::new(name),
                    kind: *kind,
                })
                .collect();
            sink.batch(&raw);
            Ok(())
        }

        fn stat(&self, _at: &Location) -> Result<Meta, FsError> {
            Err(FsError::Unsupported)
        }

        fn open_read(&self, _at: &Location) -> Result<Box<dyn rfa_api::ReadAt>, FsError> {
            Err(FsError::Unsupported)
        }

        fn create(
            &self,
            _at: &Location,
            _kind: Kind,
        ) -> Result<Box<dyn rfa_api::WriteAt>, FsError> {
            Err(FsError::Unsupported)
        }

        fn rename(&self, _from: &Location, _to: &Location) -> Result<(), FsError> {
            Err(FsError::Unsupported)
        }

        fn remove(&self, _at: &Location) -> Result<(), FsError> {
            Err(FsError::Unsupported)
        }
    }

    #[test]
    fn index_manager_build_full() {
        let backend = Arc::new(TestBackend {
            entries: vec![
                ("foo.txt".into(), Kind::File),
                ("bar.txt".into(), Kind::File),
                ("Documents".into(), Kind::Dir),
            ],
        });

        let mut crawl_config = CrawlConfig::default();
        crawl_config.roots.push(RootConfig::new(IndexLocation::new(
            BackendId(1),
            std::path::PathBuf::from("/test"),
        )));

        let manager = IndexManager::new(
            backend,
            crawl_config,
            WatcherConfig::default(),
            IndexBuildConfig::default(),
        );

        manager.build_full(None).unwrap();

        let index = manager.index();
        let idx = index.read();
        assert_eq!(idx.valid_len(), 4); // root + 3 entries
        assert!(
            idx.find_child(crate::types::ROOT_NODE_ID, "foo.txt")
                .is_some()
        );
        assert!(
            idx.find_child(crate::types::ROOT_NODE_ID, "Documents")
                .is_some()
        );
    }
}
