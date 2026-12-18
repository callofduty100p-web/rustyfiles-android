# WP-1 — Spikes and decision memo (Gate G1)

- **Agent role:** rust-builder (spike engineer)
- **Model (primary):** `tokens/scaledown/toolcall`
- **Cheap-model subtasks (optional):** `tokens/qwen/qwen4-35b-a3b` for sample fixture files and
  formatting the results tables; spike code/measurements stay on primary.
- **Depends on:** WP-0 scaffolding
- **Owns:** `spikes/`, `docs/wp/WP-1.md`
- **Read:** `AGENTS.md`, `docs/AGENT_GUIDANCE.md`, `docs/gates/G1.md`, `docs/CASE_STUDY_RUSTYFILES.md`
- **Skills/MCP:** none (do not add MCP servers)

## Do (each on a real low-end and a mid-range device; label anything run on emulator)

- **S1 — UI toolkit (Slint first):** Slint hello world through `android_main` with the
  `android-activity` backend; compare NativeActivity vs GameActivity; keyboard text entry
  (needed for rename and search); which renderers work on Android (femtovg, Skia, software)
  **(verify)**. Record APK size, start time, obvious issues.
- **S2 — Virtual list:** a Slint `Model` reading a 100k-entry mock arena with no per-row
  allocation; measure PSS and frame times while scrolling (p50/p95), plus tap-to-response.
- **S3 — Storage:** `read_dir` timing at 1k, 10k and 100k files on shared storage and on an SD
  card, with and without per-entry stat; whether `copy_file_range` works under the app sandbox
  **(verify)**; whether inotify sees changes made by other apps **(verify)**; scoped-storage path
  access limits.
- **S4 — Bridge:** a JNI round trip; cost of listing 1,000 children through SAF versus direct
  paths; file-descriptor hand-off sanity.
- **Fallback:** if Slint fails S1 or S2, repeat the same tests for egui and Makepad and report
  numbers. Do not silently pick a toolkit.
- Write a decision memo with numbers, device models + Android versions, and a recommendation for
  every G1 item. Spike code is reference only, never merged into app crates.

## Accept

- `docs/wp/WP-1.md` memo with measured numbers and device names (or explicit "no physical device
  available — not verified"), recommendation per G1 item, and known gaps.
- Spike projects under `spikes/` build/reproduce as documented.
- No app crate code touched.
- Commit on branch `wp/1-spikes`, report per §13.4.
