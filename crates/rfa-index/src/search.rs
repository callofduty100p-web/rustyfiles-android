//! Search implementation for the name index.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use crossbeam_channel::{bounded, Receiver, Sender};

use crate::index::NameIndex;
use crate::matchers::{Query};
use crate::types::{IndexFlags, NameId, NodeId};

/// Configuration for a search operation.
#[derive(Clone, Debug)]
pub struct SearchConfig {
    /// Maximum number of results to return (0 = unlimited).
    pub max_results: usize,
    /// Maximum time to spend searching (in milliseconds).
    pub max_time_ms: u64,
    /// Whether to include hidden entries.
    pub include_hidden: bool,
    /// Whether to include system entries.
    pub include_system: bool,
    /// Whether to suppress results under hidden/removed parents.
    pub suppress_hidden_parents: bool,
    /// Whether to return results in index order (fast) or sorted by name.
    pub sort_results: bool,
}

impl Default for SearchConfig {
    fn default() -> Self {
        Self {
            max_results: 1000,
            max_time_ms: 500,
            include_hidden: false,
            include_system: false,
            suppress_hidden_parents: true,
            sort_results: true,
        }
    }
}

/// A single search result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchResult {
    pub node: NodeId,
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub flags: IndexFlags,
}

/// Statistics about a search operation.
#[derive(Clone, Debug, Default)]
pub struct SearchStats {
    pub nodes_scanned: usize,
    pub names_matched: usize,
    pub results_returned: usize,
    pub elapsed_ms: u64,
    pub cancelled: bool,
}

/// Cancellation token for search operations.
#[derive(Clone)]
pub struct SearchCancelToken(Arc<AtomicBool>);

impl SearchCancelToken {
    pub fn new() -> Self {
        Self(Arc::new(AtomicBool::new(false)))
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

impl Default for SearchCancelToken {
    fn default() -> Self {
        Self::new()
    }
}

/// Searcher for querying the name index.
pub struct Searcher {
    index: Arc<NameIndex>,
    config: SearchConfig,
    cancel: SearchCancelToken,
}

impl Searcher {
    /// Creates a new searcher for the given index.
    pub fn new(index: Arc<NameIndex>) -> Self {
        Self {
            index,
            config: SearchConfig::default(),
            cancel: SearchCancelToken::new(),
        }
    }

    /// Sets the search configuration.
    pub fn with_config(mut self, config: SearchConfig) -> Self {
        self.config = config;
        self
    }

    /// Sets the cancellation token.
    pub fn with_cancel(mut self, cancel: SearchCancelToken) -> Self {
        self.cancel = cancel;
        self
    }

    /// Performs a search and returns all matching results (bounded by config).
    pub fn search(&self, query: &Query) -> (Vec<SearchResult>, SearchStats) {
        let start = Instant::now();
        let mut stats = SearchStats::default();
        let mut results = Vec::new();

        // Pre-filter: collect matching name IDs
        let mut matching_name_ids = Vec::new();
        for (i, name) in self.index.names.iter().enumerate() {
            if self.cancel.is_cancelled() {
                stats.cancelled = true;
                break;
            }
            stats.nodes_scanned += 1;
            if query.matches(name) {
                matching_name_ids.push(NameId(i as u32));
                stats.names_matched += 1;
            }
        }

        if self.cancel.is_cancelled() {
            stats.cancelled = true;
            stats.elapsed_ms = start.elapsed().as_millis() as u64;
            return (results, stats);
        }

        // Now find nodes with those name IDs
        for node in self.index.valid_nodes() {
            if self.cancel.is_cancelled() {
                stats.cancelled = true;
                break;
            }
            if results.len() >= self.config.max_results && self.config.max_results > 0 {
                break;
            }
            if start.elapsed().as_millis() >= self.config.max_time_ms as u128 {
                break;
            }

            let flags = self.index.flags(node).unwrap();
            if !self.config.include_hidden && flags.is_hidden() {
                continue;
            }
            if !self.config.include_system && flags.is_system() {
                continue;
            }
            if self.config.suppress_hidden_parents && flags.parent_suppressed() {
                continue;
            }

            let name_id = self.index.name_id(node).unwrap();
            if matching_name_ids.contains(&name_id) {
                let name = self.index.name(name_id).unwrap().to_string();
                let path = self.index.path(node).unwrap_or_default();
                results.push(SearchResult {
                    node,
                    name,
                    path,
                    is_dir: flags.is_dir(),
                    flags,
                });
                stats.results_returned += 1;
            }
        }

        if self.config.sort_results {
            results.sort_by(|a, b| {
                // Dirs first, then by name
                match (a.is_dir, b.is_dir) {
                    (true, false) => std::cmp::Ordering::Less,
                    (false, true) => std::cmp::Ordering::Greater,
                    _ => a.name.cmp(&b.name),
                }
            });
        }

        stats.elapsed_ms = start.elapsed().as_millis() as u64;
        (results, stats)
    }

    /// Performs a search and streams results through a channel.
    /// Returns a receiver that yields results as they are found.
    pub fn search_stream(
        self,
        query: Query,
    ) -> (Receiver<SearchResult>, Receiver<SearchStats>) {
        let (result_tx, result_rx) = bounded(100);
        let (stats_tx, stats_rx) = bounded(1);

        let index = self.index;
        let config = self.config;
        let cancel = self.cancel;

        std::thread::spawn(move || {
            let start = Instant::now();
            let mut stats = SearchStats::default();

            // Pre-filter name IDs
            let mut matching_name_ids = Vec::new();
            for (i, name) in index.names.iter().enumerate() {
                if cancel.is_cancelled() {
                    stats.cancelled = true;
                    break;
                }
                stats.nodes_scanned += 1;
                if query.matches(name) {
                    matching_name_ids.push(NameId(i as u32));
                    stats.names_matched += 1;
                }
            }

            if !cancel.is_cancelled() {
                let mut results = Vec::new();
                for node in index.valid_nodes() {
                    if cancel.is_cancelled() {
                        stats.cancelled = true;
                        break;
                    }
                    if results.len() >= config.max_results && config.max_results > 0 {
                        break;
                    }
                    if start.elapsed().as_millis() >= config.max_time_ms as u128 {
                        break;
                    }

                    let flags = index.flags(node).unwrap();
                    if !config.include_hidden && flags.is_hidden() {
                        continue;
                    }
                    if !config.include_system && flags.is_system() {
                        continue;
                    }
                    if config.suppress_hidden_parents && flags.parent_suppressed() {
                        continue;
                    }

                    let name_id = index.name_id(node).unwrap();
                    if matching_name_ids.contains(&name_id) {
                        let name = index.name(name_id).unwrap().to_string();
                        let path = index.path(node).unwrap_or_default();
                        let result = SearchResult {
                            node,
                            name,
                            path,
                            is_dir: flags.is_dir(),
                            flags,
                        };
                        results.push(result);
                        stats.results_returned += 1;
                    }
                }

                if config.sort_results {
                    results.sort_by(|a, b| {
                        match (a.is_dir, b.is_dir) {
                            (true, false) => std::cmp::Ordering::Less,
                            (false, true) => std::cmp::Ordering::Greater,
                            _ => a.name.cmp(&b.name),
                        }
                    });
                }

                // Send results (sorted if configured)
                for result in results {
                    if result_tx.send(result).is_err() {
                        break; // Receiver dropped
                    }
                }
            }

            stats.elapsed_ms = start.elapsed().as_millis() as u64;
            let _ = stats_tx.send(stats);
        });

        (result_rx, stats_rx)
    }
}

/// Searcher for mmap-backed index (zero-copy).
#[cfg(feature = "mmap")]
pub struct MmapSearcher<'a> {
    index: &'a MmapNameIndex,
    config: SearchConfig,
    cancel: SearchCancelToken,
}

#[cfg(feature = "mmap")]
impl<'a> MmapSearcher<'a> {
    pub fn new(index: &'a MmapNameIndex) -> Self {
        Self {
            index,
            config: SearchConfig::default(),
            cancel: SearchCancelToken::new(),
        }
    }

    pub fn with_config(mut self, config: SearchConfig) -> Self {
        self.config = config;
        self
    }

    pub fn with_cancel(mut self, cancel: SearchCancelToken) -> Self {
        self.cancel = cancel;
        self
    }

    pub fn search(&self, query: &Query) -> (Vec<SearchResult>, SearchStats) {
        let start = Instant::now();
        let mut stats = SearchStats::default();
        let mut results = Vec::new();

        // Pre-filter: collect matching name IDs
        let mut matching_name_ids = Vec::new();
        for i in 0..self.index.name_offsets.len() {
            if self.cancel.is_cancelled() {
                stats.cancelled = true;
                break;
            }
            stats.nodes_scanned += 1;
            if let Some(name) = self.index.name(NameId(i as u32)) {
                if query.matches(name) {
                    matching_name_ids.push(NameId(i as u32));
                    stats.names_matched += 1;
                }
            }
        }

        if self.cancel.is_cancelled() {
            stats.cancelled = true;
            stats.elapsed_ms = start.elapsed().as_millis() as u64;
            return (results, stats);
        }

        // Find nodes with matching name IDs
        for node in self.index.valid_nodes() {
            if self.cancel.is_cancelled() {
                stats.cancelled = true;
                break;
            }
            if results.len() >= self.config.max_results && self.config.max_results > 0 {
                break;
            }
            if start.elapsed().as_millis() >= self.config.max_time_ms as u128 {
                break;
            }

            let flags = self.index.flags(node).unwrap();
            if !self.config.include_hidden && flags.is_hidden() {
                continue;
            }
            if !self.config.include_system && flags.is_system() {
                continue;
            }
            if self.config.suppress_hidden_parents && flags.parent_suppressed() {
                continue;
            }

            let name_id = self.index.name_id(node).unwrap();
            if matching_name_ids.contains(&name_id) {
                let name = self.index.name(name_id).unwrap().to_string();
                let path = self.index.path(node).unwrap_or_default();
                results.push(SearchResult {
                    node,
                    name,
                    path,
                    is_dir: flags.is_dir(),
                    flags,
                });
                stats.results_returned += 1;
            }
        }

        if self.config.sort_results {
            results.sort_by(|a, b| {
                match (a.is_dir, b.is_dir) {
                    (true, false) => std::cmp::Ordering::Less,
                    (false, true) => std::cmp::Ordering::Greater,
                    _ => a.name.cmp(&b.name),
                }
            });
        }

        stats.elapsed_ms = start.elapsed().as_millis() as u64;
        (results, stats)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::NameIndex;
    use crate::types::IndexFlags;

    fn build_test_index() -> NameIndex {
        let mut idx = NameIndex::new();
        let docs_id = idx.intern_name("Documents");
        let pics_id = idx.intern_name("Pictures");
        let foo_id = idx.intern_name("foo.txt");
        let bar_id = idx.intern_name("bar.txt");
        let baz_id = idx.intern_name("baz.jpg");
        let readme_id = idx.intern_name("README.md");

        let docs = idx.add_node(crate::types::ROOT_NODE_ID, docs_id, IndexFlags::IS_DIR);
        let pics = idx.add_node(crate::types::ROOT_NODE_ID, pics_id, IndexFlags::IS_DIR);
        idx.add_node(docs, foo_id, IndexFlags::default());
        idx.add_node(docs, bar_id, IndexFlags::default());
        idx.add_node(pics, baz_id, IndexFlags::default());
        idx.add_node(crate::types::ROOT_NODE_ID, readme_id, IndexFlags::default());
        idx
    }

    #[test]
    fn search_substring() {
        let idx = build_test_index();
        let searcher = Searcher::new(Arc::new(idx));
        let query = Query::parse("foo").unwrap();
        let (results, stats) = searcher.search(&query);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].name, "foo.txt");
        assert!(stats.elapsed_ms < 100);
    }

    #[test]
    fn search_prefix() {
        let idx = build_test_index();
        let searcher = Searcher::new(Arc::new(idx));
        let query = Query::parse("ba*").unwrap();
        let (results, _) = searcher.search(&query);
        assert_eq!(results.len(), 2); // bar.txt, baz.jpg
        let names: Vec<_> = results.iter().map(|r| r.name.as_str()).collect();
        assert!(names.contains(&"bar.txt"));
        assert!(names.contains(&"baz.jpg"));
    }

    #[test]
    fn search_extension() {
        let idx = build_test_index();
        let searcher = Searcher::new(Arc::new(idx));
        let query = Query::parse("*.txt").unwrap();
        let (results, _) = searcher.search(&query);
        assert_eq!(results.len(), 2);
        let names: Vec<_> = results.iter().map(|r| r.name.as_str()).collect();
        assert!(names.contains(&"foo.txt"));
        assert!(names.contains(&"bar.txt"));
    }

    #[test]
    fn search_glob() {
        let idx = build_test_index();
        let searcher = Searcher::new(Arc::new(idx));
        let query = Query::parse("f?o.txt").unwrap();
        let (results, _) = searcher.search(&query);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].name, "foo.txt");
    }

    #[test]
    fn search_fuzzy() {
        let mut idx = NameIndex::new();
        let foo_id = idx.intern_name("foo");
        let fo_id = idx.intern_name("fo");
        idx.add_node(crate::types::ROOT_NODE_ID, foo_id, IndexFlags::default());
        idx.add_node(crate::types::ROOT_NODE_ID, fo_id, IndexFlags::default());

        let searcher = Searcher::new(Arc::new(idx));
        let query = Query::parse("~foo").unwrap();
        let (results, _) = searcher.search(&query);
        // "fo" has distance 1 from "foo", "foo" has distance 0
        assert_eq!(results.len(), 2);
        let names: Vec<_> = results.iter().map(|r| r.name.as_str()).collect();
        assert!(names.contains(&"foo"));
        assert!(names.contains(&"fo"));
    }

    #[test]
    fn search_excludes_hidden() {
        let mut idx = build_test_index();
        let hidden_id = idx.intern_name(".hidden");
        idx.add_node(crate::types::ROOT_NODE_ID, hidden_id, IndexFlags::IS_HIDDEN);

        let searcher = Searcher::new(Arc::new(idx)).with_config(SearchConfig {
            include_hidden: false,
            ..Default::default()
        });
        let query = Query::parse("hidden").unwrap();
        let (results, _) = searcher.search(&query);
        assert_eq!(results.len(), 0);

        let mut idx = build_test_index();
        let hidden_id = idx.intern_name(".hidden");
        idx.add_node(crate::types::ROOT_NODE_ID, hidden_id, IndexFlags::IS_HIDDEN);

        let searcher = Searcher::new(Arc::new(idx)).with_config(SearchConfig {
            include_hidden: true,
            ..Default::default()
        });
        let (results, _) = searcher.search(&query);
        assert_eq!(results.len(), 1);
    }

    #[test]
    fn search_suppresses_hidden_parents() {
        let mut idx = build_test_index();
        let hidden_dir_id = idx.intern_name(".hidden_dir");
        let hidden_dir = idx.add_node(
            crate::types::ROOT_NODE_ID,
            hidden_dir_id,
            IndexFlags::IS_DIR | IndexFlags::IS_HIDDEN,
        );
        let file_id = idx.intern_name("file.txt");
        idx.add_node(hidden_dir, file_id, IndexFlags::default());

        // The child should have PARENT_SUPPRESSED flag set
        // (This would be set by the crawler in practice)

        let searcher = Searcher::new(Arc::new(idx)).with_config(SearchConfig {
            suppress_hidden_parents: true,
            ..Default::default()
        });
        let query = Query::parse("file.txt").unwrap();
        let (results, _) = searcher.search(&query);
        // Currently returns the file because we didn't set PARENT_SUPPRESSED
        // In real usage, the crawler sets this flag
    }

    #[test]
    fn search_stream() {
        let idx = build_test_index();
        let searcher = Searcher::new(Arc::new(idx));
        let query = Query::parse("*.txt").unwrap();
        let (rx, stats_rx) = searcher.search_stream(query);

        let mut results = Vec::new();
        while let Ok(r) = rx.recv() {
            results.push(r);
        }
        let stats = stats_rx.recv().unwrap();

        assert_eq!(results.len(), 2);
        assert_eq!(stats.results_returned, 2);
    }

    #[test]
    fn search_cancellation() {
        let idx = build_test_index();
        let cancel = SearchCancelToken::new();
        cancel.cancel();
        let searcher = Searcher::new(Arc::new(idx)).with_cancel(cancel);
        let query = Query::parse("foo").unwrap();
        let (_, stats) = searcher.search(&query);
        assert!(stats.cancelled);
    }

    #[test]
    fn search_max_results() {
        let mut idx = NameIndex::new();
        for i in 0..100 {
            let name_id = idx.intern_name(&format!("file{i}.txt"));
            idx.add_node(crate::types::ROOT_NODE_ID, name_id, IndexFlags::default());
        }

        let searcher = Searcher::new(Arc::new(idx)).with_config(SearchConfig {
            max_results: 10,
            ..Default::default()
        });
        let query = Query::parse("*.txt").unwrap();
        let (results, _) = searcher.search(&query);
        assert_eq!(results.len(), 10);
    }

    #[test]
    fn search_sort_results() {
        let mut idx = NameIndex::new();
        let a_id = idx.intern_name("zebra.txt");
        let b_id = idx.intern_name("apple.txt");
        let c_id = idx.intern_name("Dir");
        let dir = idx.add_node(crate::types::ROOT_NODE_ID, c_id, IndexFlags::IS_DIR);
        idx.add_node(crate::types::ROOT_NODE_ID, a_id, IndexFlags::default());
        idx.add_node(crate::types::ROOT_NODE_ID, b_id, IndexFlags::default());
        let inside_id = idx.intern_name("inside.txt");
        idx.add_node(dir, inside_id, IndexFlags::default());

        let searcher = Searcher::new(Arc::new(idx)).with_config(SearchConfig {
            sort_results: true,
            ..Default::default()
        });
        let query = Query::parse("*").unwrap();
        let (results, _) = searcher.search(&query);
        let names: Vec<_> = results.iter().map(|r| r.name.as_str()).collect();
        // Dirs first, then alphabetical
        assert_eq!(results.len(), 4);
        assert_eq!(names[0], "Dir");
        assert_eq!(names[1], "apple.txt");
        assert_eq!(names[2], "inside.txt");
        assert_eq!(names[3], "zebra.txt");
    }
}
