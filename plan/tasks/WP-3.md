# WP-3 — `rfa-fs`: storage backends and watchers

- **Agent role:** rust-builder
- **Model (primary):** `tokens/scaledown/toolcall`
- **Cheap-model subtasks (optional):** `tokens/qwen/qwen4-35b-a3b` for odd-name test fixture
  generators and repetitive error-mapping tests; backend/watcher code stays on primary.
- **Depends on:** WP-0; WP-8 for real JNI implementations (code against traits + host fakes)
- **Owns:** `crates/rfa-fs/`, `docs/wp/WP-3.md`
- **Read:** `AGENTS.md`, `docs/AGENT_GUIDANCE.md`, `docs/CONTRACTS.md`,
  `docs/CASE_STUDY_RUSTYFILES.md` §3.2, §5
- **Skills/MCP:** none

## Do

- `DirectFs` over std + rustix: use file type from the directory read instead of per-entry stat;
  fetch metadata lazily on a background thread; support positional `ReadAt`/`WriteAt`; typed
  errors for permission denied, not found, already exists, out of space, read-only, I/O, invalid
  name; handle non-UTF-8 names and symlink loops.
- `SafFs` over the `SafBridge` trait, with a fake for host tests; map SAF document IDs/URIs and
  errors; tree grant persistence is WP-8's concern, but FS maps revoked grants to
  `PermissionDenied` (not empty list).
- Volume discovery through `VolumeProvider` (HostFake volumes in tests).
- Watcher: inotify with debounce + mtime check when a folder is reopened (inotify may miss
  changes made by other apps — **verify** from WP-1 S3); no blocking on UI thread.
- `unsafe` only where needed (rustix calls), each block with `// SAFETY:` comment.
- Benchmarks and robustness tests.

## Accept

- Benchmark numbers at 1k, 10k and 100k files with and without metadata (name device/tool;
  label emulator); host filesystem numbers clearly labeled as host.
- Cancellation tests return promptly; watcher debounce tests.
- Fuzz-style tests for odd names (non-UTF-8/UTF-16 edge, long names, links, loops, whitespace,
  Unicode normalization) — no panics, typed errors only.
- `docs/wp/WP-3.md` with decisions/gaps/numbers.
- Commit on branch `wp/3-fs`, report per §13.4.
