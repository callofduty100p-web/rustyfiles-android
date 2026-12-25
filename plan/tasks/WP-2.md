# WP-2 — `rfa-core`: entry store and listing pipeline

- **Agent role:** rust-builder
- **Model (primary):** `tokens/scaledown/toolcall`
- **Cheap-model subtasks (optional):** `tokens/qwen/qwen4-35b-a3b` for repetitive unit/property
  test tables and fixture name lists; arena/sort/pipeline code stays on primary.
- **Depends on:** WP-0
- **Owns:** `crates/rfa-core/`, `docs/wp/WP-2.md`
- **Read:** `AGENTS.md`, `docs/AGENT_GUIDANCE.md`, `docs/CONTRACTS.md`,
  `docs/CASE_STUDY_RUSTYFILES.md` §3.1–§3.3
- **Skills/MCP:** none

## Do

- Struct-of-arrays entry store: one name arena (UTF-8; handle non-UTF-8 via documented
  representation), `u32` offsets/lengths, interned extensions, `u32` sort permutation; no
  `Arc<str>`/`String` heap object per row.
- Sorting: natural name order (digit runs numeric, ASCII fast path), size, modified time, kind,
  folders first; check upstream `rf-core/src/sort.rs` and `rf-linux/src/collate.rs` before writing
  your own; preserve a locale collator hook compatible with Android.
- Listing pipeline: one job per navigation with a generation token; batches over a bounded
  channel; metadata filled progressively through `ListingSink`/events without blocking first
  paint; cancellation token checked between batches.
- Snapshot persistence: save the last listing per path as an mmap-able file for instant first
  paint, then rescan; bounded cache, droppable on low-memory event.
- Tab model: background tabs keep only path, scroll and selection (about 0 MB).
- Low-memory hook: drop/release caches when requested via `Platform`/engine command.
- Benchmarks + property tests.

## Accept

- 100k entries use at most about 6 MB of heap (proposed), shown with a counting allocator.
- No allocation per row on the read/iteration path (test/bench proof).
- Cancelling a listing returns in under 10 ms (test on mock backend).
- Property tests for sort stability/ordering correctness incl. Unicode/numeric names.
- Snapshot round-trip test (save, mmap, reopen, rescan) and low-memory release test.
- `docs/wp/WP-2.md` with measured numbers (name host/device; label emulator).
- Commit on branch `wp/2-core`, report per §13.4.
