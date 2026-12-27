# RustyFiles for Android — Repair Session Architecture Audit

Branch: `repair/autonomous-qa` (created from `main` at `4008522`, working tree clean before session edits).

## Product

All-Rust Android file manager. UI is **Slint 1.19.1** (`rfa-ui`); Android entry is a
manifest-only `android.app.NativeActivity` loading `librfa_ui.so` and calling
`android_main` (Slint `backend-android-activity-06`). A small Java shim (`android/`)
provides foreground `JobService`, `RfaProvider` (FileProvider), and JNI bridge.

## Workspace crates (`Cargo.toml` members = `crates/*`, edition 2024, Rust 1.100.1)

| Crate | Role |
| --- | --- |
| `rfa-api` | Shared contracts/types (`Location`, `FsBackend`, `ListingSink`, `CancelToken`, bridge traits). |
| `rfa-mock` | Deterministic fake backend (1k/10k/100k/1M synthetic folders). |
| `rfa-core` | Entry arena, sorting, listing pipeline, tab state, snapshots. |
| `rfa-fs` | Direct-path + SAF backends, volumes, watchers (host fakes for JNI). |
| `rfa-ops` | Copy/move/trash/undo-redo journal, conflict policies. |
| `rfa-archive` | ZIP/7z/tar/RAR/ISO/UDF read/write. |
| `rfa-thumb` | Thumbnail decode + byte-bounded caches. |
| `rfa-index` | On-disk name index + search. |
| `rfa-preview` | Quick preview (text/hex/image/archive). |
| `rfa-nearby` | Ferry device-to-device transfer (mDNS/QUIC). |
| `rfa-net` | SFTP/FTP behind feature flag (wave 3). |
| `rfa-android` | JNI bridge/native glue; `tests/host_bridge.rs`. |
| `rfa-ui` | **Slint UI + view models + in-memory store for the Android APK.** |

## `rfa-ui` (current UI surface)

- `src/lib.rs` — `slint::include_modules!()`, modules, Android `android_main`.
- `src/main.rs` — desktop host binary `rustyfiles` (winit backend, for host preview).
- `src/app.rs` — `bind_app(window)`: `AppState::seeded()` (in-memory seed data),
  `AppActions.on_action(name, arg, arg2, flag)` → `AppState::dispatch` → `sync_vm`.
- `src/store.rs` (~55 KB) — `AppState` + `dispatch` covering navigation, browser, selection,
  bulk rename, conflict/picker/compress modals, preview, snackbar, undo/redo, ferry, remote,
  trash. In-memory only; **no live FS/JNI integration yet** (Wave 2 gap documented in WP-9).
- `src/vm.rs` (~50 KB) — `build_app_vm(state)` builds Slint `AppVm`.
- `src/model.rs`, `logic.rs`, `ops.rs`, `seed.rs` — data model, pure logic, operations, seed data.
- `ui/` Slint files: `app.slint` (shell/breakpoints/safe-area), `theme.slint`, `types.slint`,
  `widgets.slint`, `icons.slint`, `sidebar.slint`, `topbar.slint`, `home.slint`,
  `browser.slint`, `collections.slint`, `inspector.slint`, `operations.slint`, `ferry.slint`,
  `remote.slint`, `settings.slint`, `modals.slint`, `preview.slint`.
- `UI_CONTRACT.md` — authoritative Slint contract (globals `VmStore`, `Assets`, `AppActions`;
  routes/actions/structs/breakpoints).
- Tests: 59 `#[test]` in-crate (`logic` 23, `ops` 22, `seed` 10, `store` 3, `vm` 1).

## Routes (`AppRoute` in `model.rs`, read by `AppWindow`)

`home` (also `""`), `browser`, `favorites`, `large`/`big-files`/`bigfiles`, `search`, `trash`,
`archives`, `recent`, `operations`, `ferry`, `remote`, `settings`. Preview and all modals are
overlays driven by `VmStore.vm.preview.visible` / modal flags.

## Shell layout (`app.slint`)

- `root.width < 768px` → phone: no sidebar, `PhoneBottomBarView` 64px at bottom.
- Desktop: `SidebarView` 220px, optional 56px `TopBarView` (routes other than home/browser/
  ferry/settings), content, optional 288px `InspectorView` at width ≥ 1024px when visible.
- `PreviewView` overlay and `ModalsView` overlay sit on top.
- Background `#FFFFFF` hardcoded; safe-area insets subtract from content rect.

## Android layer (`android/`)

- `app/build.gradle.kts`: namespace/applicationId `dev.rustyfiles.android`, compileSdk 35,
  minSdk 29, targetSdk 35, versionCode 2, versionName `0.1.0-wp9-ui`, ABIs `arm64-v8a`,
  `x86_64`, Java 17, jniLibs `src/main/jniLibs`.
- `AndroidManifest.xml`: NativeActivity launcher (`lib_name = rfa_ui`), non-exported
  `MainActivity` diagnostics, `.JobService` (dataSync), `.RfaProvider` FileProvider.
  Permissions: `MANAGE_EXTERNAL_STORAGE`, storage (maxSdk 32/29), foreground service +
  data sync, POST_NOTIFICATIONS, INTERNET, Wi‑Fi state/multicast.
- Java: `Bridge.java`, `JobService.java`, `MainActivity.java`, `RfaProvider.java`.
- `build-native.ps1`: builds `rfa-android` (debug/release) into `jniLibs`.

## Build / APK generation (verified from `.github/workflows/android-apk.yml`)

1. `cargo ndk --platform 29 -t arm64-v8a -t x86_64 -o android/app/src/main/jniLibs build --release --lib -p rfa-ui`
   with `ANDROID_NDK_HOME`/`ANDROID_NDK_ROOT` set to NDK r30+, `ANDROID_JAR=<sdk>\platforms\android-35\android.jar`,
   release profile `opt-level=s`, `lto=thin`, `codegen-units=1`, `strip=symbols`, `panic=abort`.
2. `android\gradlew.bat assembleDebug` (Gradle 8.11.1 wrapper) → `android/app/build/outputs/apk/debug/app-debug.apk`.
3. Launch component: `dev.rustyfiles.android/android.app.NativeActivity`.

## CI

`.github/workflows/android-apk.yml` (debug APK for both ABIs on push to `main` / manual).
Other workflows may exist under `.github/workflows/` — not required for this session.

## Known gaps / non-product state (from WP-9 doc)

- UI is a deterministic **in-memory demo** seeded by `seed::initial_nodes()` / `AppState::seeded()`;
  it is not wired to live filesystem/Android engines (no SAF/all-files/onboarding permission flow,
  no persistence across restarts). That is an intentional Wave 2 gap, not a hidden fact.
- No instrumentation/UI Automator tests in repo.
- No emulator hardware virtualization on this laptop → on-device testing needs a physical device
  or approved Firebase Device Streaming reservation.
