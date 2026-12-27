# RustyFiles Android — Repair Test Plan

**Last updated:** 28 Dec 2026 (branch `repair/android-audit` @ `85ee983`; cloud-only verification per owner request due to phone heating).

> **Current scope note:** Sections 1 and 2 record the 26–27 Dec physical-device baseline (historical).
> Since then the branch adds worker-backed **read-only** real storage, real-file search engine (UI
> wiring in progress), logo/branding, and engine fixes (SEC-1, BUG-2..6, DL-2). Physical device is
> offline; verification runs through GitHub Actions (`Host Tests`, `Android Build Check`,
> `Android APK`, manual `android-ui-smoke.yml`). No local `cargo` builds/tests are run.

## 1. Environment (verified Stage 1)

| Item | Value |
| --- | --- |
| Host | Termux on Redmi Note 8 Pro (`begonia`), no root |
| Android | 11 (API 30), `arm64-v8a,armeabi-v7a,armeabi` |
| Display | 1080×2340 physical, density 440 |
| Serial | `192.168.0.153:43937` (wireless ADB, state `device`) |
| Package | `dev.rustyfiles.android` |
| Launch activity | `dev.rustyfiles.android/android.app.NativeActivity` |
| Installed APK | versionName `0.1.0-wp9-ui`, versionCode 2, SHA-256 `8fa356c0ad5507583f64e7c54bf8b84d1520a83e2519a81b3ee49c827c9b95d3` = release `v0.1.0-wp9-ui-debug` (commit `a69d1fb`). **Not** latest `main` (`4008522`, SHA-256 `464c2a71…46d00`). |
| Local toolchain | `git`, `gh`, `adb` available; `rustc`, `cargo`, `gradle`, `java`, `javac`, APK tools **not installed** in Termux (do not attempt local NDK builds). |
| Build pipeline | GitHub Actions workflows: `.github/workflows/android-apk.yml` (cargo-ndk r30 + Gradle debug APK artifact `rustyfiles-android-debug-apk`), `android-ui-smoke.yml` (manual emulator smoke, `run_id` input), `host-tests.yml`, `android-build.yml`. Public repo; Actions run on `ubuntu-latest`. |
| Device input/install | **Blocked by MIUI**: `adb install -r` → `INSTALL_FAILED_USER_RESTRICTED`; `adb shell input tap/keyevent`, `monkey` → `INJECT_EVENTS` SecurityException. `uiautomator dump` works but Slint exposes only the native root view. |

### Required device settings for on-device verification (human action)

On the phone: **Settings → Additional settings → Developer options**:
1. Enable **USB debugging (Security settings)** — allows simulated input via ADB (`input tap/swipe/keyevent`).
2. Enable **Install via USB** — allows `adb install -r` (may require Mi Account sign-in).

No app data will be cleared and the app will not be uninstalled; `adb install -r` updates in place using the same debug signing key.

## 2. Runtime baseline capture (Stage 3)

- Launch: `adb shell am force-stop dev.rustyfiles.android`; `adb shell am start -W -n dev.rustyfiles.android/android.app.NativeActivity` — cold start succeeded (522 ms first run, 332 ms after).
- Home screenshot: `docs/repair/evidence/physical_home_installed_a69d1fb.png`.
- Logs: `adb logcat -c` then `adb logcat -d -t 300` filtered for `rustyfiles`, `AndroidRuntime`, `FATAL` — no app crash on launch.
- Crash buffer (`adb logcat -b crash -d`) — empty.
- Permission state: `adb shell appops get dev.rustyfiles.android MANAGE_EXTERNAL_STORAGE` → `Uid mode: MANAGE_EXTERNAL_STORAGE: allow`.
- Real storage: `adb shell df -h /storage/emulated/0` → 110 GB size, 41 GB used, 68 GB available; root listing contains real folders/files (Download, DCIM, Pictures, Music, etc.).
- App UI shows 128 GB free / 180 MB used of 128 GB — proof of seeded demo data.

## 3. Test matrix / coverage checklist

Legend: **P** = physical device, **E** = Android 11 x86_64 emulator via GitHub Actions smoke, **S** = source inspection only.

| Area / screen | Checks | Status | Notes |
| --- | --- | --- | --- |
| Launch / cold start | No crash, Home renders, safe area | P verified (installed a69d1fb); E verified | Startup good; launch logs clean |
| Home | Storage card, search, categories, tools, recent, scroll | P partial (screenshot), E verified | Operations icon blank (RFA-008); stats fake (RFA-001) |
| Bottom navigation | Browse/Recent/Transfers/Settings switch | P blocked (input); E verified | MiUI input block |
| Browser root / categories | Open from Home, list, breadcrumbs, back, sort, view toggle | P blocked; E verified for Downloads | Previous overlap/folder-tap bugs fixed in 4008522 |
| Browser folder navigation | Tap folder, back, breadcrumbs | P blocked; E verified (invoices) | Before fix: impossible to open folders |
| Browser selection | Checkbox, select all, selection header, bottom action bar | P blocked; E verified bar visible; action clipping fixed locally | 4008522 smoke: only Copy visible; SelectionAction fixed on repair branch (pending build) |
| Browser grid view | Toggle grid, layout on phone | Not run | Suspected layout risk; test next |
| Preview overlay | Text preview, header, close, prev/next, safe area | P blocked; E verified (`51940905934`) | Images/media/binary/archive not exhaustively tested |
| Dialogs | Rename/New folder prompt, bulk rename, conflict, picker, compress, properties | Not run | Keyboard overlap risk on phone |
| Search | Query typing, filters, results, empty state | Not run | Requires real storage wiring for actual search |
| Recent / Favorites / Archives / Big files / Trash | Render, empty states, tap item, actions | E verified rendering for Recent; source verified others | Trash/Favorites/Archives empty in fresh demo seed |
| Transfers (Ferry) | Layout, visibility segmented, peers, accept/decline | E verified rendering | Demo peers only |
| Settings | Scroll, theme/density/sort/toggles, Manage connections → Remote | E verified rendering; P blocked | Theme toggle no visual effect (RFA-009) |
| Remote | Screen layout, toggle, add connection, list | Not run | Suspected overflow (RFA-011) |
| Storage permissions | Prompt/gate; MANAGE_EXTERNAL_STORAGE request; real listing | Gate + worker-backed read-only real listings implemented (`12ba480`); emulator/device verification pending | Real mode shows permission gate modal, real listings/stats/text preview; mutations blocked read-only |
| Search | Query typing, filters, results, empty state | Engine implemented (`0342e75`); UI wiring via cloud subagent (`feat/rfa-ui-real-search`) pending | Real search bounded/cancellable; status/truncation feedback to verify after merge |
| File operations | Copy/Move/Rename/Delete/Trash/Compress/Extract, conflict handling | Read-only in real mode (`12ba480`); engine DL-2 copy undo fixed (`71a5acf`) | Do not test mutations on real files; demo mode in-memory only |
| Lifecycle | Background/foreground, process death, rotation, low memory | Partial | No crash on launch; input blocked for rotation tests |
| Restart persistence | State/settings after force-stop | Source confirmed none | Demo re-seeds every launch |
| Accessibility / UI tree | Element exposure | P verified limitation | Slint exposes only native frame in uiautomator |

## 4. Emulator verification protocol (when pushing/building is approved)

1. Push local repair branch commits (approval required) and trigger `Android APK` workflow.
2. Trigger `Android UI Smoke (emulator)` with the new run id:
   `gh workflow run android-ui-smoke.yml -f run_id=<apk-run-id>`.
3. Inspect artifacts: home, browse, folder, back, selected, preview, recent, transfers, settings, home2 + `logcat.txt` (filtered for FATAL/AndroidRuntime).
4. Download APK artifact (`gh run download <id> -n rustyfiles-android-debug-apk -D <dir>`).

## 5. Physical-device verification protocol (after MIUI settings enabled)

1. `adb install -r <apk>` (same debug signing key; expected “Success”).
2. `adb shell am force-stop dev.rustyfiles.android && adb shell am start -W -n dev.rustyfiles.android/android.app.NativeActivity`.
3. Capture `adb exec-out screencap -p > <evidence>.png` after each interaction.
4. Interactions: `adb shell input tap x y`, `swipe`, `keyevent KEYCODE_BACK`; verify screenshots with image read tool and monitor `adb logcat -d -t 300` for errors.
5. Verify no crashes with `adb logcat -b crash -d` and `adb shell ps -A | grep dev.rustyfiles.android`.
6. Never clear app data, uninstall, or touch real personal files without approval.

## 6. Automated checks

- Host CI (`Host Tests`): `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo test -p rfa-net --features net`, release bench, `cargo deny check`, `cargo fmt --all -- --check`.
- `Android Build Check`: workspace `cargo check` for `aarch64-linux-android` (+ `x86_64-linux-android`).
- `Android APK`: cargo-ndk release build of `rfa-ui` for arm64-v8a + x86_64, single-library check (only `librfa_ui.so` in `jniLibs`), JNI export verification with `llvm-nm` (`android_main`, `JNI_OnLoad`, 8 `Java_dev_rustyfiles_android_Bridge_*` symbols), Gradle `assembleDebug`, APK verification, artifact upload.
- Regression tests added on the branch: `ui_guard_tests` (placeholder scan + icons), real-mode helper/Unicode bulk-rename tests, `rfa-app` search tests (bounded/cancellable/worker), `rfa-archive` order-independent mtime test, `rfa-ops` DL-2 copy-undo tests, `rfa-thumb`/`rfa-core` BUG-10 panic-hardening tests (via subagent), `rfa-ui` real-search wiring tests (via subagent).
- No local builds/tests on the phone (owner request, 28 Dec); coding subagents also verify through cloud CI.

## 7. Safety rules for this repair

- Non-destructive only; no real file operations until a real backend exists and is reviewed.
- Do not clear app data or uninstall the app.
- Do not commit/push/trigger builds without owner approval where required.
- Never claim device verification unless the updated APK was installed and interacted with on-device.
