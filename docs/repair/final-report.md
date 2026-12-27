# RustyFiles Android — Repair Final Report (living draft)

**Last updated:** 28 Dec 2026 (branch `repair/android-audit` @ `ec5494e`, draft PR #2 to `main`).

## Scope and environment

- Repository: `/data/data/com.termux/files/home/rustyfiles-android` (GitHub `callofduty100p-web/rustyfiles-android`), base `main` `4008522`, repair branch `repair/android-audit`.
- Architecture: Rust workspace (`rfa-ui` Slint desktop/Android shell + `rfa-app` real-storage facade/worker + `rfa-android` WP-8 JNI bridge/Java shim + engine crates `rfa-api/core/fs/ops/archive/index/preview/thumb/net/nearby/...`). Android packaging: `android/app` Gradle app launching `android.app.NativeActivity` loading the single `librfa_ui.so`; `android_main` in `crates/rfa-ui/src/lib.rs`.
- UI: Slint files in `crates/rfa-ui/ui/*.slint`. State/model/seed/store/vm in `crates/rfa-ui/src/*.rs`; demo mode is the deterministic in-memory store, real mode is worker-backed read-only storage.
- Device: Redmi Note 8 Pro, Android 11 (API 30), 1080×2340 @ 440 dpi. Physical device is currently offline; earlier MIUI install/input restrictions remain a blocker for device verification.
- Build pipeline: cloud only — GitHub Actions (`android-apk.yml` cargo-ndk r30 + Gradle; `android-ui-smoke.yml` manual emulator smoke; `host-tests.yml` on PR/push; `android-build.yml`). Owner asked to stop local builds/tests on 28 Dec because the phone heats up; coding subagents also verify via cloud CI.

## Current implementation status (since the 27 Dec baseline)

- **Read-only real storage is wired** (`12ba480`): `rfa-app` provides `RealFs` (bounded directory listings, bounded text preview, `statvfs` volume stats) and `RealService`, a dedicated `rfa-real-io` worker thread driven by worker messages. `rfa-ui` runs real mode on Android (`/storage/emulated/0`) and on host when `RFA_UI_REAL_ROOT` is set; `app.rs` drains responses on a Slint timer; `real_mode.rs` maps real IDs/paths and prunes inactive folder data; a storage-permission gate modal is shown when all-files access is missing. Mutating actions are blocked with a read-only snackbar in real mode (no real mutations yet).
- **Real-file search engine** (`0342e75`, merged `00f9a39`): `RealFs::search(root_path, query, cancel) -> Result<RealSearch, AppError>` (DFS, bounded: 50,000 visited / 1,000 results / depth 32; symlinks and specials skipped; Unicode lowercase substring; sorted dirs-first/name/path; cancellable) plus `Request::Search` / `Response::Searched` / `request_search` / `cancel_search` in `RealService`. 14 `rfa-app` tests pass. Wiring into the `rfa-ui` Search screen is delegated to a cloud subagent on `feat/rfa-ui-real-search` (pending).
- **Engine/security fixes** (`fd02f5e`, `c252cf4`, `efa75b8`, `aa65216`, `71a5acf` / merge `53d0357`): BUG-2..6, BUG-4 trash restore race (`renameat2`), BUG-5 cancel/error, SEC-1 Java cursor-map synchronization, RFA-010 adaptive launcher icon, `statvfs` volume stats, `init_from_android`, `link_jni_exports`; flaky archive mtime test made order-independent. **DL-2 fixed** (`71a5acf`, merged `53d0357`): copy-with-Replace stages the overwritten destination to a retained backup, journals it (`JournalEntry::replaced_backup`, journal v2 with v1 read compatibility), and undo restores the original (journal undoes verify backup presence before deleting the new destination); regression tests `crates/rfa-ops/tests/dl2_copy_undo.rs` (copy replace undo/redo, dirs, KeepBoth, Skip, v1 journal read). Subagent ran `cargo test -p rfa-ops` (83 passed, 6 ignored) + clippy/fmt locally before the cloud-only switch. `DL-1` was fixed earlier on `main` (`4590a4c`).
- **Prompt/guidance docs** minimized and aligned (`051fd43`, `25d8807`): `MASTER_PROMPT.md` (build guide P0–P14 + owner-gated §9 refactor program), `AGENT_GUIDANCE.md`, `CONTRACTS.md`, `AGENTS.md`, `docs/gates/G1.md`, `docs/repair/autonomous-qa/` preserved as historical.
- **Repair loop integration** (`7b78555` + compile/clippy fixes `bf52288`, `cb78482`, `b39eb50`): `repair/autonomous-qa` merged into `repair/android-audit`; kept worker-backed read-only real storage, dropped its blocking `storage.rs`/`android.rs` and `jni` dep from `rfa-ui`; adopted `Theme.*` conversions, phone/desktop layout fixes, pluralization, pane-aware select-all, sel-rename/bulk flag, UTF-8 name validation; 10 historical session docs preserved under `docs/repair/autonomous-qa/`.
- **Branding/logo** (`ca06f53`): new warm-ivory folder + bold geometric **R** + peach back flap on rust-orange tile (`branding/logo.svg`, `logo-mark.svg`, `logo-monochrome.svg`, PNG previews, stdlib-only `render_preview.py`, `branding/README.md`); Android adaptive + monochrome launcher icon XML (`ic_launcher_fg.xml`, `ic_launcher_mono.xml`, colors `#E8622C`); sidebar `R` badge. Previews visually inspected.
- **Unicode bulk-rename fix** (`ec5ca8e`): case-insensitive literal replace no longer mis-slices/misaligns after characters whose lowercase expands (e.g. `İ`).
- **Java shim:** `android/app/src/main/java/dev/rustyfiles/android/Bridge.java` is 263 lines (within the ~300-line G1 cap); cursor sessions are synchronized (SEC-1).
- **BUG-10 panic hardening fixed** (`2a392d5`, merged `96786b8`): `rfa-thumb` recovers poisoned locks (`lock_unpoisoned`) instead of `unwrap`, `SystemTime::duration_since` unwraps replaced with saturating `unix_millis`/`now_unix_ms`, `WorkerPoolConfig::default()` degrades to a disabled memory-only `DiskCache` instead of panicking when the cache dir cannot be opened (`DiskCache::disabled`/`is_disabled` additive APIs), bitmap scaling/placeholder dimension panics removed; `rfa-core` arena overflow is fallible (`try_push_raw`/`try_push_str`, sentinel `ENTRY_NONE`, existing `push_*` return `ENTRY_NONE` when full), `ArenaSink` reports overflow and the listing pipeline emits terminal `Event::ListingError` instead of panicking, and `ListingPipeline` recovers poisoned `current` mutexes. Regression tests added (poisoned-lock recovery, clocks, cache fallback, arena/sink/pipeline overflow); subagent ran `cargo test -p rfa-thumb -p rfa-core` (62 + 15 + integration tests passed) and clippy/fmt clean before the cloud-only switch.
- **In progress via cloud subagents (DeepSeek coding):**
  - `feat/rfa-ui-real-search` — wire worker-backed search into the `rfa-ui` Search screen (verify via cloud CI/PR).

## Defects and status (original audit IDs)

| ID | Severity | Summary | Status |
| --- | --- | --- | --- |
| RFA-001 | Critical | No Android storage/permission flow; demo data only | **Substantially fixed for read-only browsing** `12ba480` (worker-backed real listings, stats, preview, permission gate; single-library packaging; JNI symbols verified by CI); emulator smoke/device verification pending; SAF picker/onboarding still open |
| RFA-002 | High | Operations mutate demo data only | **Real mode blocks mutations read-only** (`12ba480`); wiring real copy/move/rename/delete/trash/compress through engine with undo remains open; demo mode still in-memory by design |
| RFA-003 | High | Browser phone/desktop layouts overlap | Fixed `827d6b9`; emulator verified; real-mode layouts updated in `7b78555`; latest APK visual smoke pending |
| RFA-004 | High | Phone rows could not open folders/archives | Fixed `827d6b9`; emulator verified; physical pending |
| RFA-005 | High | Phone selection action bar clipped | Fixed `4008522` + SelectionAction layout fix (`7b78555` branch); emulator smoke on latest APK pending |
| RFA-006 | Medium | Literal Slint `{...}` placeholders | Fixed `2c5e466`; regression guard in `ui_guard_tests`; emulator verified |
| RFA-007 | High | Preview unreadable/duplicated/status-bar overlap | Fixed `2c5e466` + `4008522`; real preview context added `12ba480`; emulator verified earlier; latest smoke pending |
| RFA-008 | Medium | Missing `layers`/`history` icons | Fixed on branch; regression test added; build/smoke pending |
| RFA-009 | Medium | Theme setting has no effect | `Theme.*` conversions adopted from `7b78555`; real theme toggle verification still open |
| RFA-010 | Low | Launcher icon missing | **Fixed** `fd02f5e` + new adaptive/monochrome logo icons `ca06f53`; launch verification on latest APK pending |
| RFA-011 | Medium (suspected) | Remote screen likely overflows on phone | Layout fixes adopted in `7b78555`; emulator smoke pending |
| RFA-012 | Blocker | Physical-device install/input blocked by MIUI restrictions | Environment blocker; phone offline; emulator smoke used for runtime evidence |

Refactor-audit bugs (SEC-1, DL-1, DL-2, BUG-1..10) are tracked in `docs/refactoring/AUDIT.md` and `RISKS.md`; fixed items are listed above, remaining open are BUG-1 (SAF contract), BUG-7 and device-dependent work, plus known follow-ups from DL-2 (move-with-replace undo, hardcoded `BackendId(1)` in undo/redo).

## Verification status

### Cloud CI (GitHub Actions)

- **Latest merged state:** `repair/android-audit` @ `ec5494e` (draft PR #2: `https://github.com/callofduty100p-web/rustyfiles-android/pull/2`); includes DL-2 merge `53d0357`, BUG-10 merge `96786b8`, the `rfa-ui` `Response::Searched` compile fix, the APK stale-library cleanup, and the `deny.toml` zbus advisory ignore (`ec5494e`).
- **Green cloud checks:**
  - `Host Tests` on `ec5494e` (`52150486459`): clippy, workspace tests, net tests, release bench, `cargo deny check` (with documented `zbus` RUSTSEC-2026-0724 ignore — host Linux accessibility only, not in APK), and fmt all passed.
  - `Android APK` on `fe740a1` (`52149449460`): success; single-library packaging verified (only `librfa_ui.so` per ABI: arm64-v8a 22,829,520 B, x86_64 24,229,040 B), 45 exported symbols, all 10 required JNI symbols OK (`android_main`, `JNI_OnLoad`, 8 `Java_dev_rustyfiles_android_Bridge_*`).
  - `Android Build Check` on `ec5ca8e` (`52147906474`): success.
- **Emulator smoke:** dispatched `android-ui-smoke.yml` run `52151732702` (ref `repair/android-audit`) with the green APK run `52149449460`; results/screenshots pending.
- **Earlier failures (fixed):** `Host Tests` on `00f9a39` (`52148457324`) failed to compile `rfa-ui` because its `Response` match did not cover `Response::Searched` (fixed by placeholder arm in `13b7924`); `Host Tests` on `fe740a1` (`52149449065`) failed only `cargo deny check` on RUSTSEC-2026-0724 (fixed by `deny.toml` ignore in `ec5494e`); `Android APK` on `ec5ca8e` (`52147901128`) failed in "Check native libraries" because a cached `librfa_android.so` was copied alongside `librfa_ui.so` (fixed by deleting non-`librfa_ui.so` libraries from `jniLibs` before the check in `13b7924`); `Host Tests` on `ca06f53` (`52147051009`) failed on the Unicode bulk-rename test (fixed in `ec5ca8e`).
- `rfa-app` search: subagent ran `cargo fmt --check`, `cargo clippy -p rfa-app --all-targets -- -D warnings`, `cargo test -p rfa-app` (14 passed) on Termux before the cloud-only switch; merged and cloud-verified in the next run.

### Emulator smoke

- `android-ui-smoke.yml` is manual `workflow_dispatch` taking the APK workflow `run_id`. Last inspected smoke was `51940905934` on `4008522` (old baseline: browser clean, preview readable, selection bar partially clipped — since fixed on branch). Smoke run `52151732702` for APK build `52149449460` (`fe740a1`) is running; screenshots pending inspection.

### Physical device

- Physical device offline; earlier baseline (installed `a69d1fb`, no launch crash, `MANAGE_EXTERNAL_STORAGE: allow`, real storage 110G/41G used/68G free vs old demo 128G) remains historical evidence.
- MIUI restrictions (`INSTALL_FAILED_USER_RESTRICTED`, `INJECT_EVENTS`) remain the blocker for installing a freshly built APK and interaction testing.
- No real file mutations were executed; no app data cleared; app never uninstalled.

## Tests

- Cloud: `Host Tests` (fmt, clippy `-D warnings`, workspace tests, net feature tests, ignored release bench, `cargo deny`), `Android Build Check` (cross-compile + JNI symbol verification), `Android APK` (single `librfa_ui.so` build), manual emulator smoke.
- Added regression tests across `rfa-core`, `rfa-fs`, `rfa-ops`, `rfa-archive`, `rfa-app`, `rfa-android`/Java SEC-1, `rfa-ui` (guard tests, real-mode helpers, Unicode bulk rename, search wiring when merged).

## Remaining issues / known limitations

- Real-mode mutations (copy/move/rename/new folder/delete/trash/compress/extract), SAF folder picker (`RfaActivity` results), conflict handling, persisted journal/undo still unwired; real mode is read-only.
- `RealService` uses unbounded `std::sync::mpsc` and a dedicated worker thread (not yet bounded channels/shared pool); real search UI wiring and smoke pending.
- BUG-1 SAF URI/ID contract mismatch, BUG-8, RFA-009 theme verification, RFA-011/remote smoke, virtualization/incremental VM updates. DL-2 and BUG-10 fixes merged (`53d0357`, `96786b8`); known DL-2 follow-ups: hardcoded `BackendId(1)` in undo/redo, move-with-replace undo, crash window mid-swap, multi-source copy destination/backup.
- Physical-device install/input needs MIUI Developer Options toggles (see `issue-tracker.md` RFA-012); phone offline and build/test offloaded to cloud due to heating.
- No persistence across app restarts for demo/UI state; real-mode UI state is re-derived from disk.
- Final merge to `main` requires cloud CI green and merge of pending subagent branches.

## Build/install reference

- Cloud APK: push branch / dispatch `Android APK` workflow (`workflow_dispatch`, optionally `--ref repair/android-audit`), download artifact `rustyfiles-android-debug-apk`.
- Emulator smoke: dispatch `android-ui-smoke.yml` with `run_id` of the successful APK workflow run; inspect screenshots/artifacts in the run.
- Install on phone once available/allowed: `adb install -r android/app/build/outputs/apk/debug/app-debug.apk` (same debug signing key; do not uninstall/clear data); launch `adb shell am start -W -n dev.rustyfiles.android/android.app.NativeActivity`.
