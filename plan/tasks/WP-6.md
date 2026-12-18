# WP-6 — `rfa-thumb`: thumbnails and caches

- **Agent role:** rust-builder
- **Model (primary):** `tokens/scaledown/toolcall`
- **Cheap-model subtasks (optional):** `tokens/qwen/qwen4-35b-a3b` for sample image fixtures and
  repetitive cache-eviction tests; decoder/worker/cache code stays on primary.
- **Depends on:** WP-0; WP-8 for `MediaBridge` (code against trait + host fake)
- **Owns:** `crates/rfa-thumb/`, `docs/wp/WP-6.md`
- **Read:** `AGENTS.md`, `docs/AGENT_GUIDANCE.md`, `docs/CONTRACTS.md`,
  `docs/CASE_STUDY_RUSTYFILES.md` §3.5
- **Skills/MCP:** none

## Do

- Decode images at reduced size where the decoder supports it **(verify)**, with a minimal
  `image` feature set (default-features off); never decode on the UI thread.
- Byte-bounded LRU memory cache (proposed 24 MB bitmap budget) — count actual bitmap bytes, expose
  metrics; on-disk cache keyed by path, mtime and size in a compact format chosen by measurement
  (e.g., raw RGBA+header vs compressed; document tradeoff).
- Worker pool of two or three low-priority threads; requests prioritised by visibility and
  cancelled when a row scrolls away; bounded request queue; no unbounded task spawn.
- Video thumbnail, audio cover and APK icons through `MediaBridge` (fallback host fake).
- `Platform::on_low_memory` registration drops memory + disk-cache metadata within 50 ms target.
- Cache eviction/size-limit tests and decode timing benchmarks.

## Accept

- Scrolling a folder of 2,000 pictures stays within memory budget and without dropped frames on
  the reference device (or label host/emulator result if device unavailable).
- Decode timings and cache-hit/miss stats reported; low-memory release test passes.
- `docs/wp/WP-6.md`; commit on branch `wp/6-thumb`, report per §13.4.
