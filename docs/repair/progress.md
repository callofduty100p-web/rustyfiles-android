# RustyFiles Android — Repair Progress

## Current status

- **Stage:** Stage 8 repair loop paused for device settings + build approval; documentation updated through Stage 7/10 draft.
- **Branch:** `repair/android-audit` (created from `main` `4008522`; local only, not pushed).
- **Working tree:** local uncommitted changes:
  - `crates/rfa-ui/ui/icons.slint` — added missing `layers` and `history` icons.
  - `scripts/gen-icons.mjs` — added icons to list; fixed leading relative `m` path merge bug.
  - `crates/rfa-ui/src/lib.rs` — added `ui_guard_tests` regression tests.
  - `crates/rfa-ui/ui/browser.slint` — fixed `SelectionAction` horizontal layout/centering found in `4008522` smoke (only Copy was visible).
  - `docs/repair/` — repair docs/evidence (new).
- **Device:** wireless ADB connected (`192.168.0.153:43937`, Redmi Note 8 Pro, Android 11, 1080×2340, density 440).
- **Installed app:** `dev.rustyfiles.android` versionCode 2 / `0.1.0-wp9-ui`, SHA-256 `8fa356c0…9b95d3` = release `v0.1.0-wp9-ui-debug` from commit `a69d1fb` (old; does not include browser 827d6b9 / preview 2c5e466 / selection 4008522 fixes).
- **Latest source build:** commit `4008522` — Host Tests, Android Build Check, Android APK all succeeded on GitHub Actions (runs 51939995556 / 51939995646 / 51939995625); APK artifact downloaded (SHA-256 `464c2a71…46d00`).
- **Latest emulator smoke:** run `51940905934` for `4008522` completed successfully; screenshots inspected: browser clean, preview readable/inset/fixed close icon, selection bar visible but only “Copy” shown (new residual defect found). Artifacts at `/data/data/com.termux/files/usr/tmp/opencode/rfa-smoke-4008522`.

## Completed

- Stage 1 environment verification: repo clean at `4008522`, ADB connected, device/package/activity/version gathered, installed APK hash matched release.
- Stage 2 architecture mapping (see final-report): Rust workspace crates, Slint screens/components, `rfa-ui` state/store/vm/seed, Android manifest/Java shim, build workflows.
- Stage 3 runtime baseline physical device: launched installed app, captured Home screenshot, verified no crash logs; verified `MANAGE_EXTERNAL_STORAGE: allow` and real storage 110 GB / 41 GB used vs app fake 128 GB / 180 MB; captured evidence.
- Stage 4/5 defect discovery: confirmed UI layout/browser/preview/icon/theme defects via source + earlier emulator screenshots + physical baseline; documented in `docs/repair/issue-tracker.md`.
- Stage 7/8 fixes already on `main` before this audit branch:
  - `827d6b9` phone browser layout overlap + row open behavior.
  - `2c5e466` literal Slint placeholders, preview contrast/safe-area, hide duplicate hex.
  - `4008522` preview header background/tabs, close icon path, phone selection bar visibility.
- Local fixes on repair branch: missing layers/history icons + generator leading-`m` fix + regression tests.
- Docs created: `docs/repair/issue-tracker.md`, `test-plan.md`, `progress.md`, `final-report.md`, `docs/repair/evidence/*.png`.

## Blockers / required human actions

1. **MIUI blocks physical install/input**:
   - `adb install -r` → `INSTALL_FAILED_USER_RESTRICTED: Install canceled by user`.
   - `adb shell input tap/keyevent` and `monkey` → `SecurityException: Injecting to another application requires INJECT_EVENTS permission`.
   - Required on phone: Settings → Additional settings → Developer options → enable **USB debugging (Security settings)** and **Install via USB** (may need Mi Account login). Do not clear app data / uninstall.
2. **Owner approval required** before:
   - committing/pushing `repair/android-audit` changes to GitHub and triggering a new `Android APK` workflow build for the icon/test fixes;
   - any major architecture change for real Android storage/permission integration (RFA-001/002).

## Last commands executed

- `adb devices -l` → device online.
- `adb shell am start -W -n dev.rustyfiles.android/android.app.NativeActivity` → cold launch OK (~332–522 ms).
- `adb shell appops get dev.rustyfiles.android MANAGE_EXTERNAL_STORAGE` → allow.
- `adb shell df -h /storage/emulated/0` → 110G/41G used/68G avail.
- `adb exec-out cat <installed base.apk> | sha256sum` → `8fa356c0…9b95d3`.
- `adb install -r <4008522 apk>` → failed `INSTALL_FAILED_USER_RESTRICTED`.
- `adb shell input tap 945 1990` → failed `INJECT_EVENTS` SecurityException.
- `adb shell uiautomator dump` → root native view only.
- `gh workflow run android-ui-smoke.yml -f run_id=51939995625` → triggered (free public-repo emulator smoke) for 4008522 artifact.

## Next actions

1. Ask owner to enable MIUI Developer Options toggles above; then `adb install -r` a freshly built APK and verify on physical device (launch, Home, browser folder navigation, selection action bar, preview, icons, no crash).
2. Ask owner approval to commit/push `repair/android-audit` (docs + icons/tests + SelectionAction fix) and run Android APK + emulator smoke build; verify all five selection actions appear and work in emulator.
3. After approval, plan Stage 8 real-storage integration (RFA-001/002) with explicit architecture approval and data-safety review; do not fake real file ops.
