# RustyFiles Android — Final Repair Delivery Report

**Status date:** 28 Dec 2026 (local, UTC+06:00); CI observations below were taken at **2026-12-27T21:32Z**.
**Repository:** `callofduty100p-web/rustyfiles-android`
**Branch:** `feat/prompt-initial` @ `892d751e2d3b10d18906f609b3359c16b5fa45c9`
**PR:** #4 — *"feat: initial P0-P14 code pass (smooth scrolling, docs, vault, search/tools, net, archive, preview)"* — `OPEN`, **draft**, base `main`, GitHub mergeability reported `MERGEABLE`.
**Worktree used for this report:** `/data/data/com.termux/files/home/rustyfiles-wt/prompt-initial` (read-only inspection; no source files modified; only this report added).

> **Headline:** The repair code is substantially in place and merged onto `feat/prompt-initial`, but **final HEAD is not green**: both Host Tests and Android Build Check fail to compile at `crates/rfa-docs/src/xml.rs:100` (`E0502`). Android APK and emulator smoke have **not been run on final HEAD**. Full sign-off is therefore **not met** at the time of writing.

---

## 1. Executive summary, branch and PR state

### Repository / PR
| Item | Value |
|---|---|
| Repo | `callofduty100p-web/rustyfiles-android` |
| Delivery branch | `feat/prompt-initial` |
| HEAD | `892d751e2d3b10d18906f609b3359c16b5fa45c9` |
| PR | **#4** (draft, open), base `main`, head `feat/prompt-initial` |
| PR #3 | `feat/rfa-ui-real-search` @ `9c61cd9e4e27dd23e8dcc020bf204126a5975c5d` — **separate branch, not merged** into `feat/prompt-initial` (draft PR, base `main`) |
| PR #2 | `repair/android-audit` @ `16f55ef1a0b915922b683f05802d0afa6336dbbd` — **separate branch/draft PR**, historical repair baseline |
| Branch relation | `origin/main` is 91 commits behind `feat/prompt-initial`; local HEAD == `origin/feat/prompt-initial` at inspection time |

### Latest commits on `feat/prompt-initial` (`git log --oneline -20`)
```
892d751 fix(docs,index): XML decoder borrow, analyzer root slice/fingerprint errors
c8ad821 fix(docs,index): handle XML comments, restore index analyzer/cleanup/duplicates compile and clippy correctness
4e47be5 fix(nearby): export HttpReceiver and fix clippy warnings in HTTP receiver
2a40b59 fix(docs): restore zipdoc local-header/CRC reader, export ods module and quick-xml decode; format rfa-docs/rfa-net
61ad7be fix(nearby,net): fix moved request-line length and rfa-net credential re-exports
32b733a fix(vault): drop unused KDF constant imports; update Cargo.lock for argon2
9579af4 fix(vault): Argon2id KDF migration, keystore rollback, zeroized buffers, authenticated manifests, transactional restore
5e0374c fix(archive): support unsized writers in streaming extraction; fix sink borrow
d87d1bd fix(ops): satisfy clippy needless_return/borrow/collapsible_if
47fdef8 fix(docs): preserve typed CRC errors through XML reader and add corrupt-CRC regression test
88c9493 fix(ops,nearby): restore trash rename/path helpers; clean HTTP receiver warnings
51f2ada fix(android): correct PdfActivity imports and URI permission handling
00cab49 merge: fix/audit-android — intent handling, Activity lifecycle, PlayerService API 34, PdfActivity viewer
9ffbb3b fix(ops,archive,index): restore trash API/purge/restore behavior, archive sink mutability, pHash casts
ae80ca8 docs: update P1 repair notes with honest status, removed unverified claims and deleted permission
c95a576 fix(ops,net): repair public exports, jobs test delimiter, ftp/sftp keystore wiring
674653d p1: Android intent lifecycle, PlayerService API 34, PdfActivity rendering fixes
5c73663 fix(fs): restore working volume_caps API (drop broken rewrite)
ab1386a fix(nearby): reimplement HTTP transfer receiver with streaming multipart upload, CSPRNG auth, LAN bind and path safety
8c12362 merge: fix/audit-ops — trash/restore/conflict/jobs, volume capabilities, net typed errors/keystore/bandwidth
```

### Branch integration state (verified with `git merge-base --is-ancestor`)
| Branch | Tip | State |
|---|---|---|
| `fix/audit-core` | `cf16dbf` | **merged** (via `cdc0984`, `116041b`, `834e2d7`) |
| `fix/audit-ops` | `8708201` | **merged** (via `8c12362`) |
| `fix/audit-android` | `ae80ca8` | **merged** (via `00cab49`) |
| `fix/audit-net` | `b147cf8` | ancestor — branch was restored/rebased to the then-current `feat/prompt-initial` tip with no unique net commits; the net P1 work landed through `fix/audit-ops` (`8708201`) and follow-ups `c95a576`, `61ad7be` |
| `fix/audit-vault` | `b147cf8` | ancestor — **restored**; no unique vault commits on that tip; the vault P0/P1 repair landed as direct commits `9579af4` + `32b733a` on `feat/prompt-initial` |
| `fix/audit-http` | `74e6fdd` | **NOT merged** — the HTTP receiver was rewritten by the lead (`ab1386a`, `88c9493`, `4e47be5`, `61ad7be`) instead of merging that branch |
| `feat/init-android-platform`, `feat/init-archive`, `feat/init-finish`, `feat/init-index-tools`, `feat/init-net-transfer`, `feat/init-ops-fs`, `feat/init-preview-thumb`, `feat/init-rfa-docs`, `feat/init-ui-smooth-scroll`, `feat/init-vault-backup`, `feat/rfa-app-real-search` | — | **all merged** (`git branch --merged HEAD` confirms every `feat/init-*` branch plus `feat/rfa-app-real-search`) |
| `feat/rfa-ui-real-search` | `9c61cd9` | **NOT merged** (separate PR #3) |
| `repair/android-audit` | `16f55ef` | historical baseline; PR #2 separate |

---

## 2. What changed by crate / component

All paths below are relative to the worktree root. "Pre-existing" means present on `origin/main` before this branch.

### `crates/rfa-vault` (new crate on branch; repaired in `9579af4`, `32b733a`)
- `src/crypto.rs`: added `KdfParams` (`Pbkdf2HmacSha256`, `Argon2id`), explicit `argon2id` id, OWASP-style defaults (`19 MiB / 2 iterations / 1 lane`), bounds validation, `derive_password_kek_with_params`; legacy `pbkdf2-hmac-sha256` (600k default, 10k..=10M bounds) kept readable.
- `src/vault.rs`: `Vault::create_with_kdf`, `change_password_with_kdf`, `migrate_kdf` (re-wraps the master key only; blobs are not re-encrypted); header carries `kdf`, optional memory/parallelism fields with legacy headers defaulting to PBKDF2; `Vault::create` still defaults to PBKDF2 via `create_with_kdf`; keystore alias creation rollback on empty wrapped-key/header validation/commit failures plus `delete_alias`/`rotate_key` on the `Keystore` trait and `MemoryKeystore`; `Zeroizing` plaintext/chunk buffers across vault/blob; metadata key and cached header wipe on lock.
- `src/backup.rs`: legacy `load_manifest(destination_root: &Path) -> Result<Option<Manifest>, BackupError>` **signature preserved and deliberately unauthenticated**; new `load_manifest_authenticated` verifies a detached HMAC-SHA256 `.mac` file and fails closed on a missing/malformed/mismatched tag; `BackupEngine::with_manifest_key` enables authentication for engines; `RestoreOptions` unchanged (`overwrite` only); `RestoreControl` progress/cancel hook with transactional all-or-nothing restore rollback (committed files and overwritten originals restored on error/cancel); `reject_symlink_path` rejects symlinked roots and any symlink component along restore targets; `copy_file_verified`; atomic temp-file/guard helpers in `src/atomic.rs`.
- Tests: `tests/vault_engine.rs` (`argon2id_creation_migration_and_legacy_header_compatibility`, tampered-data rejection, keystore round-trip), `tests/backup_sync.rs` (`manifest_hmac_authentication_detects_tampering_and_missing_tag`, `restore_rolls_back_on_failure_and_cancellation`, transform restore).

### `crates/rfa-nearby` (`ab1386a`, `88c9493`, `4e47be5`, `61ad7be` — lead rewrite; `fix/audit-http` not merged)
- `src/transfer_http.rs`: `HttpReceiver` reimplemented (exported from `src/lib.rs`): loopback bind by default, explicit LAN opt-in (`new_lan`/`new_with_bind`, `is_lan_exposed`, `local_lan_ip`), streaming multipart upload to bounded temp/file writer, 128-bit one-time token from `ring::rand::SystemRandom`, constant-time token compare, expiry/used/in-flight/uploading state, bounded request-line/header/body limits, timeouts, bounded concurrent connections, graceful `stop()`, `sanitize_path` + `validate_filename` path-traversal/filename safety, no fake-success upload path.
- `src/identity.rs`: pairing code + manifest path validation helpers (`PairingCode`, `TransferItem`, `TransferManifest`).
- `transfer_http.rs` adds three `#[allow(clippy::too_many_arguments)]` attributes on worker functions (`copy_part_until_boundary`, route handler, request parser) rather than bundling arguments into a struct.

### `crates/rfa-ops` (`fix/audit-ops` `8708201` + `d87d1bd`, `88c9493`, `9ffbb3b`, `c95a576`)
- `src/trash.rs`: `trash`, `restore_with_policy` with `RestoreConflict::{Skip, Rename}` (never silently overwrites), `TrashPolicy` with `max_age`/`max_size`/`excluded_paths`, `plan_purge`, `purge_expired_with_policy` / `purge_expired_at_with_policy`, policy hooks, `empty_trash_with_policy`, `trash_usage`; `total_size` computed from entries without recursive directory walks.
- `src/conflict.rs`: `ConflictComparison` / `compare_entries`, `Merge` plan, Replace no longer calls `remove_dir_all` on directories, typed conflict results.
- `src/jobs.rs`: `OperationCenter` job lifecycle — cancellation sticky (`Cancelled` cannot be overwritten), `admit_next` frees concurrency slots, retries bounded by `retry_limit`, history trimmed to `history_limit`, forwarding/control threads exit at job termination, poisoned mutex recovery (`lock_unpoisoned`), pause/cancel/retry tests.
- `src/journal.rs`, `src/operations.rs`, `src/lib.rs`: restored trash/journal APIs and exports; DL-2 copy-with-replace undo retained from earlier repair baseline; tests `tests/bug_regressions.rs`, `tests/dl2_copy_undo.rs`.

### `crates/rfa-fs`
- `src/volume_caps.rs`: `VolumeCapabilities::from_volume`, `VolumeCapabilityProvider`, `SafeEjectController` (default returns unsupported error — no fake success), `VolumeCatalogue` with poisoned-RwLock recovery and refresh preserving access/mount overrides.
- `src/volume_stats.rs`: `statvfs`-based stats; one `#[allow(clippy::unnecessary_cast)]` (new on branch).
- `src/direct.rs`, `src/lib.rs`: direct/volume exports.

### `crates/rfa-net` (`8708201`, `c95a576`, `61ad7be`)
- `src/backend.rs`: `protocol_unsupported(name) -> NetError` (no panic), `NetError::Unsupported` mapping, `BandwidthLimiter` proper elapsed-time token refill with `rate_bps == 0` unbounded, `suggested_chunk_bytes`, `is_limited`; `NetBackend::capabilities()` advertises only SFTP/FTP (no FTPS/WebDAV/SMB fake support); reconnect policy.
- `src/sftp.rs`, `src/ftp.rs`: `resolve_credentials` accepts optional keystore (`KeystoreNoAndroid`), `with_keystore`; inline secrets → keystore lookup → typed `NetError::Keystore`; default constructors remain inline-only.
- `src/keystore.rs`, `src/credentials.rs`, `src/lib.rs`: `InMemoryKeystore` (delete/rotate), credential handle types, re-exports.

### `crates/rfa-archive` (`a7a0684`, `31ebb0c`, `cf16dbf`, `5e0374c`, `9ffbb3b`)
- `src/stream.rs`: `extract_entry_to_writer_stream` streams 64 KiB chunks for tar and single-file compressed formats, applies `max_write_bytes`, cancellation and progress; `verify_archive_with_limits` streams without buffering whole entries; `open_entry_with_limits` preserves the original `Box<dyn Read + Send>` return type; zip/7z/rar path uses an rarchive sink/bounded fallback (documented in code — not fully zero-copy).
- `src/p6.rs`: `extract_entry_to_writer`, `verify_archive_with_limits`, `archive_ratio`, `test_archive` delegate to streaming; `W: Write + ?Sized` support (`5e0374c`); roundtrip/write-limit/cancel/missing-entry/no-whole-entry-`Vec` tests.

### `crates/rfa-docs` (`a7a0684`, `47fdef8`, `2a40b59`, `c8ad821`, `892d751`)
- `src/error.rs`: `DocsError::Checksum { expected, actual }`.
- `src/zipdoc.rs`: streaming `Crc32Reader` over Stored/Deflate sources, verifies computed CRC32 against central-directory CRC at EOF and surfaces `DocsError::Checksum` through the XML reader; restores local-header/CRC reader; `zip_crc_mismatch_is_rejected` regression test; entry size/name validation.
- `src/xml.rs`: `Event::DocType(_)` now returns `DocsError::Xml("DOCTYPE declaration rejected")`; `Comment`/`Decl`/`PI` skipped; named entity decoding; depth/buffer bounds; typed errors preserved through quick-xml I/O downcast.
- `src/lib.rs`: exports `ods` module; clarifies formats are text/metadata extraction only.
- **Known defect at HEAD:** `src/xml.rs:100` (`let buffer_len = self.buf.len() as u64;`) still conflicts with the `quick_xml` `Event` borrowing `self.buf` from `read_event_into` (see §4). This is the sole compiler error reported on final HEAD.

### `crates/rfa-index` (`a7a0684`, `31ebb0c`, `c8ad821`, `892d751`)
- `src/analyzer.rs`: `dir_fingerprint` (dir mtime+size plus sorted immediate children name/mtime/size, capped at 512 children) replaces mtime-only cache validation; `dedupe_roots` disables nested roots; cached analysis stores `dir_fingerprint`; root slice/fingerprint error fixes in `892d751`.
- `src/duplicates.rs`: BLAKE3 `hash_file` re-checks length/mtime between chunks; `DuplicateConfig::max_size_buckets` cap; DCT 32×32 pHash (8×8 low-frequency mean-threshold bits, labelled `ImageHash::Similar`), bounded decode.
- `src/cleanup.rs`, `src/query.rs`, `src/persist.rs`, `src/lib.rs`: index query/analyzer/cleanup engine code and compile/clippy fixes; note `dir_fingerprint` covers immediate children only (deep nested changes with identical mtimes/sizes can evade cache invalidation).

### `crates/rfa-android` + Android Java shim
- `crates/rfa-android/src/jni_backend.rs`, `global_ref.rs`, `lib.rs`: JNI bridge kept behind `catch_unwind` guards; `link_jni_exports` / `init_from_android` for single-library packaging. `NativeBackend` keystore methods still return `Err(FsError::Other("keystore ... not yet implemented on NativeBackend"))` — **pre-existing on `main`** (`a4c9cb7`/`874cb6f`), untouched by this branch, and typed errors rather than fake success.
- `android/app/src/main/java/dev/rustyfiles/android/Bridge.java` (now **331 lines**, was 222 on `main`): `onIncomingIntent` handles `ClipData` for VIEW/SEND, `EXTRA_STREAM`, `EXTRA_TEXT` (text-only SEND sets `text/plain`); static `savePendingIntent(Bundle)` / `restorePendingIntent(Bundle)`; cursor sessions synchronized (SEC-1, earlier baseline).
- `RfaActivity.java` (new, 65 lines): activity launcher hosting the Slint native shell; saves/restores pending intent across config changes, forwards tree-picker results, low-memory callbacks, `Bridge.detach` in `onDestroy`.
- `PlayerService.java` (170 lines): API 34+ `startForeground(..., FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK)` guard, legacy path below 34.
- `PdfActivity.java` (249 lines): `PdfRenderer` first-page render, page indicator, prev/next boundary enable state, bitmap recycling, `takePersistableUriPermission` READ-only with `SecurityException` handling, errors shown as Toast; imports/URI handling corrected in `51f2ada`.
- `PlayerActivity.java` (new, 147 lines): `MediaPlayer` + `SurfaceView` + audio focus.
- `AndroidManifest.xml`: launcher switched to `.RfaActivity` with VIEW (`content`/`file`) and SEND (`*/*`) intent-filters, legacy `.NativeActivity` kept non-exported, `PlayerActivity`/`PdfActivity`, `PlayerService` with `foregroundServiceType="mediaPlayback"`; `FOREGROUND_SERVICE_MEDIA_PLAYBACK` retained; `FOREGROUND_SERVICE_MEDIA_PROJECTION` removed (unused); adaptive + monochrome launcher icons added (`res/drawable/ic_launcher_fg.xml`, `ic_launcher_mono.xml`, `mipmap-anydpi-v26/ic_launcher*.xml`).

### `crates/rfa-ui`, `crates/rfa-app`, `crates/rfa-preview`, `crates/rfa-thumb`, `crates/rfa-core`
- These carry the earlier merged repair baseline (`repair/android-audit` / `feat/rfa-app-real-search`) plus the new P4/P7 preview/thumb workstream (`feat/init-preview-thumb`), smooth-scrolling `ListView` work, and real-mode read-only worker (`crates/rfa-app/src/lib.rs`, `RealService`; `crates/rfa-ui/src/real_mode.rs`; mutation actions blocked read-only in real mode).
- `crates/rfa-ui/examples/render_screens.rs` added; `crates/rfa-ui/src/lib.rs` adds UI guard tests (no unexpanded Slint placeholders).
- BUG-10 panic hardening in `rfa-core` (`arena.rs`, `pipeline.rs`, `sink.rs`) and `rfa-thumb` (`lock.rs`, caches, worker, placeholder) came from earlier `fix/bug-10-panic-hardening` merged into the baseline; DL-2 copy-undo came from `fix/dl-2-copy-undo`.

### CI / build / lockfile
- `.github/workflows/host-tests.yml`: new `resolve-lockfile` job runs `cargo metadata` (no compile) and uploads `cargo-lock` artifact; Host Tests job runs Slint Linux deps, pinned Rust `1.100.1`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo test -p rfa-net --features net`, ignored release bench, `cargo deny check`, `cargo fmt --all -- --check`.
- `Cargo.lock`: regenerated via cloud artifact (`3ff4559`) and updated for `argon2` (`32b733a`); `argon2`, `rfa-docs`, `rfa-index`, `rfa-vault` entries present.
- `Cargo.toml`: root `[profile.release]` (`opt-level = 3`, `lto = true`, `codegen-units = 1`, `strip = true`, `panic = "unwind"`); `deny.toml` adds documented `RUSTSEC-2026-0724` zbus ignore (host Linux accessibility only, not in APK).
- `.github/workflows/android-apk.yml`: single-library packaging (`rm -rf jniLibs`, build only `rfa-ui`, delete non-`librfa_ui.so`, verify JNI exports with `llvm-nm`).

### Docs added/changed
`docs/repair/notes-core.md`, `notes-ops-net.md`, `notes-android-ui.md`, `audit-delegation.md`, `progress.md`, `test-plan.md`, `issue-tracker.md`, `final-report.md`, `docs/repair/autonomous-qa/*`, `docs/repair/evidence/*.png`, `docs/initial-code/*` (12 files), `docs/gates/G1.md` (size note), `docs/CONTRACTS.md`, `docs/refactoring/*`, `AGENTS.md`, `README.md`, `branding/*`, `plan/ORCHESTRATE.md`. This report (`docs/repair/FINAL_REPAIR_REPORT.md`) is the only file added by this pass; `docs/repair/COMPLETE_AUDIT_REPORT.md` was not present/owned by another agent and was not touched.

---

## 3. Requirements matrix

| Requirement | Status | Evidence / honest rationale |
|---|---|---|
| Preserve existing public APIs, architecture and persisted formats | **partial** | Legacy `load_manifest(&Path) -> Result<Option<Manifest>, BackupError>` signature and unauthenticated behavior preserved (`backup.rs:468`); `RestoreOptions` still only `{ overwrite: bool }`; PBKDF2 legacy vault headers remain readable (missing `kdf` treated as PBKDF2) and PBKDF2 remains the default in `Vault::create`; DL-2 journal v1 read compatibility retained. However `fix/audit-vault`/`fix/audit-net` branch tips carried no unique commits (repairs landed directly on the delivery branch), new public APIs were added on `rfa-vault`/`rfa-net`/`rfa-nearby`, and `Cargo.toml`/`deny.toml`/manifest behavior changed. Nothing was intentionally removed, but full API-compatibility review against downstream callers is manual. |
| No placeholders, fake success, unimplemented paths or TODOs in repaired code | **partial** | No `todo!()`/`unimplemented!()` anywhere in `crates/` or Java (grep verified). HTTP receiver no longer has a fake-success upload path; unsupported protocols return typed `NetError::Unsupported`; `SafeEjectController` default errors. Remaining gaps: `crates/rfa-vault/src/crypto.rs:7` still says `# KDF TODO` and `vault.rs:100` has `TODO(P13): replace with calibrated Argon2id parameters when approved` (stale comment, Argon2id now implemented); `crates/rfa-docs/src/odp.rs:5` and `fb2.rs:6` document TODO-level format limitations (ODP tables flattened, FB2 images not emitted); `crates/rfa-vault/src/privacy.rs:315` still says Argon2id is "pending an approved dependency" (stale); pre-existing `rfa-android/src/jni_backend.rs` `NativeBackend` keystore methods return explicit "not yet implemented" errors (pre-existing on `main`, typed errors not fake success). |
| No unnecessary `#[allow]` attributes | **partial** | Verified with `git blame` / diffs: (a) `crates/rfa-ui/src/lib.rs:39` `#[allow(unsafe_code, improper_ctypes_definitions)]` on `android_main` is **pre-existing on `main`** (`b791e19`); (b) `crates/rfa-ops/src/operations.rs:1289,1295` `#[allow(dead_code)]` on `create_undo_action`/`create_redo_action` is **pre-existing on `main`** (`2bcc450`); (c) `#[allow(clippy::too_many_arguments)]` on `copy_file_verified` (`rfa-vault/src/backup.rs:1986`) was introduced with the initial vault crate (`990e0bd`, crate absent on `main`) and **remains** — `rfa-vault` does not exist on `main`, so "pre-existing" only relative to the feature branch; (d) same allow also on `backup.rs:901,942` and three worker functions in `rfa-nearby/src/transfer_http.rs:1179,1304,1767`; (e) `#[allow(dead_code)]` `rfa-docs/src/ctx.rs:49` and `#[allow(clippy::unnecessary_cast)]` `rfa-fs/src/volume_stats.rs:101` are new on branch. None are `#[allow(warnings)]` blanket suppressions, but the new ones should be reviewed/refactored if the G1 rule forbids per-item allows. |
| Security not weakened | **partial** | Stronger: vault Argon2id support, zeroized plaintext/key buffers, keystore alias rollback, authenticated manifest option (fail-closed on missing `.mac`), transactional restore rollback, restore symlink rejection, single-library JNI export check, HTTP receiver streaming multipart with CSPRNG 128-bit tokens, expiry/used/in-flight/single-use checks, constant-time compare, loopback default bind, path traversal/filename validation, bounded headers/body. Residual risk / intentional compatibility: `load_manifest` remains unauthenticated unless callers opt into `with_manifest_key`/`load_manifest_authenticated`; `Vault::create` still defaults to PBKDF2 (Argon2id must be selected explicitly via `create_with_kdf`/`change_password_with_kdf`/`migrate_kdf`); `NativeBackend` keystore remains unimplemented (pre-existing); no device-level Keystore or Argon2id timing/memory benchmark on Android; `rfa-docs` XML borrow error blocks build. |
| Android/Rust separation (thin Java shim, Rust owns logic/UI) | **partial** | UI/logic remains in Rust (`rfa-ui` Slint, `rfa-app` worker). Java files are thin lifecycle/media/PDF adapters, but `Bridge.java` grew from 222 to **331 lines** (plus new `PdfActivity` 249, `PlayerService` 170, `PlayerActivity` 147, `RfaActivity` 65 → 1048 total Java lines). G1.3 note (updated 28 Dec in `docs/gates/G1.md`) still says `Bridge.java` is 263 lines and that thin P1+ adapters need a Q2 owner decision — the stale line count contradicts the current file. |
| Cloud-only verification (no local cargo/gradle/tests on phone) | **met for process; not met for outcome** | This pass ran only read-only git/gh/file commands; no cargo/gradle/build/test/clippy/fmt was invoked locally. Verification is delegated to GitHub Actions, but final HEAD is currently red (see §4). |

---

## 4. Verification evidence

### GitHub Actions on `feat/prompt-initial` (observed 2026-12-27T21:32Z via `gh run list/view`)

| Run ID | Workflow | Event | Head SHA | Status / conclusion | Notes |
|---|---|---|---|---|---|
| `52174146731` | Android Build Check | `workflow_dispatch` | `892d751` | **completed / failure** (21:30:35Z) | Cross-check failed: `error[E0502]: cannot borrow self.buf as immutable because it is also borrowed as mutable` at `crates/rfa-docs/src/xml.rs:100`; `could not compile rfa-docs (lib)` |
| `52174060224` | Host Tests | `pull_request` | `892d751` | **completed / failure** (21:30:03Z) | Job `Host checks (clippy, test, cargo-deny, fmt)` **failure** at step 6 `cargo clippy --workspace --all-targets -- -D warnings` with the same `rfa-docs/src/xml.rs:100` E0502 (`rfa-docs` lib and lib test). Job `Resolve Cargo.lock (cloud artifact)` **success**. |
| `52173390704` | Host Tests | `pull_request` | `c8ad821` | completed / failure | Previously failed on `rfa-docs` XML borrow + `rfa-index` analyzer `mismatched types`/`Option<u64>` call errors; addressed in `892d751` (but E0502 remains) |
| `52172446434` | Host Tests | `pull_request` | `4e47be5` | completed / failure | `quick_xml Event::Comment` non-exhaustive match in `rfa-docs`; `rfa-index` missing `RootConfig`/`IndexLocation`, `dir_mtime_ms`, `&i64 as u64`, const `f64::sqrt` |
| `52171742288` | Host Tests | `pull_request` | `2a40b59` | completed / failure | `rfa-nearby` (57 errors) and `rfa-docs` `header_start`/`OdsReader`/arity/type errors |
| `52171130188` | Host Tests | `pull_request` | `61ad7be` | completed / failure | `rfa-nearby` (57 errors) and `rfa-docs` errors |
| `52170635733` | Host Tests | `pull_request` | `32b733a` | completed / failure | `rfa-net` moved-value/`credentials` import and `rfa-nearby` errors |
| `52170309596` | Host Tests | `pull_request` | `9579af4` | completed / failure | `rfa-vault` compile error |
| `52168610299` | Host Tests | `pull_request` | `5e0374c` | completed / failure | Prior run; `rfa-vault` compile error |
| `52158246451` | Android Build Check | `workflow_dispatch` | `8cb600a` (older commit on branch) | completed / failure | `rfa-fs` missing `Volumes` import (fixed by `885c1fc`/`fb20bd2`/`8ab57fd`) |
| `52158250825` | Android APK | `workflow_dispatch` | `8cb600a` (older commit on branch) | completed / failure | Failed in `cargo ndk ... build --release --lib -p rfa-ui` on the same `Volumes` error; **no successful APK run exists on `feat/prompt-initial`** |
| — | Android APK | — | final HEAD | **not yet run on final HEAD** | Only the old failed `52158250825` exists on the branch |
| — | Android UI Smoke (emulator) | — | final HEAD | **not yet run on final HEAD** | `gh run list --workflow android-ui-smoke.yml --branch feat/prompt-initial` returned `[]` (never dispatched for this branch) |

Additional host run earlier on the branch lineage: `52159203634` @ `1f2c629` (Host Tests) — failure in `rfa-ops/src/lib.rs` Rust 2024 `ref` patterns / unused `mut` (fixed in `b147cf8`).
Not on this branch: Host Tests run `52158212644` @ `9c61cd9` (success) belongs to **PR #3 `feat/rfa-ui-real-search`**, not `feat/prompt-initial` and must not be counted as green evidence for this branch.

### Historical green evidence on `repair/android-audit` (PR #2) — historical only, not final HEAD
- Host Tests `52150486459` @ `ec5494e` — success.
- Android Build Check `52147906474` @ `ec5ca8e` — success.
- Android APK `52149449460` @ `fe740a1` — success (single `librfa_ui.so`, JNI symbol checks).
- Android UI Smoke `52151732702` @ `ec5494e` — success (emulator screenshots exist in `docs/repair/evidence/`, predating this branch's changes).
- These are recorded in `docs/repair/final-report.md` for the older branch and do **not** verify `feat/prompt-initial` @ `892d751`.

### Local-build policy
No local `cargo`, `gradle`, build, test, clippy or fmt was run on the phone for this pass (heating policy). All verification is cloud-only via GitHub Actions. Host Tests has only `pull_request`/`push` triggers (no `workflow_dispatch` in `host-tests.yml`), so a new run requires pushing to the PR branch or adding a dispatch trigger; `android-build.yml` and `android-apk.yml` support `workflow_dispatch`; `android-ui-smoke.yml` requires `run_id` input.

### Physical device limitation
No physical Android device is available (Redmi Note 8 Pro was offline; MIUI install/input restrictions from the original audit remain). Device-level checks (install, launch, real-storage permission flow, real Keystore, PDF/Player on device, performance) are **unverified**. Emulator smoke is only available through the cloud `android-ui-smoke.yml` workflow and has not been dispatched on final HEAD.

---

## 5. Files changed summary

`git diff --stat origin/main...HEAD | tail -1`: **193 files changed, 45,548 insertions(+), 3,868 deletions(-)** (all commits on `feat/prompt-initial` relative to `main`; includes the merged initial-code and repair workstreams). Relatively few lines were deleted from existing `main` code; the branch is dominated by newly added crate modules.

### By crate/component (file counts from `git diff --stat origin/main...HEAD`)
| Area | Files touched | Representative changes |
|---|---:|---|
| `crates/rfa-ui` | 26 (+ `Cargo.toml`, `examples/render_screens.rs`) | Slint screens, `app.rs`, `logic.rs`, `store.rs`, `vm.rs`, `real_mode.rs`, `lib.rs` guard tests |
| `crates/rfa-docs` | 20 | new document reader crate (`docx/xlsx/pptx/odt/ods/odp/epub/fb2/rtf/csv/xml/zipdoc/tests`) |
| `crates/rfa-vault` | 13 | new vault/backup/privacy crate + 2 integration test files |
| `crates/rfa-ops` | 9 | `trash.rs`, `conflict.rs`, `jobs.rs`, `journal.rs`, `operations.rs`, `lib.rs`, 2 test files |
| `crates/rfa-index` | 8 | `analyzer.rs`, `duplicates.rs`, `cleanup.rs`, `query.rs`, `persist.rs`, `index.rs`, `lib.rs`, `Cargo.toml` |
| `crates/rfa-thumb` | 8 | cache/worker/lock/placeholder panic hardening + cache updates |
| `crates/rfa-preview` | 6 | `editor.rs`, `hex.rs`, `markdown.rs`, `properties.rs`, `viewer.rs`, `lib.rs` |
| `crates/rfa-net` | 6 | `backend.rs`, `credentials.rs`, `ftp.rs`, `keystore.rs`, `sftp.rs`, `lib.rs` |
| `crates/rfa-fs` | 5 | `volume_caps.rs`, `volume_stats.rs`, `direct.rs`, `lib.rs`, `tests/direct.rs` |
| `crates/rfa-core` | 5 | arena/pipeline/sink panic hardening, lib/snapshot |
| `crates/rfa-archive` | 4 | `stream.rs`, `p6.rs`, `lib.rs`, `tests/archive_tests.rs` |
| `crates/rfa-android` | 3 | `jni_backend.rs`, `global_ref.rs`, `lib.rs` |
| `crates/rfa-nearby` | 3 | `transfer_http.rs`, `identity.rs`, `lib.rs` |
| `crates/rfa-app` | 2 | `src/lib.rs`, `Cargo.toml` |
| `android/` | 13 | `AndroidManifest.xml`, `Bridge.java`, `RfaActivity.java`, `PlayerService.java`, `PdfActivity.java`, `PlayerActivity.java`, `RfaProvider.java`, launcher icon resources |
| `.github/workflows`, `Cargo.*`, `deny.toml` | 6 | `host-tests.yml`, `android-apk.yml`, `Cargo.lock`, `Cargo.toml`, `deny.toml` |
| Docs / branding / plan / scripts | rest (~50 files) | `docs/repair/*` (new notes + evidence PNGs), `docs/initial-code/*` (12 files), `docs/refactoring/*`, `docs/gates/G1.md`, `docs/CONTRACTS.md`, `AGENTS.md`, `README.md`, `branding/*` |

Docs added on branch (new files): `docs/initial-code/{ERROR-REPORT,README,android-platform,lead-integration,rfa-archive,rfa-docs,rfa-index,rfa-net-transfer,rfa-ops,rfa-preview,rfa-ui-smooth-scrolling,rfa-vault}.md`, `docs/repair/{audit-delegation,final-report,issue-tracker,notes-android-ui,notes-core,notes-ops-net,progress,test-plan}.md`, `docs/repair/autonomous-qa/*` (10 files), `docs/repair/evidence/*.png` (9 files). Plus this report `docs/repair/FINAL_REPAIR_REPORT.md`.

---

## 6. Remaining issues, deferred items and manual-review risks

1. **Blocking CI failure at final HEAD:** `crates/rfa-docs/src/xml.rs:100` — `E0502` (`self.buf.len()` while `event` still borrows `self.buf` from `read_event_into`). Both Host Tests `52174060224` and Android Build Check `52174146731` fail on this exact error; no compile/test/clippy/fmt/deny steps ran past it. Fixing this requires a Rust change + new commits, outside this report-only pass.
2. **Android APK not built on final HEAD; emulator smoke never dispatched on this branch.** Old green APK/build/smoke runs on `repair/android-audit` are historical only. Any Java/manifest/Slint/JNI changes since `fe740a1` (including `Bridge.java` 331 lines, new activities, new crates, Argon2 dependency, `Cargo.lock` changes) are **unverified on Android**.
3. **Physical-device verification unavailable** (offline phone / MIUI install+input restrictions); real Keystore, PDF renderer, PlayerService API 34+, SAF/intent flows, real-storage read-only flow and performance remain unverified on device.
4. **`feat/rfa-ui-real-search` (PR #3, `@ 9c61cd9`) is not merged.** Verified with `git merge-tree --write-tree HEAD feat/rfa-ui-real-search`: **CONFLICT (content) in `crates/rfa-ui/ui/collections.slint`** (blobs `93731c1`, `90d4bff`, base `a44786b`). Both sides already replaced the search empty text with `"No matching files"`; the conflict is at `EmptyMessage text`/search section lines in `collections.slint` where the branch keeps its `VirtualNodeList`/ListView rewrite vs. the real-search branch changes (base had `text: VmStore.vm.search.empty-label;`). Search-screen wiring is therefore deferred to a separate merge/resolution.
5. **`fix/audit-http` (`74e6fdd`) remains unmerged**; the lead rewrote the HTTP receiver directly (`ab1386a` + fixes). Old branch is stale and should not be merged as-is.
6. **Vault Argon2id default choice / compatibility:** legacy PBKDF2 headers stay readable and `Vault::create` still uses PBKDF2 by default (`VaultConfig::kdf_iterations`, TODO comment asks for calibrated Argon2id when approved). New vaults get Argon2id only via `Vault::create_with_kdf`; migration via `change_password_with_kdf`/`migrate_kdf`. `docs/initial-code/rfa-vault.md` and `privacy.rs:315` still describe Argon2id as pending — documentation staleness, not runtime behavior. No device-level Keystore or Argon2id benchmarking (19 MiB / 2 iterations / 1 lane defaults, not calibrated for low-end phones).
7. **Vault restore security posture:** symlinks are rejected (root and every path component), but `load_manifest` is intentionally unauthenticated for backward compatibility and HMAC authentication is optional (`with_manifest_key` / `load_manifest_authenticated`; no in-tree caller besides tests enables it). Callers that need authentication must opt in.
8. **New `#[allow]` attributes** on branch (`rfa-vault/src/backup.rs` ×3, `rfa-nearby/src/transfer_http.rs` ×3, `rfa-docs/src/ctx.rs`, `rfa-fs/src/volume_stats.rs`) plus pre-existing `rfa-ui` `android_main` allow and `rfa-ops` `create_undo_action`/`create_redo_action` `dead_code` allows: review against the project's no-unnecessary-allow policy. `copy_file_verified`'s allow remains; crate is new on branch.
9. **Stale/contradictory docs:** `docs/gates/G1.md` says `Bridge.java` is 263 lines, actual file is 331 lines (and total Java shim is 1048 lines vs. G1.3 ~300-line cap); `privacy.rs` / `crypto.rs` / `vault.rs` comments still label Argon2id as TODO/pending; `docs/repair/notes-core.md` TODOs mention `rfa-index` `dedupe_roots` needing a call site (integrated per `31ebb0c`) and archive rarchive buffering fallback.
10. **Deferred/out-of-scope original-audit items** (from `docs/repair/final-report.md`, mostly from the `repair/android-audit` baseline, not newly closed here): real-mode mutations (copy/move/rename/delete/trash/compress through engine with undo) and SAF folder picker remain unwired/read-only; BUG-1 SAF URI/ID contract, BUG-7; theme toggle real verification (RFA-009), remote-screen smoke (RFA-011); DL-2 follow-ups (hardcoded `BackendId(1)` in undo/redo, move-with-replace undo, crash window mid-swap, multi-source copy destination/backup); no demo/real UI state persistence across restarts; `dir_fingerprint` only immediate children; archive zip/7z/rar streaming still uses bounded-buffer fallback; `NativeBackend` Android Keystore not implemented; `rfa-docs` ODP table flattening and FB2 image output are documented TODO limitations.
11. **Stale branch tips:** `fix/audit-vault` and `fix/audit-net` have no commits beyond `b147cf8`; anyone inspecting those branches expecting repair commits will find the work only on `feat/prompt-initial` (`9579af4`, `32b733a`, `8708201`, `c95a576`, `61ad7be`). `fix/audit-vault` was "restored" to the base tip and then the vault work was committed directly.

---

## 7. Handoff commands (cloud only — do not run cargo/gradle locally)

Prerequisites: `gh auth status` authenticated for `callofduty100p-web/rustyfiles-android`; run from repo root on a machine allowed to use `gh`. Never run local cargo/gradle on the phone.

### Host Tests (PR #4)
`host-tests.yml` has **no `workflow_dispatch` trigger** (only `pull_request` to `main`/`rust-rewrite` and `push` to `main`/`rust-rewrite`). After pushing a fix to `feat/prompt-initial`, the PR run is created automatically:
```bash
# trigger: push a commit to feat/prompt-initial (PR #4 re-runs Host Tests automatically)
git push origin feat/prompt-initial

# list/inspect runs
gh run list --workflow host-tests.yml --branch feat/prompt-initial --limit 10
gh run view <run_id> --json status,conclusion,headSha,jobs
gh run view <run_id> --log-failed

# optional if manual dispatch is desired first: add `workflow_dispatch:` to host-tests.yml,
# then:
gh workflow run host-tests.yml --ref feat/prompt-initial
```
Lockfile artifact job produces `cargo-lock`:
```bash
gh run download <host_run_id> -n cargo-lock -D /tmp/rfa-lock
```

### Android Build Check
```bash
gh workflow run android-build.yml --ref feat/prompt-initial
gh run list --workflow android-build.yml --branch feat/prompt-initial --limit 5
gh run view <build_run_id> --json status,conclusion,headSha,jobs
```

### Android APK
```bash
gh workflow run android-apk.yml --ref feat/prompt-initial
gh run list --workflow android-apk.yml --branch feat/prompt-initial --limit 5
gh run view <apk_run_id> --json status,conclusion,headSha,jobs
gh run download <apk_run_id> -n rustyfiles-android-debug-apk -D /tmp/rfa-apk
```
Expected artifact: `rustyfiles-android-debug-apk` containing `android/app/build/outputs/apk/debug/app-debug.apk` and `APK.sha256`.

### Emulator UI smoke
Requires a successful APK run ID from the previous step (`run_id` input is mandatory):
```bash
gh workflow run android-ui-smoke.yml --ref feat/prompt-initial -f run_id=<apk_run_id>
gh run list --workflow android-ui-smoke.yml --branch feat/prompt-initial --limit 5
gh run view <smoke_run_id> --json status,conclusion,headSha,jobs
gh run download <smoke_run_id> -n android-ui-smoke -D /tmp/rfa-smoke
```

### Updating this report with final green run IDs
After all four are green on the same SHA:
1. Capture `git rev-parse HEAD` and `gh pr view 4 --json headRefOid,mergeable,isDraft`.
2. Record the Host Tests run ID/conclusion, Android Build Check run ID/conclusion, Android APK run ID/conclusion (with artifact size/sha256 if available), and Smoke run ID/conclusion under §4, replacing "not yet run on final HEAD".
3. Update §7/§8 sign-off only if Host Tests, Android Build Check, Android APK, and Smoke are all `completed/success` on the record HEAD; otherwise keep the blocker note.

---

## 8. Sign-off status

**Full acceptance criteria are NOT met at this time. Full sign-off is withheld.**

What prevents sign-off:
1. **Host Tests on final HEAD `892d751` is red** (`52174060224` failed clippy/compile on `rfa-docs/src/xml.rs:100` E0502); no green Host Tests run exists on any commit of the current repair head.
2. **Android Build Check on final HEAD is red** (`52174146731`, same `rfa-docs` compile error).
3. **No Android APK build and no emulator UI smoke** have been run successfully (or at all for smoke) on `feat/prompt-initial`; historical green `repair/android-audit` runs do not verify this branch.
4. **Verification gaps:** physical-device checks unavailable; legacy unauthenticated `load_manifest` / optional HMAC; PBKDF2 default for `Vault::create`; new `#[allow]` attributes and stale docs/G1 line-count need manual review; PR #3 search wiring unmerged with a confirmed `collections.slint` conflict.
5. **Process/scope:** this pass was report-only and made no source edits, so it could not itself clear the compile blocker.

**What is ready:** all repair branches except `fix/audit-http` are merged or their work is represented on `feat/prompt-initial`; the P0/P1 code (vault hardening, HTTP receiver rewrite, ops/net/fs/archive/docs/index repairs, Android lifecycle/PDF/media fixes, CI lockfile job and Cargo.lock) is committed and pushed to PR #4 (draft). Once the `xml.rs` borrow error is fixed and the four cloud workflows are green on one HEAD, and the manual-review items above are dispositioned, sign-off can be re-evaluated.
