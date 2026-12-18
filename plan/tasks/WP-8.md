# WP-8 — `rfa-android` and the Kotlin shim

- **Agent role:** android-builder
- **Model (primary):** `tokens/scaledown/toolcall`
- **Cheap-model subtasks (optional):** `tokens/qwen/qwen4-35b-a3b` for boilerplate Gradle/manifest
  glue, XML resources, test scaffolding and doc polish; JNI/unsafe/code review stays on primary.
- **Depends on:** WP-0 traits (and G1 build-tool/Kotlin-shim decisions before merging UI)
- **Owns:** `crates/rfa-android/`, `android/`, `docs/wp/WP-8.md`
- **Read:** `AGENTS.md`, `docs/AGENT_GUIDANCE.md`, `docs/CONTRACTS.md`,
  `docs/CASE_STUDY_RUSTYFILES.md`, `docs/gates/G1.md`
- **Skills/MCP:** none

## Do

- Gradle app module with GameActivity glue (or NativeActivity if G1 chooses) and `cargo-ndk` (or
  tool chosen at G1). Kotlin shim target: at most about 300 lines total (report exact count).
- Permission flows: all-files access settings intent, with SAF tree picker fallback; persisted
  URI grants and revocation handling; explain denied state.
- JNI implementations of `VolumeProvider`, `SafBridge`, `MediaBridge`, `JobHost` and `Platform`:
  SAF child listing and file descriptor hand-off to Rust (Rust owns/closes fd); MediaBridge
  thumbnails; FileProvider for open-with and share; foreground service with progress
  notification; low-memory callback; multicast lock for mDNS; soft keyboard show/hide with text
  commit; clipboard.
- JNI global reference discipline: release references; no leaked global refs (test/audit).
- `unsafe` allowed here; every block needs `// SAFETY:` comment.
- Host-test fakes for every trait (in `rfa-android`/tests or `rfa-mock` via CR if shared).
- Draft Play Store all-files permission justification text in `docs/wp/WP-8.md`.

## Accept

- Instrumented tests on emulator for each bridge (or report exact blocker if emulator
  unavailable; do not claim device verification without running it).
- Shim Kotlin/Java line count reported; no leaked JNI global references.
- Release/debug build APK starts with WP-9 shell when available.
- `docs/wp/WP-8.md`; commit on branch `wp/8-android`, report per §13.4.
