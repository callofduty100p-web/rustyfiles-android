# RustyFiles Android — WP-1 spikes

Reference spike code for Gate G1. **Never merged into app crates** (`crates/`). Each spike is its
own standalone Cargo workspace (`[workspace]` in its `Cargo.toml`) and is ignored by the root
workspace (`members = ["crates/*"]`). Results and recommendations are in `docs/wp/WP-1.md`.

| Spike | Path | What it shows |
| --- | --- | --- |
| S1 | `s1-slint-hello/` | Slint 1.19.1 hello-world (`android_main`, NativeActivity), LineEdit IME test UI, minimal Gradle APK |
| S2 | `s2-virtual-list/` | SoA 100k arena over `rfa-mock`, Slint `Model`, ListView, scroll/tap harness, host alloc/latency bench |
| S3 | `s3-storage/` | `read_dir` benchmark with/without stat, `copy_file_range` and inotify probes |
| S4 | `s4-bridge/` | JNI exports (`jni` 0.22), fd hand-off via `ParcelFileDescriptor.detachFd()`, host SAF-URI scan bench |

No physical Android device was attached and the host has hardware virtualization disabled, so
**no device or emulator numbers were collected**. Host numbers are labeled as host numbers.

## Common environment (PowerShell)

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

`wp1-tools` holds one file: NDK `llvm-dlltool.exe` copied as `dlltool.exe` (works around the
rustup `dlltool` failure on this Windows GNU host, same quirk as WP-0):

```powershell
New-Item -ItemType Directory -Force "$env:TEMP\opencode\wp1-tools"
Copy-Item "$env:ANDROID_HOME\ndk\27.2.12479018\toolchains\llvm\prebuilt\windows-x86_64\bin\llvm-dlltool.exe" "$env:TEMP\opencode\wp1-tools\dlltool.exe"
```

## S1 — Slint hello world APK

```powershell
cd spikes\s1-slint-hello
cargo check                       # host type-check of the .slint UI + wire()
cargo ndk -t arm64-v8a -P 29 -o android/app/src/main/jniLibs build --release --lib
cd android
.\gradlew.bat assembleRelease --no-daemon
# APK: android\app\build\outputs\apk\release\app-release.apk (debug-signed)
```

Notes:
- Use `-P 29` (API level); in cargo-ndk 4.1.2 lowercase `-p` means `--package`.
- `ANDROID_PLATFORM=35` is required for `i-slint-backend-android-activity`'s build script
  (android-build 0.1.4 otherwise panicked with "No Android platforms found"), but cargo-ndk
  `-P 29` overrides it for build scripts. Set `$env:ANDROID_JAR = "$env:ANDROID_HOME\platforms\android-35\android.jar"` so Slint's Java helper compiles against API 35 (`getCurrentWindowMetrics()` is API 30+).
- Slint 1.19.1's Android backend uses Skia/OpenGL. Its docs state the prebuilt Skia binaries need
  NDK r30+ and that apps built with older NDKs crash at startup unless `FORCE_SKIA_BUILD=1`.
  This spike was built with NDK 27.2.12479018, so startup on a device is **unverified**.
- `android/gradle/wrapper/` is checked in; Gradle 8.11.1 + AGP 8.7.3, JDK 17.
- Host check with `default-features = false`: Slint needs `image-default-formats` plus a
  host-only `i-slint-core/image-decoders` dependency (the Android backend enables image decoders
  on Android only). `Text` is a built-in element, not a `std-widgets` export. On this host the
  pinned toolchain's linker could not find `crt2.o`; run host checks with
  `$env:RUSTUP_TOOLCHAIN = "stable"` (stable reports rustc/cargo 1.100.1 and has both Android
  targets installed).

### Device run (not executed — no device available)

```powershell
adb install -r android\app\build\outputs\apk\release\app-release.apk
adb shell am start -W -n dev.rustyfiles.spike.s1/android.app.NativeActivity   # startup time
adb shell dumpsys meminfo dev.rustyfiles.spike.s1                              # PSS
adb logcat -s RustStdoutStderr slint
```

## S2 - virtual list over 100k mock entries

Set `$env:RUSTUP_TOOLCHAIN = "stable"` for host runs on this machine (same linker workaround as
S1).

```powershell
cd spikes\s2-virtual-list
cargo test --lib --release       # arena + model unit tests
cargo run --release --bin s2_bench   # HOST bench (not Android, no rendering)
```

Android build check (compiles Slint + arena + model + android_main and links the cdylib):

```powershell
cargo ndk -t arm64-v8a -P 29 build --release --lib
```

The Android UI has a "Scroll bench" button that animates `scroll-y` in 600 ticks and reports
timer-interval p50/p95 in the status line; tap-to-ack latency is printed by `on_row_activated`.
Real frame times must be measured with `adb shell dumpsys gfxinfo dev.rustyfiles.spike.s2` and PSS
with `dumpsys meminfo` on a device (not available in WP-1).

## S3 — storage probes

```powershell
cd spikes\s3-storage
cargo test
cargo run --release -- gen   "$env:TEMP\s3-fixtures\1k" 1000
cargo run --release -- bench "$env:TEMP\s3-fixtures\1k" 5
cargo run --release -- gen   "$env:TEMP\s3-fixtures\10k" 10000
cargo run --release -- bench "$env:TEMP\s3-fixtures\10k" 5
cargo run --release -- gen   "$env:TEMP\s3-fixtures\100k" 100000
cargo run --release -- bench "$env:TEMP\s3-fixtures\100k" 5
# Linux/Android probes (compile check with cargo-ndk -t arm64-v8a -P 29 build --release):
cargo ndk -t arm64-v8a -P 29 build --release
# on device (unverified): s3-storage cp-range <src> <dst> ; s3-storage watch <dir> 5000
```

Host Windows/NTFS numbers are not shared-storage or SD-card numbers. `copy_file_range` and inotify
are compile-checked for `aarch64-linux-android` only.

## S4 — bridge probes

```powershell
cd spikes\s4-bridge
cargo test
cargo run --release --bin s4_bench    # host Rust-side SAF URI scan simulation
cargo ndk -t arm64-v8a -P 29 build --release --lib   # target/aarch64-linux-android/release/libs4_bridge.so
javac -source 17 -target 17 -classpath "$env:ANDROID_HOME\platforms\android-35\android.jar" `
  -d "$env:TEMP\s4-javac" java\dev\rustyfiles\spike\s4\BridgeSpike.java
```

Device JNI/SAF/fd timings were not run (no device). `BridgeSpike.java` is the Java-side reference
for a JNI round trip, string echo, and `ParcelFileDescriptor.detachFd()` → Rust read+close.
