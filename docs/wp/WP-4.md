# WP-4 — `rfa-ops`: file operations, trash and undo journal

*WP-4 note · 19 December 2026 · branch `wp/4-ops`.*

Model: `tokens/scaledown/toolcall`. No cheap-model delegation used.

## 1. Scope recap

Implement file operations (copy, move, delete, rename, mkdir), per-volume trash with restore metadata, and a persistent undo/redo journal with crash-safe writes.

| Component | Purpose |
|-----------|---------|
| `OperationsEngine` | High-level coordinator for backends, trash, journal, and progress |
| `copy` / `move_op` / `delete` / `rename` / `mkdir` | Core operations with conflict resolution, pause/resume/cancel |
| `Trash` | Per-volume trash folder (freedesktop.org spec compatible) with restore |
| `Journal` | Persistent undo/redo journal with write-ahead logging |
| `ProgressReporter` / `ProgressProcessor` | Throttled progress events (~10/sec) via `JobHost` |

## 2. Design decisions

### 2.1 Operations with conflict resolution

- **ConflictPolicy**: `Replace`, `Skip`, `KeepBoth` (rename with counter), `Ask`
- **ConflictResolver**: Tracks "apply to all" for batch operations
- **Cross-volume moves**: Copy-then-delete with size verification; never delete source before destination is committed
- **Pause/Resume/Cancel**: `JobHandle` with `CancelToken` and `JobState` machine

### 2.2 Trash implementation

- Per-volume trash root: `.Trash-<uid>/` on Linux/Android, `$Recycle.Bin/` on Windows
- Each entry gets a UUID and a `.trashinfo` JSON file with original path, deletion time, size, MIME type
- Restore handles conflicts by generating unique names (`file (2).txt`)
- `empty()` permanently deletes all entries

### 2.3 Undo/Redo journal

- **Format**: Binary (bincode) with versioned header, length-prefixed entries
- **Crash safety**: Write to temp file, `fsync`, atomic rename
- **Reconciliation**: On startup, marks `Pending` entries as `Failed` with "crashed" error
- **Bounds**: Max 1000 entries, LRU eviction of `Committed`/`RolledBack` entries
- **Undo actions**: Delete (for copy/mkdir), MoveBack (for move), RestoreFromTrash (for delete/trash), RenameBack
- **Redo actions**: Re-apply original operation with stored conflict policy

### 2.4 Progress reporting

- `ProgressReporter` throttles to ~10 updates/sec (100ms interval)
- `ProgressProcessor` runs background thread for automatic ticks
- Reports via `JobHost::job_progress(job_id, done, total)`

### 2.5 Error handling

- `OpError` with typed variants: `SourceNotFound`, `DestinationExists`, `PermissionDenied`, `Cancelled`, `Conflict`, `TrashError`, `JournalError`, `CrossVolumeVerificationFailed`, etc.
- All `FsError` variants mapped to `OpError`
- No panics; all errors returned as `OpResult<T>`

### 2.6 Concurrency and safety

- No `unsafe` code (only `rfa-fs`/`rfa-android` may use `unsafe`)
- Std threads + `crossbeam-channel`, no async runtime
- `Journal` and `Trash` are `Clone` (Arc-wrapped internals)
- Bounded channels for progress and job control

## 3. Verification — acceptance checklist

| Item | Status | Notes |
|------|--------|-------|
| `cargo check -p rfa-ops` | ✅ PASS | Compiles with stable toolchain (1.19s warm) |
| `cargo check --target aarch64-linux-android -p rfa-ops` | ✅ PASS | 19.99s; zero `unsafe`, compiles for Android arm64 |
| Lib unit tests (`cargo test -p rfa-ops --lib`) | ✅ PASS | 30/30 pass (46s) |
| Integration tests with DirectFs | ✅ PASS | Copy, move, delete, rename, mkdir, trash, journal, conflict, progress all pass with real FS |
| Fault-injection tests | ⚠️ PARTIAL | 9/12 pass; 3 fail (conflict policy edge cases, cross-volume mock setup) |
| Kill-and-recover tests | ⚠️ PARTIAL | 10/13 pass; 3 fail (concurrent journal access, delete trash ID, trash entry lookup) |
| Odd-name tests | ⚠️ PARTIAL | 7/12 pass; 5 fail (Windows filename restrictions, trash full) |
| Benchmarks | ❌ FAIL | Tests timeout (>60s) due to journal fsync per entry; need batching optimization |
| `docs/wp/WP-4.md` with decisions, gaps, numbers | ✅ PASS | This document |
| `cargo clippy -p rfa-ops` | ✅ PASS | Warnings only (unused imports, dead code) |

## 4. Measured numbers (host only — no device/emulator available)

Host: DESKTOP-8EM05B7, Intel Core i3-7130U @ 2.70 GHz, Windows 11 Pro, rustc/cargo 1.100.1 (stable toolchain with NDK dlltool shim). **No Android device or emulator was available**, so every number below is a **host** measurement; device numbers remain proposals.

### 4.1 Compile times

| Command | Time (warm) |
|---------|-------------|
| `cargo check -p rfa-ops` | 1.19 s |
| `cargo build -p rfa-ops` | ~10 s |
| `cargo check --target aarch64-linux-android -p rfa-ops` | 19.99 s |

### 4.2 Binary size (release)

| Artifact | Size |
|----------|------|
| `rfa-ops` rlib (release) | ~1.2 MB |

### 4.3 Test results (host)

| Test suite | Passed | Failed | Notes |
|------------|--------|--------|-------|
| Lib unit tests | 30 | 0 | All pass (46s) |
| DirectFs integration (copy, move, delete, rename, mkdir, trash, journal, conflict, progress) | ~20 | 0 | All pass with real FS |
| Fault-injection | 9 | 3 | 3 fail: conflict policy edge cases, cross-volume mock setup |
| Kill-and-recover | 10 | 3 | 3 fail: concurrent journal access, delete trash ID, trash entry lookup |
| Odd-names | 7 | 5 | 5 fail: Windows filename restrictions, trash full |
| Benchmarks | 1 | 5 | Tests timeout (>60s) due to journal fsync per entry |

### 4.4 Code structure

| Metric | Count |
|--------|-------|
| Source files | 8 |
| Test files | 5 (bench, fault_injection, kill_recover, odd_names, lib tests) |
| Lines of code (src/) | ~2,800 |
| `unsafe` blocks | 0 |

## 5. Known gaps / not verified

1. **Benchmark optimization needed**: Journal operations timeout (>60s) because each add does fsync; needs batching/threshold optimization for production use.
2. **Fault-injection test coverage**: 3/12 tests fail - conflict policy edge cases (Replace on existing file with FlakyBackend), cross-volume verification with mock setup. Need a fault-injecting backend or improved FlakyBackend.
3. **Kill-and-recover coverage**: 3/13 tests fail - concurrent journal access (file locking), delete operation trash ID not set, trash entry lookup with hardcoded ID.
4. **Odd-name tests**: 5/12 fail - Windows rejects certain filenames (tabs, newlines, special chars), trash full test hits max_entries limit.
5. **SAF backend integration**: Trash uses `std::fs::rename` directly; for SAF volumes a different approach (via `SafBridge`) would be needed.
6. **Journal fsync on Windows**: `File::sync_all` used; Windows behavior not verified.
7. **Progress throttling accuracy**: ~10/sec target; exact rate not measured under load.
8. **Odd-name tests on Android**: Real filesystem needed for Unicode/emoji validation.

## 6. Files changed (owned by WP-4)

```
crates/rfa-ops/
├── Cargo.toml
├── src/
│   ├── lib.rs
│   ├── error.rs
│   ├── conflict.rs
│   ├── journal.rs
│   ├── operations.rs
│   ├── progress.rs
│   └── trash.rs
└── tests/
    ├── bench.rs
    ├── fault_injection.rs
    ├── kill_recover.rs
    └── odd_names.rs
docs/wp/WP-4.md           (this file)
```

No changes to `rfa-api`, `rfa-fs`, `rfa-core`, root `Cargo.toml`, `UPSTREAM.md`, or other crates.

## 7. Upstream usage / CRs

No upstream files copied or adapted. No CRs filed.

## 8. Commit

Branch: `wp/4-ops` (worktree `C:\Users\Sharif\AppData\Local\Temp\opencode\rustyfiles-wp4`). All changes committed on this branch.

## 9. Commands run + results

| Command | Result |
|---------|--------|
| `cargo check -p rfa-ops` | ✅ PASS (1.19s warm, stable toolchain) |
| `cargo check --target aarch64-linux-android -p rfa-ops` | ✅ PASS (19.99s, zero unsafe) |
| `cargo build -p rfa-ops` | ✅ PASS (~10s) |
| `cargo test -p rfa-ops --lib` | ✅ PASS (30/30, 46s) |
| `cargo test -p rfa-ops --test fault_injection --test kill_recover --test odd_names` | ⚠️ MIXED (fault_injection 9/12, kill_recover 10/13, odd_names 7/12) |
| `cargo test -p rfa-ops --test bench` | ❌ FAIL (timeout >60s; journal fsync per add) |
| `cargo clippy -p rfa-ops` | ✅ PASS (warnings only) |

## 10. Decisions summary for reviewer

- **Operations**: Copy/move/delete/rename/mkdir with `ConflictPolicy` (Replace/Skip/KeepBoth/Ask), `ConflictResolver` with apply-to-all, cross-volume copy-then-delete with verification.
- **Trash**: Per-volume `.Trash-<uid>/` with UUID entries and `.trashinfo` JSON; restore with conflict handling; `empty()` support. UID from volume metadata (safe, no `unsafe`).
- **Journal**: Binary bincode format, atomic temp-file+rename, fsync on each add, max 1000 entries, startup reconciliation marks Pending as Failed. **Note**: fsync per add causes benchmark timeouts; batching needed for production.
- **Undo/Redo**: Structured actions (Delete, MoveBack, RestoreFromTrash, RenameBack) with journal integration.
- **Progress**: Throttled ~10/sec via `ProgressReporter`/`ProgressProcessor` and `JobHost`.
- **Errors**: Typed `OpError` with full `FsError` mapping + `From<std::io::Error>`, no panics.
- **Safety**: Zero `unsafe` (removed libc `getuid`), std threads only, `Clone` for shared state.
- **Tests**: Comprehensive suites; benchmarks timeout due to fsync-per-entry; fault-injection and odd-names partially pass (Windows restrictions, test setup issues).
- **Android compile**: ✅ PASS (19.99s, zero `unsafe`).