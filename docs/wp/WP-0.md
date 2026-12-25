# WP-0 — Contracts, scaffolding and upstream feasibility

*WP-0 note · 18 December 2026 · branch `wp/0-scaffolding`.*

Model: dispatched to `tokens/scaledown/toolcall`, rejected by the route ("unavailable … route
rejects streaming"); executed on fallback `tokens/deepseek/deepseek-v4.1-flash-1214` per
orchestrator instruction. No cheap-model delegation.

## 1. Workspace and toolchain decisions

- Workspace: `resolver = "3"`, edition 2024, `members = ["crates/*"]`, `exclude = []`. Future WPs
  add `crates/rfa-*/Cargo.toml` and are picked up **without root Cargo.toml edits**; keeping a
  crate out needs an explicit `exclude` (CR). Only `rfa-api`/`rfa-mock` exist now.
- `[workspace.package]`: 0.1.0, edition 2024, MIT, `publish = false`. No
  `[workspace.dependencies]`; each crate declares its own deps. `rfa-api`/`rfa-mock` have zero
  external deps; `Cargo.lock` holds only the two crates.
- Profiles: `dev` `debug = "line-tables-only"`; `rfa-api`/`rfa-mock` `opt-level = 2` in `dev` and
  `test` profiles for fast 100k/1M debug listings (§5).
- `rust-toolchain.toml`: `channel = "1.100.1"`, minimal profile, `rustfmt`+`clippy`, targets
  `aarch64-linux-android`, `x86_64-linux-android`. Host has no MSVC `link.exe`, so rustup default
  host is `x86_64-pc-windows-gnu` and `1.100.1-x86_64-pc-windows-gnu` is installed; plain `cargo`
  uses the pinned toolchain. `.gitignore` extended (bench raw/device dumps, profraw, hprof).

## 2. Frozen `rfa-api`

Modules: `types`, `error` (FsError), `cancel` (CancelToken), `io` (ReadAt/WriteAt), `backend`
(RawEntry/ListingSink/FsBackend), `bridge` (bridge traits + Bitmap/Volume/JobId), `protocol`
(Command/Event/channels). Forbids `unsafe`; zero external deps; engine channels are bounded
`std::sync::mpsc::sync_channel` (defaults 256 commands / 1024 events).

## 3. Deviations and additions vs `docs/CONTRACTS.md` proposal

1. `RawEntry<'a>` borrows `name: &'a OsStr` (shape was open): zero per-row allocation, object-safe
   `batch(&[RawEntry<'_>])`, sinks copy names into their arena during the call. Metadata index is
   zero-based emission order per `list` call.
2. `SmallText` = `Copy` inline UTF-8 (32 bytes, `SMALL_TEXT_CAPACITY`); longer text rejected, not
   truncated. `Meta` is `Copy`.
3. Frozen `attrs` bits: `HIDDEN`, `READ_ONLY`, `SYSTEM`, `SYMLINK`, `EXECUTABLE`, `ARCHIVE`.
4. `CancelToken` = `Clone` + `Arc<AtomicBool>` + `Default`; caller maps generations to tokens.
5. `FsError` adds `Display`/`Error`/`From<io::Error>` (kind → `Io` raw code → `Other`);
   `OutOfSpace`/`ReadOnly` not auto-detected.
6. `FsBackend::copy` default: 32 KiB positional chunks, cancel between chunks, `flush`+`finish`,
   returns bytes. `create(at, Kind::Dir)` may return a no-op write handle.
7. `SafBridge`: `list_children` gained `cancel`; added `stat`/`create`/`rename` (document URI)/
   `remove` — proposal allowed, needed by `rfa-fs`. SAF strings stay opaque.
8. `OwnedFd` has **no** `Drop` (unsafe banned in `rfa-api`); `rfa-fs`/`rfa-android` must close it.
9. `Bitmap`: private fields; constructors enforce exact length/non-empty/nonzero dims/
   `MAX_BITMAP_BYTES = 16 MiB`; `BitmapData::Rgba8`/`Encoded` + accessors.
10. `Platform::on_low_memory` unchanged; implementations retain **every** callback.
11. Protocol concretized: `TabId(u32)`, `GenerationId(u64)`, `EntryId(u32)`; `SortKey`/`SortDir`/
    `SortSpec` (default Name↑ dirs-first), `ViewMode`, `JobKind`, `IndexStatus`, `NoticeLevel`; all
    proposal `Command`/`Event` variants have concrete fields. Channels: std `sync_channel` (bounded,
    single consumer); no crossbeam dep — future `select` needs a CR.

## 4. `rfa-mock`

`MockFs` implements `FsBackend` for `/`, `/1k`, `/10k`, `/100k`, `/1m`. Names/metadata are generated
on demand into reused scratch buffers (no 100k-entry vector): realistic deterministic names (~8%
dirs), extension size ranges, MIME guesses, hidden entries, long names (120–255 bytes), Unicode;
`stat` agrees with listing; deterministic `open_read`; writes `Unsupported`.
`with_batch_size`/`with_batch_delay` give predictable cancellation latency. `fakes` covers
`VolumeProvider`, `SafBridge` (synthetic docs + call recording), `MediaBridge`, `JobHost`, `Platform`.
`BackendId(0xFFF0)` is reserved for the mock.

## 5. Verification commands and observed results

Host: DESKTOP-8EM05B7, Core i3-7130U, Windows 11 Pro, rustc/cargo 1.100.1 (pinned); commands ran
from the repo root with `C:\Users\Sharif\.cargo\bin` on PATH.

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | PASS (exit 0) |
| `cargo build` | PASS (exit 0, 0.08 s cached; first build 30.70 s) |
| `cargo test --workspace` | PASS (exit 0): rfa-api 11 passed; rfa-mock 17 passed, 1 ignored (1M smoke), 0.10 s |
| `cargo test -p rfa-mock -- --ignored` | PASS: 1M smoke listing passed in 0.76 s (batch size 4096) |
| `cargo check --target aarch64-linux-android -p rfa-api -p rfa-mock` | PASS (exit 0, 1.36 s cached; first run 15.17 s) |
| `cargo clippy --workspace --all-targets` | PASS (exit 0, no warnings) |

Times vary slightly per run; numbers are from the final acceptance run.

## 6. Upstream feasibility (aarch64-linux-android)

Scratch copy of upstream `2fab328136c265ca2cedc6781af96cbe281e33af` at
`C:\Users\Sharif\AppData\Local\Temp\opencode\wp0-feasibility`; only the scratch root Cargo.toml was
trimmed to members `rf-core`, `rf-archive`, `rf-convert`, `rf-jxl`, `rf-nearby` with
`[patch.crates-io]` removed. Crate sources untouched; upstream checkout never modified.

Environment for every check (exact commands in `UPSTREAM.md`): cargo at
`C:\Users\Sharif\.cargo\bin`; `<scratch>\wp0-tools` on PATH (NDK `llvm-dlltool.exe` copied as
`dlltool.exe`, host build-script fix); `ANDROID_NDK_HOME`/`ANDROID_NDK_ROOT` =
`C:\Users\Sharif\AppData\Local\Android\Sdk\ndk\27.2.12479018`; `CC_/AR_/CARGO_TARGET_...LINKER`
point at that NDK's `llvm\prebuilt\windows-x86_64\bin\aarch64-linux-android24-clang.cmd` and
`llvm-ar.exe`.

| Crate | Command (`cargo check --manifest-path <scratch>\Cargo.toml -p <crate> --target aarch64-linux-android`) | Result |
| --- | --- | --- |
| `rf-core` | same | **PASS** (exit 0; 1.04 s warm, first full run 4m 05s; 1 unused_assignments warning in `dcjpeg.rs`) |
| `rf-archive` | same | **PASS** (exit 0; 1m 24s; `rarchive`, `hadris-*`, `sevenz-rust2`, `zstd-sys` C all compiled for Android) |
| `rf-convert` | same | **PASS** (exit 0; 31.05s; pulls `rf-jxl` + `filmcraft-opus`) |
| `rf-nearby` | same | **PASS** (exit 0; 29.99s; `ring` C via NDK clang; 1 rustls deprecation warning) |

First-attempt failures (full text in `UPSTREAM.md`): `rf-archive` host build dep `getrandom` needed
a working `dlltool` (rustup's failed; NDK llvm-dlltool shim fixed it); `rf-convert` had a transient
fingerprint-write `os error 3` (passed on rerun); `rf-nearby` hit the 900 s command timeout compiling
(passed on warm rerun).

Recommendation: fork/adapt `rf-archive` → `rfa-archive` and `rf-nearby` → `rfa-nearby` (UPSTREAM.md
tracking); `rf-core` is a semantics reference for new `rfa-core` code; do not bring `rf-convert`
(out of v1 scope). Final call is gate G1.4.

## 7. Android setup notes

- Targets `aarch64-linux-android` + `x86_64-linux-android` (emulator) are pinned in
  `rust-toolchain.toml` (1.100.1, rustfmt/clippy).
- Android SDK `C:\Users\Sharif\AppData\Local\Android\Sdk`, NDK 27.2.12479018, platform 35;
  JDK 17 at `C:\Program Files\Eclipse Adoptium\jdk-17.0.21.10002-hotspot`.
- `cargo check --target aarch64-linux-android` needs no NDK linker; builds/links and C-dependent
  crates (`ring`, `zstd-sys`, …) need the §6 env vars. cargo-ndk/Gradle stays WP-1/G1.4.
- Host quirk (Windows GNU): build scripts pulling `getrandom` raw-dylib imports need `dlltool`;
  rustup's copy is broken, NDK `llvm-dlltool.exe` works as a stand-in. Linux CI unaffected.
- No physical device/emulator available yet; device numbers remain proposals.

## 8. Known gaps / not verified

- `cargo check` is compile-only: no Android APK link, runtime tests or device measurements for
  upstream crates or `rfa-api`/`rfa-mock` themselves.
- `rfa-mock` is read-only (`create`/`rename`/`remove` → `Unsupported`).
- Engine channels are std mpsc (bounded, single consumer); no select/multiplexing yet.
- Gate G1 decisions remain PENDING; orchestrator review of this note and the frozen crate is still
  required before Wave 1.

## 9. Upstream usage / CRs

No upstream file copied or adapted (feasibility commit/results in `UPSTREAM.md`; MIT attribution in
`NOTICE`). No CRs filed.

