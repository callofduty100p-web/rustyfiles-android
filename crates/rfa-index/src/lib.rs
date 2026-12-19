#![forbid(unsafe_code)]
//! `rfa-index` — on-disk mmap-able name index and search for RustyFiles for Android.
//!
//! Design highlights:
//! - **Struct-of-arrays index**: one node per file/folder (~9 bytes/entry: parent u32,
//!   name_id u32, flags u8), deduplicated UTF-8 name table (each distinct name stored once).
//! - **Mmap-able persistence**: compact binary format (`RFAIDX01`) with checksummed sections,
//!   loaded via `memmap2` for zero-copy reads.
//! - **Incremental background crawl**: low-priority worker walks granted roots, respects
//!   exclusions (caches, app data, `node_modules`, `.git`), invalidates by directory mtime
//!   and watcher events, resumes after kill without full re-walk.
//! - **Search**: prefix, substring, glob, extension; streamed/bounded results; ASCII fast path
//!   without allocation; Unicode case folding with Turkish `I`/`ı`/`İ`/`i` rules; no UI-thread
//!   blocking.
//! - **Watcher integration**: consumes `rfa-fs::watch` events for incremental updates.
//!
//! `unsafe` is confined to `memmap2` map construction (feature `mmap`); every block has a
//! `// SAFETY:` comment. The library never runs filesystem work on the UI thread.

mod build;
mod crawl;
mod index;
mod matchers;
mod persist;
mod search;
mod types;
mod watcher;

pub use build::{IndexManager, BuildProgress};
pub use crawl::{Crawler, CrawlConfig, CrawlStats, ExclusionSet, IndexBuilder, IndexBuildConfig, BuilderSink};
pub use index::{NameIndex};
pub use matchers::{MatchKind, Pattern, Query};
pub use persist::{IndexHeader, IndexPersistence, PersistError, MAGIC, VERSION, current_time_ms};
pub use search::{Searcher, SearchConfig, SearchResult, SearchStats};
pub use types::{IndexLocation, RootConfig, IndexEntry, IndexFlags, NameId, NodeId, ROOT_NODE_ID, SerBackendId};
pub use watcher::{IndexWatcher, WatcherConfig, WatchEvent};

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn index_header_magic_and_version() {
        assert_eq!(MAGIC, *b"RFAIDX01");
        assert_eq!(VERSION, 1);
    }

    #[test]
    fn root_node_id_is_zero() {
        assert_eq!(ROOT_NODE_ID, NodeId(0));
    }

    #[test]
    fn name_id_and_node_id_are_copy() {
        let a = NameId(42);
        let b = a;
        assert_eq!(a, b);
        let c = NodeId(100);
        let d = c;
        assert_eq!(c, d);
    }

    #[test]
    fn index_flags_bits_are_distinct() {
        let bits = [
            IndexFlags::IS_DIR,
            IndexFlags::IS_HIDDEN,
            IndexFlags::IS_SYSTEM,
            IndexFlags::IS_SYMLINK,
        ];
        for (i, a) in bits.iter().enumerate() {
            assert_eq!(a.0.count_ones(), 1);
            for b in &bits[i + 1..] {
                assert_eq!(a.0 & b.0, 0);
            }
        }
    }

    #[test]
    fn exclusion_set_defaults_contain_common_patterns() {
        let exclusions = ExclusionSet::default_android();
        assert!(exclusions.matches("node_modules"));
        assert!(exclusions.matches(".git"));
        assert!(exclusions.matches("cache"));
        assert!(exclusions.matches(".gradle"));
    }

    #[test]
    fn query_parsing_basic() {
        let q = Query::parse("foo").unwrap();
        assert_eq!(q.patterns.len(), 1);
        assert!(matches!(q.patterns[0], Pattern::Substring(_)));
    }

    #[test]
    fn query_parsing_prefix() {
        let q = Query::parse("foo*").unwrap();
        assert!(matches!(q.patterns[0], Pattern::Prefix(_)));
    }

    #[test]
    fn query_parsing_extension() {
        let q = Query::parse("*.txt").unwrap();
        assert!(matches!(q.patterns[0], Pattern::Extension(_)));
    }
}
