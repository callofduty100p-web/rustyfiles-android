# Upstream tracking

This file records code copied or adapted from upstream projects, as required by
`AGENTS.md` and `docs/AGENT_GUIDANCE.md` §3.5. Every entry must name the upstream
repository, commit, upstream file, local file and the changes made.

## Upstream: gelenmedya/rustyfiles

- Repository: https://github.com/gelenmedya/rustyfiles
- Upstream commit studied and checked: `2fab328136c265ca2cedc6781af96cbe281e33af`
  (version `1.3.1-beta.1`, 2026-12-18)
- License: MIT — copyright (c) 2026 Özer Güzel (gelenmedya); full notice in `NOTICE`.
- Local checkout used only as a read-only reference in WP-0:
  `C:\Users\Sharif\AppData\Local\Temp\opencode\rustyfiles-upstream`.

### Copied or adapted files

WP-0 created `rfa-api` and `rfa-mock` from scratch against `docs/CONTRACTS.md`.
WPs that fork or adapt upstream code add rows here before merging.

#### WP-10 (`rfa-nearby`, port of upstream `rf-nearby`)

| Local file | Upstream file | Upstream commit | Changes |
| --- | --- | --- | --- |
| `crates/rfa-nearby/Cargo.toml` | `crates/rf-nearby/Cargo.toml` | `2fab328136c265ca2cedc6781af96cbe281e33af` | Renamed crate; `rfa-api` + `rfa-mock` deps instead of upstream core crates. |
| `crates/rfa-nearby/src/lib.rs` | `crates/rf-nearby/src/lib.rs` | `2fab328136c265ca2cedc6781af96cbe281e33af` | Added `Platform`/`JobHost` hooks (`multicast_lock`, job progress); `Nearby::start` signature adapted to `rfa-api`. |
| `crates/rfa-nearby/src/discovery.rs` | `crates/rf-nearby/src/discovery.rs` | `2fab328136c265ca2cedc6781af96cbe281e33af` | Adapted mDNS service to `rfa-api` platform hooks. |
| `crates/rfa-nearby/src/identity.rs` | `crates/rf-nearby/src/identity.rs` | `2fab328136c265ca2cedc6781af96cbe281e33af` | Adapted to `rfa-api` types. |
| `crates/rfa-nearby/src/proto.rs` | `crates/rf-nearby/src/proto.rs` | `2fab328136c265ca2cedc6781af96cbe281e33af` | Adapted to `rfa-api` types; protocol v1 preserved. |
| `crates/rfa-nearby/src/tls.rs` | `crates/rf-nearby/src/tls.rs` | `2fab328136c265ca2cedc6781af96cbe281e33af` | Adapted to `rfa-api` types; mutual TLS 1.3 preserved. |
| `crates/rfa-nearby/src/trust.rs` | `crates/rf-nearby/src/trust.rs` | `2fab328136c265ca2cedc6781af96cbe281e33af` | Adapted to `rfa-api` types. |
| `crates/rfa-nearby/src/transfer.rs` | `crates/rf-nearby/src/transfer.rs` | `2fab328136c265ca2cedc6781af96cbe281e33af` | Added `JobHost` progress reporting; transfer state machine preserved. |
| `crates/rfa-nearby/tests/loopback.rs` | `crates/rf-nearby/tests/loopback.rs` | `2fab328136c265ca2cedc6781af96cbe281e33af` | Updated for `Nearby::start` signature and `rfa-mock` fakes. |

### WP-0 Android (`aarch64-linux-android`) feasibility results

Scratch workspace: `C:\Users\Sharif\AppData\Local\Temp\opencode\wp0-feasibility`
(copy of the upstream checkout; only the scratch root `Cargo.toml` was trimmed to
members `rf-core`, `rf-archive`, `rf-convert`, `rf-jxl`, `rf-nearby` and its
`[patch.crates-io]` section removed, because the other workspace members are
Windows/GPUI desktop crates). Crate sources and manifests were not modified.

Environment for all checks:

```powershell
$env:PATH = "C:\Users\Sharif\.cargo\bin;$env:PATH"
$env:ANDROID_NDK_HOME = "C:\Users\Sharif\AppData\Local\Android\Sdk\ndk\27.2.12479018"
$env:ANDROID_NDK_ROOT = $env:ANDROID_NDK_HOME
$bin = "$env:ANDROID_NDK_HOME\toolchains\llvm\prebuilt\windows-x86_64\bin"
$env:CC_aarch64_linux_android = "$bin\aarch64-linux-android24-clang.cmd"
$env:AR_aarch64_linux_android = "$bin\llvm-ar.exe"
$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER = "$bin\aarch64-linux-android24-clang.cmd"
```

Commands:

```powershell
cargo check --manifest-path C:\Users\Sharif\AppData\Local\Temp\opencode\wp0-feasibility\Cargo.toml -p rf-core --target aarch64-linux-android
cargo check --manifest-path C:\Users\Sharif\AppData\Local\Temp\opencode\wp0-feasibility\Cargo.toml -p rf-archive --target aarch64-linux-android
cargo check --manifest-path C:\Users\Sharif\AppData\Local\Temp\opencode\wp0-feasibility\Cargo.toml -p rf-convert --target aarch64-linux-android
cargo check --manifest-path C:\Users\Sharif\AppData\Local\Temp\opencode\wp0-feasibility\Cargo.toml -p rf-nearby --target aarch64-linux-android
```

Results (all `cargo check` invocations exited 0; full logs are in the scratch
directory above, kept outside the repository):

| Crate | Result | Finished time | Notes |
| --- | --- | --- | --- |
| `rf-core` | PASS | 1.04 s (warm re-check; first full check took 4m 05s including downloads) | one `unused_assignments` warning in `dcjpeg.rs:222`; no Android build error |
| `rf-archive` | PASS | 1m 24s | `rarchive`, `hadris-*`, `sevenz-rust2`, `zip`, `zstd`, `bzip2`, `lzma-rust2` all compiled for `aarch64-linux-android`; `zstd-sys` C build used NDK clang |
| `rf-convert` | PASS | 31.05s | pulls `rf-jxl` and `filmcraft-opus`; no Android build error |
| `rf-nearby` | PASS | 29.99s | `ring` C build used NDK clang; `rustls`/`quinn`/`tokio`/`mdns-sd` checked; one deprecation warning (`rustls::crypto::ring::default_provider`) |

Host-toolchain note (Windows only): the `x86_64-pc-windows-gnu` build host needs a
working `dlltool` for `getrandom` 0.4's raw-dylib imports used by host build
dependencies (`cc` -> `jobserver`). The rustup-bundled `dlltool.exe` failed with
`CreateProcess`, so the checks above used NDK `llvm-dlltool.exe` copied as
`dlltool.exe` onto PATH in the scratch tools directory. This affects host build
scripts only, not `aarch64-linux-android` crate code.

First-attempt failures recorded for honesty:

- `rf-archive`: `error calling dlltool 'dlltool.exe': program not found`, then with
  the rustup-bundled dlltool `dlltool could not create import library ... CreateProcess`
  (host toolchain issue above); resolved by the llvm-dlltool shim, then PASS.
- `rf-convert`: transient `failed to write ...\build\filmcraft-opus\...\fingerprint\invoked.timestamp`
  (`os error 3`) while running concurrently with other cargo/toolchain activity;
  rerun PASS.
- `rf-nearby`: first attempt was terminated by the 900 s command timeout while
  compiling dependencies; rerun with warm cache PASS.

Recommendation per crate:

- `rf-core`: reference only — port the natural-sort/rename/transfer-pacing/text
  loading semantics into new `rfa-core` code (SoA arena instead of per-row `Arc`);
  fork individual modules with notices if copied, do not fork the whole crate.
- `rf-archive`: fork/adapt into `rfa-archive` for WP-5 (high reuse value; verified
  `cargo check` above); drop `winrar.rs`; add Android naming, `ArchiveLimits`,
  streaming browse and device runtime tests.
- `rf-convert`: do not bring in — Convert is out of v1 scope; keep as reference only.
- `rf-nearby`: fork/adapt into `rfa-nearby` for WP-10 (protocol semantics are
  platform-free and verified); evaluate 2-worker tokio runtime, mDNS/foreground
  service and certificate storage on device.
