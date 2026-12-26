# Remaining issues and known limitations

Branch: `repair/autonomous-qa` (uncommitted work on top of `main @ 4008522`).
No commits or pushes were made without owner approval.

## 1. Android file access (I-17) — partial implementation

Implemented and host-tested (74/74 unit tests, clippy clean):

- JNI bootstrap from the launched `NativeActivity` (`android_main` → `android::init` →
  `Bridge.attachUi(Activity)`), permission check via `Environment.isExternalStorageManager()`
  (`Bridge.allFilesAccess()`), and auto-open of the system "All files access" screen on launch when
  the permission is missing.
- Real direct-filesystem backend (`crates/rfa-ui/src/storage.rs`) browsing `/storage/emulated/0`:
  directory listing/refresh, folder navigation (open/back/forward/up/crumb), copy absolute path,
  bounded UTF-8 text preview (128 KiB, binary rejected), new folder, rename, with containment checks
  inside the storage root and filename validation.
- Trash refuses real items with a snackbar instead of faking an in-memory trash move.

Not yet implemented (open I-17 work):

- Real **delete / trash / restore / empty trash**, **copy / move**, **conflict resolution**,
  **compress / extract**, and the Operations queue against real filesystem paths. Only the
  in-memory demo backend performs those operations.
- **Image / thumbnail / video-frame previews** for real files (text only today).
- **Secondary volumes** (SD card, USB/OTG, any `Volume` other than primary emulated storage).
- **SAF tree picker fallback** (`Bridge.pickTree` / `ACTION_OPEN_DOCUMENT_TREE` with
  `ActivityResult` forwarding) for devices/Android versions where `MANAGE_EXTERNAL_STORAGE` is not
  available or not granted. `MainActivity`/`RfaActivity` result plumbing was not added; the
  launcher remains `android.app.NativeActivity`.
- **Visible permission button/onboarding state** in Settings/onboarding. Today the app opens the
  system settings screen automatically at first launch and re-checks the grant on the next UI
  action; there is no in-app "Grant all files access" button or explicit denied-state UI.
- **Real storage capacity/legend** on Home (still the seeded 128 GB / 180 MB demo numbers).
- **Search / collections / recent / large files**: in real-storage mode these still run over the
  in-memory seed-derived VM lists (or are empty), not over a real index.
- **Undo/redo** does not cover real filesystem mutations.

## 2. Verification limits

- **On-device runtime verification is BLOCKED**: `adb devices -l` shows no device; local emulator
  is not feasible on this machine; Firebase Device Streaming (`rustfilemanager`) has billing
  disabled and needs explicit owner approval to reserve a device. Therefore the JNI permission
  handshake and real `/storage/emulated/0` browsing have not been exercised on Android hardware.
- **Live CI smoke run is BLOCKED**: requires pushing the branch and dispatching
  `android-ui-smoke.yml`, which needs owner approval.
- Verified instead on host: `cargo test -p rfa-ui` (74 passed), `cargo clippy -p rfa-ui
  --all-targets -- -D warnings` (clean), host Slint screenshot harness, Android-target
  `cargo ndk` rebuild, and Gradle `assembleDebug` + APK inspection (see `final-report.md` for the
  exact results of the latest run).
- The host screenshot harness renders the default in-memory seed (host builds do not enable real
  storage); real-storage paths are covered by unit tests over temporary directories.

## 3. Other open items

- CI smoke script (`android-ui-smoke.yml`) still uses hardcoded tap coordinates that do not reach
  the intended screens (I-7); not modified because workflow changes need owner approval/CI run.
- `audit_report.md` at the repo root was generated during auditing; keep or remove before commit.
- I-1..I-16 fixes are complete in code and host-checked, but final on-device visual confirmation of
  the repaired screens is blocked by the same device/CI limits.
- The WP-8 `rfa-android` crate (`Shell`, SAF/JNI backend) remains separate and is still only
  reachable from its own tests; `Bridge.java` is now usable by the Slint shell for the three static
  helpers above but the SAF/volume/job/clipboard helpers are not wired into `rfa-ui`.
