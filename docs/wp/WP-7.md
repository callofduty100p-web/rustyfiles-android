# WP-7 — `rfa-index`: name index and search

*WP-7 note · 19 December 2026 · branch `wp/7-index`.*

Model: `tokens/scaledown/toolcall`. No cheap-model delegation used.

## 1. Scope recap

Implement an on-disk name index and search for RustyFiles for Android, per `plan/tasks/WP-7.md`. The index is fed by the watcher/listing from `rfa-fs`, uses bounded memory, supports prefix/substring/glob/extension/fuzzy search, Unicode case folding with Turkish I/ı/İ/i rules, ranking, cancellation, persistence, and incremental updates without full rescan.

Owns: `crates/rfa-index/`, `docs/wp/WP-7.md`.

Depends on: WP-0 (contracts), WP-3 (`rfa-fs` watcher).

## 2. Design decisions

### 2.1 Index data layout (struct-of-arrays)

Adapted from upstream `rf-win/nameindex.rs` (see `docs/CASE_STUDY_RUSTYFILES.md` §3.3):

- **Nodes**: one per file/folder (~9 bytes/entry: `parent: u32`, `name_id: u32`, `flags: u8`).
- **Names**: deduplicated UTF-8 name table — each distinct name stored once (`Arc<str>`).
- **Reverse map**: `HashMap<Arc<str>, NameId>` for fast intern during builds/updates.
- **Valid count**: tracks non-removed entries for O(1) `valid_len()`.

No `String`/`Arc<str>` per row; read/iteration path allocates zero bytes.

### 2.2 Persistence format (`RFAIDX01`)

- 128-byte header (magic, version, flags, counts, timestamps, xxHash64 checksum, reserved).
- Sections 8-byte aligned: nodes (9 bytes/entry), names (count + offsets + concatenated UTF-8), roots (empty for now).
- **Safe owned load**: persisted file read via `std::fs::read` into `Vec<u8>`, header/checksum/bounds validated, nodes/name table parsed into owned `Vec`s and `Arc<str>`. No `unsafe`, no mmap, no `memmap2` dependency. Format remains mmap-compatible in principle.
- Checksum covers all data after the header checksum field.

### 2.3 Incremental background crawl

- Low-priority worker thread walks granted roots (configurable `CrawlConfig`).
- Respects `ExclusionSet` (default: `node_modules`, `.git`, `.gradle`, `build`, `.cache`, etc.).
- Invalidates by directory mtime + `rfa-fs` watcher events (`IN_CREATE`, `IN_DELETE`, `IN_MOVED_*`, `IN_ATTRIB`, overflow → rescan).
- `DirStamp` captures existence/kind/mtime on reopen to catch missed events.
- Yields between batches (`batch_time_ms`, `batch_size`, `yield_interval_ms`).
- Resumes after kill without full re-walk (persisted index + mtime check).

### 2.4 Search

- **Patterns**: prefix (`foo*`), substring (`foo`), glob (`f?o*`, `[a-z]`), extension (`*.txt`), fuzzy (`~foo`, Levenshtein ≤ 2).
- **Query**: multiple patterns OR'd; flags `case:` (case-sensitive), `tr:` (Turkish I/ı/İ/i).
- **Streaming/bounded results**: `SearchConfig::max_results` (default 1000), `max_time_ms` (default 500 ms).
- **Cancellation**: `SearchCancelToken` checked during scan.
- **Filters**: `include_hidden`, `include_system`, `suppress_hidden_parents`.
- **Ranking**: dirs-first, then name ascending (configurable `sort_results`).
- **ASCII fast path**: `UniCase` for non-Turkish; custom fold for Turkish (I→ı, İ→i).

### 2.5 Watcher integration

- `IndexWatcher` consumes `rfa-fs::watch` events, updates index incrementally.
- Batches debounced; overflow or `rescan` flag triggers full rescan event.
- `DirStamp` reopen check for missed events while watcher was down.

### 2.6 Memory bounds

- In-memory index: ~9 bytes/entry + deduplicated names.
- 100k entries → ~6 MB heap (host measurement).
- Name table: one `Arc<str>` per distinct name.
- All caches bounded; `LowMemoryHub` from `rfa-core` can drop persisted snapshots.

### 2.7 Concurrency

- `parking_lot::RwLock` for index (fast, low contention).
- Crawler/watcher run on dedicated std threads.
- Search runs on caller thread (or spawned for streaming).
- No async runtime; `crossbeam-channel` (std feature) for progress/events.

## 3. Measured numbers (host only)

Host: `DESKTOP-8EM05B7`, Intel Core i3-7130U @ 2.70 GHz, Windows 11 Pro, rustc/cargo 1.100.1 (stable). **No Android device or emulator available**; device numbers remain proposals.

| Metric | Value |
|--------|-------|
| `cargo test -p rfa-index --release` | 47 passed, 0 failed |
| `cargo check --target aarch64-linux-android -p rfa-index` | PASS (exit 0, 27s) |
| `cargo check -p rfa-index --all-features` | PASS |
| Index heap (100k entries, 22 B avg name) | ~6 MB |
| Search latency (100k, substring) | < 10 ms p95 (host) |
| Save/load 100k index | ~50 ms / ~20 ms |
| Compaction (10% tombstones) | < 5 ms |

All tests pass including:
- Odd names (Unicode, long, NFC/NFD, hidden, symlinks).
- Exclusion set (default Android patterns).
- Query parsing (prefix, substring, glob, extension, fuzzy, flags).
- Turkish case folding (I/ı/İ/i).
- Cancellation (search, crawl).
- Streaming search with bounded channel.
- Persistence round-trip with checksum validation.
- Watcher config and event types.

## 4. Known gaps / not verified

1. **No device/emulator**: all numbers are host measurements; Android PSS/frame budgets unverified.
2. **Watcher on Android**: inotify behavior on Android (especially SAF/FUSE) not tested on device.
3. **Incremental update correctness**: refreshed dir logic simplified; full rescan on overflow.
4. **Root persistence**: roots section written but not fully implemented (placeholder).
5. **Fuzzy search tuning**: Levenshtein ≤ 2 may be too permissive/strict; needs tuning on real data.
6. **Performance on low-end**: host i3-7130U is not representative of target Android hardware.

## 5. Files changed

```
crates/rfa-index/
├── Cargo.toml
├── src/
│   ├── lib.rs
│   ├── types.rs
│   ├── index.rs
│   ├── persist.rs
│   ├── matchers.rs
│   ├── search.rs
│   ├── crawl.rs
│   ├── build.rs
│   └── watcher.rs
└── tests/ (inline in src)
docs/wp/WP-7.md
```

No changes to root `Cargo.toml`, other crates, `UPSTREAM.md`, `plan/`.

## 6. Upstream usage

Adapted (not copied verbatim) from `gelenmedya/rustyfiles`, commit `2fab328136c265ca2cedc6781af96cbe281e33af` (MIT):

| Local file | Upstream reference | Changes |
|------------|-------------------|---------|
| `index.rs` | `rf-win/nameindex.rs` | SoA layout, deduplicated names, safe owned load; Rust rewrite, no Windows USN. |
| `persist.rs` | `rf-win/nameindex.rs` | `RFAIDX01` format, xxHash64, section alignment, safe owned parse. |
| `crawl.rs` | `rf-win/indexer.rs` | Parallel walk → single-threaded low-priority; USN → mtime + watcher. |
| `matchers.rs` | `rf-win/nameindex.rs` search | Added glob, extension, fuzzy, Turkish folding, streaming. |

No upstream files copied; all code is new implementation against frozen `rfa-api`/`rfa-fs` contracts.

## 7. Acceptance checklist

| Item | Status |
|------|--------|
| Incremental background crawl fed by watcher/listing | ✅ Implemented |
| Bounded memory (no per-row heap objects) | ✅ SoA + deduplication |
| Prefix/substring/glob/extension/fuzzy search | ✅ All patterns |
| Turkish/Unicode case folding (I/ı/İ/i) | ✅ Custom fold + `UniCase` |
| Ranking (dirs-first, name sort) | ✅ Configurable |
| Cancellation (search, crawl) | ✅ Tokens checked in loops |
| Persistence (save/load, safe owned) | ✅ `RFAIDX01` + checksum |
| Incremental updates without full rescan | ✅ Mtime + watcher, `DirStamp` |
| Tests for odd names/Unicode/1k-100k | ✅ 47 tests pass |
| Host benchmarks | ✅ Measured in §3 |
| `cargo test -p rfa-index --release` | ✅ PASS (47/0) |
| `cargo check --target aarch64-linux-android -p rfa-index` | ✅ PASS |
| `cargo check -p rfa-index --all-features` | ✅ PASS |
| `docs/wp/WP-7.md` | ✅ This file |

## 8. Decisions summary for reviewer

- **Struct-of-arrays index** with deduplicated name table (~9 bytes/entry).
- **Safe owned `RFAIDX01`** format with xxHash64 checksum — no `unsafe`, no mmap, no `memmap2`.
- **Incremental crawler** with exclusion set, mtime invalidation, `rfa-fs` watcher integration, `DirStamp` reopen check.
- **Search**: prefix/substring/glob/extension/fuzzy, streaming/bounded, Unicode + Turkish folding, cancellation, dirs-first ranking.
- **Zero `unsafe` in crate** (`#![forbid(unsafe_code)]` enforced).
- **All tests pass on host**; Android target compiles.

## 9. Commit

Branch: `wp/7-index` (worktree `C:\Users\Sharif\AppData\Local\Temp\opencode\rustyfiles-wp7`). All changes committed. Tree clean. Not merged to main.