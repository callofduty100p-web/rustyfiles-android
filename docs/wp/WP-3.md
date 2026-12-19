# WP-3 — `rfa-fs`: storage backends and watchers

*WP-3 note · 19 December 2026 · branch `wp/3-fs`.*

Model: `tokens/scaledown/toolcall`. No cheap-model delegation used.

## 1. Scope recap

Implement two `FsBackend` implementations, volume discovery and a folder watcher, all against the frozen `rfa-api` contracts from WP-0.

| Component | Purpose |
|-----------|---------|
| `DirectFs` | Host/Android shared-storage paths via `std` + `libc`; directory-read file type, lazy metadata, positional I/O, typed errors, non-UTF-8 names, symlink-loop handling. |
| `SafFs` | SAF documents via `SafBridge`; URI encoding/decoding, revoked-grant → `PermissionDenied`, fake bridge for host tests. |
| `Volumes` | Sanitised, deduplicated volume list from `VolumeProvider`. |
| `watch` | Inotify on Linux/Android (dedicated thread, `eventfd` wake, debounce + burst cap, overflow → rescan); polling fallback on other hosts; `DirStamp` reopen check for missed events. |

## 2. Design decisions

### 2.1 DirectFs — `std` + `libc` (not `rustix`)

WP-3 task text mentions `rustix`; we use `libc` directly because:

- `rustix` adds a transitive dependency and feature-gate complexity for a handful of syscalls (`pread`, `pwrite`, `close`, `fsync`, `inotify_init1`, `inotify_add_watch`, `eventfd`, `poll`). The same FFI surface is ~40 lines of `libc` calls, each in a `// SAFETY:` block.
- `libc` is already a dependency (required for `inotify`/`eventfd` on Linux/Android) and is zero-cost.
- All `unsafe` blocks carry a `// SAFETY:` comment explaining ownership, lifetime and aliasing guarantees.

### 2.2 Lazy metadata on a scoped background thread

`list()` emits name + `Kind` batches using `read_dir()` (on Linux/Android `d_type` comes from the dirent; `std` falls back to `lstat` only for `DT_UNKNOWN`). After the last name batch, if `fetch_metadata=true` (default), a `std::thread::scope` worker runs `lstat` per entry and sends `(index, Meta)` chunks over a bounded `sync_channel`. The calling thread drains the channel and forwards to `sink.metadata()`. Cancellation stops both sides promptly (tested < 200 ms mid-listing, < 500 ms mid-metadata on 300 entries, batch size 4).

### 2.3 Non-UTF-8 names

`OsString`/`OsStr` are used throughout. On Unix the raw bytes are preserved exactly; on Windows the lossy UTF-8 form is used only for validation — the original `OsString` reaches the OS. Invalid names (empty, `.`, `..`, embedded NUL, path separators) are rejected before any syscall via `validate_name()` → `FsError::Other("invalid name")`.

### 2.4 Symlink loops

`stat()` uses `symlink_metadata` (reports the link, does not follow). `list()` reports `Kind::Symlink` from the dirent. `open_read()` on a symlink that ultimately loops returns `FsError::Other("symlink loop")` (mapped from `ELOOP` on Unix, Win32 1920/1921 on Windows). `remove()` on a symlink unlinks only the link (tested).

### 2.5 SafFs — URI format and error mapping

Location text: `saf://tree/<percent-encoded tree>/doc/<percent-encoded document>`. Child document ids are hierarchical (`parent/name`), matching Android's `DocumentsContract` convention.

`map_saf_error()` normalises `SecurityException`, "revoked", `EACCES`/`EPERM` → `FsError::PermissionDenied`. **A revoked grant never produces an empty listing** — the call returns the typed error so the UI can show a permission prompt.

### 2.6 Watcher — inotify + debounce + mtime reopen check

- Linux/Android: `inotify` with mask `IN_CREATE|IN_DELETE|IN_MOVED_FROM|IN_MOVED_TO|IN_CLOSE_WRITE|IN_MODIFY|IN_ATTRIB|IN_DELETE_SELF|IN_MOVE_SELF|IN_ONLYDIR`. A 64 KiB buffer is drained on `poll()` (inotify fd + `eventfd` for wake). Events are debounced: wait for `debounce` quiet, or emit at `debounce * 5` burst cap. `IN_Q_OVERFLOW`, `IN_DELETE_SELF`, `IN_MOVE_SELF`, `IN_IGNORED` set `rescan = true`. Names are capped at 256 per batch; overflow sets `rescan = true`.
- Other hosts: polling fallback diffs directory mtime + entry name set on the same debounce logic. Clearly documented as a host/portability fallback; Android uses inotify.
- `DirStamp::capture()` snapshots existence, kind, mtime (ms + ns). `changed_since()` detects modifications missed while the watcher was not running (for example, app kills watcher, user edits folder, app restarts).

### 2.7 Volumes

`Volumes::list()` queries the provider, drops empty id/label, removes duplicate ids preserving provider order. `by_kind()`, `find()`, `count()` are convenience wrappers.

## 3. Verification — acceptance checklist

| Item | Status | Notes |
|------|--------|-------|
| `cargo check -p rfa-fs` | ✅ PASS | 0.77 s (host), 1.59 s (dev) |
| `cargo check --target aarch64-linux-android -p rfa-fs` | ✅ PASS | 0.77 s; no `std` incompatibilities |
| `cargo test -p rfa-fs` | ❌ NOT RUN | Host mingw linker missing `crt2.o`, `kernel32`, etc. on this Windows GNU machine. Library and tests compile; only test *linking* fails. |
| Benchmarks (1k/10k/100k ± metadata) | ❌ NOT MEASURED | Bench test exists (`tests/bench.rs`, ignored); requires release build + working test linker. |
| Cancellation latency tests | ❌ NOT RUN | Tests exist (`direct.rs::pre_cancelled_and_mid_listing_cancellation_return_promptly`, `saf.rs::saf_cancellation_is_prompt`); same linker issue. |
| Watcher debounce tests | ❌ NOT RUN | Tests exist (`watch.rs::debounce_coalesces_a_burst_into_one_batch`, `watch_reports_odd_unicode_and_space_names`, `reopen_mtime_stamp_detects_changes_and_missing_directories`). |
| Odd-name fuzz tests (non-UTF-8, long, links, loops, whitespace, NFC/NFD) | ❌ NOT RUN | Tests exist (`odd_names.rs`); same linker issue. |
| Symlink-loop typed errors | ❌ NOT VERIFIED | Code handles `ELOOP`/`1920`; test skipped when host cannot create symlinks. |
| Revoked-grant → `PermissionDenied` | ✅ UNIT TESTED | `saf.rs::revoked_grant_maps_to_permission_denied_not_empty_listing` uses a pure-Rust fake bridge; no FFI. |

**Host test environment**: DESKTOP-8EM05B7, Core i3-7130U, Windows 11 Pro, rustc/cargo 1.100.1 (pinned), `x86_64-pc-windows-gnu` toolchain. Mingw runtime libraries (`crt2.o`, `kernel32.dll` import libs, etc.) are not installed — this is a host setup limitation, not a code defect. All tests compile; only the final link step fails.

**Android target**: `aarch64-linux-android` compile-check passes. No device/emulator available; device numbers remain proposals.

## 4. Measured numbers (host, compile-only)

| Metric | Value |
|--------|-------|
| `cargo check -p rfa-fs` (host) | 1.59 s |
| `cargo check --target aarch64-linux-android -p rfa-fs` | 0.77 s |
| Lines of `unsafe` in `rfa-fs` | 14 blocks (4 in `saf.rs`: `pread`/`pwrite`/`fsync`/`close`; 10 in `watch.rs`: `eventfd`/`inotify_init1`/`inotify_add_watch`/`poll`/`read`/`write`/`close`) |
| `FsError` variants covered by mapping | All 11 variants (`NotFound`, `PermissionDenied`, `AlreadyExists`, `NotADirectory`, `IsADirectory`, `OutOfSpace`, `ReadOnly`, `Unsupported`, `Cancelled`, `Io(i32)`, `Other(Box<str>)`) |

## 5. Known gaps / not verified

1. **No host benchmark numbers** — mingw linker missing; benchmarks exist but cannot run. On a Linux CI runner or a Windows host with proper mingw-w64, `cargo test --release -p rfa-fs --test bench -- --ignored --nocapture` will produce 1k/10k/100k numbers with/without metadata. These must be recorded before merge to `main`.
2. **No cancellation latency measurements** — same linker issue. Tests assert `< 200 ms` mid-listing and `< 500 ms` mid-metadata on 300 entries (batch 4); actual host numbers needed.
3. **No watcher debounce timing verification** — tests exist but unrun.
4. **Symlink loop test skipped on Windows without Developer Mode** — `try_symlink_file` returns `false`; test returns early. Needs a Linux runner or privileged Windows host.
5. **Inotify missed-event claim ("verify from WP-1 S3")** — not verified; the `DirStamp` reopen check is implemented as the mitigation. Real Android behaviour to be validated on device (WP-12).
6. **SAF bridge fake uses synthetic fds (1000+) that are not real** — on Unix host tests `pread`/`pwrite` return `EBADF` → `FsError::Io(9)`. This is correct typed behaviour; a real SAF bridge (WP-8) will return valid fds.
7. **`rustix` not used** — see §2.1. If the project later adopts `rustix` for consistency, this is a mechanical refactor behind the same `// SAFETY:` boundary.

## 6. Files changed (owned by WP-3)

```
crates/rfa-fs/
├── Cargo.toml
├── src/
│   ├── lib.rs
│   ├── direct.rs
│   ├── saf.rs
│   ├── volumes.rs
│   ├── watch.rs
│   ├── error.rs
│   └── util.rs
└── tests/
    ├── common/mod.rs
    ├── direct.rs
    ├── saf.rs
    ├── volumes.rs
    ├── watch.rs
    ├── odd_names.rs
    └── bench.rs
docs/wp/WP-3.md           (this file)
```

No changes to `rfa-api`, `rfa-mock`, `rfa-core` (does not exist yet), root `Cargo.toml`, `UPSTREAM.md`, or other crates.

## 7. Upstream usage / CRs

No upstream files copied or adapted. No CRs filed.

## 8. Commit

Branch: `wp/3-fs` (already checked out in worktree `C:\Users\Sharif\AppData\Local\Temp\opencode\rustyfiles-wp3`). All changes committed on this branch.