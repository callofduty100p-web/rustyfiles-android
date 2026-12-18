# WP-7 — `rfa-index`: name index and search

- **Agent role:** rust-builder
- **Model (primary):** `tokens/scaledown/toolcall`
- **Cheap-model subtasks (optional):** `tokens/qwen/qwen4-35b-a3b` for query test tables and
  fixture tree generators; index format/crawl/mmap code stays on primary.
- **Depends on:** WP-0, WP-3
- **Owns:** `crates/rfa-index/`, `docs/wp/WP-7.md`
- **Read:** `AGENTS.md`, `docs/AGENT_GUIDANCE.md`, `docs/CONTRACTS.md`,
  `docs/CASE_STUDY_RUSTYFILES.md` §3.3
- **Skills/MCP:** none

## Do

- On-disk, mmap-able index storing each distinct name once (upstream `rf-win/nameindex.rs`
  approach: SoA node arrays, deduplicated UTF-8 name table, saved index file).
- Incremental, resumable, low-priority background crawl of granted roots; invalidation by
  directory mtime (Android has no NTFS USN); watcher integration where possible; save/load
  compact index; resume after kill without full re-walk.
- Exclusions: caches, app data, `node_modules`, `.git`; check which paths are even reachable on
  current Android versions **(verify)**. Fallback: direct tree walk inside excluded folders.
- Queries: substring, prefix, glob, extension; results streamed/bounded; ASCII fast path without
  allocation; Unicode case folding compatible with upstream; no blocking on UI thread.
- Index size/resident memory measurements; query latency p95 benchmark.

## Accept

- Size and resident memory measured for an index of about 1M entries (name device/host; label
  emulator).
- Query latency p95 reported; streaming/bounded result tests.
- Resumes after kill test passes; excluded folders are never crawled (test).
- Removed/revoked root yields no stale results.
- `docs/wp/WP-7.md`; commit on branch `wp/7-index`, report per §13.4.
