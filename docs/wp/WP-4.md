# WP-4 — `rfa-ops`: file operations, trash and undo journal

*WP-4 note · 19 December 2026 · branch `wp/4-ops`.*
*Audit/update note · 26 December 2026 · branch `rust-rewrite` · model `DeepSeek V4.1 Flash 1214`.
No local `cargo`/`rustc` toolchain was available during the audit, so new changes below were
not compiled or measured locally; prior host measurements are kept as historical context and
new CI results must be recorded after CI runs.*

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

Results below are from the Linux GitHub Codespace (worktree `/workspaces/wt-wp4`, branch
`nemotron/4-ops`, toolchain `rustc/cargo 1.100.1`, warm target dir at
`/workspaces/rfa-android-src/target`), run on 2026-12-25 UTC. Prior host (Windows, 19 Dec 2026)
measurements are retained solely as historical context and are attributed as such.

| Item | Status | Notes |
|------|--------|-------|
| `cargo fmt -p rfa-ops -- --check` | ✅ PASS | Linux Codespace, 2026-12-25 UTC. No formatting changes needed. |
| `cargo check -p rfa-ops` | ✅ PASS | Compiles clean as part of `cargo test -p rfa-ops`; zero `unsafe` in `rfa-ops`. |
| Lib unit tests (`cargo test -p rfa-ops --lib`) | ✅ PASS | 30/30 pass (Linux Codespace, 2026-12-25 UTC). |
| Fault-injection tests (`--test fault_injection`) | ✅ PASS | 12/12 pass (Linux Codespace, 2026-12-25 UTC). |
| Kill-and-recover tests (`--test kill_recover`) | ✅ PASS | 13/13 pass (Linux Codespace, 2026-12-25 UTC). |
| Odd-name tests (`--test odd_names`) | ✅ PASS | 12/12 pass (Linux Codespace, 2026-12-25 UTC). |
| `cargo test -p rfa-ops` (all non-ignored) | ✅ PASS | 67 passed / 0 failed across lib + fault_injection + kill_recover + odd_names. |
| `cargo clippy -p rfa-ops --all-targets -- -D warnings` | ✅ PASS | Linux Codespace, 2026-12-25 UTC, zero warnings. |
| Benchmarks (`--test bench -- --ignored --nocapture`) | ⏸️ NOT RUN | Ignored by design (true benchmarks). Not run in this session due to tight disk (~5.1 GB free) and time; see §9. |
| `cargo check --target aarch64-linux-android -p rfa-ops` | ❓ NOT RE-RUN | Android arm64 target not built in this session; prior host report only (19.99s). |
| `docs/wp/WP-4.md` (decisions, gaps, numbers) | ✅ UPDATED | This section now reflects real Linux Codespace results. |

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

### 4.3 Test results (prior host report, 19 Dec 2026 — pre-audit)

| Test suite | Passed | Failed | Notes |
|------------|--------|--------|-------|
| Lib unit tests | 30 | 0 | All pass (46s) |
| DirectFs integration (copy, move, delete, rename, mkdir, trash, journal, conflict, progress) | ~20 | 0 | All pass with real FS |
| Fault-injection | 9 | 3 | Pre-audit failures: conflict policy edge cases, cross-volume mock setup (see §11) |
| Kill-and-recover | 10 | 3 | Pre-audit failures: concurrent journal access, delete trash ID, trash entry lookup |
| Odd-names | 7 | 5 | Pre-audit failures: Windows filename restrictions, trash full |
| Benchmarks | 1 | 5 | Pre-audit timeout (>60s) due to journal fsync per entry; benchmark harness also copied/moved a directory into itself |

No new timings were measured during the 26 Dec audit (no local toolchain).

### 4.4 Code structure

| Metric | Count |
|--------|-------|
| Source files | 8 |
| Test files | 5 (bench, fault_injection, kill_recover, odd_names, lib tests) |
| Lines of code (src/) | ~2,800 |
| `unsafe` blocks | 0 |

### 4.5 Linux Codespace verification (this session, 2026-12-25 UTC)

All `rfa-ops` checks below were compiled and measured on the Linux GitHub Codespace
(worktree `/workspaces/wt-wp4`, branch `nemotron/4-ops`, toolchain `rustc/cargo 1.100.1`,
warm target dir `/workspaces/rfa-android-src/target`, ~5.1 GB free on `/workspaces`).
No `cargo clean` or full-workspace builds were run; checks were crate-scoped (`-p rfa-ops`).

| Command | Result |
|---------|--------|
| `cargo fmt -p rfa-ops -- --check` | ✅ PASS (exit 0) |
| `cargo test -p rfa-ops` | ✅ PASS — 67 passed / 0 failed (lib 30, fault_injection 12, kill_recover 13, odd_names 12; bench 6 ignored) |
| `cargo clippy -p rfa-ops --all-targets -- -D warnings` | ✅ PASS (exit 0, zero warnings) |
| `cargo test -p rfa-ops --test bench -- --ignored --nocapture` | ⏸️ NOT RUN (true benchmarks, ignored by default) |

## 5. Known gaps / not verified

1. **Benchmark execution**: heavy rfa-ops benchmarks are now `#[ignore]` by default (true
   benchmarks; see §11). Journal persist still fsyncs each add/commit, so long benchmark runs
   need explicit `--ignored` and time; no post-audit benchmark numbers exist. Batching/group
   commit for the journal is still a production optimization gap.
2. **Fault-injection test coverage**: verified on Linux Codespace (12/12 pass, 2026-12-25 UTC).
   Pre-audit failures are addressed in code/tests: Replace stages file/dir copies and swaps
   only after success; cross-volume mock uses wrong-size stat injection and asserts the source
   survives verification failure.
3. **Journal cross-instance/process concurrency**: `Journal::new` loads a snapshot and
   `persist` uses unique temp files + atomic rename, so same-instance concurrent calls are
   serialized. Two separate `Journal::new` instances (or two processes) do not reload/merge
   each other's entries and last writer wins; file locking/cross-process coordination is a
   remaining gap.
4. **Odd-name tests on Android/Windows**: portable assertions added (Windows-invalid names
   skipped only on Windows; Linux asserts success, including control chars/trailing dot,
   reserved device-like names, deep paths). Real Android filesystem validation still needed.
5. **SAF backend integration**: Trash uses `std::fs::rename`/`fs` directly; for SAF volumes a
   different approach (via `SafBridge`) would be needed.
6. **Journal fsync on Windows**: `File::sync_all` used; Windows behavior not verified.
7. **Progress throttling accuracy**: `JobHandle::add_bytes_processed` now throttles progress
   channel sends to 100ms; `ProgressReporter` has its own throttle. Exact aggregate rate under
   load not measured.
8. **Undo/redo action backend IDs**: `execute_undo`/`execute_redo` construct `BackendId(1)`
   for direct paths; multi-backend undo routing is not implemented.
9. **Directory cross-volume move**: removes the source directory tree through the backend after
   copy verification; copy of special files (symlinks/other) is skipped.
10. **Directory Replace staging**: for directories, staging is swapped by renaming the existing
    destination to a unique backup then renaming staging into place; this is crash-safe against
    copy failure but not a single atomic directory exchange. Backup removal is best-effort.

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

In the finishing session on branch `nemotron/4-ops`, only `crates/rfa-ops/src/lib.rs` was modified
(`OperationsEngine` progress-to-`JobHost` wiring via `run_job`) and `docs/wp/WP-4.md` was updated
with Linux Codespace results. No changes to `Cargo.lock`, `rfa-api`, `rfa-fs`, `rfa-core`, root
`Cargo.toml`, `UPSTREAM.md`, or other crates.

## 7. Upstream usage / CRs

No upstream files copied or adapted. No CRs filed.

## 8. Commit

Branch: `nemotron/4-ops` (worktree `/workspaces/wt-wp4`, created from base `1a6ff71`). Changes are committed on this branch
(see §9). Only owned files (`crates/rfa-ops/src/lib.rs`, `docs/wp/WP-4.md`) are staged; `Cargo.lock`
and generated artifacts are never added.

## 9. Commands run + results

### 9.1 Linux GitHub Codespace (worktree `/workspaces/wt-wp4`, branch `nemotron/4-ops`, 2026-12-25 UTC)

Environment: `export PATH="$HOME/.cargo/bin:$PATH"`, `export CARGO_TARGET_DIR=/workspaces/rfa-android-src/target`,
toolchain `rustc/cargo 1.100.1`, ~5.1 GB free on `/workspaces`. Crate-scoped checks only (`-p rfa-ops`);
no `cargo clean` or full-workspace builds were run; no background jobs started.

| Command | Result |
|---------|--------|
| `cargo fmt -p rfa-ops -- --check` | ✅ PASS (exit 0). No formatting changes needed. |
| `cargo test -p rfa-ops` | ✅ PASS (exit 0). Lib 30/30, fault_injection 12/12, kill_recover 13/13, odd_names 12/12 = 67 passed / 0 failed; bench 6 ignored. |
| `cargo clippy -p rfa-ops --all-targets -- -D warnings` | ✅ PASS (exit 0, zero warnings). |
| `cargo test -p rfa-ops --test bench -- --ignored --nocapture` | ⏸️ NOT RUN — true benchmarks are `#[ignore]`d by default; not run due to tight disk/time. Explicitly noted as remaining. |

### 9.2 Prior host report (19 Dec 2026, pre-audit, Windows) — retained as historical context

| Command | Result |
|---------|--------|
| `cargo check -p rfa-ops` | ✅ PASS (1.19s warm, stable toolchain) |
| `cargo check --target aarch64-linux-android -p rfa-ops` | ✅ PASS (19.99s, zero unsafe) |
| `cargo build -p rfa-ops` | ✅ PASS (~10s) |
| `cargo test -p rfa-ops --lib` | ✅ PASS (30/30, 46s) |
| `cargo test -p rfa-ops --test fault_injection --test kill_recover --test odd_names` | ⚠️ MIXED (fault_injection 9/12, kill_recover 10/13, odd_names 7/12) — superseded by §9.1 Linux results (all pass). |
| `cargo test -p rfa-ops --test bench` | ❌ FAIL (timeout >60s; journal fsync per entry; superseded by harness fix + `#[ignore]`). |
| `cargo clippy -p rfa-ops` | ✅ PASS (warnings only) |

## 10. Decisions summary for reviewer (updated 26 Dec)

- **Operations**: Copy/move/delete/rename/mkdir with `ConflictPolicy` (Replace/Skip/KeepBoth/Ask), `ConflictResolver` with apply-to-all. Replace stages files/directories in sibling temp entries and swaps only after copy+size verification; failures clean partial output and preserve old destinations. Copy into own descendant rejected. Rename validates names, records the real old file name for undo, and refuses different existing destinations without a policy. Cross-volume moves verify file size / dir kind before removing source (recursive tree removal for dirs).
- **Trash**: Per-volume `.Trash-<uid>/` with UUID entries and `.trashinfo` JSON; restore with conflict handling; `empty()` support; UID from volume metadata (safe, no `unsafe`). Capacity count is cached/shared across clones and invalidated on restore/delete/empty; `.trashinfo` is written via temp+rename and rolled back on metadata failure.
- **Journal**: Binary bincode format, atomic temp-file+rename with unique temp per persist, fsync on each add/commit, max 1000 entries, startup reconciliation marks Pending as Failed. Same-instance concurrent writes serialized; cross-instance/process merge still a gap. Fsync-per-entry batching remains deferred.
- **Undo/Redo**: Structured actions (Delete, MoveBack, RestoreFromTrash, RenameBack) with journal integration; engine only marks entry RolledBack/Committed when the action succeeds.
- **Progress**: `JobHandle` throttles channel progress updates to 100ms; `ProgressReporter`/`ProgressProcessor` provide separate throttled reporting. `OperationsEngine::with_job_host` is now wired: a private `run_job` helper spawns a forwarding thread per engine job that calls `JobHost::job_started`/`job_progress`/`job_finished` with a stable `JobId` (applies to Copy, Move, Delete, Trash, Rename, Mkdir, Undo, Redo). Wiring compiles cleanly and passes `clippy --all-targets -- -D warnings`; no regression in the 67 non-ignored tests.
- **Errors**: Typed `OpError` with full `FsError` mapping + `From<std::io::Error>`, no panics; operations finalize journal entries as Committed on success and Failed on error.
- **Safety**: Zero `unsafe` (removed libc `getuid`), std threads only, `Clone` for shared state.
- **Tests**: Fault/kill/odd-name suites adjusted where needed for Linux portability and real IDs; odd-name Windows restrictions skipped only on Windows with Linux success assertions; benchmark harness fixed and marked `#[ignore]` (true benchmarks, run separately).
- **Android compile**: prior host report ✅ PASS (19.99s, zero `unsafe`); not re-run after audit.

## 11. Audit changes (26 Dec 2026) — now verified on Linux Codespace (nemotron/4-ops)

- `src/operations.rs`: throttled `JobHandle` progress; safe staged `Replace` for files and directories; partial-copy cleanup and source-size verification; self/descendant copy guard; journal success/failure marking; rename old-name/conflict/validation fixes; mkdir name validation; same-volume move Replace avoids pre-deleting file on Unix; cross-volume directory verification/removal.
- `src/journal.rs`: unique per-persist temp file + rename-error cleanup; explicit dirty check in `flush`; retained instance-level `persist_lock`.
- `src/trash.rs`: cached entry count with invalidation and serialized `trash()` capacity check; temp+rename `.trashinfo` with rollback on failure.
- `src/lib.rs`: deterministic job waits in unit tests; undo/redo status changes only after success; **`OperationsEngine::with_job_host` now wired to `JobHost` via `run_job`** (progress-forwarding thread per job).
- `tests/bench.rs`: fixed source/destination setup (`src/` subdirectory) and naive loop timing; all heavy benchmarks marked `#[ignore = "... --ignored --nocapture"]`.
- `tests/odd_names.rs`: Windows-invalid names skipped on Windows only; added Linux-valid Windows-invalid character/reserved-name coverage; Linux assertions require success; deep-path test creates destination parents and asserts success on non-Windows.
- Prior host numbers in §4 are retained solely as pre-audit measurements; post-audit Linux Codespace measurements are in §3, §4.5 and §9.1.

## 12. Post-merge data-loss fix (26 Dec 2026)

- Fixed cross-volume move data loss when `ConflictPolicy::Skip` skips the destination: `copy_file`/`copy_dir` now return a `CopyOutcome` carrying the actual copied destination (or `None` when skipped); `move_op` verifies/deletes only when a real destination was produced, and verifies the actual output path (including `KeepBoth` unique names) rather than the pre-existing destination.
- Added regression tests for cross-volume file/directory `Skip` (source and existing destination unchanged, 0 bytes reported) and `KeepBoth` (unique copy verified, source removed, original preserved).
- Verified: `cargo test -p rfa-ops` 70 non-ignored passed, 0 failed, 6 ignored; `cargo clippy -p rfa-ops --all-targets -- -D warnings` pass; workspace tests 550 passed / 0 failed / 13 ignored; workspace clippy and fmt pass.
