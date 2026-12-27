# `rfa-vault` — initial P13 code (privacy, encrypted vault, backup/sync)

Status: **built, not compiled or tested** — owner asked for a code-writing phase only
(`do not run cargo build/check/test/clippy/rustfmt`). Everything below describes code that
was written and reviewed by hand, not verification results. Nothing was measured on a
device.

- Branch: `feat/init-vault-backup` (worktree `/data/data/com.termux/files/home/rustyfiles-wt/init-vault`)
- Base: `16f55ef`
- Workspace membership: automatic via `members = ["crates/*"]`; root `Cargo.toml`/`Cargo.lock`
  were **not** edited.
- Model: DeepSeek (coding agent), per `AGENTS.md`.

## Files

| Path | Purpose |
|---|---|
| `crates/rfa-vault/Cargo.toml` | New crate `rfa-vault`; deps only versions already in `Cargo.lock` |
| `crates/rfa-vault/src/lib.rs` | `#![forbid(unsafe_code)]`, module wiring, re-exports, crate docs |
| `crates/rfa-vault/src/error.rs` | `VaultError` typed error enum |
| `crates/rfa-vault/src/crypto.rs` | `ring`-based AES-256-GCM, HKDF-SHA256, PBKDF2-HMAC-SHA256, SHA-256, hex, `SecretKey32`, `Keystore` trait, `MemoryKeystore` (host tests only) |
| `crates/rfa-vault/src/atomic.rs` | Temp-file + `sync_all` + rename atomic writes, test failure hook, no-overwrite commit |
| `crates/rfa-vault/src/blob.rs` | Chunked authenticated blob format (`BlobHeader`, `BlobWriter`, `BlobReader`) + unit tests |
| `crates/rfa-vault/src/vault.rs` | Vault engine (create/open/unlock/lock/add/extract/list/verify/delete/recovery) + unit tests |
| `crates/rfa-vault/src/backup.rs` | Manifests, scanning, one-way/two-way/mirror planner, apply, restore, transform/trash hooks + unit tests |
| `crates/rfa-vault/src/glob.rs` | Dependency-free glob matcher for include/exclude patterns + tests |
| `crates/rfa-vault/src/settings.rs` | `BackupProfile`, `BackupSettings` export/import, `ScheduleSpec`, `JobScheduler` hook + tests |
| `crates/rfa-vault/src/privacy.rs` | `AppLockController` state/timing, hidden-preview/screenshot flags, explanation metadata + tests |
| `crates/rfa-vault/tests/vault_engine.rs` | Vault integration tests (round trip, wrong password, hiding, tamper, atomic failure) |
| `crates/rfa-vault/tests/backup_sync.rs` | Backup/sync integration tests (incremental, conflict, restore, mirror trash, transform) |
| `docs/initial-code/rfa-vault.md` | This report |

## Dependencies (all already in workspace `Cargo.lock`)

| Crate | Version | Why |
|---|---|---|
| `ring` | 0.17.14 (requested `0.17`, `default-features = false`, `alloc` + `dev_urandom_fallback`) | AES-256-GCM, HKDF-SHA256, PBKDF2-HMAC-SHA256, SHA-256, `SystemRandom`. Already used by `rfa-nearby`/`rfa-net`/rustls |
| `serde` | 1.0.230 (`default-features = false`, `derive`, `std`) | Vault header/metadata, manifest, settings, privacy settings |
| `serde_json` | 1.0.157 (`default-features = false`, `std`) | JSON encoding of headers/manifests/settings |
| `thiserror` | 1.0.69 | Typed errors (`VaultError`, `BackupError`) |
| `zeroize` | 1.9.2 (`default-features = false`, `alloc`) | Wipe in-memory key material on lock/drop |
| `tempfile` (dev only) | 3.27.0 | Synthetic temporary directories in tests |

No Argon2 dependency exists in the lockfile, so Argon2id is a documented TODO (below).
No async runtime, no `unsafe`, no platform/JNI dependency.

## Vault API (`rfa_vault::vault`, re-exported at crate root)

- `Vault::create(root, password, VaultConfig { chunk_size, kdf_iterations }, Arc<dyn Keystore>)`
  — creates `vault.json`, `meta.dat`, `blobs/`, returns unlocked. Refuses existing `vault.json`
  and passwords shorter than `MIN_PASSWORD_LEN` (8 chars).
- `Vault::open(root, Arc<dyn Keystore>)` — loads/validates header, stays locked; no keys loaded.
- `unlock_with_password`, `unlock_with_keystore`, `unlock_with_recovery_password`,
  `unlock_with_recovery_file(password, json)`; `lock()` drops and zeroizes keys.
- `add_file(source, name)`, `add_reader(reader, name, plaintext_len)`,
  `extract_file(name, destination)`, `list()`, `verify_file(name)`, `verify_all()`,
  `delete_file(name)`, `remove_orphan_blobs()`.
- `change_password(current, new)`, `set_recovery_password(current, recovery)`,
  `clear_recovery_password(current)`, `export_recovery_file(file_password)`.
- Types: `VaultConfig`, `VaultHeader`, `KeyWrap`, `RecoveryFile`, `VaultEntryInfo`,
  `VerifyReport`, `VerifyFailure`, `VaultError`.

### On-disk format

```text
<root>/
  vault.json      format, vault_id, kdf name, password_wrap, recovery_wrap?, keystore_wrap?, chunk_size
  meta.dat        b"RFAM" || version(1) || nonce(12) || AES-256-GCM(json metadata)
  blobs/<id>.rfav encrypted file content; <id> = 24 random hex chars (12 random bytes)
```

- **Master key:** random 256-bit key per vault. Never stored in plaintext.
- **Key wrapping:** AES-256-GCM with a random 96-bit nonce and AAD bound to
  `context || vault_id`:
  1. `password_wrap`: KEK = PBKDF2-HMAC-SHA256(password, random 16-byte salt, iterations)
     followed by HKDF-SHA256 domain separation with context `rfa-vault:password-wrap:v1`.
  2. `recovery_wrap` (optional): same construction with a separate salt and context
     `rfa-vault:recovery-wrap:v1`, set through `set_recovery_password`.
  3. `keystore_wrap`: opaque blob from the injected `Keystore::wrap_key(alias, &master_key)`;
     alias is `rfa-vault-<vault_id>`. `MemoryKeystore` is provided for host tests only and is
     **not** secure storage.
  4. Recovery file: JSON containing a `KeyWrap` of the master key under a KEK derived with
     context `rfa-vault:recovery-file:v1` and `vault_id`; import rejects other vault ids.
- **Subkeys:** HKDF-SHA256(master_key, salt = vault_id):
  - metadata key: info `rfa-vault:metadata-key:v1`
  - file-key wrapping key: info `rfa-vault:filekey-kek:v1`
- **Metadata:** serialized JSON with entry names, sizes, chunk counts, chunk size, plaintext
  SHA-256 and wrapped per-file keys; encrypted with AES-256-GCM (random nonce, AAD
  `rfa-vault:meta:v1|<vault_id>`), header `RFAM` + version + nonce, replaced atomically.
- **Per-file key:** random 256-bit key per added file, wrapped by the file-key wrapping key
  with AES-256-GCM (random nonce, AAD `rfa-vault:file-key:v1|<vault_id>|<file_id>`) and stored
  only inside encrypted metadata. Wrapped bytes are 60 bytes (nonce || ciphertext 32 || tag 16).

### Blob format (chunked AES-256-GCM, `src/blob.rs`)

Header (36 bytes, little-endian): magic `RFAVBLB1` (8), version `u16` (2), reserved `u16` (2),
chunk size `u32` (4), flags `u32` (4), total plaintext length `u64` (8), random nonce prefix
(8).

Each chunk is `u32 LE plaintext_len || ciphertext || 16-byte tag`.

- **Nonce:** `nonce_prefix (8 random bytes per file) || chunk_index (u32 LE)`. Fresh random key
  and prefix per encryption, so nonces never repeat; counter space is 2^32 chunks per file
  (4 PiB at 1 MiB chunks).
- **Chunk count:** `ceil(total_len / chunk_size)`, minimum 1 (zero-byte files have one empty
  authenticated end chunk).
- **AAD:** full 36-byte header `|| chunk_index (u32 LE) || total_chunks (u32 LE) ||
  plaintext_len (u32 LE) || is_last (u8)`. This authenticates chunk order, chunk position,
  end-of-file, chunk length, total length and header parameters (chunk size, nonce prefix,
  total length).
- **Default chunk size:** 1 MiB (`DEFAULT_CHUNK_SIZE`); accepted range 64 B – 4 MiB; tests use
  256 B. Memory per stream is bounded by one chunk.
- **Streaming:** `BlobWriter::new/append/finish`, `BlobReader::new/read_plain`; `add_reader`
  requires the plaintext length up front and rejects shorter/longer sources with
  `VaultError::SourceChanged`.
- **Typed corruption errors:** `CorruptBlobHeader`, `ChunkAuthenticationFailed { file, chunk }`,
  `Truncated { file, expected, actual }`, `TrailingData`, `UnsupportedFormat`,
  `ChecksumMismatch`, `LengthMismatch`, `BlobNotFound`, `MetadataAuthenticationFailed`,
  `InvalidCredentials`, `CorruptHeader`.

### File-name hiding

- Entry names exist only in encrypted `meta.dat`. Blob files are `blobs/<random-id>.rfav`;
  temp files use random names (`.rfa-<tag>-<random>.tmp`), not entry names.
- Unit test `file_names_and_contents_are_hidden_on_disk` walks the whole vault directory while
  locked and asserts that neither file names nor file bytes contain the entry name or
  plaintext, and that blob ids are 24 hex characters.

### Atomicity and failure handling

- **Add:** encrypt stream to temp file in `blobs/`, `sync_all`, rename to `blobs/<id>.rfav`;
  then atomically replace `meta.dat` (temp + sync + rename). If the metadata write fails, the
  new blob is removed and the old metadata is untouched. Error paths drop a `TempGuard` that
  removes the temp file. A crash between blob rename and metadata rename can only leave an
  unreferenced encrypted blob (`remove_orphan_blobs()` cleans those).
- **Extract:** decrypt to a temp file next to the destination, fsync, verify decrypted size
  and SHA-256 against metadata, then commit with `hard_link` (fails atomically if destination
  exists) falling back to existence-check + rename where hard links are unsupported
  (FUSE/FAT); the temp file is removed on success and on every error.
- **Delete:** metadata removal is committed atomically first, then the blob is unlinked; the
  worst failure leaves an unreferenced encrypted blob, never a dangling entry.
- **Extract never overwrites** an existing destination (`DestinationExists`).
- `write_atomic_with_hook` gives a test seam that simulates failure after temp sync/before
  rename; tests cover atomic-write failure, mid-stream read failure, metadata commit failure,
  source-length mismatch and tampered-extract cleanup.

### Recovery policy (documented in `vault.rs`)

- Recovery password (Q7 suggested answer) is implemented as a separate wrap of the same
  master key; `change_password` re-wraps only, files are not re-encrypted.
- Recovery file is implemented as a password-protected JSON file with the wrapped master key,
  bound to `vault_id`; it only unlocks the matching vault. Store it separately from the vault.
- Losing the Android Keystore entry does not lose data while the password or recovery password
  is known. There is no backdoor: if password, recovery password and recovery file are all
  lost, the vault cannot be decrypted.
- The owner/Q7 decision is not recorded in `docs/gates/G1.md`; both recovery password and
  recovery file are implemented so either policy can be selected by the UI.

### Known vault gaps / TODOs

- **Argon2id TODO (required before release sign-off):** `ring` has no Argon2id and no approved
  Argon2 crate is in `Cargo.lock`. Current KDF is PBKDF2-HMAC-SHA256 + HKDF-SHA256
  (default 600,000 iterations, accepted range 10,000 – 10,000,000, per-wrap random 16-byte
  salt). Header stores `kdf = "pbkdf2-hmac-sha256"` so an Argon2id migration can add a new
  algorithm id and re-wrap the master key without touching blobs.
- No vault folders/hierarchy: entries are a flat name → file map. No rename/replace (duplicate
  names are rejected).
- Plaintext file size (and therefore approximate chunk count) is visible from the blob header
  and file size — size leakage is documented in the privacy explanation metadata.
- `add_reader` needs a known total length; unknown-length streams must be staged first.
- `change_password` preserves the existing iteration count instead of raising it; no password
  strength meter/breach check (only minimum length 8).
- `Keystore` has no delete/rotate method; failed `create` after `wrap_key` may leave an orphan
  keystore alias. Android Keystore implementation (via `rfa-android`) is not written in this
  crate.
- `Vault` is not internally synchronized; wrap it in the worker thread / `Mutex` at the app
  layer. Not connected to UI yet.
- No `zeroize` on plaintext heap buffers dropped on error inside `BlobWriter::buffered`.

## Backup/sync API (`rfa_vault::backup`)

- `BackupEngine::new()` + builder hooks `.with_trash(Arc<dyn TrashSink>)`,
  `.with_transform(Arc<dyn Transform>)`, `.with_conflict_policy(ConflictPolicy)`.
- `plan(&profile) -> Result<SyncPlan, BackupError>` — dry-run preview; no filesystem changes.
- `apply(&profile, &plan) -> Result<RunReport, BackupError>`, convenience `run(&profile)`.
- `restore(&profile, dest_root, &RestoreOptions)` and
  `restore_paths(&profile, &[paths], dest_root, &RestoreOptions)`.
- `manifest_path`, `load_manifest`, `validate_rel_path` helpers.
- Types: `BackupProfile`, `SyncMode::{OneWay, TwoWay, Mirror}`,
  `BackupKind::{Incremental, Full}`, `PlanAction::{Copy, Trash, Conflict, Forget, Unchanged,
  Skip}`, `PlanSummary`, `SyncPlan`, `Manifest`, `ManifestEntry`, `RunReport`, `RestoreReport`,
  `ConflictKind`, `ConflictPolicy::{Manual, Skip, PreferSource, PreferDestination}`,
  `TrashReason`, `TrashSink`, `Transform`, `BackupError`.

### Manifest and incremental scan

- Stored at `<destination>/.rfa-backup/manifest.json` (atomic write, 64 MiB load guard,
  format version 1, profile id and transform id checked on load).
- Entry fields: plaintext `size`, `sha256`, `source_mtime_ns`, `dest_mtime_ns`,
  `dest_stored_size` (raw size of the destination-root file, including transform overhead;
  unknown/0 forces a re-hash).
- `Incremental` reuses the manifest hash only when the side-specific mtime and the relevant
  size match (source: plaintext size; destination: raw stored size, including the encoded size
  with a transform); otherwise the file is hashed (streaming SHA-256). `Full` always
  re-hashes. Files rewritten with the same size and identical mtime within the timestamp
  granularity can still be missed in Incremental mode; `Full` is the fallback.
- Include/exclude patterns: `*` and `?` do not cross `/`, `**` crosses `/`, `**/` matches zero
  or more directories; patterns without `/` match base names at any depth; excluded
  directories are pruned. Compatibility of `**/` relies on Rust 2024 (toolchain 1.100.1; see
  compile risks). Manifest entries for currently excluded paths are preserved, not forgotten.
- Symlinks are never followed (loop/escape safety) and non-UTF-8 names, sockets/FIFOs/devices
  are currently skipped (documented limitation).
- Source files only change the manifest through apply; hashing detects source changes between
  planning and copy (size/SHA-256 verification before commit).

### Planning semantics

Manifest base = last synced/backed-up state.

- **OneWay (backup):**
  - source-only / dest missing → copy (no overwrite).
  - both equal → unchanged.
  - differ: dest equals base → copy source→dest (overwrite); source equals base or both
    changed → conflict (`DestinationDiverged` / `BothChanged`); dest-only unknown file →
    conflict `DestinationDiverged`.
  - source deleted, dest present → `Forget` manifest entry; destination copy is kept (never
    deleted). Dest-only file not in manifest → `Skip` with reason.
- **Mirror (source → destination):**
  - both equal → unchanged; differ or dest missing → copy source→dest (overwrite if exists).
  - source missing, dest present → `Trash` destination copy with reason
    `RemovedFromSource` or `ExtraInDestination` (never direct delete).
- **TwoWay:**
  - both equal → unchanged.
  - one side changed vs base → propagate automatically (copy with overwrite).
  - both changed vs base (or both new with different content) → conflict `BothChanged`.
  - source deleted + dest unchanged → trash destination copy (`RemovedFromSource`).
  - dest deleted + source unchanged → trash source copy (`RemovedFromDestination`).
  - source modified + dest deleted → conflict `DestinationDeleted`; dest modified + source
    deleted → conflict `SourceDeleted`.
  - both deleted → `Forget`.
- **Conflict policies:** `Manual` (default) leaves `Conflict { resolution: Unresolved }` and
  `apply` fails with `UnresolvedConflict` before touching anything. `Skip` records
  `Conflict { resolution: Skip }`, keeps the old base manifest entry so the conflict is
  reported again next run. `PreferSource` / `PreferDestination` become explicit `Copy` or
  `Trash` actions (deletion conflicts: the preferred side wins; if the preferred side is the
  deleted side, the other side's copy goes to trash). All choices appear in the preview plan.

### Apply preflight and execution

- Preflight before any action: profile/plan id and mode match, manifest transform id matches
  engine, no unresolved conflicts, `TrashSink` present if any `Trash` action, and every action
  path is validated as a safe relative path (no absolute/`..`/`.`/empty/NUL/`.rfa-backup`) and
  must exactly equal `<profile root>/<native path>`.
- Copy: create destination parent dirs, copy through temp file in the destination directory
  (`encode` when writing into the destination root if a transform is configured; `decode`
  when writing an encoded destination copy back into the source root), fsync, decode/hash the
  temp file and compare to planned size/SHA-256, then commit (atomic rename for overwrite,
  hard-link/no-overwrite otherwise). Mismatch leaves destination untouched and removes temp.
- Trash: calls `TrashSink::move_to_trash(target_path)`; on `Err` returns `TrashFailed` and
  keeps the manifest entry. There is no `fs::remove_file` of user files anywhere in the backup
  engine.
- Manifest is written atomically at the end of a successful apply; on a mid-run failure the
  manifest is not written and the next run re-scans content hashes, so it self-corrects (a
  partially applied FS state is possible if a later action fails; documented).
- Resulting manifest mtimes for copied files are re-stat'ed from disk after each copy.

### Restore

- Reads `<destination>/.rfa-backup/manifest.json`, checks profile id + transform id.
- Selected paths validated; duplicate selections deduplicated; preflight checks existing
  destination files when `RestoreOptions::overwrite` is false (default) and returns
  `DestinationExists` before writing anything.
- Each file: decode (if transform configured) into a temp file next to the destination,
  fsync, hash plaintext and compare size + SHA-256 to the manifest, then commit (rename over
  for overwrite, no-overwrite commit otherwise). Any mismatch returns `SizeMismatch` /
  `ChecksumMismatch` / `Transform` error and leaves no destination or temp file.
- `RestoreReport { restored: [{ path, bytes, sha256 }], total_bytes }`.

### Hooks and settings

- `Transform` (object-safe, streaming): `id()`, `encode(&mut dyn Read, &mut dyn Write)`,
  `decode(...)`. Manifest stores the transform id; plan/apply/restore fail with
  `TransformMismatch` if the engine's transform differs. No compression/encryption codec is
  bundled; tests use a synthetic XOR transform. Privacy note: destination files are encoded
  through the hook, but `.rfa-backup/manifest.json` keeps **plaintext relative paths, sizes
  and SHA-256 hashes** — use the vault or a protected destination if that metadata matters.
- `TrashSink::move_to_trash(&Path) -> Result<(), String>` — platform/user trash callback; tests
  move files into a trash dir and verify bytes are preserved.
- `TrashReason`: `RemovedFromSource`, `RemovedFromDestination`, `ExtraInDestination`.
- `BackupProfile { id, name, source_root, destination_root, include, exclude, mode, kind }`;
  validation rejects empty ids/names/roots, ids outside `[A-Za-z0-9_-]{1,128}`, equal or
  nested roots (lexical + canonical check at plan time).
- `BackupSettings { format_version: 1, profiles, schedules }`;
  `export_settings` / `import_settings` (JSON, validation: unique profiles, schedules reference
  existing profiles, interval ≥ 15 minutes (Android `JobScheduler` period minimum), one
  schedule per profile).
- `ScheduleSpec`, `ScheduledJob`, `JobScheduler` trait (`schedule`, `cancel`, `list_scheduled`),
  `job_id_for_profile`, `scheduled_job_for`, `apply_schedules`, `cancel_schedule`. No Android
  calls or timers in this crate; the adapter maps plain structs to `JobScheduler`.

### Known backup/sync gaps / TODOs

- Not wired to UI, `rfa-android`, `rfa-ops` trash, or a real `JobScheduler` adapter yet.
- No real compression/encryption codec bundled; Transform hook only.
- Backups of files are not stored through the vault; backup encryption relies on the hook or
  an encrypted destination.
- Sync plan requires hashing all new/changed files in both trees up front (no cached index
  beyond mtime-based manifest reuse); large trees will be slow. No progress/cancel tokens yet
  (should run on the shared worker pool).
- Non-UTF-8 names and symlinks skipped; no sparse-file, permission, xattr or mtime
  preservation on copies (mtime changes on copy; manifest tracks both side mtimes).
- `commit_new_file` fallback for filesystems without hard links does an existence check then
  rename (small TOCTOU window) — POSIX/Android internal storage uses the atomic hard-link
  path.
- Directory fsync after rename is best-effort (some Android/FUSE volumes reject it).
- Manifest is plaintext JSON (see privacy note above); integrity of the manifest itself is
  not authenticated (tampered manifest hash causes restore verify failure, tampered paths are
  rejected by `validate_rel_path`, but a tampered manifest could redirect which backup files
  are restored within the destination root).
- Cross-device restore paths, partial failure rollback, and conflict UI flows not implemented.

## Privacy helpers (`rfa_vault::privacy`)

- `PrivacySettings { app_lock_enabled, lock_on_launch, lock_on_background,
  lock_after_background_secs, lock_after_inactivity_secs, hidden_previews, block_screenshots }`
  with serializable defaults (lock on launch on, background lock off, 60 s background delay,
  300 s inactivity, hidden previews on, screenshot block off).
- `AppLockController::new(settings, credential_configured, now)` and methods:
  `on_user_activity`, `on_background`, `on_foreground`, `tick(now) -> bool` (true when it
  locks), `lock_now`, `on_unlock_succeeded(now)`, `set_credential_configured`,
  `update_settings`, `should_hide_previews`, `should_block_screenshots`, `app_lock_active`,
  `is_locked`, `status() -> PrivacyStatus`, `last_unlock_at`.
  - No fake behaviour: if app lock is requested without a configured credential, lock is
    inactive, `lock_now`/background never claim to lock, and `status()` carries a
    `configuration_warning`.
  - `on_unlock_succeeded` only updates state; the platform/UI performs actual
    PIN/password/biometric verification.
  - Time is passed in as `Instant` (no timers/threads in the crate).
- `PrivacyExplanation { feature, title, summary, protects, limitations }`,
  `privacy_explanations()`, `explanation_for(feature)`: features `hidden_previews`, `app_lock`,
  `screenshots`, `vault`, `local_only`. Hidden previews explanation explicitly says
  "Hidden is not encrypted" / "does not encrypt any file"; vault explanation lists size
  leakage, PBKDF2 status and no-recovery-if-all-keys-lost.

## Tests written (NOT run)

All tests use synthetic data in `tempfile` directories only; no real user files.

- `src/blob.rs`: round trip at sizes 0, 1, chunk−1, chunk, chunk+1, 3×chunk, 3×chunk+17;
  ciphertext hides plaintext and is non-deterministic; tamper every chunk (typed
  `ChunkAuthenticationFailed { chunk }`); reorder/duplicate chunks and swap last two equal-size
  chunks; truncate (mid-ciphertext, missing last chunk, cut header, header-only); trailing
  data; modified header fields (total length, nonce prefix, magic, version); wrong key; empty
  file end chunk; writer source length mismatch; streaming verify + tampered last chunk.
- `src/crypto.rs`: hex round trip/errors, AEAD round trip + tamper/AAD/nonce mismatch,
  `SecretKey32` redaction and length check, password KEK determinism/context separation,
  iteration bounds.
- `src/atomic.rs`: atomic replace leaves no temp files; injected failure keeps original and
  removes temp; no-overwrite commit refuses existing destination.
- `src/vault.rs`: entry name validation (separators, `.`/`..`, control chars, NUL, length),
  password policy, key wrap wrong secret/context/vault id, wrapped file key bound to id.
- `src/backup.rs`: relative path traversal/reserved directory rejection; manifest round trip;
  hostile manifest path rejection; missing manifest returns `None`.
- `src/glob.rs`: exclude/include matching, case sensitivity, `**`/`**/`/`?`/`*`, directory
  pruning.
- `src/settings.rs`: settings export/import round trip; bad version, short interval, duplicate
  profile, unknown schedule profile, bad JSON rejected; profile overlap/bad id validation;
  scheduler hook apply/cancel idempotence.
- `src/privacy.rs`: no credential never fakes lock + warning; launch lock/unlock flow; immediate
  and delayed background lock (59 s vs 60 s); inactivity timeout locks once and activity while
  locked does not unlock; settings/credential updates; hidden previews flag and explanation
  contains "not encrypted"/"does not encrypt".
- `tests/vault_engine.rs`:
  - `vault_round_trip_chunked_and_persisted`: chunk-boundary sizes incl. empty file, `add_file`,
    sorted list, duplicate/unsafe names rejected, verify_all, extract all bytes, locked state
    blocks all operations, reopen with fresh keystore via password, delete persists.
  - `wrong_password_keystore_recovery_and_password_changes`: wrong password typed error leaves
    locked; keystore unlock; missing keystore alias fails as `Keystore` while password still
    works; recovery password set/unlock/wrong; recovery file export/import/wrong password/other
    vault mismatch/tampered vault id; change password (wrong current rejected, old password
    stops working, files not re-encrypted); clear recovery; set recovery while locked; create
    over existing vault refused; short password refused.
  - `file_names_and_contents_are_hidden_on_disk`: locked vault walk asserting no entry names or
    plaintext in any path or bytes; blob ids 24 hex; locked list rejected; names visible after
    unlock.
  - `tampered_vault_data_is_rejected_with_typed_errors`: tamper each of 4 chunks (verify +
    extract fail, no destination/temp), `verify_all` collects failure, reorder chunks 0/1,
    truncate, append trailing byte, garbage blob, empty blob, missing blob (`BlobNotFound`),
    tampered metadata tag (`MetadataAuthenticationFailed`, wrong password still
    `InvalidCredentials`), header tampering (format 99, kdf, iterations 1, chunk size 1,
    password-wrap ciphertext) and restore.
  - `failed_add_and_extract_leave_no_partial_state`: short source, long source, `FailingReader`
    mid-stream error (temp blob removed), `meta.dat` made unreplaceable so metadata commit
    fails (in-memory list unchanged, new blob cleaned up, vault still usable after restore),
    extract refuses existing destination without modification, successful extract leaves no
    temp, tampered-blob extract leaves no destination/temp.
- `tests/backup_sync.rs`:
  - `one_way_backup_incremental_manifest_and_verified_restore`: include/exclude, dry-run plan
    leaves destination untouched, hashes/sizes in manifest, apply, incremental second run
    (modified + added + deleted source; deletion drops manifest entry while destination copy is
    kept), third run skip, restore byte match, restore no-overwrite + explicit overwrite,
    partial `restore_paths`, missing entry error, tampered backup checksum mismatch with no
    partial output, restore after repair.
  - `profile_include_exclude_patterns_are_applied`: include `*.jpg` + `docs/**/*.pdf`, exclude
    `*.tmp` + `cache`; changing includes keeps excluded files and manifest entries.
  - `mirror_deletions_are_routed_to_trash_and_never_direct_delete`: plan preview; apply without
    trash sink fails `NoTrashSink` and changes/deletes nothing and writes no manifest; apply
    with trash sink moves stale destination file to trash (bytes preserved), mirrors source
    deletion to trash (`RemovedFromSource`).
  - `two_way_sync_detects_conflicts_and_propagates_changes`: initial two-sided merge, no-op
    run, deletion propagation to trash on the remaining side (both directions), one-sided
    modification propagation both directions, `BothChanged` conflict blocks Manual apply,
    Skip keeps files and base manifest entry and re-detects next run, PreferSource resolves,
    deletion conflict `DestinationDeleted` blocks Manual apply and PreferSource recreates the
    destination copy.
  - `transform_hook_encodes_destination_payloads_and_verifies_restore`: encoded destination
    payloads hide plaintext, manifest transform id + plaintext hash, plain engine and
    different-id engine rejected with `TransformMismatch`, restore refused without transform,
    incremental run decodes destination for hashing (unchanged), restore decodes and verifies,
    two-way destination-side encoded edit decodes back to source plaintext, corrupted encoded
    payload fails restore with no destination/temp output.

## Compile / review risks (not verified by a compiler)

Because compilation was intentionally skipped, a reviewer should run `cargo check/test/clippy`
and expect to fix small issues, mainly:

1. **`ring` 0.17 API usage:** `Aad::from(&[u8])`, `LessSafeKey::seal_in_place_append_tag`,
   `open_in_place`, `hkdf::Salt::extract` / `Prk::expand(&[info], KeyLen32)` / `Okm::fill`,
   `pbkdf2::derive(..., NonZeroU32, ...)` follow ring 0.17 signatures but were not compiled.
   Feature set `ring = { default-features = false, features = ["alloc", "dev_urandom_fallback"] }`
   assumes those feature names exist in 0.17.14.
2. **`serde_json` with `default-features = false, features = ["std"]`:** relies on `serde/std`
   and `serde_json/std`; all serde calls are standard (`to_vec`, `to_vec_pretty`, `from_slice`,
   `from_str`, `to_string_pretty`, `Value`).
3. **Rust 2024 dead-code/unused-import lints** may flag leftover imports in tests if any were
   missed; `#![forbid(unsafe_code)]` is set on the crate.
4. **Clippy `-D warnings`:** `#[allow(clippy::too_many_arguments)]` is placed on
   `PlanContext::conflict`, `PlanContext::deletion_conflict`, `copy_file_verified`; nested ifs
   in privacy timing were flattened to avoid `collapsible_if`; any remaining clippy findings
   are unverified.
5. **`std::io::Error::other`** requires Rust ≥ 1.74 (toolchain 1.100.1 is pinned).
6. **Workspace lockfile:** root `Cargo.lock` has no `rfa-vault` package entry yet (root
   `Cargo.toml`/`Cargo.lock` were not edited). Cargo will add the local package entry on the
   first build; all third-party versions already exist in the lock.
7. **Trait object coercions** (`Arc<MemoryKeystore>` → `Arc<dyn Keystore>`, `File` →
   `&mut dyn Read/Write`) and `Zeroizing<Vec<u8>>` indexing in vault streaming helpers are
   standard but unverified.
8. **Test expectations that may need adjustment** after a real run: mtime nanosecond precision
   assertions (`source_mtime_ns > 0`, incremental reuse) assume a filesystem with nonzero
   nanosecond mtimes (ext4/f2fs/tmpfs); if a test filesystem has coarse timestamps, a rewrite
   with the same size could be judged unchanged in Incremental mode (full-kind fallback).
   Restore preflight expects `DestinationExists` before any writes; `fresh_dir` is created by
   `create_dir_all` before the first temp write, so "empty dir" assertions account for that.

## Not done (for the lead / next phases)

- No Android Keystore adapter, no UI/screens, no engine command wiring, no `JobScheduler`
  platform adapter, no `rfa-ops::Trash` bridge, no Argon2id, no codec implementations.
- Not built, not tested, not linted, not benchmarked, no APK/device verification, no size
  measurement.
- No `docs/wp/` P13 note yet; root `Cargo.lock` entry for `rfa-vault` is left for the lead.
