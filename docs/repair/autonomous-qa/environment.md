# Repair Session — Environment Audit (Windows 11 laptop)

All values verified by running the commands/tools on 2026-12-26.

## Host

- Windows 11, x86_64. Shell: PowerShell 7 (`pwsh`). i3-7130U 2c/4t, 8 GB RAM, no hypervisor
  (local Android emulator not viable).

## Toolchain (verified)

| Tool | Path / Version |
| --- | --- |
| Git | `C:\Program Files\Git\cmd\git.exe` |
| JDK | OpenJDK 17.0.21.1 Temurin at `C:\Program Files\Eclipse Adoptium\jdk-17.0.21.10002-hotspot`; `JAVA_HOME` (User) set |
| Rust | rustc/cargo 1.100.1, toolchain `1.100.1-x86_64-pc-windows-gnu` (default, from repo `rust-toolchain.toml`); components rustfmt+clippy; targets `aarch64-linux-android`, `x86_64-linux-android`; `C:\Users\Sharif\.cargo\bin` on User PATH |
| cargo-ndk | 4.1.2 (`C:\Users\Sharif\.cargo\bin\cargo-ndk.exe`, invoked via `cargo ndk`) |
| MinGW | WinLibs gcc 16.2.0 UCRT POSIX (`...\WinGet\Packages\BrechtSanders.WinLibs.POSIX.UCRT_...\mingw64\bin`) on User PATH |
| Android SDK | `C:\Users\Sharif\AppData\Local\Android\Sdk` (`ANDROID_HOME`/`ANDROID_SDK_ROOT` User env) |
| SDK packages | `platforms;android-35` (rev 2), `build-tools;35.0.0`, `platform-tools` 37.0.3 (`adb` 1.0.41 / 37.0.3), `ndk;30.0.16248370`, `cmdline-tools;latest` (sdkmanager 12.0) |
| dlltool shim | `C:\Users\Sharif\.local\bin\dlltool.exe` = copy of NDK r30 `toolchains\llvm\prebuilt\windows-x86_64\bin\llvm-dlltool.exe` (fixes Rust GNU `dlltool.exe: program not found` build-script errors) |
| Google Android CLI | 1.1.17205650 at `C:\Users\Sharif\AppData\AndroidCLI\android.exe` (on User PATH); signed in as callofduty100p@gmail.com; `~/.androidrc` = `device remote --project rustfilemanager`; Device Streaming API enabled; **billing disabled** (no billing account; reservation not attempted) |

`C:\Users\Sharif\rustyfiles-dev\verify-env.ps1` → `RESULT PASS: all checks passed` (as of end of env setup).

## Important shell quirk

The OpenCode shell process inherits a stale PATH/PATH-derived env. In each shell command that needs
the toolchain, rebuild the environment:

```powershell
$env:PATH = [Environment]::GetEnvironmentVariable('PATH','Machine') + ';' + [Environment]::GetEnvironmentVariable('PATH','User')
$env:JAVA_HOME = [Environment]::GetEnvironmentVariable('JAVA_HOME','User')
$sdk = "$HOME\AppData\Local\Android\Sdk"
$env:ANDROID_HOME = $sdk; $env:ANDROID_SDK_ROOT = $sdk
$env:ANDROID_NDK_HOME = "$sdk\ndk\30.0.16248370"; $env:ANDROID_NDK_ROOT = $env:ANDROID_NDK_HOME
$env:ANDROID_JAR = "$sdk\platforms\android-35\android.jar"
```

## Device status

- `adb devices -l` → **no device attached** at session start (adb daemon started by audit).
- Local emulator not viable (no virtualization).
- Firebase Device Streaming project `rustfilemanager`: API enabled, permissions OK, **billing
  disabled**; reservation/connect is quota-consuming and needs explicit owner approval →
  on-device runtime verification currently **blocked** unless a phone is connected or owner
  approves billing + reservation.
- Host fallback: `rfa-ui` has a desktop host binary (`cargo run -p rfa-ui --bin rustyfiles`,
  winit backend, not gated behind the `desktop` feature on non-Android targets) for static/layout
  inspection without a device.

## Repo state at start

- Remote `origin` = `callofduty100p-web/rustyfiles-android`, branch `main` at `4008522`, clean tree.
- Created branch `repair/autonomous-qa` for this session's fixes.
- No prior `target/`, `android/app/src/main/jniLibs/` or APK build output present → baseline APK
  must be built.
- Gradle 8.11.1 distribution already cached at `C:\Users\Sharif\.gradle\wrapper\dists\gradle-8.11.1-bin`.

## Build commands used

Native lib (release, both ABIs, same as CI):

```powershell
cargo ndk --platform 29 -t arm64-v8a -t x86_64 -o android/app/src/main/jniLibs build --release --lib -p rfa-ui
```

with release env: `CARGO_PROFILE_RELEASE_OPT_LEVEL=s`, `CARGO_PROFILE_RELEASE_LTO=thin`,
`CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1`, `CARGO_PROFILE_RELEASE_STRIP=symbols`,
`CARGO_PROFILE_RELEASE_PANIC=abort`, `RUSTUP_TOOLCHAIN=1.100.1`, `ANDROID_JAR` as above.

APK:

```powershell
cd android; .\gradlew.bat assembleDebug --no-daemon --stacktrace
```

Output: `android\app\build\outputs\apk\debug\app-debug.apk`.
