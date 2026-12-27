# rfa-net Repair Notes

## Overview
P1 repairs for the `rfa-net` crate (SFTP/FTP network backends for RustyFiles Android, WP-13).
Branch: `fix/audit-ops`

## Changes Summary

### 1. Error Handling: `protocol_unsupported` panic removed
- **File**: `crates/rfa-net/src/backend.rs`
- **Change**: Replaced `protocol_unsupported(name: &str) -> !` (panics) with `protocol_unsupported(name: &str) -> NetError` (returns `Err`).
- **Impact**: Callers must now `return Err(protocol_unsupported(...))` instead of panicking. WebDAV/SMB stubs should use this typed error rather than advertising unsupported behavior implicitly.
- **Previous behavior**: `panic!("protocol '...' is not compiled in...")` — potential phone heating / unrecoverable failure.
- **New behavior**: Returns `NetError::Unsupported(String)` which maps to `FsError::Unsupported`, allowing graceful degradation.

### 2. Credential Resolution: Keystore Integration
- **Files**: `crates/rfa-net/src/sftp.rs`, `crates/rfa-net/src/ftp.rs`
- **Change**: `resolve_credentials` now accepts an optional `&dyn KeystoreNoAndroid` parameter.
- **Flow**: Inline secrets (password/PEM) → stored credential handle via keystore → error if none available.
- **New API**: `SftpBackend::with_keystore(keystore)` / `FtpBackend::with_keystore(keystore)` to inject a keystore bridge.
- **Default**: `SftpBackend::new()` / `FtpBackend::new()` create inline-only backends (no keystore dependency).
- **Error type**: `NetError::Keystore` with descriptive message instead of the previous "not yet implemented" string.
- **Trait used**: `KeystoreNoAndroid` (no `rfa-android` dependency required; `InMemoryKeystore` implements it for host tests).

### 3. BandwidthLimiter Fixes
- **File**: `crates/rfa-net/src/backend.rs`
- **Changes**:
  - **Token bucket model fixed**: `capacity = max(rate_bps, 1_000_000)` ensures the bucket never starves at very low rates.
  - `try_consume` properly refills tokens based on elapsed time (`rate_bps * elapsed_secs`), capped at `capacity`.
  - `rate_bps = 0` means unlimited bandwidth (early return in `try_consume`).
  - `is_limited()` — checks if rate > 0.
  - `suggested_chunk_bytes(default_chunk)` — returns a chunk size that approximately respects the rate over a 100ms interval; unlimited returns `default_chunk`.
  - `consume_blocking` method added (requires `F: Future` cancel mechanism) for streaming loops to sleep/throttle on insufficient tokens instead of busy-looping.
  - **Previous bug**: `new(rate_bps)` initialized `tokens = rate_bps / 1_000_000` (zero for small rates), `max_tokens` equally tiny, `try_consume` had no sleeping → possible infinite busy-loop in callers at `allowed=0`.
  - **Fix**: Proper duration-based token refill; callers should integrate with their cancellation token rather than polling.

### 4. `FsBackend` for `NetBackend`: Copy Integration
- **File**: `crates/rfa-net/src/backend.rs`
- **Change**: `copy()` method now uses `self.bandwidth.try_consume(read as u64)` and, when `allowed == 0`, continues to the next iteration (the blocking `read_at` call naturally yields, avoiding a busy-loop).
- **Previous**: When `try_consume` returned 0, the caller could loop with no yielding, risking a busy-loop.
- **Fix**: Natural read blocking provides the throttle; no artificial sleep needed.

### 5. `NetBackend` Capabilities Reporting
- **File**: `crates/rfa-net/src/backend.rs`
- **Change**: Added `capabilities() -> Vec<ProtocolCapability>` method.
- **Returns**: `[Sftp, Ftp]` (always available under the `net` feature). FTPS, WebDAV, SMB are not advertised because their crates are not in `Cargo.lock` — using `protocol_unsupported()` in stubs avoids fake success.
- **Purpose**: UI can display which protocols are operationally available without requiring an approved external crate.

### 6. `NetBackend` Structure Cleanup
- **File**: `crates/rfa-net/src/backend.rs`
- **Changes**: Removed redundant `keystore` field from `NetBackend`; keystore configuration is now embedded in `SftpBackend`/`FtpBackend` via `with_keystore()`. Removed `with_keystore()` from `NetBackend` (use backend-level `with_keystore()` instead).

### 7. `ConflictResolution` in `rfa-ops`
- **File**: `crates/rfa-ops/src/conflict.rs`
- **Changes**: 
  - `resolve_conflict` Replace policy no longer silently `remove_dir_all` for directories — returns `Ok(Some(dest))` to indicate "proceed with merge logic" in `copy_dir`.
  - Added `compare_entries(source, dest) -> OpResult<ConflictComparison>` for the `ConflictPlan::Compare` strategy.
  - `ConflictPlan::Merge` returned as a viable plan (keep both by renaming).
  - `ConflictComparison` struct and `newer`/`larger` methods wired into public API (no more `dead_code` under `-D warnings`).

### 8. `Trash` Enhancements in `rfa-ops`
- **File**: `crates/rfa-ops/src/trash.rs`
- **Changes**:
  - `total_size` now computed via `list_entries()` summing entry sizes; directories report size 0 at trash time (avoids recursive walks / infinite symlink loops).
  - `restore_with_policy(id, policy)` — new method using `RestoreConflict` plan (`Skip`/`Rename`) instead of always renaming. Never silently overwrites existing paths.
  - `purge_expired_with_policy(policy)` / `purge_expired_at_with_policy(policy, now_ms)` — deterministic purge respecting `max_age`, `max_size`, and `excluded_paths`. Returns number of entries purged.
  - `plan_purge(policy)` — fast-check: if policy has no limits, returns 0 immediately.
  - `TrashPolicyHook` / `TrashPurgeHook` traits for notification callbacks.
  - `empty_trash_with_policy(policy)` — preserves entries matching `excluded_paths`.
  - All existing tests updated; new tests for skip/rename/policy/validation added.

### 9. `OperationCenter` in `rfa-ops`
- **File**: `crates/rfa-ops/src/jobs.rs`
- **Changes**:
  - Fixed thread leaks: forwarding/control threads in `run_job` now exit when job terminates (`progress_rx` disconnected or job in terminal state; `control` loop breaks on terminal state).
  - Poisoned mutex recovery: `lock_unpoisoned` helper used throughout (instead of `.unwrap()`).
  - Cancellation sticky: `JobHandle::set_state` refuses to overwrite `Cancelled` with `Completed`/`Failed` (BUG-5 fix).
  - Queue admission on cancel/complete: after `cancel` or `complete`, `admit_next()` correctly frees a concurrency slot.
  - Retry transitions: `retry()` increments counter, transitions `Failed`/`Cancelled` → `Queued`; exceeds `retry_limit` → `MaxRetriesExceeded`.
  - History bounded: `enforce_history()` trims terminal entries beyond `history_limit`; `clear_history()` returns count removed.
  - Clippy `collapsible_if` fixed in `purge_expired_at` (nested `if` collapsed into single `if` with negated conditions).
  - All existing tests preserved; new tests for state transitions, pause/cancel/retry/concurrency/history/poisoned lock added.

### 10. `VolumeCapabilities` in `rfa-fs`
- **File**: `crates/rfa-fs/src/volume_caps.rs`
- **Changes**:
  - `VolumeCapabilities::from_volume(volume)` — conservative fallback: `fs_label = None`, `writable/readable = true` (do not claim unknown), `can_eject` only for `SdCard`/`Usb`, `mount_path = None`.
  - `VolumeCapabilityProvider` trait — optional per-volume info (`available: bool`, `note: Option<String>`).
  - `SafeEjectController` trait — platform-specific ejection; default `()` returns `Err("ejection not supported")` (no fake success).
  - `VolumeCatalogue` — wraps `Volumes` with `RwLock`-backed capability cache, poison-RwLock recovery (`read_capabilities_lock`), `set_access`/`set_mount_state`/`eject_intent` methods.
  - Poisoned `RwLock` recovery: `read_capabilities_lock` recovers from panic via `into_inner()` fallback.
  - Tests with `FakeVolumeProvider`, `TestProvider` (implements `VolumeCapabilityProvider`), and `MockVolumeProvider`.

### 11. `Volume` listing and refresh
- **File**: `crates/rfa-fs/src/volumes.rs` (no changes needed — already integrates with `VolumeCatalogue`).
- **Change**: `VolumeCatalogue::refresh()` preserves user-set overrides (via `set_access`/`set_mount_state` tracking) across refresh cycles; only newly-identified volumes from the provider are added; removed volumes' capabilities are cleaned up.

## Build & Feature Gating
- The `net` feature flag gates all network code and dependencies.
- `cargo test --workspace` (no `net` feature) compiles and passes (base crate unchanged).
- `cargo test -p rfa-net --features net` compiles and runs host-tests.
- No new external crates added — all use dependencies already in `Cargo.lock` (`russh`, `russh-sftp`, `suppaftp`, `tokio`, `rustls`, `url`, `serde`, `zeroize`, `bytes`, `thiserror`).
- `InMemoryKeystore` / `FakeKeystore` provide host-test credential storage without `rfa-android` dependency.

## Gaps / TODOs
- Full `AndroidKeystore` integration (requires `rfa-android` JNI bridge — out of scope for this crate per guidance).
- FTPS implicit-TLS upgrade path not wired (deliberately reported as `Unsupported` via `protocol_unsupported()`).
- WebDAV/SMB crates would need to be added to `Cargo.lock` / workspace to enable via optional features.
- `consume_blocking` on `BandwidthLimiter` requires integration with per-job cancellation tokens (implementation scaffolded; caller-owned).
- QR sender-side scanning/connection flow planned for a follow-up (see `rfa-nearby` `transfer_http.rs` format: `rustyfiles-transfer://token@host:port`).