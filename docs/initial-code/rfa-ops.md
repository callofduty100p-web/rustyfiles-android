# rfa-ops / rfa-fs — Initial P2/P1 Engine Code Report

Model: DeepSeek V4.1 Flash 1214 (coding subagent).
Branch: `feat/init-ops-fs` (base `16f55ef`). No cargo/gradle/build/test/lint/fmt
commands were run (owner code-first phase). Everything below is "built, not verified".

## Files changed / added

### `crates/rfa-ops/src/jobs.rs` (new) — Operation Center

Public API (re-exported from crate root):
- `OperationState` — `Queued`, `Running`, `Paused`, `Cancelled`, `Failed`, `Done`
  with `is_terminal`, `is_active`, `can_pause`, `can_resume`, `can_cancel`, `can_retry`.
- `OperationProgress` — per-item + total bytes progress (`items_done/total`,
  `bytes_done/total`) with `item_fraction`, `byte_fraction`, `overall_fraction`,
  `is_complete`.
- `compute_speed_bps(bytes_done, active: Duration) -> u64` and
  `estimate_eta_seconds(bytes_done, bytes_total, speed_bps) -> Option<u64>`.
- `SkippedFile` (source, destination, reason) and `OperationErrorDetail`
  (message, item, code, recoverable).
- `OperationDraft` builder + `OperationRecord` + `OperationSnapshot` (record +
  `speed_bps`, `eta_seconds`, `elapsed_ms`).
- `OperationCenterConfig` (`max_concurrent`, `history_limit`,
  `io_throttle_bytes_per_sec`, `retry_limit`) and `IoThrottle` helper
  (`delay_for`, `suggested_chunk_bytes`; 0 = unlimited).
- `OperationNotice` events (Registered, StateChanged, Progress, CurrentFile,
  Skipped, ErrorDetail, Failed) and `OperationNotifier` hook trait.
- `OperationCenter` (cheap clone): `register`, `submit`, `try_start`,
  `start_job`, `admit_next`, `pause`, `resume`, `cancel`, `complete`, `fail`,
  `fail_message`, `retry`, `record_error`, `update_progress`,
  `update_bytes_progress`, `add_progress`, `increment_item`, `set_totals`,
  `set_current_file`, `record_skipped`, `snapshot`, `record`, `state`, `list`,
  `active`, `history`, `len`, `is_empty`, `running_count`, `queued_count`,
  `occupied_slots`, `remove`, `clear_history`, `config`, `set_max_concurrent`,
  `set_history_limit`, `io_throttle`, `set_io_throttle`, `throttle_for_job`.
- Constants: `DEFAULT_HISTORY_LIMIT=200`, `DEFAULT_MAX_CONCURRENT=2`,
  `MAX_CONCURRENT_LIMIT=64`, `MAX_SKIPPED_FILES=500`.

Behavior:
- Queued -> Running enforced by concurrency limit; Running/Paused occupy slots.
- Bounded terminal history evicted oldest-first by finish time.
- Skipped details capped at `MAX_SKIPPED_FILES`; `skipped_count` keeps the true total.
- `retry` allowed from Failed/Cancelled, resets progress/skipped/error, increments
  retries, rejects past `retry_limit` with `OpError::MaxRetriesExceeded`.
- All mutex locks use `lock_unpoisoned` (recovers from poison, no panic).
- Notices are emitted after releasing the internal lock (no re-entrant deadlock).
- Tests: transitions/notifications, progress/speed/ETA helpers, skipped/error
  bounding, history bounding, concurrency + throttle config, poisoned-lock recovery.

### `crates/rfa-ops/src/operations.rs` (additive)

- `JobHandle` gained private `center_job_id: Arc<Mutex<Option<JobId>>>` and
  additive methods `attach_center_job(JobId)` / `center_job_id() -> Option<JobId>`.
- All existing constructors, signatures, states and tests unchanged.

### `crates/rfa-ops/src/lib.rs` (additive)

- Added `mod jobs`; re-exported Operation Center types, `ConflictPlan`, and trash
  policy types (`RestoreConflict`, `TrashPolicy`, `TrashPolicyHook`, `TrashUsage`).
- `OperationsEngine` gained `operation_center: Option<OperationCenter>` and
  `with_operation_center(OperationCenter)` builder.
- `run_job` integration: registers a center job, waits for a concurrency slot,
  forwards progress updates to both `JobHost` and center through one bounded
  channel consumer, bridges center pause/resume/cancel to `JobHandle` and
  handle pause/resume back to center, finalizes center state on done/failed/
  cancelled and calls `admit_next()` to start queued jobs.
- Existing engine methods `new/with_trash/with_journal/with_job_host/copy/move_op/
  delete/trash/rename/mkdir/undo/redo/can_undo/can_redo/reconcile` untouched.

### `crates/rfa-ops/src/trash.rs` (additive)

- `TrashPolicy` { `max_age: Duration`, `max_size: u64` (0=unlimited),
  `expire_by_age`, `expire_by_size`, `excluded_paths: Vec<String>` } with
  `is_excluded(path)` and `is_expired(deleted_at_ms, now_ms)`.
- `TrashUsage` { `total_size`, `entry_count`, `largest_entry` }.
- `RestoreConflict` { `Skip`, `Rename { base_name }` } with `plan_target()` —
  restore conflict planning that never overwrites (Overwrite intentionally not
  offered because trash restore must never overwrite).
- `TrashPolicyHook` trait (`on_purge`, `on_empty`).
- `Trash` additive methods: `trash_usage()`, `purge_expired(policy)` +
  deterministic `purge_expired_at(policy, now_ms)`, `empty_trash()`,
  `empty_trash_with_policy(policy)`.
  - `purge_expired_at` honors age, exclusions, and oldest-first size-limit purge.
- Existing `trash/restore/delete_permanently/empty/list_entries/total_size/root`
  preserved (total_size/root restored after edit check).
- Tests added for policy default, usage, purge age/no-age/exclusion/size-limit,
  empty_trash, empty_trash_with_policy, restore conflict plan, hook trait.

### `crates/rfa-ops/src/journal.rs` (additive)

- Added `DestinationMapping` and `map_sources_into_directory(sources,
  destination_dir)` safe multi-source destination helper (rejects empty list,
  missing/invalid names, identical src/dst, duplicate destination names, and
  directory-into-itself). Existing `Journal` format/API and undo/redo actions
  unchanged; test added on tempdirs.

### `crates/rfa-ops/src/conflict.rs` (additive)

- `ConflictPlan` { ApplyToAll, Compare, Merge } with `label()` and
  `supports_default_policy()`.
- `ConflictComparison` (source/dest path, size, modified_ms, kind) with
  `newer()` and `larger()`.
- Existing `ConflictResolver`, `resolve_conflict`, `generate_unique_name`,
  `validate_name` unchanged. Tests added for plan labels and comparison helpers.

### `crates/rfa-fs/src/volume_caps.rs` (new) + `src/lib.rs`

- `MountState` { Mounted, Unmounted, Ejecting, Error }.
- `VolumeCapabilities` { id, label, kind, fs_label, can_eject, writable,
  readable, mount_state, mount_path } derived from `rfa_api::Volume`.
- `SafeEjectIntent` { volume_id, volume_label, user_initiated }.
- `VolumeCatalogue` wraps `Volumes` (Arc shared capabilities) with `refresh()`,
  `capabilities_for(id)`, `all_capabilities()`, `set_mount_state`,
  `set_access`, `set_fs_label`, `eject_intent(id)`, `inner()`, and `Deref<Target=Volumes>`.
- Re-exported from `rfa_fs`; `DirectFs`/`SafFs` untouched.
- Tests use `FakeVolumeProvider` and a mutable fake provider to cover
  capabilities, refresh add/remove, mount/access/label setters, eject intent
  (SD card yes, internal no), all_capabilities and Deref.

## Unfinished / gaps (explicit)

- **Android JobService / foreground service**: long jobs still run on std
  threads; P2 JobService lifecycle (6 h/day dataSync limit, save/stop on timeout)
  is not implemented here (rfa-engine/Android bridge work).
- **Multi-source destination/undo granularity**: `JournalEntry` still records
  `sources: Vec<PathBuf>` + one `destination`; per-item multi-source undo is not
  modelled. Copy undo still deletes the combined destination path. No journal
  format change was made to avoid breaking existing v1/v2 journals. Additive
  helper `journal::DestinationMapping` + `map_sources_into_directory(sources,
  dest_dir)` now validates per-source destination names, duplicate conflicts, and
  folder-into-itself before any copy/move.
- **Trash purge is not automatically scheduled**: `purge_expired`/`empty_trash`
  are helpers only; reminders/background scheduling and crash-recovery wiring
  remain TODO. Directory entries still record size 0 (existing Trash behavior).
- **Trash restore** continues to always choose a unique name on conflict;
  `RestoreConflict::Rename` plan is a helper and is not wired into `restore()`.
- **Safe eject** returns an intent only; opening Android storage settings is
  platform/UI work. `mount_path` is not populated by `rfa_api::VolumeProvider`
  (frozen contract lacks it).
- **Conflict plans/compare/merge** are pure data helpers; the copy/move engine
  still uses `ConflictResolver` (ApplyToAll + per-item policies). Merge-folder
  execution is not implemented.
- **Operation Center concurrency with engine**: if the center is configured with
  a smaller concurrency than callers expect, queued engine jobs wait on their
  body thread until admitted; no cancellation timeout while queued except
  through `JobHandle::cancel`/center cancel.

## Compile risks / TODOs

- Not compiled or tested (owner instruction). Highest-risk compile spots:
  - `jobs.rs` test module: 505-iteration skipped cap loop and panic-catch poison
    test (`std::panic::catch_unwind` with `AssertUnwindSafe`).
  - `lib.rs::run_job`: closure captures of `OperationCenter`/`JobId`; one
    progress channel consumer only (fixed from earlier duplicate-recv bug).
  - `volume_caps.rs`: `Arc<RwLock<HashMap<..>>>` clone/refresh logic and
    `Shared` wrapper test implementing `VolumeProvider`.
  - `trash.rs`: the additive code was appended after restoring a corrupted edit;
    verify module-level placement of `TrashPolicy`/`TrashUsage`/`RestoreConflict`
    and that existing tests still compile with the expanded `TrashPolicy` fields.
- No new dependencies added; crate `Cargo.toml` files unchanged; root
  `Cargo.toml`/`Cargo.lock` untouched.
- No `unsafe` added (`rfa-ops` has `#![forbid(unsafe_code)]`).
