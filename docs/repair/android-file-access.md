# Android file-access defect (user report: "app can't access files even after given permission")

Status: **ROOT CAUSE CONFIRMED; first fix increment implemented and host-tested (uncommitted, branch `repair/autonomous-qa`). Android-target compile/APK verification in progress; on-device verification still BLOCKED (no device/emulator).** See "Implementation" below.

## Symptom
User granted storage permission (presumably "All files access" / `MANAGE_EXTERNAL_STORAGE` or the
legacy storage prompt) and the app still does not show or open real files from the device.

## Root cause (verified by code inspection in the repo)

The shipped APK launches the **WP-9 Slint demo shell**, which is a deterministic in-memory UI:

1. **Launcher is `android.app.NativeActivity` loading `librfa_ui.so`**
   - `android/app/src/main/AndroidManifest.xml`: launcher activity is `android.app.NativeActivity` with
     `android.app.lib_name = rfa_ui`.
   - `crates/rfa-ui/src/lib.rs`: `android_main(app)` calls `slint::android::init(app)` and
     `app::run_app()`.
   - `crates/rfa-ui/src/app.rs`: `bind_app` creates `AppState::seeded()` (in-memory seed data) and
     dispatches UI actions against that in-memory vector only.

2. **The Slint UI has no filesystem backend at all**
   - `crates/rfa-ui/Cargo.toml` depends only on `slint` and `regex`; it does **not** depend on
     `rfa-fs`, `rfa-core`, `rfa-ops`, `rfa-android`, or any engine crate.
   - `crates/rfa-ui/src/*.rs` contains no `std::fs`, `read_dir`, `PathBuf`, or `/storage` access.
   - `docs/wp/WP-9.md` states explicitly: *"The demo UI is deterministic and in-memory: all data comes
     from `seed::initial_nodes()` / `AppState::seeded()`. It is deliberately NOT wired to live Android
     engines - live engine integration remains a Wave 2 gap."* Remaining gaps list: *"Android
     integration (`backend-android-activity-06`), SAF / all-files access, onboarding and permission
     screens."*
   - `crates/rfa-ui/src/seed.rs` builds fake "Internal storage" content (Documents, Download, Pictures,
     etc.). That is what the user sees regardless of Android permissions.

3. **The WP-8 permission/SAF/JNI layer exists but is unreachable from the running app**
   - `android/app/src/main/java/dev/rustyfiles/android/Bridge.java` implements:
     `allFilesAccess()` (line 129), `openAllFilesSettings()` (line 130-134, launches
     `android.settings.MANAGE_APP_ALL_FILES_ACCESS_PERMISSION`), `pickTree()` (line 135, SAF
     `ACTION_OPEN_DOCUMENT_TREE`), SAF list/stat/create/rename/remove, volumes, jobs, clipboard,
     share/open via FileProvider.
   - `crates/rfa-android/src/shell.rs` implements `AccessState` / `request_all_files_access()` /
     `request_tree_access()` over `ShellBackend`, and `jni_backend.rs` calls the Java `Bridge` static
     methods.
   - **But:** `Bridge.attach(this)` is only called from `MainActivity.java`, which is declared
     `android:exported="false"` and is not the launcher. The launcher is `NativeActivity`; its Rust
     `android_main` never attaches `Bridge`, never calls `nativeInit`, and never requests permission.
   - `crates/rfa-android/src/jni_backend.rs` / `Bridge.java` load native library `rfa_android`
     (`System.loadLibrary("rfa_android")`); the Gradle workflow and `android/app/src/main/jniLibs/`
     only build/package **`librfa_ui.so`** (`lib/{arm64-v8a,x86_64}/librfa_ui.so`). So the Java bridge
     class cannot even initialize in the packaged APK.
   - No code in `crates/rfa-ui` calls `Shell::request_all_files_access()`, `request_tree_access()`, or
     `Shell::access_state()`; grep across `crates/` shows callers only in `rfa-android`'s own tests.

4. **Why granting the permission changes nothing**
   - `MANAGE_EXTERNAL_STORAGE` is a special app-op on Android 11+; it must be granted on the system
     "All files access" screen and checked at runtime with
     `Environment.isExternalStorageManager()`. The app never launches that screen or reads the state,
     so there is no onboarding/permission-request flow in the UI.
   - Even if the user manually enables it in system Settings, the running UI code has no code path
     that reads real directories or maps them into `AppState.nodes`; it continues to render the
     in-memory demo tree.

## Reproduction evidence
- `aapt2 dump badging` on baseline `app-debug.apk`: launchable activity `android.app.NativeActivity`,
  package `dev.rustyfiles.android`.
- `unzip -l app-debug.apk`: `lib/arm64-v8a/librfa_ui.so`, `lib/x86_64/librfa_ui.so` only — no
  `librfa_android.so`.
- UI screenshots (CI `smoke-4008522/*.png` and host baseline `phone-01-home.png`) show the seeded
  demo content ("Internal storage 180 MB used of 128 GB", sample documents/videos), not device data.
- `crates/rfa-ui` dependency graph has no engine crate (see `Cargo.lock` / `crates/rfa-ui/Cargo.toml`).

## What a real fix requires (Wave 2 integration — larger than a defect patch)
1. Build and package `librfa_android.so` (or implement JNI exports inside `rfa_ui`), attach the
   `Bridge` from the actual `NativeActivity` (e.g. custom `RfaActivity extends NativeActivity` that
   calls `Bridge.attach(this)` and forwards `onActivityResult`/`onTrimMemory`, or JNI bootstrap in
   `android_main` via `AndroidApp`).
2. Add an onboarding/permission screen in Slint that calls `Shell::access_state()` and
   `request_all_files_access()` / `request_tree_access()`, re-checks on resume, and persists SAF
   grants.
3. Replace the in-memory `AppState.nodes` seed in `rfa-ui` with a real engine adapter (direct `/storage/emulated/0`
   paths via `rfa-fs::DirectFs`, SAF trees via `rfa-fs::SafFs`, volume discovery via `Volumes`),
   including background listing/thumbnails and mapping real nodes into `FsNode`/VM.
4. Wire operations (`rfa-ops`: copy/move/delete/rename/trash/compress/extract) and preview/thumb
   engines to the dispatcher instead of mutating the in-memory vector.
5. On-device verification (needs a physical device/emulator or approved Device Streaming/CI run).

This is intentionally not claimed as fixed by the UI/theme repairs in this branch. Tracked as
**I-17** in `docs/repair/issue-tracker.md`.

## Implementation (first increment, uncommitted on `repair/autonomous-qa`)

Goal of this increment: with "All files access" granted, the app now asks the system for the
permission and browses/opens real files on `/storage/emulated/0`.

- **JNI bootstrap in the launched `NativeActivity`** — `crates/rfa-ui/src/android.rs` (Android target
  only, `jni = "=0.21.1"` Android-target dependency):
  - `android::init(&app)` captures the `JavaVM` and Activity pointers from `AndroidApp`, then calls
    `Bridge.attachUi(Activity)` (new static helper in
    `android/app/src/main/java/dev/rustyfiles/android/Bridge.java`) without needing WP-8
    `nativeInit`/`librfa_android.so`.
  - `Bridge`'s static initializer now wraps `System.loadLibrary("rfa_android")` in
    `try/catch (UnsatisfiedLinkError)` so the Slint shell can use the static helpers when only
    `librfa_ui.so` is packaged.
  - `android_main` (`crates/rfa-ui/src/lib.rs`) checks `Bridge.allFilesAccess()` before Slint takes
    the app handle, and opens the system "All files access" screen
    (`Bridge.openAllFilesSettings()`) on launch when not granted.
- **Real direct-filesystem backend** — `crates/rfa-ui/src/storage.rs`:
  - Node IDs: `root:internal` for the storage root, `real:<absolute path>` for entries below it.
  - `list_dir` / `load_children` list real directories into `FsNode`s (size, mtime, hidden `.name`),
    refresh on re-entry, enforce containment inside the configured root.
  - `read_text_preview` reads a bounded UTF-8 preview (128 KiB cap, rejects NUL/binary).
  - `create_folder` / `rename_path` with filename validation (`/`, `\`, NUL, `.`/`..`, 200 chars).
- **`AppState` integration** — `crates/rfa-ui/src/store.rs`:
  - `real_root: Option<PathBuf>` + `enable_real_storage(root)`: replaces the demo seed with
    `[root_node]` + real root children and resets panes/tabs to the real storage root.
  - `app.rs::bind_app`: activates real storage at startup when the permission is already granted;
    the first UI action after returning from the system settings screen re-checks the grant and
    activates real storage.
  - Hooks: `navigate_pane`, browser back/forward/up, `browser-refresh`, `browser-copy-path`
    (real absolute path), `handle_open` (loads text preview from disk), `confirm_prompt`
    (real mkdir/rename then reload), pane navigation refresh.
  - Trash: real nodes are refused with snackbar `Moving real files to Trash is not available in this build`.
- **Tests**: `storage::tests::*` (listing/reload, text preview, create/rename, path escape) and
  `store::tests::real_storage_enable_browses_opens_and_mutates_real_files` (folder navigation,
  new folder, rename, text preview). `cargo test -p rfa-ui`: 74 passed, 0 failed;
  `cargo clippy -p rfa-ui --all-targets -- -D warnings`: clean.

### Still not implemented in this increment (open I-17 work)

- Real copy/move/delete/trash/compress/extract and the Operations screen against real paths
  (trash currently refuses real items).
- Preview images/thumbnails/video frames from real files (text previews only).
- Secondary/shared volumes (SD card, USB) — only `/storage/emulated/0`.
- SAF tree picker fallback (`Bridge.pickTree` / `ACTION_OPEN_DOCUMENT_TREE` + `ActivityResult`
  forwarding) for devices/Android versions where `MANAGE_EXTERNAL_STORAGE` is unavailable.
- A visible "Grant all files access" button/onboarding state in Settings; currently auto-opened at
  startup and re-checked on the next UI action.
- Home storage capacity/legend is still the hardcoded 128 GB demo numbers.
- On-device runtime verification (no adb device/emulator; Device Streaming billing disabled).
