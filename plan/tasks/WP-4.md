# WP-4 — `rfa-ops`: file operations, trash and undo journal

- **Agent role:** rust-builder
- **Model (primary):** `tokens/scaledown/toolcall`
- **Cheap-model subtasks (optional):** `tokens/qwen/qwen4-35b-a3b` for fault-injection test tables,
  fixture files and doc tables; job/journal/state-machine code stays on primary.
- **Depends on:** WP-0, WP-3
- **Owns:** `crates/rfa-ops/`, `docs/wp/WP-4.md`
- **Read:** `AGENTS.md`, `docs/AGENT_GUIDANCE.md`, `docs/CONTRACTS.md`,
  `docs/CASE_STUDY_RUSTYFILES.md` §3.6
- **Skills/MCP:** none

## Do

- Jobs for copy, move, delete, rename and mkdir with conflict policy (replace, skip, keep both,
  apply-to-all), pause, resume and cancel.
- Own trash folder per volume with restore metadata; cross-volume moves are copy-then-delete;
  never delete source before destination copy is committed/verified.
- Undo and redo journal persisted to disk so it survives process death; jobs can resume after a
  kill; reconcile non-terminal jobs on startup.
- Chunked I/O with tuned buffers; try `copy_file_range`/`sendfile` with read/write fallback
  (**verify** S3); throttle progress events to about 10 per second; report through `JobHost`.
- Use upstream's copy/transfer pacing (`rf-core/transfer.rs`) as design reference only; it is
  Windows-desktop-oriented. No new async runtime.
- Fault-injection tests with a Flaky/Full fake backend.

## Accept

- Fault-injection tests (no space, I/O error, permission denied, cancellation at every step):
  nothing is ever overwritten without a policy decision, no data loss.
- Kill-and-recover test: simulated kill at each journal step, restart reconciles safely; journal
  survives process death.
- Benchmark of 10,000 small files against a naive loop; report buffers and results with device.
- `docs/wp/WP-4.md`; commit on branch `wp/4-ops`, report per §13.4.
