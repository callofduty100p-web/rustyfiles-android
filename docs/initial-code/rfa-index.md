# rfa-index — P5 initial code report

Branch: `feat/init-index-tools` (worktree `/data/data/com.termux/files/home/rustyfiles-wt/init-search`)
Base: `16f55ef`
Agent/model: coding subagent, DeepSeek V4.1 Flash 1214

Status: **built, not compiled/tested**. Per the owner's updated prompt, no
`cargo build/check/test/clippy/fmt`, `rustc` or other verification command was
run. Unit tests are written alongside the code and have not been executed.

## Files

Modified:
- `crates/rfa-index/Cargo.toml` — added deps already present in root
  `Cargo.lock`: `blake3 1` (`default-features = false, features = ["std"]`),
  `regex 1` (`default-features = false, features = ["std", "perf", "unicode"]`,
  same features as `rfa-ui`), `image 0.25` (`default-features = false`,
  `jpeg/png/webp/bmp/gif`, same subset as `rfa-preview`). Root `Cargo.toml` /
  `Cargo.lock` were not edited.
- `crates/rfa-index/src/lib.rs` — added modules and public re-exports; existing
  exports/tests preserved.
- `crates/rfa-index/src/index.rs` — `NameIndex::save_with_roots` /
  `load_with_roots`; existing `save`/`load` unchanged.
- `crates/rfa-index/src/persist.rs` — implemented the roots section in format
  `RFAIDX01` (previously a placeholder zero count). Backward-compatible with
  existing files whose roots section is an empty count; validation bounds-checks
  root counts/paths/times before allocation; added `LoadedIndex`,
  `IndexPersistence::save_with_roots` / `load_with_roots`; old `save` writes
  zero roots and old `load` returns just the index. Root flags bit 0 stores
  `RootConfig::enabled`; Unix paths round-trip as raw bytes.

Added:
- `crates/rfa-index/src/query.rs`
- `crates/rfa-index/src/analyzer.rs`
- `crates/rfa-index/src/duplicates.rs`
- `crates/rfa-index/src/cleanup.rs`
- `docs/initial-code/rfa-index.md` (this file)

## Public API summary

### `query`
- `SearchQuery` (`clauses`, `combine`, `case_sensitive`, `filter`) with
  constructors `auto/substring/wildcard/regex/exact`, builders
  `with_filter/with_case_sensitive/with_combine/and/or`, `compile()`,
  `matches_name()`, `matches()`.
- `SearchFilter`: `extensions`, `exclude_extensions`, `kind` (`KindFilter`),
  `min_size`/`max_size`, `modified_after_ms`/`modified_before_ms`,
  `include_hidden`, `include_empty`; normalized on compile and range-validated.
- `NameMatchMode` (`Auto` supports `re:` prefix and wildcard detection),
  `BoolOp` (AND/OR), `NameClause`, `SearchCandidate`, `CompiledQuery`
  (`matches_name`, `filter_matches`, `matches`, `score`, `rank`),
  `RankedCandidate`, `QueryError` (`EmptyPattern`, `InvalidWildcard`,
  `InvalidRegex`, `InvalidSizeRange`, `InvalidDateRange`).
- Wildcard matcher is an own DP implementation (`*`, `?`, `[abc]`, `[a-z]`,
  `[!...]`); regex uses the workspace `regex` crate (bounded size limits).
- Ranking is deterministic: clause quality (exact 1000, prefix 750, substring
  500, regex/wildcard 350/600) + shorter-name and shallower-path bonuses; ties
  by path then name.

### `analyzer`
- `AnalysisConfig` (hidden, symlinks, depth, exclusions, top-K, progress
  cadence, max entries, fixed `now_ms`), `Analyzer::analyze` /
  `analyze_with_progress` with `CancelToken`.
- `AnalysisReport`: totals (scanned bytes, files, dirs), `roots: Vec<RootAnalysis>`
  with per-root `VolumeSpace` (`total_space` aggregated), per-extension and
  per-category (`FileCategory`) bytes/counts, `AgeBucket` stats, `largest_files`
  (`FileStat`), `largest_folders` (`FolderStat` recursive sizes), `inaccessible`,
  `depth_limited`, `symlinks_skipped`, `special_entries`, `cache_hits`,
  `cancelled`, `truncated`, `sample_errors` (bounded to 16).
- `VolumeStatsProvider` hook; default `FsVolumeStatsProvider` uses
  `rfa_fs::volume_stats` (statvfs/df in `rfa-fs`, keeping `unsafe` out of this
  crate). `AnalysisCache` hook with `CachedAnalysis` per-directory subtree
  summaries, validated on `complete` + path + directory mtime.
- Streams `read_dir`, never follows symlinks by default, bounded top-K and
  aggregate maps, cancellation checked per entry/inside recursion.

### `duplicates`
- `DuplicateFinder` + `DuplicateConfig` (partial bytes, chunk bytes, hidden,
  empty, size bounds, entry/depth/groups limits, total hash-byte budget,
  exclusions, progress cadence) and `DuplicateProgress`/`DuplicatePhase`.
- `find_exact` / `find_exact_with_progress`: size buckets -> partial BLAKE3 ->
  full streaming BLAKE3 (64 KiB chunks default) -> `DuplicateGroup` with
  `DuplicateKind::Exact`, full digest, `DuplicateFile` metadata, per-group and
  report `reclaimable_bytes`. Cancellation and truncation never emit false
  groups; unreadable files count as `inaccessible`.
- Similar-image skeleton: `compute_image_phash` (8x8 aHash, bounded pixel
  pre-check via `image::ImageReader::into_dimensions` before decode),
  `ImageHash::hamming_distance`, `find_similar_images` with
  `ImageSimilarConfig` (`max_distance`, `max_decode_pixels`, `max_images`).
  Results are labelled `DuplicateKind::Similar`, never mixed with `Exact`.
  `image_hasher` is not in `Cargo.lock`, so a simple aHash is used.

### `cleanup`
- `CleanupConfig`, `CleanupScanner::scan` / `scan_with_progress`,
  `CleanupReport`, `CleanupCandidate`, `CleanupProgress`.
- Rules (`CleanupRuleKind`): large files, old APKs, old archives, empty folders,
  zero-byte files, old screenshots, old downloads, large videos, temp/leftovers,
  thumbnail cache, protected locations. Classes: `Safe` (temp/leftovers,
  thumbnail cache), `Review` (rule-based old/large/empty/zero items), `Protected`
  (protected directory pruned from walking and reported separately).
- Exclusions: exact names, root-relative path substrings, extensions; default
  protected dirs include `Android`, `.Trash`, `lost+found`; defaults are
  root-relative/case-insensitive and never match unrelated parent paths.
- `CleanupPlan::from_report` previews only Safe/Review items, tracks
  `protected_skipped`, `by_rule`, `estimated_reclaimable_bytes`, with
  `requires_confirmation = true` and `auto_delete = false`. Module has **no
  delete/trash function**; callers must route confirmed actions through
  `rfa-ops` trash.

## Unit tests added

All use `tempfile` trees; no destructive operations:
- `query.rs`: substring/case, wildcard with `* ? [] [!]`, regex + errors,
  filters (extensions/kind/size/date/hidden/empty), AND/OR, range errors,
  ranking order, extension helper.
- `analyzer.rs`: tree totals/determinism, hidden/exclusions/top limits,
  cancellation before/during with progress, max-entries truncation, missing
  root inaccessible, age buckets, in-memory cache reuse.
- `duplicates.rs`: exact groups/reclaimable, empty/size filters, cancel/limits/
  progress phases, max hash budget, pHash similar-vs-exact labelling.
- `cleanup.rs`: rule classes/exclusions/protected directory, preview plan
  (actionable-only, no auto delete), cancellation/limits, hidden toggle/missing
  root.
- `persist.rs`: roots round-trip (enabled flag, mtime ns, Unicode path), legacy
  no-roots round-trip, mismatched root count and truncated roots rejected.

## Unfinished / TODO

- **Not verified**: no compile/test/clippy run; `Cargo.lock` not regenerated
  (lead should run workspace check and commit lock update if needed).
- Document text search (P8 `rfa-docs`), search history/saved searches/
  suggestions/highlight, and UI wiring are not part of this crate change.
- Analyzer: cache freshness relies on directory mtime + hook policy; file
  content changes that do not change directory mtime need cache implementation
  invalidation. CSV/JSON report export and snapshot comparison UI helpers are
  not implemented yet. Volume stats provider hook is per root; mount-point
  dedup for nested roots is left to the caller.
- Duplicates: similar video sampled-frame scanning, incremental/saved scans,
  keep newest/oldest/preferred selection helpers, and trash actions are not
  implemented. The simage helper uses aHash, not a DCT pHash/`image_hasher`.
- Cleanup: custom user-defined rule editor, batch/trash execution/history,
  reminders, and thumbnail-cache directory-level sizes are left to later
  engine/UI work; scanner reports protected directories only; it does not walk
  their contents.
- `IndexManager` itself still uses `NameIndex::save`/`load` (no roots); the new
  roots API lives on `NameIndex`/`IndexPersistence` and can be wired by the
  caller/lead without breaking existing calls.

## Known compile risks (unverified)

- `regex`, `blake3`, `image` are already in `Cargo.lock` at compatible versions
  but `Cargo.lock` was not updated for the new `rfa-index` edges; a build with
  `--locked --offline` would fail until the lead regenerates/commits the lock.
- `image::ImageReader` + `write_with_encoder` API usage in duplicates tests
  follows existing `rfa-preview`/`rfa-thumb` image 0.25 usage but is unverified.
- Minor type/borrow nits are possible in the new modules/tests since no compiler
  pass was run, notably around the `Analyzer` progress callback reborrow and
  the cleanup/duplicates test helpers. Existing public APIs and tests were kept
  source-compatible.
