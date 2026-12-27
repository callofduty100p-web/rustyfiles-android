# Lead integration notes (initial code pass)

- Branch: `feat/prompt-initial` (based on `repair/android-audit` @ `16f55ef`).
- Explicit smooth scrolling feature documented in `docs/refactoring/MASTER_PROMPT.md` §4,
  P1/P3/P14 and §7 targets, and in `docs/AGENT_GUIDANCE.md`.
- New viewer registry in `crates/rfa-preview/src/viewer.rs`:
  - `ViewerKind` enum with stable `as_str()` ids.
  - `detect(name, first_bytes, mime) -> ViewerKind` with magic-byte priority, ZIP
    extension/MIME disambiguation, extension/MIME classification, UTF-8/text fallback and
    hex fallback for unknown binary.
  - Exported as `rfa_preview::viewer` and `rfa_preview::detect_viewer` (avoids conflict with
    existing `detect_encoding`).
  - 6 unit tests covering magic bytes, ZIP formats, documents/media, code/text/hex,
    misleading names and stable ids. Not yet compiled/tested (code-first pass).
- Release profile P0 added to root `Cargo.toml`; Android APK workflow env overrides removed
  so the profile applies. Not yet measured in CI/device.
- `docs/initial-code/README.md` tracks all parallel branches; each subagent writes its own
  `docs/initial-code/<area>.md` and pushes its branch to origin.
