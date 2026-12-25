//! Watcher integration for incremental index updates.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use crossbeam_channel::Sender;

use rfa_fs::{DirStamp, WatchBatch, WatchGuard, watch};

use crate::index::NameIndex;
use crate::types::{IndexFlags, IndexLocation, NodeId, RootConfig};

/// Configuration for the index watcher.
#[derive(Clone, Debug)]
pub struct WatcherConfig {
    /// Roots to watch.
    pub roots: Vec<RootConfig>,
    /// Debounce duration for watcher events.
    pub debounce: std::time::Duration,
    /// Maximum names per batch before forcing rescan.
    pub max_names_per_batch: usize,
}

impl Default for WatcherConfig {
    fn default() -> Self {
        Self {
            roots: Vec::new(),
            debounce: std::time::Duration::from_millis(500),
            max_names_per_batch: 256,
        }
    }
}

/// Events emitted by the index watcher.
#[derive(Clone, Debug)]
pub enum WatchEvent {
    /// A batch of changes detected in a watched directory.
    Changes {
        root: IndexLocation,
        added: Vec<(PathBuf, NodeId)>,
        removed: Vec<PathBuf>,
        modified: Vec<PathBuf>,
        rescan: bool,
    },
    /// A full rescan is needed for a root.
    RescanNeeded { root: IndexLocation },
    /// Watcher error.
    Error { root: IndexLocation, error: String },
    /// Watcher started for a root.
    Started { root: IndexLocation },
    /// Watcher stopped for a root.
    Stopped { root: IndexLocation },
}

/// The index watcher that consumes filesystem events and updates the index.
pub struct IndexWatcher {
    config: WatcherConfig,
    index: Arc<parking_lot::RwLock<NameIndex>>,
    cancel: Arc<AtomicBool>,
    event_tx: Sender<WatchEvent>,
    guards: Arc<parking_lot::Mutex<HashMap<PathBuf, WatchGuard>>>,
    dir_stamps: Arc<parking_lot::Mutex<HashMap<PathBuf, DirStamp>>>,
}

impl IndexWatcher {
    /// Creates a new index watcher.
    pub fn new(
        config: WatcherConfig,
        index: Arc<parking_lot::RwLock<NameIndex>>,
        event_tx: Sender<WatchEvent>,
    ) -> Self {
        Self {
            config,
            index,
            cancel: Arc::new(AtomicBool::new(false)),
            event_tx,
            guards: Arc::new(parking_lot::Mutex::new(HashMap::new())),
            dir_stamps: Arc::new(parking_lot::Mutex::new(HashMap::new())),
        }
    }

    /// Starts watching all configured roots.
    pub fn start(&self) -> Result<(), String> {
        for root in &self.config.roots {
            if !root.enabled {
                continue;
            }
            self.start_root(&root.location)?;
        }
        Ok(())
    }

    fn start_root(&self, root: &IndexLocation) -> Result<(), String> {
        let path = root.path.clone();
        let path_for_watcher = path.clone();
        let path_for_guard = path.clone();
        let debounce = self.config.debounce;
        let event_tx = self.event_tx.clone();
        let root_loc = root.clone();
        let root_loc_for_watcher = root.clone();
        let root_loc_for_error = root.clone();
        let index = Arc::clone(&self.index);
        let dir_stamps = Arc::clone(&self.dir_stamps);
        let cancel = Arc::clone(&self.cancel);
        let max_names = self.config.max_names_per_batch;

        // Capture initial DirStamp
        let stamp = DirStamp::capture(&path).map_err(|e| e.to_string())?;
        dir_stamps.lock().insert(path.clone(), stamp);

        let _ = event_tx.send(WatchEvent::Started {
            root: root_loc.clone(),
        });

        let path_for_closure = path_for_watcher.clone();
        match watch(&path_for_watcher, debounce, move |batch: WatchBatch| {
            if cancel.load(Ordering::Acquire) {
                return;
            }

            // Update DirStamp
            if let Ok(new_stamp) = DirStamp::capture(&path_for_closure) {
                dir_stamps
                    .lock()
                    .insert(path_for_closure.clone(), new_stamp);
            }

            let mut added = Vec::new();
            let mut removed = Vec::new();
            let mut modified = Vec::new();

            let mut index_write = index.write();

            for name_os in &batch.names {
                let name = name_os.to_string_lossy();
                if name == "." || name == ".." {
                    continue;
                }

                let child_path = path_for_closure.join(name_os);

                // Check if it exists now
                let exists = child_path.exists();

                if exists {
                    // Added or modified
                    let parent_node = index_write
                        .valid_nodes()
                        .find(|&n| {
                            index_write
                                .path(n)
                                .map(|p| p == root_loc_for_watcher.path.to_string_lossy())
                                .unwrap_or(false)
                        })
                        .unwrap_or(crate::types::ROOT_NODE_ID);

                    let name_id = index_write.intern_name(&name);
                    let mut flags = IndexFlags::default();
                    flags.set_dir(child_path.is_dir());

                    // Check if already exists
                    let existing = index_write.find_child(parent_node, &name);
                    if let Some(node) = existing {
                        // Update flags if needed
                        let old_flags = index_write.flags(node).unwrap();
                        if old_flags != flags {
                            index_write.update_flags(node, flags);
                        }
                        modified.push(child_path);
                    } else {
                        // New entry
                        let node = index_write.add_node(parent_node, name_id, flags);
                        added.push((child_path, node));
                    }
                } else {
                    // Removed
                    // Find and mark as removed
                    // We need to find the node by path
                    removed.push(child_path);
                }
            }

            // Handle removed entries - need to drop the immutable borrow first
            let removed_paths: Vec<PathBuf> = removed.clone();

            // Collect nodes to remove first (to avoid borrow checker issues)
            let mut nodes_to_remove = Vec::new();
            for rem_path in &removed_paths {
                if let Some(node) = index_write.valid_nodes().find(|&n| {
                    index_write
                        .path(n)
                        .map(|p| p == rem_path.to_string_lossy())
                        .unwrap_or(false)
                }) {
                    nodes_to_remove.push(node);
                }
            }

            // Now remove them
            for node in nodes_to_remove {
                index_write.remove_node(node);
            }

            // Handle rescan
            if batch.rescan || added.len() + removed.len() + modified.len() > max_names {
                let _ = event_tx.send(WatchEvent::RescanNeeded {
                    root: root_loc_for_watcher.clone(),
                });
            } else if !added.is_empty() || !removed.is_empty() || !modified.is_empty() {
                let _ = event_tx.send(WatchEvent::Changes {
                    root: root_loc_for_watcher.clone(),
                    added,
                    removed,
                    modified,
                    rescan: false,
                });
            }
        }) {
            Ok(guard) => {
                self.guards.lock().insert(path_for_guard, guard);
            }
            Err(e) => {
                let _ = self.event_tx.send(WatchEvent::Error {
                    root: root_loc_for_error.clone(),
                    error: e.to_string(),
                });
                return Err(e.to_string());
            }
        }

        Ok(())
    }

    /// Stops all watchers.
    pub fn stop(&self) {
        self.cancel.store(true, Ordering::Release);
        let mut guards = self.guards.lock();
        for (_, guard) in guards.drain() {
            drop(guard);
        }
        for root in &self.config.roots {
            let _ = self.event_tx.send(WatchEvent::Stopped {
                root: root.location.clone(),
            });
        }
    }

    /// Checks if the watcher is running.
    pub fn is_running(&self) -> bool {
        !self.cancel.load(Ordering::Acquire) && !self.guards.lock().is_empty()
    }

    /// Forces a rescan of a specific root.
    pub fn request_rescan(&self, root: &IndexLocation) {
        let _ = self
            .event_tx
            .send(WatchEvent::RescanNeeded { root: root.clone() });
    }
}

/// Handle for a running index watcher.
pub struct WatcherHandle {
    watcher: Arc<IndexWatcher>,
    thread: Option<thread::JoinHandle<()>>,
}

impl WatcherHandle {
    pub fn new(watcher: Arc<IndexWatcher>) -> Self {
        let watcher_clone = Arc::clone(&watcher);
        let thread = thread::Builder::new()
            .name("rfa-index-watch".into())
            .spawn(move || {
                // Keep the watcher alive
                while watcher_clone.is_running() {
                    thread::sleep(std::time::Duration::from_secs(1));
                }
            })
            .ok();
        Self { watcher, thread }
    }

    pub fn stop(&self) {
        self.watcher.stop();
    }

    pub fn request_rescan(&self, root: &IndexLocation) {
        self.watcher.request_rescan(root);
    }

    pub fn join(mut self) -> thread::Result<()> {
        self.stop();
        if let Some(t) = self.thread.take() {
            t.join()
        } else {
            Ok(())
        }
    }
}

impl Drop for WatcherHandle {
    fn drop(&mut self) {
        self.stop();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watcher_config_default() {
        let config = WatcherConfig::default();
        assert_eq!(config.debounce.as_millis(), 500);
        assert_eq!(config.max_names_per_batch, 256);
    }

    #[test]
    fn watch_event_debug() {
        let event = WatchEvent::Started {
            root: IndexLocation::new(rfa_api::BackendId(1), std::path::PathBuf::from("/test")),
        };
        let _ = format!("{:?}", event);
    }
}
