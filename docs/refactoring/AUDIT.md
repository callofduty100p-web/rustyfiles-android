# AUDIT — Stage 1 (repository, Rust, boundary, Android, structure)

*Stage 1 audit · 2026-12-26 · worktree `/workspaces/wt-refactor`, branch `refactor/stage1-audit`,
commit `4c5fbaf` · read-only audit; no production code changed, no commits made.*

Evidence labels used throughout: **(verified)** = read in the source/manifests or observed from a
command run in this Stage 1 session; **(assumed)** = inferred, not executed/confirmed on device.
Issues found are logged separately in **Bugs logged separately**; no bug was fixed in Stage 1.

> **Base-commit discrepancy (verified).** `4c5fbaf` is an ancestor of local `rust-rewrite`
> (`git merge-base --is-ancestor 4c5fbaf rust-rewrite` = 0), but `rust-rewrite` is 4 commits ahead
> at `051a1b4`. Those commits remove the ignored `[profile.release]` from
> `crates/rfa-ui/Cargo.toml` (`85c5799`), make `rfa-api` optional behind `rfa-net`'s `net` feature,
> and add WP-9 parity tests. Findings below describe `4c5fbaf` as instructed; where `rust-rewrite`
> already differs it is noted. Confirm the base before Stage 3.

## 1. Repository, CI and licensing

- **Git / hosting**: branch `refactor/stage1-audit` at `4c5fbaf`; remote `origin`
  `https://github.com/callofduty100p-web/rustyfiles-android`; many local/remote `wp/*` branches plus
  `main`, `rust-rewrite`, backup/nemotron branches **(verified via git)**. Open issues, PRs and
  Actions run logs could not be queried because `gh` is not authenticated in the Codespace
  **(verified: `gh auth status`)** — treat issue/PR state as unavailable, not empty; CI results
  below are attributed historical evidence only.
- **Workspace**: root `Cargo.toml` uses `resolver = "3"`, `edition = "2024"`, `members = ["crates/*"]`,
  workspace license MIT, `publish = false`; pinned toolchain `1.100.1` with
  `aarch64-linux-android` and `x86_64-linux-android` targets (`rust-toolchain.toml`) **(verified)**.
  13 crates: `rfa-api`, `rfa-core`, `rfa-fs`, `rfa-ops`, `rfa-archive`, `rfa-thumb`, `rfa-index`,
  `rfa-preview`, `rfa-nearby`, `rfa-net`, `rfa-mock`, `rfa-android`, `rfa-ui`.
- **Release profile**: root `Cargo.toml` has no `[profile.release]`. `crates/rfa-ui/Cargo.toml:58-63`
  declares `opt-level="s"`, `lto="thin"`, `strip="symbols"`, `panic="abort"` in a non-root package;
  `cargo metadata` emits `warning: profiles for the non root package will be ignored` **(verified)**.
  `bench/release-profile.toml` is only a proposal; `panic=abort`/fat-LTO/strip are **not** in effect
  at `4c5fbaf`. (`rust-rewrite` `85c5799` removes the ignored block; it does not add a root release
  profile.)
- **CI**:
  - `.github/workflows/host-tests.yml`: fmt, workspace clippy `-D warnings`, workspace tests,
    `rfa-net --features net` tests, release ignored `rfa-core` bench, `cargo deny check` **(verified
    file)**. Historically documented green on `f7e25a8` (run `51846762836`, README/PROGRESS); not
    re-run in this session.
  - `.github/workflows/android-build.yml`: `cargo check` for `aarch64-linux-android` on the workspace
    only if `ANDROID_NDK_LATEST_HOME`/`ANDROID_NDK_HOME` is present; otherwise checks only six pure
    Rust crates (`rfa-api`, `rfa-core`, `rfa-fs`, `rfa-ops`, `rfa-index`, `rfa-preview`). No x86_64
    check, no `rfa-android` link check, no Gradle build/APK, no lint, no test. It uses
    `aarch64-linux-android24-clang` while `minSdk = 29` and `build-native.ps1` uses `--platform 29`
    **(verified)**.
  - `ci/host-tests.yml` and `ci/android-build.yml` are stale duplicates not referenced by
    `.github/workflows/`; the emulator smoke step is a printed placeholder and the fallback condition
    tests `github.event.repository.labels` **(verified)**.
  - Android APK packaging is manual: `android/build-native.ps1` runs `cargo ndk --platform 29` for
    `arm64-v8a,x86_64` and copies `librfa_android.so` into gitignored `android/app/src/main/jniLibs`
    **(verified)**. No Linux/macOS equivalent and no Gradle task wired to cargo-ndk.
- **Repo hygiene**: `.gitignore` covers `/target`, Android build outputs, `*.keystore`, `*.jks`,
  `.env`, `local.properties`, bench raw output, generated archive fixtures **(verified tracked
  files: no ignored files tracked)**. Tracked binaries are the standard `gradle-wrapper.jar`
  (two copies), test fixture `.bin`, and prototype/UI JPEG/PNG assets; `node_modules` is not tracked.
  `git grep` found no secrets in the current tree (only a dummy PEM literal in a `rfa-net` unit
  test); git history was not exhaustively scanned (**assumed clean for tracked tree only**).
- **Licensing**: no root `LICENSE` file exists (only `NOTICE`) **(verified)**. `NOTICE` carries MIT
  and the upstream `gelenmedya/rustyfiles` MIT notice; `UPSTREAM.md` records `rfa-nearby` file
  provenance; `crates/rfa-archive/LICENSE.upstream` exists. Upstream code is MIT with attribution
  retained. Slint is `GPL-3.0-only OR Slint-Royalty-free-2.0 OR Slint-Software-3.0`; owner chose
  Royalty-free 2.0 in `docs/gates/G1.md` and `deny.toml` allows `LicenseRef-Slint-Royalty-free-2.0`;
  terms/attribution still need owner/legal review before release (`docs/wp/WP-1.md`) **(verified
  docs; legal terms assumed)**. `deny.toml` ignores four RustSec advisories with reasons
  (`RUSTSEC-2025-0141` bincode 1.3, `RUSTSEC-2026-0002`, `RUSTSEC-2026-0253`, `RUSTSEC-2026-0543`)
  and sets `multiple-versions = "warn"`; `cargo deny check` was not run in this session
  **(verified config)**. `Cargo.lock` has 820 packages and 66 duplicated crate names, e.g. `jni`
  0.21.1/0.22.5, `bincode` 1.3.3/2.0.1, `thiserror` 1/2, `lzma-rust2` 0.23/0.25, `ndk` 0.8/0.9,
  `android-activity` 0.5.2/0.6.2, `getrandom` 0.2/0.3/0.4 **(verified by script over Cargo.lock)**.
- **Docs vs tree drift**: README claims WP-0..WP-13 implemented and "545 workspace tests passed";
  the tree has 581 `#[test]` markers and 12 `#[ignore]` markers, not run in this session
  **(verified counts)**. `docs/wp/WP-9.md` says "merge ready" but also says the UI is deliberately
  not wired to live engines. `docs/refactoring/README.md` still says DORMANT while this Stage 1 was
  delegated; README was left unchanged per Stage 1 scope.

## 2. Rust: crate graph, state, threads, cancellation, errors, panics, unsafe, deps

### 2.1 Crate graph and entry points

Path-dependency graph from `cargo metadata --no-deps` **(verified)**:

```mermaid
flowchart LR
  API[rfa-api]
  CORE[rfa-core] --> API
  FS[rfa-fs] --> API
  OPS[rfa-ops] --> API
  ARCH[rfa-archive] --> API
  THUMB[rfa-thumb] --> API
  INDEX[rfa-index] --> API
  INDEX --> FS
  PREV[rfa-preview] --> API
  PREV --> ARCH
  NEAR[rfa-nearby] --> API
  NET[rfa-net] --> API
  NET -. optional net feature .-> AND[rfa-android]
  AND --> API
  MOCK[rfa-mock] --> API
  UI[rfa-ui] -. no path dependencies .-> NONE[Slint + regex only]
```

- `rfa-ui` declares **no** dependency on `rfa-api`, `rfa-core`, `rfa-fs`, `rfa-ops`,
  `rfa-archive`, `rfa-thumb`, `rfa-index`, `rfa-preview`, `rfa-nearby`, `rfa-net` or `rfa-android`
  (`crates/rfa-ui/Cargo.toml`; `cargo metadata` output) **(verified)**. Its only entry point is the
  desktop binary `rustyfiles` (`crates/rfa-ui/src/main.rs`, `app::run_app`); `store.rs::AppState::seeded()`
  builds deterministic in-memory data. The Android dependency
  `slint` feature `backend-android-activity-06` is declared but the Gradle app builds no `rfa-ui`
  target **(verified)**.
- `rfa-android` is a `cdylib`/`rlib` with `JNI_OnLoad` plus `Java_dev_rustyfiles_android_Bridge_*`
  exports **(verified)**. The APK's `MainActivity.java` only calls `Bridge.nativeSelfTest()` and puts
  the returned text in a `TextView` **(verified)**. There is no engine/app crate connecting the
  libraries to either UI.
- `rfa-net` depends on `rfa-android` when `net` is enabled (`crates/rfa-net/Cargo.toml`), i.e. a
  platform-neutral domain crate points at the Android adapter **(verified)**. `rfa-net` also uses
  `rfa-api` non-optionally at `4c5fbaf` (fixed to optional behind `net` on `rust-rewrite`).

### 2.2 Feature flags

- `rfa-net`: `default = []`, `net` enables `russh`, `russh-sftp`, `suppaftp`, `tokio`, etc.
  **(verified)**. Feature-off exports only `NET_FEATURE_ENABLED = false`; feature-on modules are
  gated in `crates/rfa-net/src/lib.rs`.
- `rfa-index`: `[features] persist = []` with comment "default: on", but no `default` key and **no
  `cfg(feature = "persist")` anywhere** in `src/`; persistence is always compiled **(verified
  grep)**. Dead feature declaration.
- `rfa-ui`: `desktop = ["slint/backend-winit", ...]` is declared but not referenced in code
  (`grep` only finds `Cargo.toml:20`); host target-specific dependencies already enable those
  Slint features unconditionally **(verified)**. Redundant/dead feature.
- `rfa-ui` `[profile.release]` ignored by Cargo as noted above **(verified)**.

### 2.3 Global state and singleton hazards

- `rfa-core/src/sort.rs:50-63`: `static COLLATOR: OnceLock<Arc<dyn CharCollator>>` and
  `static TURKISH: AtomicBool` — process-wide collation configuration, not per-arena **(verified)**.
- `rfa-archive/src/tr.rs:14`: `static TRANSLATOR: OnceLock<fn(&'static str) -> &'static str>`;
  `names.rs:15` `OnceLock<u32>` code page cache; `edit.rs:348`, `convert.rs:752`, `volume.rs:482`
  `Atomic*` sequence/counter statics **(verified)**.
- `rfa-android`: `VM: OnceLock<JavaVM>`, `BRIDGE_CLASS: OnceLock<Mutex<Option<TrackedGlobalRef>>>`
  (`jni_backend.rs:30-36`), `GLOBAL_EVENTS: OnceLock<Arc<EventBus>>` (`events.rs:69`),
  `CALLBACKS: OnceLock<Mutex<Vec<...>>>` (`callbacks.rs:14`), `GLOBAL_REFS` counters
  (`global_ref.rs:58`) **(verified)**.
- Java shim: static `Activity activity`, static `HashMap<Long, Cursor> SESSIONS`, static
  `long nextSession = 1`, static `EditText capture`, static `boolean forwarding`, static multicast
  lock in `android/app/src/main/java/dev/rustyfiles/android/Bridge.java:24-31` **(verified)**.
  `SESSIONS`/`nextSession` are accessed from JNI worker threads without synchronization — see
  **SEC-1** in bugs.
- `rfa-ui`: one `Rc<RefCell<AppState>>` per `AppWindow` in `app.rs::bind_app` (single UI thread)
  **(verified)**.
- `rfa-nearby` keeps all state in its `Inner` struct (no globals) **(verified grep)**; `rfa-net`,
  `rfa-index`, `rfa-thumb`, `rfa-fs`, `rfa-ops`, `rfa-preview` have no process-global mutable
  state beyond their instances **(verified grep)**.

### 2.4 Threads, async, channels and locks

- **rfa-core**: `ListingPipeline` owns `Arc<RwLock<EntryArena>>`, `Mutex<Option<ActiveJob>>`, and
  spawns one `rfa-list-<generation>` thread per navigation (`pipeline.rs:28-150`). `current.lock()`
  uses `.expect("pipeline mutex poisoned")` (line 102). `ArenaSink`/`send_event` uses a bounded
  event channel with cancel polling (`sink.rs:25-50`) **(verified)**. `SnapshotCache` uses
  `Mutex<CacheInner>` and writes temp + rename (`snapshot.rs:536-565`) **(verified)**.
- **rfa-fs**: `DirectFs::list` spawns a scoped metadata worker thread and a bounded
  `sync_channel(4)` (`direct.rs:236-300`); cancellation path has a deadlock hazard (see **BUG-2**).
  `watch.rs` spawns a thread and uses `libc::inotify_init1`/`eventfd`/`poll` (`watch.rs:398-560`)
  **(verified)**. `SafFs` does blocking bridge calls on caller thread; `FdGuard` closes fds on Drop
  (`saf.rs:264-296`).
- **rfa-ops**: `OperationsEngine::run_job` spawns a job thread and, when a `JobHost` is present, a
  progress-forwarding thread per job (`lib.rs:89-145`); bounded `crossbeam_channel(100)` progress
  (`operations.rs:30`, `progress.rs`). `JobHandle::cancel` sets state `Cancelled`, but the job thread
  later sets `Failed`/`Completed`, overwriting it (`operations.rs:86-95`; `lib.rs:130-137`) — see
  **BUG-7**. Locks are `Mutex` with `.unwrap()` throughout `journal.rs`, `progress.rs`, `trash.rs`,
  `operations.rs`; poisoning panics on next access.
- **rfa-thumb**: worker pool spawns N std threads (default 2) with bounded channels, coalesces
  requests, uses `Mutex` LRU/memory/disk caches; locks use `.unwrap()` in `cache_mem.rs`,
  `cache_disk.rs`, `worker.rs`, `low_memory.rs` **(verified grep)**. `WorkerPoolConfig::default()`
  calls `DiskCache::new(...).unwrap()` (`worker.rs:40`) — panic if cache dir/init fails.
- **rfa-index**: `IndexManager`/`Crawler` use `parking_lot::RwLock`/`Mutex`; crawler thread spawn
  uses `.expect("Failed to spawn crawler thread")` (`crawl.rs:217`); search results channel via
  `crossbeam-channel` **(verified)**.
- **rfa-nearby**: `tokio` multi-thread runtime with 2 workers (`lib.rs:210-216`), quinn/rustls
  async tasks, mDNS via `mdns-sd` thread, `std::sync::Mutex` with poison recovery
  (`unwrap_or_else(|e| e.into_inner())`) throughout `lib.rs`/`transfer.rs` **(verified)**.
- **rfa-net**: every `FsBackend` method constructs a new `tokio` current-thread runtime and calls
  `block_on` (`backend.rs:288-440`) **(verified)**. `SftpBackend`/`FtpBackend` open a connection per
  operation; `open_read` downloads the whole remote file into `Vec<u8>` (`sftp.rs:416-420`,
  `ftp.rs:416-420`; `ftp.rs:327` `read_to_end`) **(verified)**. Cancellation is checked before start
  and between listed entries, not during `stat`/`open_read` (`sftp.rs:147-170`, `ftp.rs:104-125`).
- **rfa-android**: every JNI call uses `attached()` (`jni_backend.rs:45-52`), which attaches the
  current thread per call; `call_static_raw` creates local Java string refs per call and holds no
  lock during the call **(verified)**. Java `Bridge.job*` calls `activity.startForegroundService`
  on every progress update **(verified)**.
- **rfa-fs `DirectFs`** creates no global threads; **rfa-archive** uses worker pools in
  `parwrite.rs`/`zipwrite.rs`/`pardeflate.rs` with `Condvar`/`Mutex` and `.unwrap()`s
  **(verified)**.

### 2.5 Cancellation

`CancelToken` is an `Arc<AtomicBool>` (`rfa-api/src/cancel.rs`) checked in `DirectFs::list`/
`fill_metadata`, `rfa-core` pipeline/sink, `rfa-archive` extraction callbacks, `rfa-thumb` worker
loops, `rfa-ops` copy/move/delete/trash loops, and `rfa-net` list/connect. Gaps: the `DirectFs`
metadata deadlock on cancel; `rfa-net` `stat`/`open_read` have no cancel token; `rfa-android` SAF
listing cancel is checked between pages in `AndroidBridge::list_children` (`bridge.rs:78-108`)
**(verified)**.

### 2.6 Error types and propagation

- `rfa-api::FsError` (frozen enum) is the shared storage error **(verified)**.
- `rfa-fs::error` maps errno/SAF messages to `FsError`; `SafFs` wraps bridge errors with
  `map_saf_error` **(verified)**.
- `rfa-ops`: `OpError` (`thiserror`) wraps `FsError`, `ConflictError`, `TrashError`,
  `JournalError`; `OperationsEngine` job thread only stores `JobState`, discards the actual
  `OpError` (no error on `JobHandle`) **(verified)**.
- `rfa-archive`: `anyhow::Result` at public API plus `Cancelled`/`PasswordError` types; `rfa-preview`
  maps to `PreviewError`; `rfa-index` has `PersistError`/`SearchStats`; `rfa-net` has `NetError`;
  `rfa-thumb` has `DecodeError`/`DiskCacheError`/`WorkerPoolError`; `rfa-nearby` `NearbyError`;
  `rfa-core` `SnapshotError` **(verified)**. Cross-crate error vocabulary is therefore mixed
  (`FsError`, `OpError`, `anyhow`, per-crate enums) — target design keeps domain errors typed and
  maps at the application boundary.
- **Panic strategy**: no root `[profile.release]`, so workspace release uses Cargo defaults
  (`panic = "unwind"`, no LTO/strip) while `rfa-ui`'s abort profile is ignored **(verified)**.
  `EventBus::emit` uses `std::panic::catch_unwind` (`rfa-android/src/events.rs:45-60`), which cannot
  catch under `panic=abort` if a proposed release profile is ever applied **(verified)**. All JNI
  `extern "system"` exports lack a `catch_unwind` guard; a Rust panic crossing a non-unwind ABI
  aborts the process rather than unwinding **(verified code; Rust ABI behavior assumed per
  toolchain)**. See **BUG-6**.

### 2.7 Panics / `unwrap` / `expect` before `#[cfg(test)]`

Counts exclude code after the first `#[cfg(test)]` in each file; full-file grep counts are much
higher (e.g. `rfa-archive/src/lib.rs` has 453 matches including a ~3000-line test module).
Verified production-side hotspots:

- `rfa-thumb/src/cache_disk.rs`: `SystemTime::duration_since(UNIX_EPOCH).unwrap()` (lines 65, 102,
  202) — panics if clock is before epoch; every `Mutex::lock().unwrap()` can panic after poison;
  `cache_mem.rs:76,98,...`, `worker.rs:40,118,206,241,272` same pattern; `media_bridge.rs:81`
  `from_raw(...).expect("Invalid bitmap dimensions")` (bitmap constructors preserve invariant
  **(assumed)**); `low_memory.rs:17-64` lock unwraps.
- `rfa-index/src/persist.rs`: `from_bytes` `.try_into().unwrap()` on header slices after a
  `>= 128` check (safe **(verified)**), but `load` slices `data[base..base+4]` with counts from the
  header **without bounds checks** (lines 364-440; `IndexHeader::validate` checks only magic/version/
  checksum, lines 201-221) — malformed file can panic or OOM; `index.rs:325-343` has the same
  unchecked slicing; `crawl.rs:455,714` `.unwrap()` on index lookups; `search.rs:155-251` unwraps
  on node lookups; `matchers.rs:306,343` unwrap on iterator results (non-empty invariant
  **(assumed)**).
- `rfa-ops`: `journal.rs` lock unwraps (`entries`, `dirty`, `persist_lock`), `operations.rs`
  lock unwraps (`JobHandle`), `trash.rs` lock unwraps (`cached_count`), `progress.rs` lock unwraps;
  `execute_*` return errors rather than panic mostly **(verified)**.
- `rfa-archive`: lib.rs production side has 7 matches, e.g. `unreachable!("not a stream format")`
  at line 808 and guarded `.unwrap()`s at 941, 976, 1068, 1109, 1143, 2707 (`self.file.as_mut()`);
  `own.rs`/`parwrite.rs`/`zipwrite.rs`/`edit.rs`/`iso.rs` lock unwraps, `parwrite.rs:137`
  `expect("writer thread")`, `volume.rs:303` `expect("part() leaves it open")`,
  `edit.rs:162` `expect("top registered above")` **(verified lines; reachability assumed
  guarded)**.
- `rfa-core`: `arena.rs:327` `expect("name arena overflow")`; `pipeline.rs:102`
  `expect("pipeline mutex poisoned")` **(verified)**.
- `rfa-ui`: `logic.rs:1177` `safe.unwrap()` after `if safe.is_none() { continue; }` (safe by
  construction) **(verified)**.
- `rfa-android`: `callbacks.rs` test-helper `CallbackRegistry` lock unwraps; production registry
  handles poison **(verified)**.
- `rfa-net`: `keystore.rs` fake-keystore lock unwraps; `sftp/ftp` tests unwrap **(verified)**.

### 2.8 Unsafe code

`#![forbid(unsafe_code)]` in `rfa-api`, `rfa-archive`, `rfa-core`, `rfa-index`, `rfa-mock`,
`rfa-net`, `rfa-ops`, `rfa-preview`, `rfa-thumb`; `rfa-ui` uses `#![deny(unsafe_code)]` because
Slint generated code emits `#[allow(unsafe_code)]`; `main.rs` forbids **(verified grep)**.

Actual unsafe is confined to **(verified)**:

- `crates/rfa-fs/src/saf.rs`: `FdGuard::drop` `close` (291), `pread` (320), `pwrite` (364), `fsync`
  (403).
- `crates/rfa-fs/src/watch.rs`: `eventfd` (126), `OwnedFd::from_raw_fd` (132), write eventfd (167),
  `inotify_init1` (400), `from_raw_fd` (406), `inotify_add_watch` (421), `poll` (483), `read` (497),
  parse inotify event (511).
- `crates/rfa-android/src/jni_backend.rs`: 9 `#[unsafe(no_mangle)]` attributes on JNI exports
  (lines 460, 468, 491, 502, 512, 531, 543, 555, 604). No `unsafe {}` blocks in `rfa-android`;
  `jni` crate safely wraps JNI calls.

Every `unsafe {}` block in `rfa-fs` has a nearby `// SAFETY:` comment by inspection **(verified)**.
Miri was not run (no command run; see BASELINE manual check). `OwnedFd` in `rfa-api` intentionally
has no `Drop`; the only production closer is `rfa-fs::FdGuard` **(verified)**.

### 2.9 Dependency notes

- Heavy/unusual dependencies: Slint 1.19.1 pinned (`rfa-ui`), `rarchive` 0.1 + `zip` 9.3 +
  `sevenz-rust2` 0.24 + `hadris-*` 3.0.0-rc.3 + `lzma-rust2` 0.25 + `zstd`/`bzip2` (`rfa-archive`);
  `quinn`/`rustls`/`ring`/`rcgen`/`mdns-sd`/`tokio` (`rfa-nearby`); `russh`/`suppaftp`/`tokio`/
  `rustls` behind `net` (`rfa-net`); `jni =0.21.1` (`rfa-android`) while Slint's Android backend
  brings another `jni` version in the lockfile **(verified manifests/lock)**.
- `deny.toml` allows a broad license list incl. `MPL-2.0`, `BSL-1.0`, `bzip2-1.0.6`,
  `LicenseRef-Slint-Royalty-free-2.0`; advisories ignored are documented; `cargo deny check` not
  run here **(verified config; pass historical only)**.

## 3. Boundary (JNI / NDK / native)

```mermaid
flowchart LR
  subgraph APK[Android APK]
    MA[MainActivity.java: TextView self-test]
    BR[Bridge.java: static JNI surface]
    JS[JobService.java: dataSync FGS]
    RP[RfaProvider.java: cache/shared provider]
  end
  MA --> BR
  BR -->|JNI / System.loadLibrary rfa_android| AND[rfa-android cdylib]
  AND --> JNI[JniBackend extern exports]
  JNI --> BRIDGE[AndroidBridge + Shell trait impls]
  BRIDGE --> API[rfa-api traits]
  AND -. no dependency .-> UI[rfa-ui Slint]
  UI -. not built by Gradle .-> APK
```

- **JNI surface**: `Bridge.java` declares `nativeInit`, `nativeOnLowMemory`, `nativeOnTreePicked`,
  `nativeOnTreeRevoked`, `nativeOnTextCommitted`, `nativeGlobalRefs`, `nativeSelfTest`; `nativeShutdown`
  is exported in Rust but not declared in Java (comment says tests/tools) **(verified)**.
  `Bridge.java` loads `librfa_android` in a static initializer **(verified)**.
- **Object lifetimes / refs**: `JNI_OnLoad` stores `JavaVM`; `nativeInit` stores one tracked global
  ref to `Bridge.class`; a second init drops the old ref; all other Java objects are local refs per
  call and die on return; `GLOBAL_REFS` counters expose live/create/delete counts; host tests
  cover `TrackedGlobalRef`/bridge logic but not a live JVM **(verified)**. `call_static_raw`
  allocates local Java strings in a `Vec<JObject>` per call without explicit `DeleteLocalRef`; arg
  count is at most 3, so no local-ref table overflow expected **(verified; assumed safe)**.
- **Thread attach**: `attached()` calls `JavaVM::attach_current_thread()` per JNI call and drops the
  attach guard afterward; class lookup cache is behind a `Mutex`; Java exception is cleared and
  mapped in `jni_call`/`take_java_exception`; `jstring_arg`/`nativeInit`/`nativeSelfTest` clear
  pending exceptions **(verified)**.
- **Data copied across boundary**: wire format is escaped TSV records with `D`/`M` page headers
  (`codec.rs`, `Bridge.java` `esc`/`rec`); volumes, SAF list pages/stat, strings, thumbnail JPEG
  bytes, and keystore credentials (stubbed) **(verified)**. The TSV grammar is duplicated by hand in
  Rust and Java (hidden coupling; target design keeps it in one documented codec with contract
  tests).
- **SAF contract mismatch (BUG-1)**: `SafFs::open_read` builds a `saf://tree/<tree>/doc/<doc>` string
  (`saf.rs:202-212`) and passes it to `SafBridge::open_fd`; `JniBackend::saf_open_fd` forwards the
  same string to Java `Bridge.safOpenFd(uri, mode)`, which calls
  `ContentResolver.openFileDescriptor(Uri.parse(uri), mode)` (`Bridge.java:91-95`). `saf://...` is
  not a `content://` document URI, so SAF reads fail on device **(verified by code inspection)**.
  Separately, Java `safListOpen/Page` never returns `COLUMN_DOCUMENT_ID` (`Bridge.java:62-80`);
  `SafFs::child_location` synthesises `<parent>/<name>` (`saf.rs:150-158`), which only matches
  hierarchical providers such as ExternalStorageProvider, not generic SAF trees
  **(verified; impact on non-hierarchical providers assumed)**. `SafFs::rename` only checks tree
  equality and passes `new_name` to `bridge.rename`, ignoring a different destination parent
  (`saf.rs:240-253`); Java `renameDocument` renames in place — moving between SAF directories
  silently renames in the source directory **(verified; BUG-9)**.
- **Java cursor sessions (SEC-1)**: `static final Map<Long, Cursor> SESSIONS = new HashMap<>()` and
  `static long nextSession` (`Bridge.java:28-29`) are read/written by `safListOpen/Page/Close`
  (`Bridge.java:62-81`) which are called from Rust worker threads via JNI; unsynchronized
  `HashMap`/non-atomic long are a data race/possible corruption or duplicate session IDs
  **(verified code; runtime failure race-dependent)**.
- **Keystore**: `NativeBackend::keystore_*` in `JniBackend` are explicit stubs returning
  `"not yet implemented"` (`jni_backend.rs:325-362`); Java `Bridge.java` has no keystore methods
  **(verified)**. `rfa-net::AndroidKeystore` therefore cannot persist credentials on device; host
  tests use `FakeKeystore` **(verified)**.
- **Native/NDK**: `TODO`-free build script `android/build-native.ps1` targets `arm64-v8a` and
  `x86_64`, platform 29, `cargo ndk ... build -p rfa-android` **(verified)**; no explicit 16 KB
  page linker/`useLegacyPackaging` configuration and no NDK version pin in the repo
  (`rust-toolchain.toml` only pins Rust) **(verified)**. `build-native.ps1` has no Linux path.

## 4. Android platform

- **Manifest** (`android/app/src/main/AndroidManifest.xml`): `MANAGE_EXTERNAL_STORAGE` (no
  `maxSdkVersion`), `READ_EXTERNAL_STORAGE` max 32, `WRITE_EXTERNAL_STORAGE` max 29,
  `FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_DATA_SYNC`, `POST_NOTIFICATIONS`, `INTERNET`,
  `ACCESS_WIFI_STATE`, `CHANGE_WIFI_MULTICAST_STATE`; application `allowBackup=false`,
  `requestLegacyExternalStorage=true`, `supportsRtl`; `MainActivity` exported with launcher intent
  and a broad `configChanges` list; `JobService` exported=false `foregroundServiceType="dataSync"`;
  `RfaProvider` exported=false `grantUriPermissions=true` with `FILE_PROVIDER_PATHS` meta-data
  **(verified)**. `POST_NOTIFICATIONS` is never requested at runtime (no permission request code in
  `MainActivity.java`/`Bridge.java`) **(verified)**.
- **Activity lifecycle**: `MainActivity extends Activity`; `onCreate` calls `Bridge.attach(this)`
  and sets a `TextView` from `Bridge.nativeSelfTest()`; `onTrimMemory`/`onLowMemory` forward to
  `Bridge.lowMemory()`; `onActivityResult` forwards tree picker result **(verified)**. No
  `onSaveInstanceState`/restore, no `onDestroy` detach/release; static `activity` holds the Activity
  for process lifetime; process death recreates and reattaches (state lost, self-test recomputed);
  `configChanges` suppresses recreation for rotation/size/density/uiMode but not all cases
  **(verified manifest/code; lifecycle behavior assumed not device-tested)**.
- **Storage access**: all-files check via `Build.VERSION.SDK_INT < 30 || isExternalStorageManager()`
  (`Bridge.java:139`); settings intent; SAF picker `ACTION_OPEN_DOCUMENT_TREE` with persistable
  flags (`Bridge.java:142-147`); persisted URI enumeration/validation/release
  (`Bridge.java:148-166`); `onTreeResult` fallback to read-only permission on `SecurityException`
  (`Bridge.java:41-48`). `releaseTreeGrant` always passes read+write flags; if only read was
  granted it catches `SecurityException` and returns false without releasing **(verified; minor)**.
  Rust `Shell::access_state` filters revoked grants and emits events **(verified)**.
- **Foreground service**: `JobService` creates channel `jobs`, on every `onStartCommand` builds a
  notification and calls `startForeground(1, ..., FOREGROUND_SERVICE_TYPE_DATA_SYNC)`, stops on
  `ACTION_FINISH`, returns `START_NOT_STICKY` **(verified)**. No `onTimeout(int, int)` override
  (Android 15+ `dataSync` 6h/24h limit can trigger `ForegroundServiceStartNotAllowedException` /
  timeout failure), starts FGS from every progress update (`Bridge.java:121-129`), no job
  persistence/resume, fixed notification id, no runtime notification permission **(verified)**.
  `OperationsEngine` wires `JobHost` only if caller supplies one; no app code constructs the engine.
- **RfaProvider**: custom `ContentProvider`, resolves only direct children of
  `cache/shared` with canonical-parent check and file check; `openFile` calls
  `ParcelFileDescriptor.open(resolve(uri), ParcelFileDescriptor.parseMode(mode))` — accepts
  non-read modes despite "read-only" comment **(verified)**; `getType` by extension; manifest
  declares `FILE_PROVIDER_PATHS` meta-data even though custom provider ignores it. `Bridge.sharedUri`
  also restricts to `cache/shared` **(verified)**, but no code in the tree copies files into
  `cache/shared` (preview external handoff is classified only) **(verified grep)**.
- **Keyboard/clipboard/multicast/share**: Java shim methods exist for all ShellBackend methods
  (`Bridge.java`), hidden `EditText` capture attached on keyboardShow, clipboard get/set, share/open
  chooser, multicast lock acquire/release **(verified)**; no app code subscribes to
  `global_events()` or creates `Shell` in the APK; compile-only per WP-8 note **(verified)**.
- **Gradle/packaging** (`android/build.gradle.kts`, `app/build.gradle.kts`, wrapper 8.11.1, AGP
  8.7.3): `namespace`/`applicationId dev.rustyfiles.android`, `compileSdk 35`, `minSdk 29`,
  `targetSdk 35`, versionCode 1/versionName `0.1.0-wp8`, ABIs `arm64-v8a`, `x86_64`, Java 17,
  `isMinifyEnabled=false` for both build types, release **uses `signingConfigs.getByName("debug")`**,
  `lint { abortOnError = false }` **(verified)**. No R8/ProGuard keep rules because R8 is off; no
  `ndk.debugSymbolLevel`; no `useLegacyPackaging`/16 KB check; no Kotlin; no `cargo-ndk` Gradle
  integration; no AAB/release signing config; `jniLibs` directory gitignored and manually populated
  **(verified)**.

## 5. Structure: god files, responsibilities, duplication, dead code

### 5.1 God files / large modules (line counts verified)

| File | Lines | Notes |
|------|-------|-------|
| `crates/rfa-archive/src/lib.rs` | 5978 | ~3000 production + ~2977 tests (`#[cfg(test)]` at 3001); mixes format dispatch, listing, extraction, compression, stream open, conversion, limits |
| `crates/rfa-archive/src/edit.rs` | 1663 | in-place archive editing |
| `crates/rfa-archive/src/zipwrite.rs` | 1166 | parallel ZIP writer |
| `crates/rfa-archive/src/convert.rs` | 1059 | archive conversion |
| `crates/rfa-ui/src/logic.rs` | 1591 | pure UI logic incl. archive path handling, dates, hex, bulk rename |
| `crates/rfa-ui/src/seed.rs` | 1536 | deterministic in-memory dataset |
| `crates/rfa-ui/src/ops.rs` | 1416 | in-memory clone of copy/move/trash/archive/undo semantics |
| `crates/rfa-ui/src/vm.rs` | 1366 | `AppState` → Slint `AppVm` |
| `crates/rfa-ui/src/store.rs` | 1345 | `AppState` + all action dispatch |
| `crates/rfa-ui/src/model.rs` | 896 | UI domain/model structs |
| `crates/rfa-ui/ui/*.slint` | 8074 total | 17 files, largest `browser.slint` 1637, `modals.slint` 1016 |
| `crates/rfa-ops/src/operations.rs` | 1494 | copy/move/delete/trash/rename/mkdir/undo/redo/actions; mixes backend and `std::fs` |
| `crates/rfa-ops/src/journal.rs` | 719 | journal + duplicate undo/redo action builders |
| `crates/rfa-ops/src/trash.rs` | 494 | `std::fs` trash |
| `crates/rfa-nearby/src/transfer.rs` | 1421 | QUIC transfer state machine |
| `crates/rfa-nearby/src/lib.rs` | 1085 | facade + Inner state |
| `crates/rfa-index/src/crawl.rs` | 756 | crawler/watcher |
| `crates/rfa-thumb/src/cache_disk.rs` | 743 | disk cache |
| `crates/rfa-android/src/jni_backend.rs` | 617 | JNI exports + `JniBackend` + `ShellBackend` |
| `crates/rfa-fs/src/watch.rs` | 604 | inotify/poll watcher |
| `crates/rfa-mock/src/synthetic.rs` | 455 | synthetic fixtures |

### 5.2 Mixed responsibilities / hidden coupling / duplication

- **rfa-ui owns presentation + application state + domain operations + seed data** (`store.rs`,
  `ops.rs`, `seed.rs`, `model.rs`, `vm.rs`) and duplicates operation semantics that also exist in
  `rfa-ops`/`rfa-archive` (conflict policies, trash restore, compress/extract, undo/redo) in a
  string-id node graph **(verified)**. It has no dependency on engine crates, so it cannot represent
  real backends yet. `rfa-ui::ops::ConflictPolicy` and `rfa-ops::conflict::ConflictPolicy` are
  separate implementations with separate semantics.
- **rfa-ops mixes backend-neutral logic with host `std::fs`**: `conflict.rs::resolve_conflict`
  uses `Path::exists`/`std::fs::metadata`/`remove_dir_all`/`remove_file` (`conflict.rs:9-48`);
  `trash.rs` uses `std::fs::rename`/`read`/`remove_*`; `same_volume` uses `std::fs::metadata`
  (`operations.rs:150-176`); `execute_undo`/`execute_redo` reconstruct `Location` with hardcoded
  `BackendId(1)` (`operations.rs:1235-1342`) — multi-backend/SAF undo and trash are not supported
  **(verified)**. `operations.rs` also contains **duplicate copies** of `create_undo_action`/
  `create_redo_action` (lines 1038-1218) while `journal.rs` defines the exported ones and
  `lib.rs` re-exports `journal::*`; the `operations.rs` copies are marked `#[allow(dead_code)]`
  **(verified dead duplicate)**.
- **rfa-archive**: one 3000-line production file for all archive formats/dispatch; helper logic
  (`sanitize`, unique path, extraction loop) is intertwined with format cases; `convert.rs`,
  `edit.rs`, `zipwrite.rs` share writer logic duplicating some stream handling; `unreachable!` at
  `lib.rs:808` sits in format dispatch **(verified)**.
- **rfa-android**: `jni_backend.rs` combines JNI export ABI, Java exception mapping, `NativeBackend`
  capability implementation, `ShellBackend` implementation, self-test formatting; `bridge.rs`,
  `shell.rs`, `events.rs`, `callbacks.rs`, `codec.rs` are otherwise cleanly separated and
  host-testable **(verified)**. Hidden protocol coupling with `Bridge.java` (TSV escaping, SAF
  pseudo-URI, native method names) has no cross-language contract test.
- **rfa-fs**: `DirectFs`, `SafFs`, `Volumes`, `watch` are separated; `validate_name` in
  `rfa-fs/src/util.rs` duplicates `rfa-ops/src/conflict.rs::validate_name` **(verified)**.
- **No Cargo dependency cycles** among path deps **(verified by metadata)**; the only wrong-way
  edge is `rfa-net -> rfa-android` (optional). `rfa-preview -> rfa-archive` is a domain-to-domain
  dependency (acceptable, keep). `rfa-index -> rfa-fs` is domain-to-domain for watcher/listing.
- **Dead-code candidates (checked JNI/reflection/Codegen before calling dead)**:
  - Duplicate `operations.rs::create_undo_action` / `create_redo_action` — dead, not re-exported
    **(verified)**: removal candidate in `rfa-ops` phase.
  - `rfa-index` `persist` feature and `rfa-ui` `desktop` feature — declared, unused **(verified)**:
    cleanup candidates.
  - Android `JobService`/`RfaProvider`/`Bridge` methods are referenced by manifest/Java/native
    method names: **not dead**; keep. `Bridge.nativeShutdown` has no Java declaration but is a JNI
    export intended for tools/tests; keep unless owner confirms no external use (JNI discovery is
    name-based).
  - `rfa-android` `CallbackRegistry`, `RefLease`, `Shell` helpers, `GlobalRef` accounting are
    test/tooling APIs not called by the Android app yet; not provably dead (public API). `rfa-android`
    `AndroidBridge` methods are used by JNI tests.
  - `rfa-ui` assets/slint modules are referenced by `app.slint`/assets includes; not dead without
    compiling Slint (assumed).
  - `ci/` duplicate YAMLs unused by GitHub Actions (**verified**; removal candidate after owner
    confirms no external use).
  - `prototype/` (React/Vite prototype + duplicated ~13 MB assets), `spikes/`, `bench/` (separate
    Cargo workspace), `tools/`, `design/` are reference/dev tooling; not linked into app. Do not
    delete without owner approval.

## 6. Feature status (evidence required)

Status meaning: **implemented** = end-to-end usable on a supported target with tests; **partial** =
some layers exist but integration/device validation or required behavior is missing; **stubbed** =
surface exists but core behavior returns placeholder/error; **spec only** = docs/UI mock only.
On this repository snapshot the Android APK is a JNI self-test `TextView`; the desktop `rfa-ui`
is an in-memory seeded demo; library crates are host-tested but not connected to either.

| Feature | Status | Evidence (file:symbol) | Notes |
|---|---|---|---|
| Home with category shortcuts | partial | `crates/rfa-ui/ui/home.slint`; `rfa-ui/src/seed.rs:150 initial_nodes`; `store.rs AppState::seeded` | UI + seeded categories only; no live storage/engine wiring; not visible in Android APK |
| My Files / Folder Browser | partial | `rfa-fs/src/direct.rs DirectFs`, `saf.rs SafFs`, `crates/rfa-core/src/pipeline.rs ListingPipeline`, `rfa-ui/ui/browser.slint` | Backends/pipeline implemented + host tests; UI uses seeded `FsNode`s; Android `MainActivity.java` shows self-test `TextView`; no wiring |
| Favorites | stubbed (persistence spec only) | `rfa-ui/src/model.rs`/`store.rs` `pinned_ids`; no backend/persist crate code | In-memory UI state only; no persistence, no engine backend |
| Big Files | partial (UI in-memory only) | `rfa-ui/src/logic.rs` big-files helpers; `seed.rs` | In-memory computation over seeded nodes; no streaming disk scan engine, no wiring |
| Transfers (copy/move/delete/rename/mkdir) | partial | `rfa-ops/src/operations.rs copy/move_op/delete/rename/mkdir`; `rfa-ops/src/lib.rs OperationsEngine`; `rfa-ui/src/ops.rs`; `JobService.java` | Engine host-tested; critical data-loss bug **DL-1**; trash/conflict use `std::fs` (direct only); UI demo duplicates logic; not wired; no device test |
| Transfers (Ferry nearby) | partial | `crates/rfa-nearby/src/lib.rs Nearby`, `transfer.rs`, `tls.rs`, `trust.rs`, loopback tests `tests/loopback.rs` | Upstream port + host loopback tests; Android hooks only via `Platform`/`JobHost` traits; no app wiring; mDNS/FGS compile-only; Android UI ferry seeded only |
| Transfers (SFTP/FTP network) | partial / stubbed subsystems | `rfa-net/src/sftp.rs`, `ftp.rs`, `backend.rs`, `keystore.rs`; `docs/wp/WP-13.md` | Feature-gated `net` default off; read/list/stat/rename/remove/mkdir wired; writes return Unsupported; pubkey/FTPS return explicit Unsupported; Android keystore stubs; runtime per call; no live server/device tests; not wired to UI |
| Trash | partial | `rfa-ops/src/trash.rs Trash`; `rfa-ui/src/ops.rs trash_nodes/restore_trashed_nodes`; `rfa-ui/ui` trash view | Host tests; custom `.Trash-<uid>` JSON not freedesktop spec (despite doc claim); direct `std::fs` only, SAF unsupported; no 30-day purge; restore no-replace race (**BUG-4**); UI demo seeded |
| Settings | partial | `rfa-ui/src/model.rs AppSettings`, `settings.slint`, `store.rs dispatch` | In-memory only; no settings persistence layer; name-index consent in docs/design only |
| Undo / Redo journal | partial | `rfa-ops/src/journal.rs Journal`, `operations.rs create_undo_action/execute_undo`; `rfa-ui/src/store.rs` undo_stack | Host tests incl. persist/reload/kill recover; journal hardcodes `BackendId(1)` on undo; delete undo needs `trash_id` never set; copy-undo deletes destination without restoring replaced original (**BUG-5**); cross-instance journal merge missing |
| Archives (browse/extract/compress/convert/edit) | partial | `rfa-archive/src/lib.rs` (`list`, `extract`, `compress`, `convert`, `open_entry_with_limits`), `edit.rs`, `zipwrite.rs`; `archive_tests.rs`; `rfa-ui/src/ops.rs compress_nodes/extract_archive` | Library host-tested incl. zip-slip/symlink destination tests; split volume writer not wired; large entry open buffers; UI demo in-memory; not wired; no device perf |
| Quick preview | partial | `rfa-preview/src/{lib,text,image_view,encoding,highlight}.rs`; WP-11 tests; `rfa-ui/ui/preview.slint` | Library host-tested (bounded text/image, archive summary, external handoff classification); Android `RfaProvider` not wired/no copy into cache/shared; UI preview seeded; no device memory numbers |
| Thumbnails | partial / stubbed media | `rfa-thumb/src/worker.rs WorkerPool`, `decode.rs`, `cache_mem.rs`, `cache_disk.rs`, `placeholder.rs`; `media_bridge.rs MediaBridgeExt` (trait only) | Image decode/caches/worker host-tested; video/audio/APK extraction is a trait with no implementation (WP-6 gap); panics/lock unwraps; not wired |
| Search / name index | partial | `rfa-index/src/{index,search,matchers,crawl,persist,watcher}.rs`; `rfa-ui/src/logic.rs` search over seeded nodes | Host tests + property tests; persistence roots placeholder; no bounds validation on load (**BUG-3**); not wired to UI/device; index default-off consent is design only |
| SAF / all-files permissions | partial | `rfa-android/src/shell.rs Shell`, `Bridge.java` permission/picker methods, `AndroidManifest.xml` | Host-tested shell logic with fake backend; Java shim compile-only; no UI onboarding; all-files Play declaration deferred (G1.6); SAF read/ID/rename contract bugs (**BUG-1**, **BUG-9**) |
| Android UI shell | stubbed on Android | `MainActivity.java` (`TextView` + `Bridge.nativeSelfTest()`), `crates/rfa-ui` Slint UI | Slint UI is desktop-only in current Gradle build; `rfa-ui` not packaged; `MainActivity` comment says "WP-8 harness; WP-9 replaces this" |
| Background jobs / notifications | partial | `JobService.java`, `Bridge.java jobStarted/Progress/Finished`, `rfa-ops/src/lib.rs run_job` | FGS + notification code exists; no app creates OperationsEngine/JobHost; no `onTimeout`; startForeground on every progress; compile-only |
| Favorites/trash/settings persistence | spec only on Android | `rfa-ui/src/store.rs` in-memory; no datastore/preferences path | Nothing persisted across app restarts in Android shell; journal/trash/index only exist in library APIs |

> **Post-audit note:** DL-1 was fixed separately after this audit on `rust-rewrite` commit `4590a4c` with regression tests; all other findings below remain open at this snapshot.

## 7. Bugs logged separately (no fixes applied in Stage 1)

Per MASTER_PROMPT rule 6 these are reported immediately and must be handled outside normal refactor
phases. **DL-1 is a data-loss bug.** Details and severity are also in `RISKS.md`.

| ID | Severity | Status | Summary / evidence |
|---|---|---|---|
| **DL-1** | **Critical data loss** | **verified by code inspection; not executed** | Cross-volume move with `ConflictPolicy::Skip` (and mis-verification for `KeepBoth`) can delete the source without copying it. `move_op` calls `copy_file(..., conflict_policy)` (`rfa-ops/src/operations.rs:827`); when destination exists + Skip, `copy_file` returns `Ok(0)` (`operations.rs:328-340`) and `copy_dir` returns `Ok(0)` via resolver (`operations.rs:615-630`); verification then stats the pre-existing `destination` (`operations.rs:831-842`), not the staged/actual output; for a directory `dest_meta.kind == Kind::Dir` always passes, and for a file a same-size existing destination passes, then `remove_tree`/`backend.remove` deletes the source (`operations.rs:844-848`). KeepBoth verifies the original `destination` too. **Stop before shipping; fix separately with regression tests.** |
| **SEC-1** | High (concurrency/crash) | **verified by code inspection** | `Bridge.java` static `HashMap<Long, Cursor> SESSIONS` and non-atomic `nextSession` accessed from JNI worker threads without synchronization (`Bridge.java:28-29,62-81`) — data race, cursor leak/corruption/duplicate ids. |
| **DL-2** | High (data loss on undo) | **verified by code inspection** | Undo of `Copy` is `UndoAction::Delete { destination }` (`operations.rs:1040-1052`) and deletes the destination; if the copy used Replace over an existing file (staged swap on disk), undo deletes the new file and does not restore the overwritten original. `execute_undo` also hardcodes `BackendId(1)` (`operations.rs:1235-1272`). |
| **BUG-1** | High (SAF broken) | **verified by code inspection; device assumed** | `SafFs::open_read` passes `saf://...` pseudo-URI to `SafBridge::open_fd` (`rfa-fs/src/saf.rs:202-212`); JNI `safOpenFd` passes it to `ContentResolver.openFileDescriptor(Uri.parse(uri), mode)` (`Bridge.java:91-95`), which expects a `content://` document URI. Also list pages omit `COLUMN_DOCUMENT_ID`, and `child_location` synthesises hierarchical `<parent>/<name>` ids (`saf.rs:150-158`), failing on non-hierarchical SAF providers. |
| **BUG-2** | High (hang/ANR) | **verified by code inspection; timing assumed** | `DirectFs::fill_metadata` receiver can return `Err(Cancelled)` while worker is blocked on `tx.send(batch)` in a bounded `sync_channel(4)` (`rfa-fs/src/direct.rs:245-300`); `rx` lives in the outer function until `thread::scope` returns, and scope waits for the blocked worker → deadlock when a cancelled listing has enough entries to fill the channel (≳1280 entries). |
| **BUG-3** | High (panic/OOM on corrupt index) | **verified by code inspection** | `IndexHeader::validate` checks only magic/version/checksum (`rfa-index/src/persist.rs:201-221`); `IndexPersistence::load`/`OwnedNameIndex::load` slice `data[base..]` using unchecked `entry_count`/`name_count`/`names_bytes` and `Vec::with_capacity(entry_count)` (`persist.rs:364-440`; `index.rs:300-360`) → panic/abort or huge allocation on malformed local index file. |
| **BUG-4** | Medium/High (silent overwrite race) | **verified by code inspection; race assumed** | `Trash::restore` uses `original_path.exists()` / `generate_unique_name` then `fs::rename` (`rfa-ops/src/trash.rs:243-268`); on Unix rename replaces an existing target created between check and rename, and `exists()` follows symlinks (broken symlink treated as absent). Violates "restore must never silently overwrite"; needs no-replace syscall/hardened check. Trash also uses `std::fs` only (SAF unsupported) and JSON `.trashinfo`, not freedesktop spec. |
| **BUG-5** | Medium | **verified by code inspection** | Delete journal entries never set `trash_id`, so `create_undo_action` for `OpType::Delete` always errors "delete has no trash ID" (`journal.rs`/`operations.rs:1079-1098`); `execute_undo` hardcodes `BackendId(1)`. Job cancellation state overwritten to `Failed`/`Completed` by job thread (`operations.rs:86-95`, `lib.rs:130-137`); job errors are not surfaced to caller. |
| **BUG-6** | Medium/High (crash boundary) | **verified by code inspection** | JNI `extern "system"` exports in `rfa-android/src/jni_backend.rs:460-617` have no `catch_unwind`; a panic aborts the process across the foreign boundary. `EventBus::emit` relies on `catch_unwind` (`events.rs:45-60`), ineffective if `panic=abort` (proposed `bench/release-profile.toml`) — currently release is unwind at `4c5fbaf` only because `rfa-ui`'s abort profile is ignored. |
| **BUG-7** | Medium | **verified** | `SafFs::rename` ignores destination parent and never uses the returned new URI (`saf.rs:240-253`); moving between folders on SAF silently renames in the source parent and reports success. `Bridge.releaseTreeGrant` passes read+write flags even for read-only grants, failing to release them (`Bridge.java:163-166`). `RfaProvider.openFile` accepts arbitrary `parseMode(mode)` although documented read-only (`RfaProvider.java:26-28`). |
| **BUG-8** | Medium (memory/perf) | **verified** | `rfa-net` `open_read` buffers whole remote file in memory (`sftp.rs:416-420`, `ftp.rs:416-420`, `ftp.rs:327`); constructs a new tokio runtime per FsBackend call (`rfa-net/src/backend.rs:294-438`); Android keystore stubs make `AndroidKeystore` unusable on device (`jni_backend.rs:325-362`); `rfa-net` depends on `rfa-android` (wrong direction). |
| **BUG-9** | Medium | **verified** | `rfa-index` `save` uses `File::create` directly (non-atomic) and re-opens/reads the file while the writer is still open to compute checksum (`persist.rs:278-360`); `persist` feature declared unused; `roots` placeholder `TODO: pass roots` (`persist.rs:284`). |
| **BUG-10** | Low/Medium | **verified** | `rfa-thumb`: lock-poison `.unwrap()` throughout caches/worker; `SystemTime::duration_since(...).unwrap()` (`cache_disk.rs:65,102,202`); `WorkerPoolConfig::default()` panics if `DiskCache::new` fails (`worker.rs:40`); `MediaBridgeExt` is trait-only (no video/audio/APK impl). `rfa-ops` `JobHandle` lock unwraps; `rfa-core` arena overflow `expect` (`arena.rs:327`); `pipeline.rs:102` poison expect. |

## 8. Existing failures and warnings baseline

- **Ran in this Stage 1 session (verified)**:
  - `cargo fmt --all -- --check` → exit 0 (PASS).
  - `cargo metadata --no-deps --format-version 1` → exit 0, with warning: profiles for non-root
    package `crates/rfa-ui/Cargo.toml` ignored.
  - `cargo test -p rfa-api --offline` → 11 passed, 0 failed, 0 ignored, 0 doc tests, exit 0.
- **Not run in this session (why + manual check in `BASELINE.md`)**: full `cargo clippy --workspace
  --all-targets -- -D warnings`, `cargo test --workspace`, `cargo test -p rfa-net --features net`,
  release bench, `cargo deny check`, Gradle `assembleDebug`/`lint`, device/emulator/Firebase runs —
  disk headroom was ~1–2.6 GB free and the shared target dir is 14 GB; no Android device/emulator or
  APK exists in this Codespace; `gh` unauthenticated. **Historical attribution only**: README and
  `docs/refactoring/PROGRESS.md` record host CI green on `f7e25a8` (Host Tests run `51846762836`:
  545 passed, 0 failed, 13 ignored; clippy/fmt/net/deny/release-bench pass) and Android Build Check
  run `51846762849`. `docs/wp/WP-8.md` records a historical Windows debug APK (12.4 MB) and debug
  `.so` sizes; release build failed on the Windows host linker. Those are not re-verified here.
- **Tree test count**: 581 `#[test]` occurrences and 12 `#[ignore]` occurrences (verified by grep;
  includes tests added after `f7e25a8` on WP-9 parity, so count drift is expected).

## 9. Release-readiness snapshot (details and official citations in `RISKS.md`)

Target SDK/compile SDK 35 (Play requires API 36 for new apps/updates from 2026-08-31 per checked
official page); no 16 KB page verification/flags; `MANAGE_EXTERNAL_STORAGE` declared without Play
declaration path; `dataSync` FGS missing `onTimeout`; ABIs arm64-v8a + x86_64 only; release signed
with debug key; no native debug symbol config; R8 off, lint non-aborting; no Gradle CI/APK build;
Slint UI not packaged on Android; no root `LICENSE`.

## 10. Decisions needed from owner

1. **Base commit**: verify whether Stage 3 branches should be based on `4c5fbaf` or rebased onto
   `rust-rewrite` `051a1b4` (which already contains manifest/profile cleanup and WP-9 parity).
2. **Data-loss/security escalation**: confirm urgent separate fixes for **DL-1**, **SEC-1**,
   **DL-2**, **BUG-1/2/3/4** before any distribution; these are logged outside refactor phases.
3. **Pre-production data policy**: do testers hold favorites, trash, settings, transfer queue,
   journal, index, thumb cache or nearby trust data that must survive schema changes? See
   `MIGRATION.md` unresolved questions.
4. **Scope boundary**: wiring `rfa-ui`/Android to live engines is missing product integration
   (not a pure refactor). Approve whether Stage 3 refactors only structure/tests/boundaries, and
   whether a separate feature program is desired for live integration.
5. **Target design**: approve adding one `rfa-app` application crate (desktop+Android shared,
   no Slint/JNI), keeping existing domain crates, and inverting `rfa-net -> rfa-android` via the
   existing keystore trait; approve or reject the rejected alternatives in `ARCHITECTURE.md`.
6. **Android/release distribution**: Play (API 36, all-files declaration, Play signing) vs
   side-loading (G1.6); min ABI set / 32-bit coverage; Slint Royalty-free attribution/legal review;
   target API 36 / 16 KB timing.
7. **Cleanup permissions**: approve removal of stale `ci/` workflows, dead `persist`/`desktop`
   features, duplicate undo/redo builders, and whether `prototype/`/`spikes/` stay tracked.
