# WP-1 — Spikes and decision memo (Gate G1)

*WP-1 note · 19 December 2026 · branch `wp/1-spikes`.*

Model: dispatched to `tokens/scaledown/toolcall`, unavailable in this environment; executed on
fallback `tokens/deepseek/deepseek-v4.1-flash-1214` per orchestrator instruction. No cheap-model
delegation. No REA or MCP tools used. Spike code is under `spikes/` (reference only); no app crate,
contract, root workspace file, `plan/` or guidance file was touched.

> **Device honesty statement.** No physical Android device was available. The host has
> hardware virtualization disabled (`Win32_Processor.VirtualizationFirmwareEnabled = False`,
> `Win32_ComputerSystem.HypervisorPresent = False`) and no emulator/system-image package is
> installed, so an emulator cannot run here either. Every runtime/device item below is recorded
> as **"no physical device available — not verified"**. Numbers labeled **host** were measured on
> the Windows development PC and are not Android results. No start time, PSS, frame time or
> on-device storage/SAF number was measured.

## 1. Recommendations for every G1 item

| # | Item | WP-1 recommendation | Basis / confidence |
| --- | --- | --- | --- |
| G1.1 | UI toolkit | **Slint 1.19.1, conditional on device validation.** It is the only candidate tried: hello-world built a real arm64 APK and the 100k virtual-list model compiled + passed host checks. If the first device run fails S1 or S2 (startup, IME, frame time), run the same S1/S2 tests on egui and Makepad before WP-9; do not treat Slint as proven on-device yet. | Build/host facts measured (§3–§4); runtime unverified |
| G1.2 | Slint licence route | **Owner/legal decision required before release; no legal advice given here.** Slint 1.19.1 crates declare `GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0` (crates.io metadata). Choosing GPL-3.0-only would make the distributed app GPL-3.0; the royalty-free or commercial routes avoid that but have their own terms the owner must read. WP-1 does not pick a route. | Licence expression verified from crates.io; terms not reviewed |
| G1.3 | Kotlin shim ≤ ~300 lines | **Accept.** S1 proves a Slint app can run from a manifest-only `android.app.NativeActivity` with no app Kotlin/Java; Slint embeds its own Java IME helper (`SlintAndroidJavaHelper`, compiled to dex by Slint's build script, not counted in our shim). The shim is still needed for permissions, SAF/DocumentsContract, foreground service, FileProvider, clipboard, media/thumbnails and JNI hand-off. Keep it at the ≤ ~300-line budget. | S1 build; S4 javac/JNI compile check |
| G1.4 | Build tooling + upstream | **Gradle 8.11.1 + AGP 8.7.3 + cargo-ndk 4.1.2**, with the environment pinning in §2 and the two Windows/Slint workarounds below. Upstream: **fork/adapt** `rf-archive` → `rfa-archive` and `rf-nearby` → `rfa-nearby` with `UPSTREAM.md`; **rewrite** `rfa-core`, `rfa-fs`, `rfa-ui`; do not port `rf-app`/`rf-win`/`rf-convert` (WP-0 feasibility, consistent with this spike). | APK build measured (§3); WP-0 aarch64 checks |
| G1.5 | Reference devices | **None available.** Owner must supply one low-end and one mid-range physical device (model + Android version). Emulator is not a reference substitute here (virtualization disabled, no image installed). | Host check §2 |
| G1.6 | Publish on Google Play? | **Defer; decide after the file-access model is fixed.** Play distribution of a file manager that lists arbitrary shared-storage paths needs the "All files access" (`MANAGE_EXTERNAL_STORAGE`) declaration and policy review, or an SAF-only/limited-access UX. WP-8 should draft the justification; WP-1 has no policy or device evidence to decide it. | Policy summary §5; not verified with Play |
| G1.7 | Design direction/tokens | **Owner review of WP-D package; no toolkit blocker found in WP-1.** Slint 1.19.1 enables its `accessibility` feature in these spikes and renders through Skia; WP-1 did not review design files and leaves G1.7 to the owner. | WP-D on `main`; not re-reviewed here |

## 2. Environment and method

Host PC (`DESKTOP-8EM05B7`): Intel Core i3-7130U (2 cores / 4 threads), 8 GB RAM, Windows 11 Pro,
no MSVC linker. Toolchain: rustc/cargo 1.100.1 (`x86_64-pc-windows-gnu` host toolchain), targets
`aarch64-linux-android` and `x86_64-linux-android`; cargo-ndk 4.1.2; Slint 1.19.1; jni 0.22.5;
libc 0.2.191. Android: SDK `C:\Users\Sharif\AppData\Local\Android\Sdk` with platform `android-35`
(installed) and `android-29` (installed by WP-1, see §3), build-tools 35.0.0, NDK
`27.2.12479018`, JDK 17.0.21.1 (Temurin). Gradle 8.11.1 downloaded from services.gradle.org
(not pre-installed); AGP 8.7.3 from Google Maven.

Standard environment for every Android build in this note (PowerShell):

```powershell
$env:PATH = "C:\Users\Sharif\.cargo\bin;C:\Users\Sharif\AppData\Local\Temp\opencode\wp1-tools;$env:PATH"
$env:JAVA_HOME = "C:\Program Files\Eclipse Adoptium\jdk-17.0.21.10002-hotspot"
$env:PATH = "$env:JAVA_HOME\bin;$env:PATH"
$env:ANDROID_HOME = "C:\Users\Sharif\AppData\Local\Android\Sdk"
$env:ANDROID_SDK_ROOT = $env:ANDROID_HOME
$env:ANDROID_PLATFORM = "35"
$env:ANDROID_BUILD_TOOLS_VERSION = "35.0.0"
$env:ANDROID_NDK_HOME = "$env:ANDROID_HOME\ndk\27.2.12479018"
$env:ANDROID_NDK_ROOT = $env:ANDROID_NDK_HOME
```

`wp1-tools` contains the NDK's `llvm-dlltool.exe` copied as `dlltool.exe` (fixes the rustup
`dlltool` failure for host build scripts, same quirk WP-0 documented). `spikes/README.md` has
every per-spike command.

Device check: `adb devices` shows no device (platform-tools installed). Emulator was not
downloaded; `sdkmanager --list` shows `emulator` and NDK r30 packages are available, but the CPU
reports hardware virtualization disabled and no hypervisor, so an x86_64 emulator could not be
accelerated; installing ~1 GB of emulator + system image was judged not worth the budget and would
still not be a physical-device reference. **No emulator numbers exist.**

## 3. S1 — Slint hello world on Android

Spike: `spikes/s1-slint-hello/`. `src/lib.rs` defines one `.slint` component compiled on all
targets (`slint::slint!`): title, tap counter, a `LineEdit` (for IME/keyboard entry), a "Commit
typed text" button, and a Rust `on_submit` echo. On Android the `#[unsafe(no_mangle)] fn
android_main(app: slint::android::AndroidApp)` calls `slint::android::init(app)`, creates the
window and runs the Slint event loop. The Android shell is a manifest-only Gradle module:
`android.app.NativeActivity` with `android.app.lib_name = s1_slint_hello`, `minSdk 29`,
`targetSdk 35`, `compileSdk 35`, `arm64-v8a` only, no app Java/Kotlin sources. Gradle wrapper
8.11.1 is committed under `android/gradle/wrapper/`.

Exact build commands and observed results:

| Step | Command | Result |
| --- | --- | --- |
| Host type-check | `cargo check` in `spikes/s1-slint-hello` | **PASS** (exit 0; first full check 4m 37s on the host with `RUSTUP_TOOLCHAIN=stable`; needs `image-default-formats` feature and a host-only `i-slint-core/image-decoders` dependency because `default-features=false`; see failures/fixes) |
| Android native lib | `cargo ndk -t arm64-v8a -P 29 -o android/app/src/main/jniLibs build --release --lib` | **PASS** (exit 0, 406 s = 6m 38s on this host; 1 warning `improper_ctypes_definitions` for `android_main(app: slint::android::AndroidApp)` which is Slint's required signature; `RUSTUP_TOOLCHAIN=stable`; requires `ANDROID_JAR=<SDK>\platforms\android-35\android.jar`) |
| APK | `.\gradlew.bat assembleRelease --no-daemon` in `spikes/s1-slint-hello/android` (after deleting `app/build`) | **PASS** (exit 0, 140 s = 2m 15s; BUILD SUCCESSFUL; 45 tasks, 43 executed, 2 up-to-date) |
| APK size / `.so` size | `Get-Item app-release.apk`, `Get-Item libs1_slint_hello.so` | **APK 14,893,152 bytes (~14.20 MiB)**; `libs1_slint_hello.so` **14,870,688 bytes (~14.18 MiB)** |

Failures hit and fixes (in order):

1. `cargo ndk -t arm64-v8a -p 29 ...` panicked with `unknown package: 29` (cargo-ndk 4.1.2 uses
   lowercase `-p` for `--package`; the API-level flag is uppercase `-P` / `--platform`). Fixed by
   using `-P 29`.
2. Build scripts failed with `error calling dlltool 'dlltool.exe': program not found` (WP-0 host
   quirk). Fixed by putting the NDK `llvm-dlltool.exe` copy on `PATH` as `dlltool.exe`.
3. `i-slint-backend-android-activity` build script panicked with `No Android platforms found`.
   Cause: cargo-ndk sets `ANDROID_PLATFORM=29`, and `android-build` 0.1.4 resolves that to
   `platforms/android-29/android.jar`; only `android-35` was installed. Fixed by installing SDK
   platform `android-29` (`sdkmanager "platforms;android-29"`). Installing `android-35` alone is
   not enough when `-P 29` is used.
4. The inline `slint!` markup first failed with `No exported type called 'Text' found in
   "std-widgets.slint"` (`Text` is a built-in element, not a std-widgets export), then
   `Unknown element 'VerticalBox'` when the whole import was removed, and finally
   `cannot find function load_image_from_embedded_data in module sp`. Fix: import only
   `{ VerticalBox, Button, LineEdit }`, add `image-default-formats` to the slint features, and
   add a host-only (`cfg(not(target_os = "android"))`) dependency on
   `i-slint-core = { version = "=1.19.1", default-features = false, features = ["image-decoders"] }`
   because Slint's Android backend enables `image-decoders` on Android but the host target has no
   backend selected when `default-features=false`. The inline `slint!` macro also requires
   `#[edition = "1.19"]` (otherwise a deprecation warning).
5. The pinned rustup toolchain's host linker (`x86_64-w64-mingw32-gcc` with `-nodefaultlibs`)
   could not find `crt2.o`/`dllcrt2.o` in fresh build-script links. Host builds/checks here were
   run with `RUSTUP_TOOLCHAIN=stable` (stable rustc/cargo reports 1.100.1 and has both Android
   targets installed); Android `cargo ndk` builds use the same `stable` toolchain setting.
6. `cargo ndk ... -P 29` sets `ANDROID_PLATFORM=29` for build scripts, so `android-build` 0.1.4
   compiled Slint's Java helper against `platforms/android-29/android.jar`, failing with 25
   errors (e.g. `getCurrentWindowMetrics()` missing from `WindowManager`, an API 30+ method).
   Fix: set `ANDROID_JAR=<SDK>\platforms\android-35\android.jar` before `cargo ndk`; the native
   build then succeeded and the rebuilt APK contains the 14.87 MB `.so`. An earlier Gradle run
   without the `.so` produced a 7,300-byte APK with no native code; that artifact was discarded
   and is not counted.
7. *(first compile attempt before the above fixes took 560 s and 731 s and failed on items 2 and
   3; the successful host check took 4m 37s cold; the successful release native build took
   406 s after the failed 692 s attempt was reused from Cargo cache.)*

Toolkit facts gathered from the Slint 1.19.1 sources and docs (not runtime tests):

- **Backend/activity:** `backend-android-activity-06` (Slint's supported Android backend) uses
  `android-activity` 0.6 and requires the activity to be `android.app.NativeActivity` (or a
  subclass). Slint's Java IME helper is compiled and dexed by the backend's `build.rs` and embedded
  in the `.so` via `include_bytes!` (needs `JAVA_HOME`, `ANDROID_HOME`, platform/build-tools).
  **GameActivity** exists in `i-slint-backend-android-activity` as a Cargo feature
  (`game-activity`), but Slint's own docs describe NativeActivity for `android-activity-06`; WP-1
  built and tested NativeActivity only. GameActivity was **not** built or compared.
- **Renderers on Android:** the Android backend only uses **Skia via OpenGL**
  (`i-slint-renderer-skia` is a target dependency; its `build.rs` sets
  `skia_backend_software` to `not(target_os = "android")`). Slint's desktop renderers (femtovg,
  software) are not selectable through the Android backend; no Android software renderer option
  was found in 1.19.1.
- **NDK requirement:** Slint's Android guide (1.19.1) states the prebuilt Skia binaries need the
  NDK r30+ C++ standard library; "with an older NDK, the app builds, but crashes at startup",
  unless `FORCE_SKIA_BUILD=1` (compiles Skia from source, much longer). This spike used NDK
  27.2.12479018. **Startup on a device is therefore not verified and is a known risk; for WP-8/9
  use NDK r30+ (or set `FORCE_SKIA_BUILD=1`) and verify on device.** The `FORCE_SKIA_BUILD=1`
  path was not attempted (expected very long build; not budgeted).
- **Keyboard/IME text entry:** the UI contains a `LineEdit` with `edited` and `accepted`
  callbacks; Slint's embedded helper is documented to provide predictive text, composition,
  selection handles and cut/copy/paste. **No device run: not verified** (typing, Enter/IME action,
  soft-keyboard show/hide with `adjustResize`, and logcat output all need a device).
- **APK size / start time / issues:** APK size is in the table above; **start time, PSS and
  on-device issues: no physical device available — not verified.**

## 4. S2 — virtual list over the 100k mock arena

Spike: `spikes/s2-virtual-list/`. It has its own standalone Cargo workspace and depends by path on
`crates/rfa-api` and `crates/rfa-mock` (read-only). Components:

- `src/arena.rs` — `EntryArena`, a struct-of-arrays listing: one contiguous name buffer, a
  `Vec<u32>` of `len + 1` offsets, `kind: Vec<u8>`, `flags: Vec<u8>`, `size: Vec<u64>`,
  `modified_ms: Vec<i64>`. Fixed storage is **22 bytes/row** plus name bytes; no heap object per
  row. It implements the frozen `rfa_api::ListingSink` directly, so `MockFs` 100k fills it through
  the real contract (`batch` + `metadata`). The arena is pre-reserved for the spike; production
  `rfa-core` must grow in batches instead of trusting a row count.
- `src/model.rs` — `ArenaModel` implements `slint::Model<RowData>` over
  `Rc<EntryArena>`; `row_count()` is the arena length and `row_data(row)` formats only the
  requested row (name, `size · UTC date`, dir/hidden flags). `model_tracker()` returns `&()` (the
  model is immutable during the spike).
- `src/lib.rs` — `.slint` `MainWindow` with a `ListView` of 48 px rows bound to the model's
  `rows` property, a tap handler and a "Scroll bench" button; `android_main` lists `MockFs`'s
  `/100k` folder into the arena and runs the window.
- `src/bin/s2_bench.rs` — host-only bench with a counting global allocator.

**Host measurements (HOST: Windows PC above, single-threaded, release build, mock backend; no
Slint renderer, no Android):**

| Measurement (host) | Result |
| --- | --- |
| `list_reserved` 1k / 10k / 100k into arena | median **0.72 ms** (min 0.60, max 1.64), **6.61 ms** (6.42-8.30), **48.58 ms** (33.25-59.84); 12 / 30 / 206 allocations |
| Allocations during 100k list (pre-reserved arena) | 206 allocations, 7,263,516 bytes allocated in total |
| 100k arena heap / used / names | heap 4,800,004 B (48.0 B/row reserved), used 4,405,908 B (44.1 B/row), names 2,205,904 B; fixed storage 22 B/row |
| `row_data` for 30-row viewport, 2,000 steps (host latency, allocations) | p50 **0.0410 ms**, p95 **0.0592 ms**, mean 0.0411 ms; allocations/step p50 146 / p95 150; bytes/step p50 3,975 / p95 4,234 (all 30 rows fetched per step, host CPU only, no rendering) |
| Unit tests (`cargo test --release`, spike workspace) | **2 passed**, 0 failed, 0 ignored (0.01 s) |
| Android compile/link check (`cargo ndk -t arm64-v8a -P 29 build --release --lib`) | **PASS** (exit 0, 3m 48s; `libs2_virtual_list.so` 15,016,864 bytes; one `improper_ctypes_definitions` warning for Slint's required `android_main(app: AndroidApp)` signature; NDK r27.2.12479018, API 29; runtime on device unverified) |

Command for the host rows: `cargo run --manifest-path spikes/s2-virtual-list/Cargo.toml --release --bin s2_bench` (and `cargo test --manifest-path spikes/s2-virtual-list/Cargo.toml --release`) with `RUSTUP_TOOLCHAIN=stable` and MinGW gcc 16.2.0, after a clean rebuild (the earlier access-violation crashes were stale Zig-linked artifacts in `target/`, not the code).

Interpretation (host only):

- The arena layout meets the "no heap object per row" rule: 100k rows live in ~4.8 MB (4,800,004 B
  reserved, 4,405,908 B used) of contiguous arrays with zero per-row allocations; listing allocates
  only the pre-reserved vector buffers (206 allocations / 7,263,516 B total for the 100k list).
- Slint's `Model<RowData>` API requires owned row data, so each `row_data` call creates the
  visible row's `SharedString`s (measured above). That is per *visible* row per model fetch, not
  per stored row; with a 30-row viewport it is bounded by the viewport, not by 100k. WP-9 should
  keep `RowData` small and avoid extra string formatting per call (the spike formats a
  `size · date` detail for every fetched row as a deliberate worst-case `String` allocation).
- **No device metrics:** PSS while scrolling 100k rows, frame times p50/p95, and tap-to-response
  are **"no physical device available — not verified"**. The in-app harness (600 timer ticks
  changing `scroll-y`; `on_row_activated` prints handler microseconds) compiles into the Android
  library for later use, but its timer-interval numbers are not frame times; real frame timing
  must come from `dumpsys gfxinfo` on a device (WP-12). The budget numbers in guidance §4 remain
  unvalidated proposals.

## 5. S3 — Storage

Spike: `spikes/s3-storage/` (binary `s3-storage`). Subcommands: `gen <dir> <count>`, `bench <dir>
[runs]` (warm-up pass, then 5 runs: pass 1 = `read_dir` + `DirEntry::file_type()` only; pass 2 =
`read_dir` + `metadata()` on every entry), `cp-range <src> <dst>` (`libc::copy_file_range` loop,
Linux/Android only) and `watch <dir> <ms>` (`inotify_init1` + `inotify_add_watch` + non-blocking
reads, Linux/Android only).

**Host measurements (HOST: Windows 11 / NTFS temp directory, same PC, release build; NOT Android
shared storage and NOT an SD card):**

| Fixture | `read_dir` names/type only (median) | `read_dir` + per-entry `metadata()` (median) | Per-entry stat cost |
| --- | --- | --- | --- |
| 1,000 files | 1.55 ms | 1.47 ms | 1.47 us/entry |
| 10,000 files | 14.08 ms | 35.87 ms | 3.59 us/entry |
| 100,000 files | 207.44 ms | 231.23 ms | 2.31 us/entry |

Host caveats: the directory was warm (one warm-up pass); Windows Defender/indexing and the
2-core host add variance, so single-run spread is shown in the append-only raw lines below.
The host benchmark does not model Android FUSE/sdcardfs/media provider latency and must not be
used as a shared-storage or SD-card estimate.

Android-specific items (all **"no physical device available — not verified"**):

- `read_dir` timing at 1k / 10k / 100k files on shared storage (`/storage/emulated/0/...`) and on
  a removable SD card, with and without per-entry stat: **not verified**. The binary was built
  for `aarch64-linux-android` with `cargo ndk -t arm64-v8a -P 29 build --release` (exit 0); the
  `bench`/`gen` code paths are target-independent, so the same tool can be pushed to a device.
- `copy_file_range(2)` under the app sandbox: **not verified**. It compiles and links for
  `aarch64-linux-android` (the `libc::copy_file_range` call is inside the `aarch64` build, which
  passed). On the host it prints "Linux/Android only". Whether Android's FUSE/sdcardfs supports it
  between two app-sandbox fds, or returns `EINVAL`/`EXDEV`/`EOPNOTSUPP`, can only be answered by
  `s3-storage cp-range <src> <dst>` on a device; `rfa-ops` must keep a read/write fallback.
- inotify seeing changes made by other apps: **not verified**. `inotify_init1`/`inotify_add_watch`
  compile for `aarch64-linux-android`; `watch` prints event batches for the given directory. A
  device test needs a second app (or `adb shell` writing as another uid) modifying a file while
  the app watches its shared-storage directory; keep directory-mtime + SAF/periodic refresh as
  fallback in `rfa-fs`/`rfa-index` until then.

Scoped-storage path-access limits (summary of documented Android 10+ platform behavior, **not
device-verified in WP-1**; WP-3/WP-8 own the implementation and must test on the reference
devices):

- API 29 (Android 10) introduced scoped storage; `requestLegacyExternalStorage` is ignored on
  API 30+ for apps targeting 30+.
- App-specific directories (`/storage/emulated/0/Android/data/<pkg>/...` and internal
  `/data/data/<pkg>/...`) are reachable by direct path without storage permission; files there
  are removed on uninstall.
- Shared storage (`/storage/emulated/0/...`): direct path access to media collections is
  possible with the relevant media permissions (`READ_MEDIA_IMAGES`/`_VIDEO`/`_AUDIO` on API 33+;
  `READ_EXTERNAL_STORAGE` on API 29–32); arbitrary non-media files and other apps' data need
  either SAF (user-granted tree/document URIs through `DocumentsContract`/`ContentResolver`,
  which our `SafBridge` wraps) or the special "All files access" permission
  (`MANAGE_EXTERNAL_STORAGE`, API 30+, Play-policy restricted, granted from Settings). `Android/
  data`, `Android/obb` and some top-level directories remain restricted even with it.
- Removable SD card: direct path write access is limited to the app-specific directory on that
  volume; broader SD-card access goes through SAF tree URIs (`SafBridge`) or All-files access.
  MediaStore/SAF and direct paths can disagree on visibility of pending/deleted files.

## 6. S4 — Bridge

Spike: `spikes/s4-bridge/`. Rust cdylib (`jni` 0.22.5, `default-features = false`) exporting
`Java_dev_rustyfiles_spike_s4_BridgeSpike_nativeRoundTrip` (int transform `x*31+7`),
`nativeEcho` (JNI string round trip via `EnvUnowned::with_env`) and `nativeReadAllFd` (reads up
to 64 KiB from a Java-owned raw fd, closes it once, returns bytes or `-errno`). Java side
`java/dev/rustyfiles/spike/s4/BridgeSpike.java` declares the natives, loads `s4_bridge`, and
shows the fd hand-off: `ParcelFileDescriptor.open(...)` → `detachFd()` → `nativeReadAllFd(raw)`
with `pfd.close()` in `finally` (no-op after detach).

What was verified (host/build):

| Check | Command | Result |
| --- | --- | --- |
| Host unit tests | `cargo test` in `spikes/s4-bridge` | PASS: 2 passed (`round_trip_transform_matches_java_expectation`, `saf_uri_display_name_ranges`) |
| Java syntax/API check | `javac -source 17 -target 17 -classpath <SDK>\platforms\android-35\android.jar -d <tmp> java\dev\rustyfiles\spike\s4\BridgeSpike.java` | exit 0 (`BridgeSpike.class` produced) |
| Android cdylib | `cargo ndk -t arm64-v8a -P 29 build --release --lib` | exit 0; `libs4_bridge.so` 812,464 bytes |
| Host Rust-side scan simulation | `s4_bench` (release binary) | 1,000 SAF-style URI names vs 1,000 direct names: **416.08 us vs 3.51 us** per 1,000 entries (latest host run; earlier run 487.44 us vs 4.70 us; host CPU variance; 0 heap alloc/entry; excludes Binder/DocumentsContract/JNI) |

Not verified (**no physical device available — not verified**):

- JNI round-trip cost (ns/call) for primitives/strings: **not measured**; the JNI code is
  compile/link-checked only. The host scan simulation is not a JNI number.
- Cost of listing 1,000 children through SAF versus direct paths: **not measured**. The host
  number above only shows the Rust-side string scan of SAF URI names costs sub-microsecond
  totals; the real cost is `DocumentsContract` Binder IPC in the Java side (one cursor query per
  directory, not one `getDocumentInfo`/`openInputStream` per child). WP-8 should batch a single
  `queryChildDocuments` with a projection and stream rows over JNI, and avoid per-child Binder
  calls; direct paths avoid Binder entirely.
- File-descriptor hand-off sanity on Android: **not executed**. The code closes the detached fd
  exactly once in Rust on both success and read-error paths; `ParcelFileDescriptor.detachFd()`
  ownership transfer must be tested on a device (including a pipe/SAF provider fd) before WP-8
  relies on it.
- SAF fd modes / seekability and `copy_file_range` between SAF fds are untested.

## 7. Fallback toolkits (egui / Makepad)

Fallback was **not triggered and not evaluated**: Slint S1 produced an Android APK and S2
compiled for Android + passed host checks. Because no device run was possible, S1/S2 have not
"passed" in the runtime sense; if the first device run fails startup, IME or frame budget, the
same S1/S2 tests should be repeated for egui and Makepad (no numbers exist for either here) and
the toolkit decision revisited before WP-9. Do not silently switch toolkits.

## 8. Known gaps and follow-ups

1. **No device/emulator numbers at all**: S1 start time/PSS/IME/keyboard, S2 PSS/frame p50/p95/
   tap-to-response, S3 shared-storage and SD-card timings, `copy_file_range`/inotify behavior,
   S4 JNI/SAF/fd timings. Each is marked "no physical device available — not verified" above.
2. **NDK r30+ for Slint:** the S1 APK was built with NDK 27.2.12479018, which Slint's docs say
   produces an app that builds but crashes at startup; WP-8/9 must use NDK r30+ or
   `FORCE_SKIA_BUILD=1` and verify on device. `FORCE_SKIA_BUILD=1` and GameActivity were not
   tried.
3. **Host quirks to carry into CI (WP-12):** Windows GNU needs `dlltool.exe` from the NDK;
   `ANDROID_PLATFORM` must match an installed SDK platform when using cargo-ndk (`-P 29` needs
   `platforms;android-29`); Slint requires the `compat-1-18` feature when `default-features =
   false` (otherwise `compile_error!`).
4. **S2 harness:** timer ticks are not frame times; use `dumpsys gfxinfo` for frame statistics.
   The spike's model formats detail strings eagerly per `row_data`; WP-9 can trim allocations by
   precomputing size/date in the arena or using shorter inline strings.
5. **S3 scoped storage section is documentation, not measurement**: WP-3/WP-8 must verify SAF,
   All-files access and SD-card behavior on the reference devices.
6. **G1.6 Play policy** and **G1.2 licence** need owner/legal decisions; WP-1 took no position
   on their terms.

## 9. Files, reproduce, and raw logs

Committed spike files: `spikes/README.md`, `spikes/.gitignore`, `spikes/s1-slint-hello/**`,
`spikes/s2-virtual-list/**`, `spikes/s3-storage/**`, `spikes/s4-bridge/**`, `docs/wp/WP-1.md`.
Build outputs (`target/`, Gradle `build/`, `jniLibs/`, APKs) are git-ignored.

Reproduce: see `spikes/README.md` (common environment block, then per-spike commands). All pins:
Slint `=1.19.1`, `jni =0.22.5`, `libc 0.2.191`, Gradle 8.11.1, AGP 8.7.3, NDK 27.2.12479018,
platform android-35 + android-29, build-tools 35.0.0, JDK 17.0.21.1, rustc 1.100.1.

Raw S3 host bench output (final idle run, host Windows/NTFS):

```text
bench host=windows dir=C:\Users\Sharif\AppData\Local\Temp\opencode\wp1-s3-fixtures\1000 entries=1000 runs=5 warmup_names_ms=1.57 names_only_median_ms=1.55 with_stat_median_ms=1.47 stat_median_us_per_entry=1.47 names_only_all_ms=[1.44, 1.44, 1.55, 1.56, 1.87] with_stat_all_ms=[1.44, 1.44, 1.47, 1.57, 1.73]
bench host=windows dir=C:\Users\Sharif\AppData\Local\Temp\opencode\wp1-s3-fixtures\10000 entries=10000 runs=5 warmup_names_ms=12.82 names_only_median_ms=14.08 with_stat_median_ms=35.87 stat_median_us_per_entry=3.59 names_only_all_ms=[12.58, 12.94, 14.08, 33.42, 36.89] with_stat_all_ms=[13.35, 14.59, 35.87, 48.28, 51.98]
bench host=windows dir=C:\Users\Sharif\AppData\Local\Temp\opencode\wp1-s3-fixtures\100000 entries=100000 runs=5 warmup_names_ms=274.13 names_only_median_ms=207.44 with_stat_median_ms=231.23 stat_median_us_per_entry=2.31 names_only_all_ms=[205.23, 206.92, 207.44, 231.96, 261.85] with_stat_all_ms=[218.23, 228.53, 231.23, 248.22, 271.82]
```
