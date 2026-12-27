# RustyFiles Android — Repair Progress

**Last updated:** 28 Dec 2026.

## Current status

- **Branch:** `repair/android-audit` @ `ec5494e`, pushed to origin; draft PR #2 against `main` (`https://github.com/callofduty100p-web/rustyfiles-android/pull/2`). `main` is still `4008522`.
- **Working tree:** clean; repair docs update being committed as docs-only.
- **Mode:** cloud-only builds/tests (GitHub Actions) and cloud coding subagents (DeepSeek) per owner request on 28 Dec to avoid phone heating. No local `cargo` builds/tests; `rfa-ui` cannot build locally anyway (no Android SDK/Java).
- **Device:** physical phone offline; MIUI restrictions remain for install/input. Emulator smoke runs via `android-ui-smoke.yml` are manual `workflow_dispatch` using an APK workflow `run_id`.

## Delivered on `repair/android-audit` (27–28 Dec)

- Prompt/guidance docs minimized and kept accurate: `docs/refactoring/MASTER_PROMPT.md` (build guide P0–P14 + §9 refactor program), `docs/AGENT_GUIDANCE.md`, `docs/CONTRACTS.md`, `AGENTS.md`, `docs/gates/G1.md`; Luna review findings applied (`25d8807`).
- Engine/security fixes: BUG-2..6, SEC-1 Java cursor-map races, statvfs, archive mtime test fix, clippy casts (`fd02f5e`, `c252cf4`, `efa75b8`, `aa65216`).
- Worker-backed **read-only** real storage (`12ba480`): `rfa-app` `RealFs` + `RealService` (`rfa-real-io` thread), `rfa-ui` real mode (`app.rs`, `real_mode.rs`, `vm.rs`, `logic.rs`) with permission gate, blocked mutations, bounded list/preview/stats, single `librfa_ui.so` packaging and JNI symbol verification in CI.
- Integration of `repair/autonomous-qa` (`7b78555` + `bf52288`, `cb78482`, `b39eb50`): kept worker-backed read-only real storage and `Bridge.java` (263 lines); adopted `Theme.*` conversions, phone/desktop layout fixes, pluralization, pane-aware select-all, sel-rename/bulk flag, UTF-8 validation; preserved 10 session docs under `docs/repair/autonomous-qa/`.
- Logo/branding (`ca06f53`): `branding/logo.svg`, `logo-mark.svg`, `logo-monochrome.svg`, PNG previews via stdlib-only `render_preview.py`, `branding/README.md`; adaptive + monochrome Android launcher icons, `#E8622C` brand color, sidebar `R` badge.
- Unicode case-insensitive literal-replace fix (`ec5ca8e`), found by Host Tests on `ca06f53` and verified with standalone rustc check.
- DL-2 copy-with-replace undo data-loss fix (`71a5acf`, merged `53d0357`): staged backup + journal v2 (`replaced_backup`) + restoring undo `UndoCopyReplace`, v1 journal read compatibility, regression tests in `crates/rfa-ops/tests/dl2_copy_undo.rs`; subagent ran `cargo test -p rfa-ops` (83 passed, 6 ignored), clippy/fmt clean before the cloud-only switch. Known gaps reported: hardcoded `BackendId(1)` in undo/redo, move-with-replace undo still doesn't restore, crash window mid-swap, multi-source copy records one destination/backup.
- BUG-10 panic hardening (`2a392d5`, merged `96786b8`): `rfa-thumb` poisoned-lock recovery, saturating time conversion, disabled fallback cache for `WorkerPoolConfig::default()`, bitmap/placeholder panic removal; `rfa-core` fallible arena pushes (`ENTRY_NONE`, `try_push_*`), `ArenaSink` overflow → terminal `Event::ListingError`, `ListingPipeline` poisoned-mutex recovery; regression tests added; subagent ran `cargo test -p rfa-thumb -p rfa-core` (all passed) and clippy/fmt clean.
- Bounded cancellable real-file search in `rfa-app` (`0342e75`, merged `00f9a39`): `RealFs::search`, `Request::Search`/`Response::Searched`, `request_search`/`cancel_search`, 14 tests passing.

## Cloud CI status

- `Android Build Check`: green on `ca06f53` (`52147055298`), `ec5ca8e` (`52147906474`) and `b39eb50` (`52145567406`).
- `Host Tests`: green on `ec5494e` (`52150486459`) — clippy, workspace tests, net tests, bench, `cargo deny check`, fmt all passed. (Earlier failures, now fixed: Unicode bulk-rename on `ca06f53` → `ec5ca8e`; `rfa-ui` missing `Response::Searched` arm on `00f9a39` → `13b7924`; zbus advisory RUSTSEC-2026-0724 on `fe740a1` → documented ignore in `deny.toml`, `ec5494e`.)
- `Android APK`: green on `fe740a1` (`52149449460`) — single-library packaging verified, only `librfa_ui.so` per ABI, 45 exported symbols, all 10 required JNI symbols OK. (Earlier `ec5ca8e` run failed on a cached `librfa_android.so`; fixed by deleting non-`librfa_ui.so` libraries from `jniLibs` in `13b7924`.)
- Emulator smoke: dispatched `android-ui-smoke.yml` run `52151732702` (ref `repair/android-audit`) with APK run `52149449460`; results/screenshots pending.

## Active cloud subagents (DeepSeek coding)

- `feat/rfa-ui-real-search` (worktree `rustyfiles-wt/ui-search`, session `ses_d47580bccffepPXOw4den7nEbC`): wire `RealFs::search`/worker search into the `rfa-ui` Search screen, add tests, verify via cloud PR + Android Build Check.
- Completed: `fix/dl-2-copy-undo` (`71a5acf`, merged `53d0357`); `fix/bug-10-panic-hardening` (`2a392d5`, merged `96786b8`).

## Completed earlier (26–27 Dec)

- Stage 1 environment/architecture/defect baseline against `main` `4008522`; UI fixes `827d6b9`, `2c5e466`, `4008522`; physical baseline audit and emulator smoke runs through `4008522`.
- `repair/android-audit` created from `4008522`; original audit docs/evidence under `docs/repair/`.

## Next actions

1. Collect cloud CI results for `00f9a39`/`ec5ca8e`; fix any failures via cloud CI.
2. Review/merge subagent branches `fix/dl-2-copy-undo`, `fix/bug-10-panic-hardening`, `feat/rfa-ui-real-search` when they report back, pushing each for cloud verification.
3. Re-run `Android APK` + `android-ui-smoke.yml` on the merged branch and inspect screenshots.
4. Update living docs with final hashes/run IDs and merge PR #2 (`repair/android-audit` → `main`) once cloud CI is green.
