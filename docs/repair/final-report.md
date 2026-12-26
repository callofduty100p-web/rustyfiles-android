# RustyFiles Android — Repair Final Report (living draft)

## Scope and environment

- Repository: `/data/data/com.termux/files/home/rustyfiles-android` (GitHub `callofduty100p-web/rustyfiles-android`), local repair branch `repair/android-audit` from `main` `4008522`.
- Architecture confirmed: Rust workspace (`rfa-ui` Slint desktop/Android shell + `rfa-android` WP-8 JNI bridge/Java shim + engine crates `rfa-api/core/fs/ops/archive/index/preview/thumb/net/nearby/...`). Android packaging: `android/app` Gradle app launching `android.app.NativeActivity` loading `librfa_ui.so`; `android_main` in `crates/rfa-ui/src/lib.rs`.
- UI: Slint files in `crates/rfa-ui/ui/*.slint` (app shell, sidebar, topbar, home, browser, preview, collections, settings, ferry, operations, remote, inspector, modals, widgets, icons, theme, types). State/model/seed/store/vm in `crates/rfa-ui/src/*.rs` (in-memory demo store).
- Device: Redmi Note 8 Pro, Android 11 (API 30), 1080×2340 @ 440 dpi; wireless ADB connected.
- Build pipeline: GitHub Actions only (`android-apk.yml` cargo-ndk r30 + Gradle; `android-ui-smoke.yml` emulator smoke; `host-tests.yml`; `android-build.yml`). Termux has no Rust/Gradle/Java/APK toolchain; no local NDK builds attempted.

## Screens and features inspected

- **Physical device (installed APK a69d1fb):** app launch + Home screen (screenshot), package/permissions/activity, logcat, real-vs-demo storage evidence.
- **Emulator (GitHub Actions Android 11 x86_64, prior smoke runs):** Home, Browser (Download root, folder navigation, back, selection mode), Preview overlay, Recent, Transfers/Ferry, Settings; latest 4008522 smoke run triggered for final UI fix screenshots.
- **Source inspection:** all Slint screens/components, `rfa-ui` store/vm/seed/logic/ops, Android manifest/Java shim, workflows.
- **Blocked on physical device:** input interactions (taps/swipes/back) and installing updated APK, due to MIUI `INJECT_EVENTS` / `INSTALL_FAILED_USER_RESTRICTED` restrictions.

## Confirmed defects and root causes

| ID | Severity | Summary | Root cause | Status |
| --- | --- | --- | --- | --- |
| RFA-001 | Critical | No Android storage permission flow; app never reads real storage; fake 128 GB/180 MB and demo files | `rfa-ui` seeded in-memory demo; Slint NativeActivity not wired to `rfa-android`/storage; manifest permissions never requested/used | Confirmed on device; unfixed (major architecture work pending approval) |
| RFA-002 | High | All file operations are in-memory demo only | `store.rs`/`ops.rs` mutate `Vec<FsNode>` only | Confirmed by source/runtime; unfixed |
| RFA-003 | High | Browser phone and desktop layouts overlap | Missing `if !is-phone` desktop guard | Fixed source `827d6b9`; built; emulator verified (`51940905934`); physical pending |
| RFA-004 | High | Phone rows could not open folders/archives | Double-click guarded to files only; row tap selected | Fixed source `827d6b9`; built; emulator verified (`51940905934`); physical pending |
| RFA-005 | High | Phone selection action bar pushed offscreen; then action buttons clipped | Listing body `height: 100%`; each `SelectionAction` had `width: 100%` in a HorizontalLayout | Part 1 fixed `4008522` (smoke verified bar visible); part 2 fixed locally on repair branch; build/verify pending |
| RFA-006 | Medium | Literal `{...}` placeholders rendered | Slint has no auto string interpolation | Fixed source `2c5e466`; emulator verified; regression test added locally |
| RFA-007 | High | Preview text/bars unreadable, duplicate hex, status-bar overlap, broken close icon | Hardcoded light-theme-incompatible colors, missing safe-area inset, duplicate sections, malformed SVG path merge | Fixed source `2c5e466` + `4008522`; emulator verified (`51940905934`); physical pending |
| RFA-008 | Medium | Missing `layers`/`history` icons (Operations tool icon blank) | Icons absent from `icons.slint`/generator list | Confirmed on physical Home; fixed locally on repair branch; build pending approval |
| RFA-009 | Medium | Theme setting has no effect | `Theme` functions unused (0 references); all UI colors hardcoded light | Confirmed by source; unfixed (broader theming change) |
| RFA-010 | Low | No launcher icon declared | Manifest lacks `android:icon`/`roundIcon` | Confirmed by source; unfixed |
| RFA-011 | Medium (suspected) | Remote screen likely overflows on phone | Same 100%-width-in-padded-layout / row pattern as old broken Settings/Ferry | Suspected; not runtime verified |

## Fixes implemented

- **Pre-audit commits already on `main`:**
  - `827d6b9` — fixed Browser phone/desktop overlap; phone row tap opens folders/archives / previews files; checkbox selects; header stretch; removed phone orange frame.
  - `2c5e466` — fixed literal placeholders, preview contrast/safe-area, removed duplicate hex pane, fixed selection/status strings.
  - `4008522` — fixed preview card header backgrounds/tabs, `x` close icon path, phone selection bar visibility (`vertical-stretch: 1`).
- **Local `repair/android-audit` changes (uncommitted, pending approval):**
  - Added `layers`, `history` icons to `crates/rfa-ui/ui/icons.slint` and `scripts/gen-icons.mjs`; fixed generator leading-`m`→`M` merge bug that produced malformed icons (`x`, `arrow-left-right`).
  - Added `ui_guard_tests` in `crates/rfa-ui/src/lib.rs` (guard against literal Slint placeholders; assert Operations icons exist).
  - Added `docs/repair/` documents and evidence screenshots.

## Verification status

### Verified on physical device (installed a69d1fb)
- App launches to Home (`adb shell am start -W` success; screenshot `docs/repair/evidence/physical_home_installed_a69d1fb.png`).
- No startup crash in logcat/crash buffer.
- Installed APK hash matches release `v0.1.0-wp9-ui-debug` (a69d1fb) — confirms installed app is not latest source (`4008522`).
- Permission/storage evidence: `MANAGE_EXTERNAL_STORAGE: allow`; real storage 110G/41G used/68G free vs app demo 128G/180MB; confirms missing real backend.
- Missing Operations icon visible on physical Home screenshot (RFA-008).

### Verified on emulator (GitHub Actions Android 11 x86_64)
- `827d6b9`, `2c5e466`, and `4008522` smoke runs succeeded; screenshots viewed: Home, Browser Download root, folder navigation (`invoices`), back, selection, Preview, Recent, Transfers, Settings.
- `4008522` smoke run `51940905934`: browser phone layout clean, preview readable/inset with fixed close icon and single text pane; selection action bar visible but only “Copy” rendered → residual clipping fixed locally in `browser.slint::SelectionAction`.

### Awaiting runtime verification
- Local repair branch icon fix + regression tests + `SelectionAction` layout fix: not yet built; requires approval to push/trigger Android APK workflow.
- All physical-device interaction on updated builds blocked by MIUI settings (see below).
- Physical device verification of any post-a69d1fb build blocked by MIUI `Install via USB` + `USB debugging (Security settings)`.

## Tests executed

- Physical: `adb devices -l`, `wm size/density`, `dumpsys package`, `am force-stop/start -W`, `screencap`, `logcat`, `appops get`, `df`, installed APK hash compare, `uiautomator dump`, attempted `input`/`monkey`/`adb install -r` (documented failures).
- Emulator CI: `android-ui-smoke.yml` on `51939995625` (4008522 artifact), prior runs on `51939265710` (2c5e466), `51937916119` (827d6b9), `51933692324` etc.
- Host CI (on 4008522): Host Tests run 51939995556 success; Android Build Check 51939995646 success; Android APK 51939995625 success. Local new regression tests not yet executed (no local Rust toolchain; pending CI build after approval).
- No real file operations were executed; no app data cleared; app not uninstalled.

## Changed files (branch `repair/android-audit`)

- `crates/rfa-ui/ui/icons.slint`
- `crates/rfa-ui/ui/browser.slint`
- `scripts/gen-icons.mjs`
- `crates/rfa-ui/src/lib.rs`
- `docs/repair/issue-tracker.md`, `progress.md`, `test-plan.md`, `final-report.md`
- `docs/repair/evidence/*.png`
- (main commits already built `4008522`: `crates/rfa-ui/ui/{browser,preview,app,icons,sidebar,home,ferry,settings,collections}.slint`, `.github/workflows/android-ui-smoke.yml`)

## Build and installation instructions

- Local Termux cannot build APK (no Rust/Gradle/Java/NDK; no root/desktop emulator).
- Remote build: push branch/merge then GitHub Actions `Android APK` workflow (`cargo ndk --platform 29 -t arm64-v8a -t x86_64 ... build --release --lib -p rfa-ui`, NDK r30, Android jar 35, Gradle `assembleDebug`); download artifact `rustyfiles-android-debug-apk`.
- Install on phone once MIUI allows: `adb install -r android/app/build/outputs/apk/debug/app-debug.apk` (same debug signing key; do not uninstall/clear data). Launch: `adb shell am start -W -n dev.rustyfiles.android/android.app.NativeActivity`.

## Remaining issues / known limitations

- Real Android storage/permission integration and real file operations are not implemented (RFA-001/002); requires approved architecture work (permission flow, real storage adapter, real safe operations, conflict handling, tests). Do not use current build to manage real files.
- Theme toggle is non-functional (RFA-009).
- Remote screen layout suspected issue (RFA-011); modals/keyboard and grid view not yet exercised on device/latest build.
- MIUI device restrictions currently block ADB input and install; user must enable the two Developer Options toggles.
- No persistence across app restarts (demo re-seeds by design; real persistence not implemented).
- UI is intentionally light-colored demo shell despite prototype dark design tokens; preserve existing visual identity unless a themed pass is approved.
