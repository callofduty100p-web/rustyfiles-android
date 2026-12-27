# RustyFiles Android — Complete Audit Report (repair pass on `feat/prompt-initial`)

**Audit snapshot:** 2026-12-27T21:43:39Z (2026-12-28 03:43 local, UTC+06:00)  
**Worktree:** `/data/data/com.termux/files/home/rustyfiles-wt/prompt-initial`  
**Branch:** `feat/prompt-initial`  
**HEAD at snapshot:** `490b66a5b67cbb30ac6de10959067ed4b202875a` (`fix(docs,index): address clippy in ctx/xml/zipdoc/tests and borrow root slice in analyzer`)  
**Base:** `main` @ `4008522` (`main` is an ancestor of HEAD; 94 commits on `main..HEAD` at snapshot)  
**PR:** #4 (draft, open, base `main`, head `feat/prompt-initial`, mergeability reported `MERGEABLE`)

> **Snapshot note.** The lead pushed to this branch while this audit was running: HEAD moved
> `892d751` → `75c0162` → `a22d1df` → `490b66a`. Findings tied to earlier SHAs are labelled with
> that SHA. CI results below are the `gh run view` conclusions observed at the snapshot time; this
> branch is still being iterated, so re-check `gh run list --branch feat/prompt-initial --limit 5`
> before treating any status as final. Line numbers are approximate current line numbers at `490b66a`.

---

## 1. Scope and methodology

### 1.1 What was audited

This report audits the **repair pass** committed on `feat/prompt-initial` across `crates/*` and
`android/app`, using the code on disk at the snapshot HEAD and git history from `main..HEAD`.
Focus areas were the nine repaired workstreams named for this pass plus anything else that actually
landed on the branch:

1. `rfa-vault` — KDF/Argon2id versioning and migration, keystore alias lifecycle and creation
   rollback, zeroization, authenticated manifests, transactional restore.
2. `rfa-nearby` — HTTP receiver rewrite (`transfer_http.rs`), CSPRNG pairing/manifest path
   validation (`identity.rs`), public exports (`lib.rs`).
3. `rfa-ops` / `rfa-fs` — trash restore/policy/purge helpers, conflict/job lifecycle fixes,
   restored `volume_caps` API.
4. `rfa-net` — typed unsupported protocols, bandwidth limiter, keystore credential wiring,
   ftp/sftp signatures and credential re-exports.
5. `rfa-archive` — push-based streaming (`WriterSink`), `?Sized` writers, restored base helpers,
   streaming `p6` verification.
6. `rfa-docs` — ZIP local-header/CRC32 verification, XML DOCTYPE/Comment/quick-xml fixes, `ods`
   export and tests.
7. `rfa-index` — analyzer cache fingerprint/dedupe roots, duplicates/hash budget, size-bucket cap,
   DCT pHash + `ImageHashError::TooLarge`.
8. Android — `Bridge.java` intents/pending-intent state, `RfaActivity`, `PlayerService` API 34
   foreground type, `PdfActivity`, manifest permission cleanup.
9. P2 repairs that actually landed — CI lockfile resolution job, `Cargo.lock` sync, compile/clippy
   hygiene, honest repair notes.

### 1.2 What was not re-audited as new repairs

`main..HEAD` also contains the merged initial-code pass (`rfa-preview`, `rfa-thumb`, `rfa-core`,
`rfa-ui`/`rfa-app` read-only real mode, JNI bridge, etc.) and the earlier `repair/android-audit`
baseline (RFA-001..012, SEC-1, DL-2, BUG-10, etc.). Those are **pre-existing branch lineage**, not
new fixes in this repair pass. Their claims in `docs/repair/final-report.md` / `progress.md` /
`issue-tracker.md` refer to the earlier `repair/android-audit` branch and are **not** evidence for
`feat/prompt-initial` at this HEAD.

### 1.3 Method and evidence rules

- Read-only inspection only: `git log/show/diff/status/rev-parse/merge-base`, `grep`/`read` of
  current files, `gh run view/list` and `gh api` (when the branch advanced on the remote).
- **No** `cargo`, `gradle`, build, test, clippy, fmt, commit, push, or source-file modification was
  performed by this audit. Only this report file was created.
- Statements are marked as:
  - **on-disk** = read directly in the current worktree;
  - **CI-verified** = read from a specific GitHub Actions run with its ID and SHA;
  - **code-inspection finding** = deduced by reading code but not executed (clearly labelled,
    especially where no CI run covers the feature).
- A test name is only listed when it exists on disk; a test is **not** claimed to pass unless a
  matching Actions run shows that test step succeeded for the same SHA.

---

## 2. Environment and limitations

| Item | Status |
|---|---|
| Local build/test execution | **Not allowed / not performed** (owner phone-heating policy). All verification is cloud-only. |
| Host Tests at snapshot HEAD `490b66a` | **Failure** — run `52175605423` fails in `cargo clippy --workspace --all-targets -- -D warnings`: `rfa-docs` 39 lint errors, `rfa-index` 33 lint errors (details in §3). Test steps never ran. |
| Android Build Check at snapshot HEAD `490b66a` | **Success** — run `52175618570` (`cargo check --target aarch64-linux-android --workspace`). This is a Rust cross-compile check only; it does **not** run Gradle, javac, or build an APK. |
| Android APK on this branch | **Never succeeded on `feat/prompt-initial`.** Last run was `52158250825` @ `8cb600a` (older commit) and it failed. No APK run on `490b66a`. |
| Android UI Smoke (emulator) on this branch | **Never dispatched** on `feat/prompt-initial`. |
| Physical device | **Not available**; earlier MIUI install/input restrictions remain. No device-level verification of any repair here. |
| Java/Gradle compilation of the Android changes | **Not covered by any run on this branch.** `Android Build Check` only runs `cargo check`; Java files are compiled only by the `Android APK` workflow, which has not been run on this HEAD. |
| `rfa-net --features net` | **Not covered by any verified run at HEAD.** Host Tests step `cargo test -p rfa-net --features net` was skipped because the clippy step failed earlier. The default clippy run does not compile feature-gated modules (`backend.rs`, `sftp.rs`, `ftp.rs`, `keystore.rs`). |
| `rfa-vault` runtime tests | Compiles in the clippy phase on HEAD, but no test execution is verified on this branch (test step skipped). |

---

## 3. Verification matrix (GitHub Actions)

### 3.1 Runs observed at the snapshot (2026-12-27T21:43Z)

| Run ID | Workflow | Head SHA | Event | Conclusion | Notes |
|---:|---|---|---|---|---|
| `52175605423` | Host Tests | `490b66a` | pull_request | **failure** | `Resolve Cargo.lock` job **success**. `Host checks` failed at step 6 clippy: `rfa-docs` (lib + lib test) 39 lint errors, `rfa-index` (lib test) 33 lint errors. `cargo test --workspace`, `cargo test -p rfa-net --features net`, release bench, `cargo deny check`, `cargo fmt --all -- --check` were **skipped**. |
| `52175618570` | Android Build Check | `490b66a` | workflow_dispatch | **success** | `cargo check --target aarch64-linux-android --workspace` passed. No Gradle/Java. |
| `52175163324` | Host Tests | `a22d1df` | pull_request | **failure** | Clippy: `rfa-docs` 49/50 lint errors; `rfa-index` `E0382 borrow of moved value: root` (2 errors). |
| `52175037787` | Host Tests | `75c0162` | pull_request | **failure** | Clippy: `rfa-docs` 50/49 lint errors; `rfa-index` same 2 `E0382` errors. |
| `52174060224` | Host Tests | `892d751` | pull_request | **failure** | Clippy compile error `E0502` at `crates/rfa-docs/src/xml.rs:100` (lib + lib test). `Resolve Cargo.lock` job **success**. All test/deny/fmt steps skipped. |
| `52174146731` | Android Build Check | `892d751` | workflow_dispatch | **failure** | Same `E0502` in `rfa-docs` during workspace cross-check. |
| `52173390704` | Host Tests | `c8ad821` | pull_request | **failure** | `rfa-docs` `E0502`; `rfa-index` mismatched `Path`/`PathBuf` (`analyzer.rs:748,765,782,792`) and shadowed `dir_fingerprint` (`analyzer.rs:1067`). |
| `52172446434` | Host Tests | `4e47be5` | pull_request | **failure** | `rfa-docs` non-exhaustive `Event::Comment`; `rfa-index` missing `RootConfig`/`IndexLocation`/`dir_mtime_ms`, `&i64 as u64` cast, const `f64::sqrt` in `duplicates.rs`. |
| `52171742288` | Host Tests | `2a40b59` | pull_request | **failure** | `rfa-nearby` 57 errors; `rfa-docs` (`header_start`, `OdsReader`, arity/type errors). |
| `52170635733` | Host Tests | `32b733a` | pull_request | **failure** | `rfa-nearby` moved-value in `read_request_head`; `rfa-net` unresolved `credentials` import in feature-off lib test. |
| `52170309596` | Host Tests | `9579af4` | pull_request | **failure** | `rfa-vault` unused Argon2 constant imports (fixed in `32b733a`). |
| `52158250825` | Android APK | `8cb600a` (older) | workflow_dispatch | **failure** | `cargo ndk ... -p rfa-ui` failed on `rfa-fs` missing `Volumes` (fixed later). No APK artifact exists for this branch. |
| `52158246451` | Android Build Check | `8cb600a` (older) | workflow_dispatch | **failure** | Same `rfa-fs` `Volumes` error (fixed later). |

### 3.2 Workflow triggers and how to verify

| Workflow | File | Trigger | What it proves |
|---|---|---|---|
| Host Tests | `.github/workflows/host-tests.yml` | `pull_request` / `push` to `main`, `rust-rewrite` (no `workflow_dispatch`) | fmt, workspace clippy `-D warnings`, `cargo test --workspace`, `cargo test -p rfa-net --features net`, ignored release bench, `cargo deny check`, plus `resolve-lockfile` job (`cargo metadata` only). |
| Android Build Check | `.github/workflows/android-build.yml` | `workflow_dispatch` / `push` paths (`crates/**`, `android/**`, `Cargo.toml`, toolchain, workflow) | `cargo check --target aarch64-linux-android --workspace` (with NDK if present). **No Gradle, No Java.** |
| Android APK | `.github/workflows/android-apk.yml` | `workflow_dispatch` / `push` to `main` | cargo-ndk release `rfa-ui` for arm64-v8a + x86_64, single `librfa_ui.so` check, `llvm-nm` JNI symbol check, Gradle `assembleDebug`, APK artifact `rustyfiles-android-debug-apk`. This is the only workflow that compiles Java. |
| Android UI Smoke | `.github/workflows/android-ui-smoke.yml` | `workflow_dispatch` with `run_id` input | Boots API 30 x86_64 emulator, installs APK artifact from a prior APK run, launches activity, captures screenshots/logcat. |

**Read-only inspection commands:**

```bash
git rev-parse HEAD
gh run list --branch feat/prompt-initial --limit 8 \
  --json databaseId,workflowName,headSha,status,conclusion
gh run view <run_id> --json status,conclusion,headSha,jobs
gh run view <run_id> --log-failed
```

**Claim rule used in this report:** a build/test claim is made only where the relevant step in the
run on the same SHA concluded `success`. At snapshot, the only green build check on HEAD is the
Android Rust cross-compile (`52175618570`). Host tests, clippy as a whole, cargo-deny, fmt, net
feature tests, APK/Gradle, and emulator smoke are **not green** on HEAD.

### 3.3 Historical green runs (not evidence for this HEAD)

| Run | Workflow | Branch @ SHA | Conclusion |
|---:|---|---|---|
| `52150486459` | Host Tests | `repair/android-audit` @ `ec5494e` | success |
| `52147906474` | Android Build Check | `repair/android-audit` @ `ec5ca8e` | success |
| `52149449460` | Android APK | `repair/android-audit` @ `fe740a1` | success |
| `52151732702` | Android UI Smoke | `repair/android-audit` @ `ec5494e` | success |
| `52158212644` | Host Tests | `feat/rfa-ui-real-search` @ `9c61cd9` | success (different branch/PR #3, not merged) |

These do not verify `feat/prompt-initial` @ `490b66a`; they are included only to prevent them from
being misread as current-branch evidence in older docs.

---

## 4. Issue inventory summary

| ID | Severity | Component | Short title | Status |
|---|---|---|---|---|
| P0-VAULT-01 | P0 | rfa-vault | Argon2id KDF, versioned `KeyWrap`, migration, legacy compatibility, header/KDF tamper checks | fixed (verification pending cloud CI) |
| P0-VAULT-02 | P0 | rfa-vault | Keystore alias lifecycle (`delete_alias`/`rotate_key`) and creation rollback | fixed (verification pending cloud CI) |
| P0-VAULT-03 | P0 | rfa-vault | Zeroizing plaintext/writer/reader/KDF buffers | fixed (verification pending cloud CI) |
| P0-VAULT-04 | P0 | rfa-vault | HMAC-SHA256 manifest authentication sidecar | fixed (verification pending cloud CI) |
| P0-VAULT-05 | P0 | rfa-vault | Transactional restore with rollback, progress and cancellation | fixed (verification pending cloud CI) |
| P0-NEARBY-01 | P0 | rfa-nearby | HTTP receiver rewrite (CSPRNG token, streaming multipart, loopback/LAN, path safety, cleanup) | fixed (verification pending cloud CI) |
| P0-NEARBY-02 | P0 | rfa-nearby | CSPRNG pairing code, unconditional manifest path validation, public exports | fixed (verification pending cloud CI) |
| P1-ARCHIVE-01 | P1 | rfa-archive | True streaming extraction (`WriterSink`), unsized writers, restored base helpers, streaming verify | fixed (verification pending cloud CI) |
| P1-OPS-01 | P1 | rfa-ops | Trash restore policy, purge age/size, usage helpers, exports | fixed (verification pending cloud CI) |
| P1-OPS-02 | P1 | rfa-ops | Conflict directory-replace safety, comparison helpers, job lifecycle fixes | fixed (verification pending cloud CI) |
| P1-FS-01 | P1 | rfa-fs | Restored working `volume_caps` API after broken rewrite | fixed (verification pending cloud CI) |
| P1-NET-01 | P1 | rfa-net | Typed unsupported protocol, bandwidth limiter, capabilities | partial |
| P1-NET-02 | P1 | rfa-net | Keystore credential wiring, ftp/sftp connect + resolve signatures, re-exports | partial |
| P1-DOCS-01 | P1 | rfa-docs | ZIP local-header offset parsing, CRC32 verification wrapper, typed `Checksum` | partial |
| P1-DOCS-02 | P1 | rfa-docs | XML DOCTYPE rejection, Comment handling, quick-xml 0.41 decode/borrow, `ods` export | partial |
| P1-INDEX-01 | P1 | rfa-index | Analyzer cache fingerprint, nested-root dedupe, analyzer compile fixes | partial |
| P1-INDEX-02 | P1 | rfa-index | Duplicate hashing budget/cancel, `max_size_buckets`, DCT pHash, `TooLarge` | partial |
| P1-ANDROID-01 | P1 | android/app | Intent handling and pending-intent persistence (`Bridge`, `RfaActivity`) | fixed (verification pending cloud CI) |
| P1-ANDROID-02 | P1 | android/app | `PlayerService` API 34 foreground service type | fixed (verification pending cloud CI) |
| P1-ANDROID-03 | P1 | android/app | `PdfActivity` open/render/recycle/nav/imports/URI permission | fixed (verification pending cloud CI) |
| P1-ANDROID-04 | P1 | android/app | Manifest permission cleanup (removed MediaProjection) and launcher/activities | fixed (verification pending cloud CI) |
| P2-CI-01 | P2 | CI / lockfile | Cloud `resolve-lockfile` job and `Cargo.lock` sync | fixed (verified) |
| P2-BUILD-01 | P2 | workspace | Compile/clippy/format hygiene repairs | partial |
| P2-DOCS-01 | P2 | docs | Repair notes honesty/staleness corrections (android notes, KDF comments) | fixed (verified on disk) |
| P2-DOCS-02 | P2 | docs | Remaining stale/overstated repair notes and reports | deferred |
| P2-DEPS-01 | P2 | deny.toml | Documented `RUSTSEC-2026-0724` zbus ignore | fixed (verification pending cloud CI) |

**Counts:** 26 issues total — **P0: 7**, **P1: 14**, **P2: 5**.  
**Statuses:** fixed/pending CI or verified = 18 (2 verified + 16 pending), partial = 7, deferred = 1.

---

## 5. P0 issues (verified against code on disk)

### P0-VAULT-01 — Argon2id KDF, versioned `KeyWrap`, migration, legacy PBKDF2 compatibility and header/KDF tamper validation

| Field | Detail |
|---|---|
| Severity / component | P0 · `crates/rfa-vault` |
| Files / lines | `crates/rfa-vault/src/crypto.rs:37-114` (KDF constants, `KdfParams`, `validate`), `334-390` (`derive_password_kek`, `derive_password_kek_with_params` with `argon2` + HKDF), `crates/rfa-vault/src/vault.rs:96-183` (`VaultConfig`, `KeyWrap` with optional `kdf`/`memory_kib`/`parallelism`, `KeyWrap::kdf_params`), `297-383` (`create`, `create_with_kdf`), `394`, `514`, `542-612` (`change_password`, `change_password_with_kdf`, `migrate_kdf`), `1008-1085` (`validate_key_wrap`, `validate_header`), `crates/rfa-vault/src/lib.rs:64-67`, `crates/rfa-vault/Cargo.toml:13-24`, `Cargo.lock:373-383` (`argon2 0.5.3`), `Cargo.lock:5848-5858` (`rfa-vault` deps) |
| Failure mode (reproduction) | Create a vault and inspect `vault.json`: before this repair the only password KDF was `pbkdf2-hmac-sha256` (600,000 rounds); there was no API to select or migrate to Argon2id, and header validation did not cross-check that the declared header KDF agreed with the inside of `password_wrap` (or that the wrap parameters matched the declared KDF). |
| Root cause | Initial crate shipped only `ring::pbkdf2` with a single unversioned `KeyWrap` (`salt`, `iterations`, `nonce`, `ciphertext`), a single hard-coded `KDF_ALGORITHM` check, and no KDF parameter validation tied to a typed parameter enum. |
| Fix implemented | `KdfParams::{Pbkdf2HmacSha256, Argon2id}` with `validate()` bounds (PBKDF2 10,000–10,000,000; Argon2id parallelism 1–8, memory 8 MiB–1 GiB, iterations 1–20), default Argon2id constants 19 MiB / 2 iterations / 1 lane (`ARGON2_DEFAULT_*`, crypto.rs:48-57); `derive_password_kek_with_params` derives with PBKDF2 or RustCrypto `Argon2::new(Algorithm::Argon2id, Version::V0x13, ...).hash_password_into` then HKDF-SHA256 domain separation, zeroizing the intermediate IKM; `KeyWrap` gained serde-default optional `kdf`/`memory_kib`/`parallelism` fields so old headers (missing `kdf`) decode as PBKDF2; `Vault::create_with_kdf`, `change_password_with_kdf`, `migrate_kdf` re-wrap only the master key (blobs are not re-encrypted); `validate_key_wrap` validates params and the `kdf` field-vs-params agreement, and `validate_header` rejects top-level `kdf` mismatching `password_wrap`. `Vault::create` still defaults to PBKDF2 via `VaultConfig::kdf_iterations` for compatibility; old PBKDF2 vaults remain readable. |
| Tests | On disk: `crates/rfa-vault/src/crypto.rs` — `password_kek_is_deterministic_and_context_separated` (~564), `password_kek_rejects_out_of_range_iterations` (576); `crates/rfa-vault/tests/vault_engine.rs:918` `argon2id_creation_migration_and_legacy_header_compatibility` (covers Argon2id create, wrong/correct password, recovery password + file using Argon2id, bad params rejection, legacy header without `kdf`, blob bytes unchanged after migration, password change preserving Argon2id, top-level KDF tamper rejected as `CorruptHeader`). Not executed on this branch at snapshot. |
| Status | **fixed (verification pending cloud CI)** — `rfa-vault` compiles in the HEAD clippy phase (no vault errors reported in `52175605423`), but the workspace test step was skipped. |

### P0-VAULT-02 — Keystore alias lifecycle (`delete_alias`/`rotate_key` defaults + `MemoryKeystore`) and vault creation rollback

| Field | Detail |
|---|---|
| Severity / component | P0 · `crates/rfa-vault` |
| Files / lines | `crates/rfa-vault/src/crypto.rs:411-435` (`Keystore::delete_alias`, `Keystore::rotate_key` defaults), `443-522` (`MemoryKeystore` wrap/unwrap/delete/rotate with mutex poison handling and zeroize), `crates/rfa-vault/src/vault.rs:313-383` (`create_with_kdf`: rollback of alias on empty blob, header validation failure, header write failure, and metadata write failure with header removal), `crypto.rs:493-515` (zeroize replaced keys) |
| Failure mode (reproduction) | A `Keystore` implementation had no way to delete a rollback alias or rotate a wrapped key; `Vault::create` returned early after `keystore.wrap_key` on validation/write failures without deleting the alias, leaving an orphan key alias. `MemoryKeystore` stored raw bytes and replaced entries without wiping old key bytes. |
| Root cause | Trait surface only provided wrap/unwrap; creation flow did not clean up on post-wrap failures. |
| Fix implemented | `Keystore` trait now has default `delete_alias` returning `Ok(false)` and default `rotate_key` returning typed `VaultError::Keystore("… does not support in-place key rotation")` (no fake success); `MemoryKeystore` implements both (remove/zeroize old bytes, replace and zeroize existing bytes, errors for missing alias; lock poisoning maps to typed errors). Creation path calls `delete_alias` on empty wrapped blob, header validation failure, header atomic-write failure, and on metadata write failure together with removing the header so a half-created vault is not left behind. |
| Tests | On disk: `crates/rfa-vault/src/crypto.rs:592` `memory_keystore_delete_and_rotate_round_trip` (wrap/unwrap, rotate, missing alias errors, delete, delete missing, unwrap after delete fails). No dedicated unit test was found that injects a failing keystore/write hook to assert creation rollback; rollback is verified by code inspection only. Not executed. |
| Status | **fixed (verification pending cloud CI)**. |

### P0-VAULT-03 — Zeroizing buffers for plaintext chunks, reader plaintext, KDF intermediate, and streaming I/O

| Field | Detail |
|---|---|
| Severity / component | P0 · `crates/rfa-vault` |
| Files / lines | `crates/rfa-vault/src/crypto.rs:351-390` (`ikm.zeroize()` after KDF), `crates/rfa-vault/src/blob.rs:36,209,253,277-300` (`BlobWriter::buffered: Zeroizing<Vec<u8>>`, wipe+clear after each emitted chunk), `blob.rs:351,398,482,495-500` (`BlobReader::plain_buf: Zeroizing<Vec<u8>>`, wipe on discard/end verification), `crates/rfa-vault/src/vault.rs:69,1347,1374` (`Zeroizing` streaming buffers in `encrypt_reader_to_temp`/`stream_decrypt_verify`), `SecretKey32` drop at `crypto.rs:152-158` |
| Failure mode (reproduction) | After a chunk was encrypted/decrypted, the plaintext buffer remained allocated in the process heap until overwritten; the temporary password-KDF IKM was left in stack memory after derivation. A crash/memory disclosure after lock could expose recent plaintext. |
| Root cause | Plain `Vec<u8>`/array buffers without `Zeroize`/`Zeroizing` wrappers; `BlobWriter::finish(self)` destructured fields without consistently wiping remaining buffers. |
| Fix implemented | `BlobWriter::buffered` and `BlobReader::plain_buf` are `Zeroizing<Vec<u8>>`; writer wipes/clears after emitting chunks, reader wipes on end verification of unread plaintext, `BlobReader` replaces buffer with newly decrypted plaintext; KDF IKM is zeroized after HKDF; vault streaming helpers use `Zeroizing` chunk buffers. |
| Tests | On disk (functional, not a direct memory-wipe assertion): `crates/rfa-vault/src/blob.rs` tests include `round_trip_sizes_around_chunk_boundaries` (637), `tampering_each_chunk_is_detected` (664), `reordering_and_duplicating_chunks_is_detected` (694), `truncation_and_trailing_data_are_detected` (758), `modified_header_fields_are_rejected` (804), `empty_file_has_one_authenticated_end_chunk` (846), `writer_rejects_source_length_mismatch_and_streams` (865), `verify_blob_reports_counts_and_rejects_tamper` (890). No dedicated zeroization test exists; wiping is verified by code reading. |
| Status | **fixed (verification pending cloud CI)**. |

### P0-VAULT-04 — Authenticated backup manifests (`manifest.json.mac`, HMAC-SHA256 sidecar)

| Field | Detail |
|---|---|
| Severity / component | P0 · `crates/rfa-vault` |
| Files / lines | `crates/rfa-vault/src/backup.rs:29` (`use ring::hmac`), `46` (`MANIFEST_MAC_FILE_NAME = "manifest.json.mac"`), `52-110` (`BackupError::ManifestAuthentication`, `RestoreCancelled`), `412-423` (`manifest_path`, `manifest_mac_path`), `468-539` (`load_manifest`, `manifest_mac_tag`, `load_manifest_authenticated`), `542-565` (`store_manifest`: writes `manifest.json`, writes hex tag when key present, removes stale `.mac` when no key), `1245-1311` (`BackupEngine::manifest_key`, `with_manifest_key`, `load_verified_manifest`), `1672-1685` (apply stores with key), `crates/rfa-vault/src/lib.rs:52-59` (exports incl. `load_manifest_authenticated`, `manifest_mac_path`, `MANIFEST_MAC_FILE_NAME`) |
| Failure mode (reproduction) | A backup destination's `.rfa-backup/manifest.json` was unauthenticated JSON. Someone who could edit the backup directory could rewrite manifest entries (paths/hashes/mtimes) before a restore or incremental sync; there was no way for a key-holding engine to detect tampering or a missing tag. |
| Root cause | Manifest integrity relied only on per-file SHA-256 checks during copy/restore; there was no MAC over the manifest itself, and no engine-level key option. |
| Fix implemented | `BackupEngine::with_manifest_key(SecretKey32)` enables authentication; `store_manifest` writes a detached `manifest.json.mac` containing hex HMAC-SHA256 over exact `manifest.json` bytes using `ring::hmac`; `load_manifest_authenticated` fails closed when the tag is missing, oversized (>4096 bytes), non-UTF-8, non-hex, wrong length, or mismatches (`BackupError::ManifestAuthentication`), and returns `Ok(None)` only if the manifest itself is absent; `load_verified_manifest` uses it when a key is set, otherwise legacy `load_manifest` (unchanged signature and unauthenticated behavior for compatibility); a no-key engine's apply removes a stale `.mac` so a previously signed manifest is not left with a tag after being rewritten. |
| Tests | `crates/rfa-vault/tests/backup_sync.rs:977` `manifest_hmac_authentication_detects_tampering_and_missing_tag` (verifies `.mac` exists, verified load, restore; tampered manifest bytes fail auth for load/plan/restore; deleting `.mac` fails closed; malformed/wrong tag rejected; legacy no-key apply removes stale tag). Not executed on this branch. |
| Status | **fixed (verification pending cloud CI)**. Note: authentication is opt-in; callers using `BackupEngine::new()` without a key remain legacy/unauthenticated by design. |

### P0-VAULT-05 — Transactional restore with overwrite preservation, rollback, progress and cancellation control

| Field | Detail |
|---|---|
| Severity / component | P0 · `crates/rfa-vault` |
| Files / lines | `crates/rfa-vault/src/backup.rs:93-96` (`ManifestAuthentication`, `RestoreCancelled`), `336-387` (`RestoreOptions`, `RestoreControl` trait, `NoopRestoreControl`, `RestoreReport`), `1700-1741` (`restore`, `restore_with_control`, `restore_paths`, `restore_paths_with_control`), `1743-1905` (`restore_filtered`), `1941-1972` (`create_dir_all_tracked`, `unique_side_path`), `1978-2100` (`copy_file_verified`, `restore_entry_to_temp`), `crates/rfa-vault/src/lib.rs:55-58` |
| Failure mode (reproduction) | A restore of multiple entries wrote and committed files one by one. If a later entry failed verification (corrupt backup payload) or the user cancelled, earlier committed files/created directories were left behind and previously overwritten destination files were lost. There was no progress callback or cancellation hook. |
| Root cause | Restore loop lacked a transaction journal of committed targets/previous files and created directories; it committed directly to final paths and had no control interface. |
| Fix implemented | `restore_filtered` preflights the manifest/profile match, transform match, path validation, symlink rejection (`reject_symlink_path` for root and every target component), overwrite policy, and duplicate path dedupe; each file is decoded and verified to a temp file first; overwrite mode moves an existing target to a unique `restore-backup` side path before atomic replace and records it in `committed`; success deletes preserved previous files, while any error/cancel removes committed new targets, restores preserved originals in reverse order, removes created directories in reverse, leaving no partial destination; `RestoreControl::on_progress(index, total, path)` returning `false` or `is_cancelled()` (checked before entries and during decode via `restore_entry_to_temp`) returns `BackupError::RestoreCancelled`; `restore`/`restore_paths` call with `NoopRestoreControl`. |
| Tests | `crates/rfa-vault/tests/backup_sync.rs:1107` `restore_rolls_back_on_failure_and_cancellation` (tampered last entry rolls back overwritten `a.txt` to prior content and removes `sub/` and temp files; fresh restore removes root dir; `CancelAtPath` reports progress and returns `RestoreCancelled` with no destination left; `CancelMidEntry` cancels during decode; repaired backup restores 3 files; `NoopRestoreControl` success). Not executed on this branch. |
| Status | **fixed (verification pending cloud CI)**. |

### P0-NEARBY-01 — HTTP transfer receiver reimplementation (streaming multipart, CSPRNG token, replay/cancel, bounded IO, loopback/LAN, symlink-safe atomic commit, cleanup)

| Field | Detail |
|---|---|
| Severity / component | P0 · `crates/rfa-nearby` (`transfer_http.rs`, export in `lib.rs`) |
| Files / lines | `crates/rfa-nearby/src/transfer_http.rs`: limits at `34-40`; `random_hex`/`ct_eq` at `53-80`; `TransferToken` at `137-216`; `sanitize_path`/`validate_filename` at `221-320`; bounded line/head reader at `611-757`; streaming multipart `BodyReader`/`process_multipart` at `759-1442`; `TempGuard`/`create_temp_file`/`commit_temp_no_overwrite` at `945-1002`; `HttpReceiver` at `1450-1648`; token validation at `1655-1676`; request routing/handler at `1736-1957`; `crates/rfa-nearby/src/lib.rs:38-63` |
| Failure mode (reproduction) | Pre-repair code (seen at `ab1386a^`) derived a 32-bit token from `SystemTime` microseconds (`format!("{:08x}", now % ...)`) and bound only `127.0.0.1`; the P0 hardening targets — CSPRNG token, constant-time auth/replay checks, streaming multipart uploads, bounded connections/headers/timeouts, explicit LAN opt-in, symlink-safe path handling, atomic no-overwrite commit and cleanup — were missing or weak. |
| Root cause | Token entropy came from time; auth and upload handling were ad hoc; paths were resolved with check-then-use logic; no explicit LAN opt-in or bind separation; receiver implementation needed a from-scratch hardening pass. |
| Fix implemented | `TransferToken::new_with_expiry` uses `ring::rand::SystemRandom` 16 random bytes (32 hex chars = 128 bits), default 5-minute expiry; `validate_token` uses `ct_eq` constant-time compare and rejects expired, used, in-flight, or cancelled tokens (HTTP 403/410); uploads require an active token, mark in-flight/uploading, commit atomically via hard link (with checked rename fallback) and only report success after commit; `HttpReceiver::new` binds `127.0.0.1`; `new_lan` binds `0.0.0.0` explicitly and advertises actual LAN IP or a clear "LAN unavailable" marker; `new_with_bind` canonicalizes destination dir; `run` accepts with `MAX_CONNECTIONS = 8`, socket read/write timeouts 30 s (`IO_TIMEOUT`), bounded request line/header count/bytes (`MAX_HEADER_LINE`, `MAX_HEADER_LINES`, `MAX_HEADER_BYTES`), content length/body caps, 64 KiB chunks; multipart parser streams parts to temp files in canonicalized destination root; `sanitize_path` rejects absolute/drive/backslash/control/`.`/`..`/embedded `..` components and any existing symlink component, re-canonicalizes the deepest existing ancestor and re-resolves at commit time; `TempGuard` removes partial temp files on error/cancel; `process_multipart` cleans up all files created by a failed request. |
| Tests | All `#[cfg(test)]` in `crates/rfa-nearby/src/transfer_http.rs` (lines 1959-2320): `token_has_128_bits_and_expires` (1965), `token_replay_and_cancel_state` (1977), `sanitize_path_rejects_traversal_and_absolute` (1988), `validate_filename_cases` (2004), `sanitize_path_rejects_symlink_escape` (2018, Unix symlink), `qr_payload_roundtrip` (2028), `pairing_session_and_progress` (2039), `response_serializer_has_headers_and_length` (2056), `multipart_parses_multiple_files_and_duplicates` (2068), `multipart_rejects_traversal_and_cleans_up` (2118), `multipart_rejects_truncated_and_oversized_with_cleanup` (2136), `multipart_handles_boundary_split_across_reads` (2183), `http_loopback_upload_and_replay_rejected` (2228, real loopback socket upload + replay/invalid token), `http_stop_terminates_run` (2283). Existing loopback QUIC tests in `crates/rfa-nearby/tests/loopback.rs`. No test exercises LAN-mode (`new_lan`) or `local_lan_ip` on disk. Not executed at HEAD (clippy phase compiled `rfa-nearby` with no reported errors in `52175605423`, but tests did not run). |
| Status | **fixed (verification pending cloud CI)**. |

### P0-NEARBY-02 — CSPRNG pairing code, unconditional manifest path validation, exports

| Field | Detail |
|---|---|
| Severity / component | P0 · `crates/rfa-nearby` (`identity.rs`, `lib.rs`) |
| Files / lines | `crates/rfa-nearby/src/identity.rs:211-244` (`validate_manifest_paths`); `crates/rfa-nearby/src/identity.rs:98-150` (`PairingCode`, `generate`); `crates/rfa-nearby/src/identity.rs:155-177` (`TransferItem::hash` no longer behind `#[cfg(feature = "net")]`); `crates/rfa-nearby/src/lib.rs:38-63` (`QrPayload`, `TransferToken`, `TransferProgress`, `PairingSession`, `sanitize_path`, `validate_filename`, `HttpReceiver`, `PairingCode`, `validate_manifest_paths`, `TransferItem`, `TransferManifest`) |
| Failure mode (reproduction) | Pre-repair `PairingCode::generate()` was a time-derived value (`now % 1_000_000`) and panicked on pre-epoch clocks; `validate_manifest_paths` was compiled as a no-op `Ok(())` when the `net` feature was disabled and only checked leading `/`, exact `.`/`..`, controls, and empty segments (so embedded `..`, backslashes, drive prefixes, over-long components passed); `TransferItem::hash` disappeared without the `net` feature. |
| Root cause | Pairing code used wall-clock microseconds instead of CSPRNG; manifest validation was feature-gated and incomplete; identity types had inconsistent cfg gating. |
| Fix implemented | `PairingCode::generate()` now returns `anyhow::Result<Self>`, draws 4 bytes from `ring::rand::SystemRandom` with rejection sampling to avoid modulo bias (up to 32 attempts, explicit error on CSPRNG failure), errors rather than panicking on pre-epoch clocks, and keeps 300 s expiry with saturating micros arithmetic. `validate_manifest_paths` is unconditional and rejects empty/length >4096, absolute/leading backslash, any backslash, control characters, drive prefixes (`X:`), empty/`.`/`..`/contains-`..` components, and components >255 bytes. `TransferItem::hash` is unconditional; `lib.rs` re-exports `HttpReceiver` and `validate_manifest_paths`/`PairingCode` alongside existing HTTP helpers. |
| Tests | `crates/rfa-nearby/src/identity.rs:248-256` only `an_identity_is_made_once_and_read_back` exists; **no unit test on disk covers `PairingCode::generate` rejection/expiry or `validate_manifest_paths`**; no test found referencing `validate_manifest_paths`/`PairingCode`. |
| Status | **fixed (verification pending cloud CI)** — tests absent for these two helpers. |

---

## 6. P1 issues

### P1-ARCHIVE-01 — True push-based streaming extraction, `?Sized` writers, restored base helpers, streaming verification

| Field | Detail |
|---|---|
| Severity / component | P1 · `crates/rfa-archive` (`stream.rs`, `p6.rs`, `lib.rs`) |
| Files / lines | `crates/rfa-archive/src/stream.rs:24-58` (`Collect` for legacy API), `60-88` (`open_via_rarchive`), `89-106` (`open_entry_limited` restored), `109-164` (`open_from_tar`, `open_single`), `166-220` (`stream_tar_entry<R: Read, W: Write + ?Sized>`), `222-265` (`stream_single_entry<W: Write + ?Sized>`), `267-318` (`WriterSink<'a, W: Write + ?Sized>` implementing `rarchive::Sink` with cancel/write-limit/progress), `321-380` (`stream_rarchive_entry<W: Write + ?Sized>`), `382-430` (`extract_entry_to_writer_stream` pub); `crates/rfa-archive/src/p6.rs:38-56` (`extract_entry_to_writer`), `61-107` (`verify_archive_with_limits` streaming to `std::io::sink()` with cumulative `max_write_bytes` budget and cancel/progress), `109-146` (`archive_ratio`, `test_archive`); `crates/rfa-archive/src/lib.rs:74-77` exports |
| Failure mode (reproduction) | Earlier repair states had a `stream_rarchive_entry` that collected ZIP/7z/RAR data into a `Cursor` (buffer-the-whole-entry fallback), lacked unsized-writer support, and the base `open_entry_limited` helper / `open_via_rarchive` / `Collect` were lost during rewrites, breaking dependents and p6 verification; `verify_archive_with_limits` buffered each entry into memory. |
| Root cause | rarchive integration was written as a collecting sink instead of forwarding callbacks to the caller's writer; generic bounds used `W: Write` (sized) so `&mut dyn Write` or unsized sinks failed; a mid-pass rewrite dropped base helpers. |
| Fix implemented | `WriterSink` implements `rarchive::Sink` and forwards `data(&[u8])` chunks directly to the caller's writer, enforcing cancellation (returns `io::Error` containing `Cancelled` and mapped back), `max_write_bytes` (`ArchiveLimitError::WriteBytes` mapped back), progress reporting and dictionary/memory budgets. `stream_rarchive_entry` opens the archive, checks `dict_size <= max_dictionary_bytes`, runs `a.extract(&mut sink)`, reports `entry not found` when unmatched, flushes and returns bytes written. Tar and single-file compressed formats stream in 64 KiB chunks. `Collect`/`open_via_rarchive`/`open_entry_limited` are restored for the legacy `Box<dyn Read + Send>` API (that legacy API still necessarily collects into a `Vec`). `p6::verify_archive_with_limits` lists entries and streams each non-directory into `std::io::sink()` with per-entry remaining budget, cancellation, and progress; `p6::extract_entry_to_writer` delegates to `extract_entry_to_writer_stream`. Tests were updated in `5e0374c`/`9ffbb3b`. |
| Tests | `crates/rfa-archive/src/p6.rs`: `tar_xz_roundtrip_verify_ratio_extract` (216), `tar_bz2_roundtrip_verify_ratio_extract` (221), `write_limit_and_cancel_are_enforced` (226), `missing_entry_is_an_error` (275), `streaming_extract_no_whole_entry_vec` (303). No new `stream.rs` unit tests found on disk. |
| Status | **fixed (verification pending cloud CI)** — `rfa-archive` compiled in the HEAD clippy phase without reported errors; tests not executed. Documentation nit: `p6.rs:35-37` comment still says zip/7z/rar "still require a bounded buffer"; the code now uses push streaming (`WriterSink`). |

### P1-OPS-01 — Trash restore policy, purge age/size logic, empty/usage helpers and exports

| Field | Detail |
|---|---|
| Severity / component | P1 · `crates/rfa-ops` (`trash.rs`, `lib.rs`) |
| Files / lines | `crates/rfa-ops/src/trash.rs:49-69` (`rename_noreplace` via `rustix::fs::renameat_with(..., NOREPLACE)` on Unix), `71-76` (`path_exists_nofollow`), `257-359` (`restore_with_policy`), `361-386` (`restore` delegates to `Rename`), `419-445` (`list_entries`), `449-490` (`empty`, `total_size`, `empty_trash`, `empty_trash_with_policy`, `trash_usage`), `506-546` (`TrashPolicy`, `is_excluded`, `is_expired`), `562-606` (`RestoreConflict::{Skip, Rename}`, `plan_target`), `609-634` (`TrashPolicyHook`, `purge_expired_with_policy`), `634-678` (`purge_expired_at_with_policy`: age pass with exclusions, then size pass sorted oldest-first), `680-710` (`purge_expired`, `purge_expired_at`, `plan_purge`), `714-722` (`TrashPurgeHook`); `crates/rfa-ops/src/lib.rs:45-48` exports |
| Failure mode (reproduction) | Earlier repair states broke the trash public API/restore behavior (`restore`/`restore_with_policy` mismatch, missing `empty_trash`/`total_size`/effective purge), restore could overwrite existing files or symlinks, purge ignored exclusions/size ordering, and `plan_target` produced wrong names after attempts. |
| Root cause | An earlier rewrite introduced inconsistent helper names and incorrect purge loops; truncating/collapsing changes in `9ffbb3b` and `88c9493` restored behavior. |
| Fix implemented | `restore_with_policy(id, Skip/Rename)` checks trashinfo/blob with `symlink_metadata` (broken symlink counts as existing), computes candidate with `plan_target` (Rename picks `<stem> (<attempt+2>)<ext>`), retries atomic `rename_noreplace` up to 10,000 times on `AlreadyExists`, removes `.trashinfo`, invalidates cached count; `restore` delegates to Rename and errors if skipped; `empty_trash` aliases `empty`; `empty_trash_with_policy` preserves exclusions; `total_size`/`trash_usage` sum listed entry sizes (directories recorded as 0 at trash time, avoiding recursive walks); `purge_expired_at_with_policy` purges excluded-aware age-expired entries then evicts oldest non-excluded entries until total ≤ `max_size` (0 = unlimited), counting successful permanent deletions; `plan_purge` fast-returns 0 only when both `max_age == 0` and `max_size == 0`, otherwise runs the same purge. |
| Tests | `crates/rfa-ops/src/trash.rs`: `test_restore_with_policy_skip` (768), `test_restore_with_policy_rename` (787), `test_restore_never_overwrites_existing_or_broken_symlink` (820), `test_empty_trash_additive` (1039), `test_empty_trash_with_policy_excludes` (1056), `test_restore_conflict_plan` (1076), `test_trash_policy_hook_trait` (1091), `test_purge_expired_with_policy_basic` (1105), `test_purge_expired_with_policy_no_age` (1130), `test_purge_expired_with_policy_respects_exclusion` (1152), `test_purge_expired_with_policy_size_limit_removes_oldest_first` (1174), `test_plan_purge_no_limits` (1197), `test_trash_original_path_validation` (1220), plus legacy `test_purge_expired_*` (943-1035) and `crates/rfa-ops/tests/bug_regressions.rs:94` `trash_restore_conflict_picks_unique_name_and_never_overwrites`. `TrashPolicyHook`/`TrashPurgeHook` traits have one test impl but are not invoked by `Trash` internals; `plan_purge` is not a dry-run preview (it performs the purge). |
| Status | **fixed (verification pending cloud CI)** — `rfa-ops` compiled in HEAD clippy phase without reported errors; tests not executed. |

### P1-OPS-02 — Conflict handling safety/compare helpers and OperationCenter job lifecycle fixes

| Field | Detail |
|---|---|
| Severity / component | P1 · `crates/rfa-ops` (`conflict.rs`, `jobs.rs`, `lib.rs`) |
| Files / lines | `crates/rfa-ops/src/conflict.rs:17-79` (`resolve_conflict`: Replace on a directory no longer calls `remove_dir_all`, returns `Ok(Some(dest))` for merge/stage; files still remove then proceed; Skip/KeepBoth/Ask semantics), `109-184` (`ConflictResolver::resolve_with_plan`, `resolve`), `232-256` (`ConflictPlan`), `259-287` (`ConflictComparison::newer`/`larger`), `290-336` (`compare_entries`); `crates/rfa-ops/src/jobs.rs:25-29` (`lock_unpoisoned`), `471-522` (`find_index`/`admit_next` helpers, `enforce_history`), `683-719` (`admit_next`), `783-855` (`cancel` refuses Done/Failed, idempotent on Cancelled; `complete` requires Running/Paused), `926-970` (`retry`), `1605-1700` (tests); `crates/rfa-ops/src/lib.rs:27-36` exports `ConflictComparison`, `compare_entries`, job types |
| Failure mode (reproduction) | Replace on a destination directory could delete user files (`remove_dir_all`) before merge; `ConflictComparison`/`newer`/`larger` were dead code; `OperationCenter` cancellation state could be overwritten, queue slots were not admitted on cancel/complete, history was unbounded and poisoned locks could panic; test delimiter in `jobs.rs` broke a test. |
| Root cause | Conflict Replace path did not distinguish file vs directory; new comparison helpers were not wired into public API; job registry lacked terminal-state guards and bounded history. |
| Fix implemented | Directory Replace leaves existing directory whole for caller merge/staging; `compare_entries` returns sizes/mtimes/kinds and `ConflictComparison::{newer, larger}` are public; `ConflictResolver::resolve_with_plan` handles ApplyToAll/Merge (Merge returns `generate_unique_name` for files/dirs, skips type mismatches). `OperationCenter` uses `lock_unpoisoned` throughout, `enforce_history` trims terminal jobs to `history_limit`, `admit_next` transitions the oldest queued job when slots are free, cancel is sticky and idempotent, retry transitions failed/cancelled to queued within `retry_limit`, notifier notices are emitted; `compute_speed_bps`/`estimate_eta_seconds` helpers exist. |
| Tests | `crates/rfa-ops/src/conflict.rs`: `test_resolve_conflict_replace_file` (354), `test_resolve_conflict_replace_dir` (365), `test_resolve_conflict_skip` (381), `test_resolve_conflict_keep_both` (393), `test_conflict_resolver_apply_to_all` (407), `test_conflict_plan_labels` (425), `test_conflict_comparison_newer` (435). `crates/rfa-ops/src/jobs.rs`: `test_state_transitions_and_notifications` (1353), `test_history_is_bounded_and_active_jobs_are_kept` (1513), `test_concurrency_limit_and_throttle_config` (1545), `test_poisoned_lock_is_recovered` (1605), `test_cancellation_sticky` (1620), `test_queue_admission_on_cancel_and_complete` (1633), `test_retry_transitions` (1669). Integration `crates/rfa-ops/tests/bug_regressions.rs:17` `job_cancelled_state_is_sticky_and_error_is_exposed`, `:46` `engine_job_failure_surfaces_error`. |
| Status | **fixed (verification pending cloud CI)**. Nuance: `resolve_with_plan(..., ConflictPlan::Compare)` returns `Ok(None)` when destination exists and does not call `compare_entries`; `compare_entries` is currently exercised only by unit test `test_conflict_comparison_newer`, so Compare strategy remains a stub beyond the helper itself. |

### P1-FS-01 — Restored working `volume_caps` API after broken rewrite (`fix/audit-ops` 5c73663)

| Field | Detail |
|---|---|
| Severity / component | P1 · `crates/rfa-fs` (`volume_caps.rs`, `lib.rs`) |
| Files / lines | `crates/rfa-fs/src/volume_caps.rs:15-27` (`MountState`), `29-66` (`VolumeCapabilities::new`: conservative `fs_label=None`, `can_eject` only for SdCard/Usb, `readable/writable=true`, `mount_path=None`), `69-80` (`SafeEjectIntent`), `83-180` (`VolumeCatalogue::new/refresh/capabilities_for/all_capabilities/set_mount_state/set_access/set_fs_label/eject_intent/inner`, `Deref<Target=Volumes>`), `crates/rfa-fs/src/lib.rs:33-35` exports |
| Failure mode (reproduction) | Commit `8708201` (then merged as `8c12362`) replaced `volume_caps.rs` with a rewrite that did not compile (16 errors on `52166038056` / `52166540611`: unresolved imports `MountState`/`SafeEjectIntent`/`VolumeCapabilities`, missing `VolumeCapabilities`, typo `overridded`). On `5c73663` the working API was restored. |
| Root cause | Broken/incomplete rewrite of `volume_caps.rs` landed from the ops branch; methods referenced types not defined/imported. |
| Fix implemented | Current file defines the simple catalogue model: capabilities seeded from provider volumes, `refresh()` inserts new volumes with `or_insert_with` (preserving existing overrides for ids already in the map) and retains only currently listed ids, `capabilities_for`/`all_capabilities` read the cache, setters mutate entries, `eject_intent` returns `None` for unknown or non-ejectable volumes, `Deref` exposes `Volumes` queries. |
| Tests | `crates/rfa-fs/src/volume_caps.rs`: `test_volume_capabilities_from_provider` (223), `test_refresh_updates_capabilities` (241), `test_set_mount_state_access_and_fs_label` (269), `test_eject_intent` (290), `test_all_capabilities_and_deref` (305). |
| Status | **fixed (verification pending cloud CI)**. **Correction to `docs/repair/notes-ops-net.md`:** the traits `VolumeCapabilityProvider`, `SafeEjectController`, `VolumeCapInfo`, and poison-recovering `RwLock` helpers described there are **not present on disk**; `refresh`/`capabilities_for` use `RwLock::read()/write().unwrap()`. The earlier Android Build Check failure `52158246451` on `8cb600a` was caused by the broken rewrite (missing `Volumes` import), fixed by `885c1fc`/`fb20bd2` before this pass's later commits. |

### P1-NET-01 — Typed unsupported protocol, token-bucket bandwidth limiter, protocol capabilities

| Field | Detail |
|---|---|
| Severity / component | P1 · `crates/rfa-net` (`backend.rs`, feature-gated by `net`) |
| Files / lines | `crates/rfa-net/src/backend.rs:233-236` (`NetBackend` struct), `321-398` (`BandwidthLimiter::new/try_consume/rate_bps/is_limited/suggested_chunk_bytes`), `402-423` (`ProtocolCapability`), `425-430` (`protocol_unsupported(name) -> NetError`), `435-465` (constructors), `478-490` (config/reconnect/bandwidth getters), `498-509` (`capabilities()`), `crates/rfa-net/src/lib.rs:54-67` re-exports |
| Failure mode (reproduction) | Pre-repair `protocol_unsupported` was a diverging panic (`-> !`), so unsupported FTPS/WebDAV/SMB paths would abort the app; `BandwidthLimiter` previously initialised tiny token counts and had no refill/pacing helpers. Current code: typed `NetError::Unsupported` maps to `FsError::Unsupported`, limiter refills by elapsed time with 1 MB floor capacity and unlimited mode at `rate_bps == 0`, `suggested_chunk_bytes` gives a throttled chunk hint. `capabilities()` returns SFTP/FTP only. |
| Root cause | Stubs panicked instead of returning typed errors; limiter model had no refill. |
| Fix implemented (actual code) | As above. However, **code-inspection finding at HEAD `490b66a`**: the struct `NetBackend` declares only `sftp_backend` and `ftp_backend` (lines 233-236), while `NetBackend::new`, `without_sftp`, `without_ftp` (lines 436-464) initialise `config`, `reconnect`, and `bandwidth` fields, and `config()`, `reconnect_policy()`, `bandwidth_limiter()` (478-490) read them. With `--features net`, rustc should reject the unknown fields (`E0560`) and missing fields on `self` (`E0609`). `capabilities()` (498-509) also always pushes both `Sftp` and `Ftp` even for `without_sftp()`/`without_ftp()` instances. No `#[cfg(test)]` module exists in `backend.rs`; no verified run has ever compiled `--features net` at this branch. |
| Tests | No unit tests on disk in `backend.rs` for `protocol_unsupported`, `BandwidthLimiter`, or `capabilities()`; only crate-level `net_feature_flag_compile_time_check` in `lib.rs`. |
| Status | **partial** — typed error/limiter code is present but cannot be built/tested until the `net` feature is compiled; struct-field mismatch and unconditional `capabilities()` are unresolved defects. |

### P1-NET-02 — Keystore credential wiring, ftp/sftp connect/resolve signatures, credential re-exports

| Field | Detail |
|---|---|
| Severity / component | P1 · `crates/rfa-net` (`sftp.rs`, `ftp.rs`, `keystore.rs`, `credentials.rs`, `lib.rs`; feature-gated `net`) |
| Files / lines | `crates/rfa-net/src/sftp.rs:47-76` (`SftpBackend { keystore: Option<Arc<dyn KeystoreNoAndroid>> }`, `new`, `with_keystore`), `77-137` (`connect(backend, loc)`: TCP/SSH/session/SFTP subsystem, explicit `NetError::Authentication` for PEM public key without password), `140-194` (`resolve_credentials`: inline first → keystore handle lookup → `NetError::Keystore`), `crates/rfa-net/src/ftp.rs:43-115` (`FtpBackend` same pattern; FTPS returns `NetError::Unsupported`), `crates/rfa-net/src/keystore.rs:25-180` (`InMemoryKeystore` implements full `Keystore` and `KeystoreNoAndroid`), `crates/rfa-net/src/credentials.rs:293-320` (`KeystoreNoAndroid` trait), `crates/rfa-net/src/lib.rs:54-67` (`NetBackend`, `NetLocation`, `NetScheme`, credentials types incl. `Keystore`, `KeystoreNoAndroid`, `NetError`, `FakeKeystore`, `InMemoryKeystore`) |
| Failure mode (reproduction) | Earlier ftp/sftp credential resolution ignored stored credential handles and only accepted inline secrets; `with_keystore` did not exist; `resolve_credentials`/`connect` signatures did not match callers; lib re-exports were missing (run `52170635733` failed with unresolved import `credentials` for the feature-off lib test before cfg gating was restored). |
| Root cause | Keystore bridge was not threaded through protocol backends; feature-gated modules were re-exported unconditionally at one point. |
| Fix implemented | `SftpBackend`/`FtpBackend` hold an optional `Arc<dyn KeystoreNoAndroid>`; `with_keystore(Option<Arc<dyn KeystoreNoAndroid>>)` constructs them; `resolve_credentials` prefers inline secret, then retrieves by `CredentialHandle.id` from the injected keystore, otherwise returns typed `NetError::Keystore`; `connect` takes `&self`/`&SftpBackend` consistently; SFTP public-key-only path returns explicit authentication gap rather than silently ignoring key; FTPS reports typed unsupported; `lib.rs` gates all net modules and re-exports behind `#[cfg(feature = "net")]`. |
| Tests | `crates/rfa-net/src/sftp.rs`: `sftp_connect_refused_returns_connection_error` (525), `sftp_resolve_credentials_inline_password` (545), `sftp_resolve_credentials_inline_public_key` (556), `sftp_resolve_credentials_no_inline_secret` (568, calls `resolve_credentials(&creds, None)` and expects `NetError::Keystore`), `sftp_public_key_without_password_is_clear_gap` (588), `sftp_file_type_to_kind` (615), `sftp_reader_positional_reads` (627), `sftp_map_sftp_error_not_found` (643), `sftp_backend_debug_no_secrets` (652). `crates/rfa-net/src/ftp.rs`: `ftp_connect_refused_returns_connection_error` (519), `ftp_resolve_credentials_inline_password` (535), `ftp_resolve_credentials_no_inline_secret` (545), `ftp_parse_mlsd_line` (565), `ftp_parse_mlsd_time` (586), `ftp_reader_positional_reads` (593), `ftp_map_ftp_error_connection_refused` (607), `ftp_backend_debug_no_secrets` (616). **No test on disk exercises keystore retrieval through `with_keystore` or `InMemoryKeystore`'s `KeystoreNoAndroid` impl**; `keystore.rs` tests only `FakeKeystore` (lines 282-340) and credential redaction. |
| Status | **partial** — modules are behind `#[cfg(feature = "net")]` and no verified run compiles `--features net` at HEAD; besides missing compile coverage, `NetBackend` field mismatch (P1-NET-01) blocks the feature build. |

### P1-DOCS-01 — ZIP local-header offset parsing, CRC32 verification wrapper, typed `Checksum` propagation

| Field | Detail |
|---|---|
| Severity / component | P1 · `crates/rfa-docs` (`zipdoc.rs`, `error.rs`, `xml.rs`, `tests.rs`, `Cargo.toml`) |
| Files / lines | `crates/rfa-docs/src/error.rs:39-44` (`DocsError::Checksum { expected, actual }`), `75-81` (Display); `crates/rfa-docs/src/zipdoc.rs:159-269` (`ZipDoc::open_entry`: gets `header_start`, sizes, method, name, CRC from `by_index_raw`; validates local header signature `0x04034b50`, reads name/extra lengths, computes `data_start` with checked adds and bounds, seeks to data, takes `compressed_size`, wraps Stored or Deflate decoder in `Crc32Reader` over `LimitedRead`); `zipdoc.rs:280-323` (`Crc32Reader` updates `crc32fast::Hasher` as bytes are read, at EOF compares to central-directory CRC and returns `io::Error` carrying `DocsError::Checksum`); `zipdoc.rs:326-340` (`ZipEntryStream` Read impl); `zipdoc.rs:341+` (`load_rels`, `read_entry_prefix`); `crates/rfa-docs/src/xml.rs:197-210` (`map_xml_error` downcasts `io::Error` inner to `DocsError` and returns it so CRC errors survive quick-xml I/O wrapping); `crates/rfa-docs/Cargo.toml` (`crc32fast = "1.5"`); source commits `47fdef8`, `2a40b59`, `c8ad821`, `490b66a` |
| Failure mode (reproduction) | Earlier repair commit lost `header_start`/local-header parsing and the CRC-verifying reader (`52172446434` reported missing `header_start` in zipdoc). A ZIP with a corrupted entry payload or a lying central-directory CRC was not rejected with a typed `DocsError::Checksum`; quick-xml wrapped reader I/O errors into generic `DocsError::Xml`, hiding the typed checksum. |
| Root cause | Rewrite of `zipdoc.rs` replaced the custom local-header reader with an incomplete wrapper; error mapping collapsed `io::Error` to string. |
| Fix implemented | Custom local-header offset parsing (validated signature, name/extra lengths, bounds) feeds `LimitedRead`/`Flate2` streams through `Crc32Reader`; on EOF the computed CRC32 is compared to `entry.crc32()` and mismatch yields `DocsError::Checksum { expected, actual }` via `io::Error::new(InvalidData, DocsError)`. `map_xml_error` unwraps the inner `DocsError` through quick-xml `Error::Io`. Note: CRC is checked lazily when the caller reads to EOF; callers that stop reading early do not trigger the mismatch for that entry (no separate `finalize_crc` method exists on disk despite older notes). |
| Tests | `crates/rfa-docs/src/tests.rs:1104` `zip_crc_mismatch_is_rejected` (constructs a raw stored ZIP with a valid `word/document.xml`, flips the CRC32 in the central directory header, expects `DocsError::Checksum` surfaced through the DOCX reader). Existing `docx_rejects_missing_document_malformed_xml_depth_and_size` (465) covers malformed XML/depth/size. Not executed on this branch. |
| Status | **partial** — code and test are on disk and `cargo check --target aarch64-linux-android` passes (`52175618570`), but Host Tests run `52175605423` still fails workspace clippy with 39 lint errors in `rfa-docs` (e.g. `collapsible_if` in `zipdoc.rs:357`), so the Host Tests gate and the test run are not green. (The `E0502` at `xml.rs:100` reported on `892d751` was fixed by `75c0162` `.into_owned()` and further clippy work in `490b66a`.) |

### P1-DOCS-02 — XML DOCTYPE rejection, `Comment` handling, quick-xml 0.41 decode/borrow fixes, `ods` module export

| Field | Detail |
|---|---|
| Severity / component | P1 · `crates/rfa-docs` (`xml.rs`, `lib.rs`, callers `docx.rs`, `xlsx.rs`, `epub.rs`, `fb2.rs`, `rtf.rs`, `odt.rs`, `ods.rs`, `ctx.rs`) |
| Files / lines | `crates/rfa-docs/src/xml.rs:1-11` (docs: DOCTYPE/DTD rejected, custom entities not expanded), `55-84` (`XmlStream::new/with_max_buffer`), `86-108` (`next_event`: `self.reader.decoder().to_owned()`, `read_event_into(&mut self.buf)?.into_owned()` to detach event before `self.buf.len()` check, max buffer check, depth increment), `122-141` (`Text`/`CData` use `.decode()`), `143-182` (`GeneralRef`: numeric char refs resolved, predefined + common HTML named entities, unknown left literal), `184` (`Event::Comment(_) | Event::Decl(_) | Event::PI(_) => continue`), `185-187` (`Event::DocType(_) => Err(DocsError::Xml("DOCTYPE declaration rejected"))`), `197-210` (`map_xml_error`), `215-229` (`attrs_of` uses `decoded_and_normalized_value(XmlVersion::Implicit1_0, decoder)` with 256-attr cap), `285+` (`parse_dc_meta` match arms collapsed in `490b66a`); `crates/rfa-docs/src/lib.rs:57` (`pub mod ods`), `75` (`pub use ods::OdsReader`), `102` (`DocumentReader::Ods`), `177` (kind dispatch); commit `c8ad821` added Comment arm, `2a40b59` restored `.decode()`/`ods`, `75c0162` fixed event borrow, `490b66a` clippy followed |
| Failure mode (reproduction) | Earlier repair states: `quick_xml 0.41` API mismatch (`xml_content()` no longer available → `.decode()`), exhaustive match missed `Event::Comment(_)` (run `52172446434` `E0004`), `OdsReader`/`ods` module was not exported (`52171742288` “cannot find type OdsReader”), and `Event` borrowed `self.buf` while `self.buf.len()` was read (runs `52174060224`/`52174146731` `E0502` at `xml.rs:100`). DOCTYPE declarations were skipped rather than rejected at the initial stage; entity expansion was avoided only by not expanding custom refs. |
| Root cause | Incremental repairs against a newer quick-xml than the code was originally written for; missing `Comment` arm; module declaration/re-export missing; borrow of Event across buffer length check. |
| Fix implemented | As listed above: DOCTYPE now returns typed `DocsError::Xml` instead of continuing; Comment/Decl/PI skipped; quick-xml 0.41 APIs updated (`.decode()`, `.into_owned()` event detach, `decoded_and_normalized_value`); `ods` module and `OdsReader` exported and wired into `DocumentReader`; typed DocsError preserved through XML reader I/O errors. |
| Tests | No dedicated unit test for DOCTYPE rejection or XML comments exists in `crates/rfa-docs/src/tests.rs` or `xml.rs` on disk (grep found no DOCTYPE/comment test). Existing tests covering XML paths: `docx_rejects_missing_document_malformed_xml_depth_and_size` (tests.rs:465), `ods_streams_tables_repeats_and_limits` (725), `epub_rejects_missing_container_and_unsafe_opf_path` (911), `sniffing_unknown_extensions_and_rejecting_binaries` (1036), plus the 23 tests in `tests.rs` overall. |
| Status | **partial** — all workspace compile errors are resolved and Android cross-check is green (`52175618570`), but Host Tests clippy fails in `rfa-docs` at `490b66a` (`52175605423`, 39 lint errors), so tests/fmt have not run. Add DOCTYPE/comment regression tests when the crate is green. |

### P1-INDEX-01 — Analyzer cache invalidation via `dir_fingerprint`, nested-root dedupe, analyzer root-slice compile fixes

| Field | Detail |
|---|---|
| Severity / component | P1 · `crates/rfa-index` (`analyzer.rs`, `cleanup.rs`, `duplicates.rs`) |
| Files / lines | `crates/rfa-index/src/analyzer.rs:335-350` (`dedupe_roots`: drops later roots nested inside an earlier root, preserves order), `353-413` (`dir_fingerprint`: dir own mtime+size plus sorted immediate children `(name, mtime, size)` capped at 512 children, golden-ratio-style wrapping hash), `427-460` (`from_cached`/`to_cached` include `dir_fingerprint`), `699-...` (`analyze_with_progress`: `let enabled_roots = dedupe_roots(roots)` at 715, iterates `for root in &enabled_roots` at 738, borrows `root` for `symlink_metadata`/`note_error`/`record_error`/`stats_for`/`scan_dir`), `868-1070` (`scan_dir`: computes `let current_fingerprint = dir_fingerprint(dir)` at 891, validates cached entry with `cached.path == dir && cached.complete && cached.dir_fingerprint == current_fingerprint` and returns cached subtree, stores new fingerprint with stats at end), fixes in `31ebb0c`, `c8ad821`, `892d751`, `490b66a` |
| Failure mode (reproduction) | Cache validation compared only `dir_mtime_ms`; nested file content changes that left the directory mtime resolution unchanged could reuse stale analysis. Passing nested roots (e.g. `/a` and `/a/b`) counted entries twice. Intermediate repair code failed to compile: `RootConfig`/`IndexLocation`/`dir_mtime_ms` missing, const `f64::sqrt`, shadowed `dir_fingerprint` binding, moved `PathBuf` root in the root loop, mismatched `&Path`/`PathBuf` arguments (`52172446434`, `52173390704`, `52175037787`, `52175163324`). |
| Root cause | Initial analyzer cache key was directory mtime only; root list was not deduped; repai-agent edits left stale identifiers and a local variable shadowing the `dir_fingerprint` function. |
| Fix implemented | As above: `dedupe_roots` called at start of `analyze_with_progress`; `CachedAnalysis.dir_fingerprint` stored/compared; `scan_dir` uses renamed local `current_fingerprint`; root loop iterates references (`for root in &enabled_roots`, `490b66a`) and passes `root`/`&root` consistently. Note `dir_fingerprint` covers immediate children only (deep changes with identical immediate child mtime/size can still evade it); hashing is non-cryptographic and capped at 512 children, so very large dirs or same-mtime rewrites are a documented residual limitation. |
| Tests | `crates/rfa-index/src/analyzer.rs`: existing `totals_match_tree_and_are_deterministic` (1110), `hidden_exclusions_and_top_limits` (1150), `cancellation_before_and_during_scan` (1174), `max_entries_truncates_and_marks_truncated` (1205), `missing_root_counts_as_inaccessible` (1222), `age_buckets_classify` (1233), `cache_reuse_keeps_totals` (1261, MemCache hit keeps totals). **No test on disk specifically asserts fingerprint invalidation after a file change, and none tests `dedupe_roots`.** |
| Status | **partial** — compiles (`52175618570`), but Host Tests clippy fails at `490b66a` with 33 lint errors in `rfa-index` (`52175605423`) and tests are skipped; add focused invalidation/dedupe tests. |

### P1-INDEX-02 — Duplicate hashing budget/cancel, `max_size_buckets`, DCT pHash and `ImageHashError::TooLarge`

| Field | Detail |
|---|---|
| Severity / component | P1 · `crates/rfa-index` (`duplicates.rs`) |
| Files / lines | `crates/rfa-index/src/duplicates.rs:40-82` (`DuplicateConfig` incl. `max_size_buckets` default 0), `282-298` (`max_size_buckets` truncation: iterates `BTreeMap` in size order, keeps first N size buckets), `569-628` (`hash_file`: `symlink_metadata` initial len, optional `partial_bytes` limit clamped to file len, per-chunk metadata re-read to abort with `HashOutcome::Io` if file shrank, cancel check each loop, budget spend/`BudgetExhausted`, BLAKE3), `186-218` (`budget_allows`/`spend_budget`), `639-657` (`ImageHashError::{Io, Decode, TooLarge { pixels, max }}`, `ImageHash::hamming_distance`), `706-730` (`dct2_32` 2D DCT), `732-786` (`compute_image_phash`: dimensions-first pixel cap (`TooLarge` if `w*h > max_decode_pixels`), decode, `to_luma8`, resize 32×32, 2D DCT, 8×8 low-frequency coefficients, mean threshold bits), `790-820` (`find_similar_images`: bounded by `max_images`, failures recorded, groups labeled `Similar`), fixes across `a7a0684`, `31ebb0c`, `9ffbb3b`, `c8ad821` |
| Failure mode (reproduction) | Earlier duplicates code had unbounded size-bucket map memory, could hash a file while it shrank (producing inconsistent partial/full hash buckets or wrong duplicates), `compute_image_phash` had const-context `sqrt` compile errors and cast issues; there was no pixel-limit typed error. |
| Root cause | Duplicate scanner stored unbounded buckets and hashed without re-checking metadata or enforcing budget cleanly; pHash implementation was incomplete/compile-broken. |
| Fix implemented | `max_size_buckets` truncates size map after scan (default 0 = unlimited); partial/full hashing checks `budget_allows` before each file and `spend_budget` per read chunk, returning truncated without creating false groups; metadata is re-read before each chunk and a shrunk file returns `Io` (inaccessible) rather than a partial digest; DCT pHash resizes to 32×32 grayscale, computes 2D DCT, takes top-left 8×8 coefficients, binarizes vs their mean, returns `ImageHash` used with `DuplicateKind::Similar`; dimension check returns `ImageHashError::TooLarge { pixels, max }` before decoding. |
| Tests | `crates/rfa-index/src/duplicates.rs`: existing `finds_exact_groups_and_reclaimable` (856), `includes_empty_when_requested_and_respects_size_filter` (879), `limits_cancel_and_progress` (907), `max_hash_budget_truncates_without_false_groups` (944), `image_phash_similar_vs_exact_labels` (956). **No test exercises `max_size_buckets` truncation or the mid-hash file-shrink path.** No cancellation token is passed into `compute_image_phash` (doc comment notes this); image format support depends on enabled `image` features. |
| Status | **partial** — compiles (`52175618570`), Host Tests clippy still failing in `rfa-index` at `490b66a` (33 lints, `52175605423`), tests skipped. |

### P1-ANDROID-01 — Intent handling (VIEW/SEND ClipData/EXTRA_TEXT) and pending-intent persistence across recreation

| Field | Detail |
|---|---|
| Severity / component | P1 · `android/app` (`Bridge.java`, `RfaActivity.java`) |
| Files / lines | `android/app/src/main/java/dev/rustyfiles/android/Bridge.java:25-31` (`rfa_ui` load with `rfa_android` fallback), `32-39` (`volatile activity`, `pendingIntentUri/Mime`, `ConcurrentHashMap`, `AtomicLong` session ids from earlier SEC-1 baseline), `47-49` (`attach`/`detach`), `51-89` (`onIncomingIntent`: VIEW data or ClipData item 0; SEND EXTRA_STREAM, then ClipData, then EXTRA_TEXT → `pendingIntentUri=null`, `pendingIntentMime="text/plain"` and return; URI/mime set; otherwise clears both), `91-101` (takePendingIntentUri/Mime), `103-115` (`savePendingIntent`/`restorePendingIntent` into Bundle keys `pending_uri`/`pending_mime`); `android/app/src/main/java/dev/rustyfiles/android/RfaActivity.java:13-14` (unused `KEY_PENDING_*` constants), `17-29` (`onCreate`: super, `Bridge.restorePendingIntent(state)`, `Bridge.onIncomingIntent(getIntent())`; `onNewIntent`: `setIntent(intent)` then `onIncomingIntent`), `32-36` (`onSaveInstanceState` -> `Bridge.savePendingIntent`), `39-44` (tree picker result -> `Bridge.onTreeResult`), `47-58` (low-memory callbacks), `61-64` (`onDestroy` -> `Bridge.detach`); `AndroidManifest.xml:30-55` (`.RfaActivity` launcher with MAIN/LAUNCHER, VIEW content/file, SEND `*/*` filters) |
| Failure mode (reproduction) | Previously `onIncomingIntent` read only `getData()` (VIEW) / `getParcelableExtra(EXTRA_STREAM)` (SEND) and never looked at `ClipData` or `EXTRA_TEXT`, so shared files from apps using ClipData/text-only shares were dropped. Pending URI/mime lived only in static fields, so an activity recreation (rotation/config change) could lose the pending share before Rust consumed it. |
| Root cause | Java shim never implemented ClipData/EXTRA_TEXT extraction or saved pending state to `Bundle`. |
| Fix implemented | As above: ClipData and EXTRA_TEXT support, text-only share signalled via `text/plain` mime with empty/null URI; static save/restore helpers invoked from `RfaActivity.onCreate`/`onSaveInstanceState`; `onNewIntent` forwards new intents; `detach` clears the static activity reference on destroy. Note: `RfaActivity` itself does not call `Bridge.attach(this)`; on this branch attachment occurs through the Rust `android_main` -> `rfa_android::init_from_android(vm, activity)` (`crates/rfa-ui/src/lib.rs:41-52`, `crates/rfa-android/src/jni_backend.rs:575-619`) which invokes `Bridge.attach` via JNI. `KEY_PENDING_URI`/`KEY_PENDING_MIME` constants are unused; Bundle keys are duplicated in `Bridge.java`. |
| Tests | No Java unit/instrumentation tests exist for `Bridge.onIncomingIntent`/`savePendingIntent`/`restorePendingIntent` on disk; existing host tests in `crates/rfa-android/tests/host_bridge.rs` test JNI codec/bridge pieces only. Not compiled or run on this branch (no Gradle/APK run on HEAD). |
| Status | **fixed (verification pending cloud CI)** — Java/Gradle compilation not yet run on this branch. |

### P1-ANDROID-02 — `PlayerService` API 34 foreground service type

| Field | Detail |
|---|---|
| Severity / component | P1 · `android/app` (`PlayerService.java`, `AndroidManifest.xml`) |
| Files / lines | `android/app/src/main/java/dev/rustyfiles/android/PlayerService.java:60-76` (`onStartCommand`: on `Build.VERSION.SDK_INT >= UPSIDE_DOWN_CAKES` calls `startForeground(NOTIFICATION_ID, buildNotification(), ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK)`; else legacy two-arg `startForeground`; `START_NOT_STICKY`), `78-96` (notification builder with immutable PendingIntent to `PlayerActivity`), `98-113` (prepare player), `130-140` (channel creation), `139-165` (release); `AndroidManifest.xml:13-14` (`FOREGROUND_SERVICE_MEDIA_PLAYBACK` permission kept), `76-80` (`PlayerService` `foregroundServiceType="mediaPlayback"`) |
| Failure mode (reproduction) | On Android 14+ (API 34), calling `startForeground(id, notification)` without a foreground service type for a service declaring `mediaPlayback` throws `MissingForegroundServiceTypeException`/`AndroidException` and crashes or fails to start playback service. |
| Root cause | Service only used the pre-API-34 two-argument `startForeground` path. |
| Fix implemented | API-34+ branch uses the three-argument `startForeground` with `ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK`; pre-34 path unchanged. Manifest declares `foregroundServiceType="mediaPlayback"` and keeps `FOREGROUND_SERVICE_MEDIA_PLAYBACK`. |
| Tests | None on disk for `PlayerService`; no Android API 34 emulator run (smoke workflow uses API 30 and has not run on this branch anyway); no device. |
| Status | **fixed (verification pending cloud CI)** — code present; API 34 runtime behavior unverified. |

### P1-ANDROID-03 — `PdfActivity` open/render/recycle/navigation/imports/URI permission

| Field | Detail |
|---|---|
| Severity / component | P1 · `android/app` (`PdfActivity.java`) |
| Files / lines | `android/app/src/main/java/dev/rustyfiles/android/PdfActivity.java:1-17` (imports including `android.content.ContentResolver` at 12 and `android.view.Gravity` at 14; corrected in `51f2ada`), `20-113` (`onCreate`: builds header/Prev/Next/page indicator/ImageView/Close footer, reads `EXTRA_URI` and calls `open`), `117-128` (`navigatePage` clamps 0..pageCount-1, renders, updates indicator/buttons), `130-146` (`buttonByTag` helper is dead code now that direct fields are used), `149-183` (`renderPage`: downscale to max 1024×1024, `PdfRenderer.Page` try-with-resources, render to ARGB_8888 bitmap with white erase, recycle previous `currentBitmap` before assigning new, Toast on failure), `185-202` (`closeRenderer`: recycle bitmap, close renderer/descriptor, reset page), `204-208` (`onDestroy`), `210-223` (`ensureUriPermission`: for `content` scheme calls `takePersistableUriPermission(uri, FLAG_GRANT_READ_URI_PERMISSION)` catching `SecurityException`), `225-245` (`open`: ensure permission, `openFileDescriptor(uri, "r")`, `new PdfRenderer(descriptor)`, render page 0, update indicator/buttons; on exception `closeRenderer()` + `showError` Toast + finish); `AndroidManifest.xml:82-88` activity declaration |
| Failure mode (reproduction) | Intermediate repair commit (`00cab49`/`51f2ada` context) had invalid imports (`android.widget.LinearLayout.LayoutParams`, `android.widget.Gravity`), double/inconsistent URI permission taking (read+write flags in `open` plus `ensureUriPermission`), no recycle of prior bitmaps, broken Prev/Next wiring via tag lookup, and exceptions on corrupt/password-protected PDFs were uncaught. |
| Root cause | Repair edit used wrong package for `Gravity`/`LayoutParams`, duplicated permission logic, and did not track `currentBitmap`. |
| Fix implemented | `51f2ada` fixed imports to `android.view.Gravity` and added `ContentResolver`; URI permission is taken only in `ensureUriPermission` with read flag and `SecurityException` handling; `open` creates `PdfRenderer`, renders first page, updates navigation; `renderPage` downsizes and recycles old bitmap; `closeRenderer` closes renderer and descriptor; exceptions show a Toast; Prev/Next buttons enable/disable at page boundaries with direct field references. |
| Tests | None on disk for `PdfActivity` (no instrumentation tests). Android APK/Gradle has not built this code on this branch; no device/emulator PDF test. Dead `buttonByTag` and tag constants remain as cleanup debt. |
| Status | **fixed (verification pending cloud CI)**. |

### P1-ANDROID-04 — Manifest permission cleanup and launcher/activity declarations

| Field | Detail |
|---|---|
| Severity / component | P1 · `android/app` (`AndroidManifest.xml`) |
| Files / lines | `android/app/src/main/AndroidManifest.xml:4-19` (permissions: `MANAGE_EXTERNAL_STORAGE`, `READ_EXTERNAL_STORAGE` maxSdk 32, `WRITE_EXTERNAL_STORAGE` maxSdk 29, `FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_DATA_SYNC`, `FOREGROUND_SERVICE_MEDIA_PLAYBACK`, `POST_NOTIFICATIONS`, `INTERNET`, `ACCESS_WIFI_STATE`, `CHANGE_WIFI_MULTICAST_STATE`; **no** `FOREGROUND_SERVICE_MEDIA_PROJECTION`), `30-55` (`.RfaActivity` launcher + VIEW content/file + SEND `*/*` intent filters), `57-66` (legacy `android.app.NativeActivity` `exported=false`), `68-74` (`PlayerActivity`), `76-80` (`PlayerService` mediaPlayback), `82-88` (`PdfActivity`), `90-95` (`MainActivity` diagnostics), `97-100` (`JobService` dataSync), `102-110` (`RfaProvider` non-exported with `grantUriPermissions=true`) |
| Failure mode (reproduction) | Commit `dbcd884` added an unnecessary `FOREGROUND_SERVICE_MEDIA_PROJECTION` permission (nothing in the app uses MediaProjection); the repair branch initially documented it as required for Android 14+ then removed it in `674653d` after correcting the API-34 foreground type path (which uses `FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK`, not media projection). Launcher was moved to `.RfaActivity` (which hosts NativeActivity with `lib_name=rfa_ui`) so Java lifecycle callbacks are available. |
| Root cause | Misdiagnosis of Android 14 foreground service requirement as MediaProjection; launcher intent filters needed to be on the Java `RfaActivity` rather than platform `NativeActivity`. |
| Fix implemented | `FOREGROUND_SERVICE_MEDIA_PROJECTION` is absent from the final manifest; all original permissions kept; `.RfaActivity` is the exported launcher with MAIN/LAUNCHER + VIEW + SEND filters; legacy `NativeActivity` retained non-exported; media/PDF/Job services declared with matching foreground service types. `docs/repair/notes-android-ui.md` was corrected in `ae80ca8` to stop claiming the permission is required. |
| Tests | None; manifest is not validated by any Android workflow run on this branch (APK not run). `Android Build Check` does not parse the manifest. |
| Status | **fixed (verification pending cloud CI)** — needs `Android APK` Gradle build to validate manifest merge and Java compile. |

---

## 7. P2 repairs that actually landed

### P2-CI-01 — Cloud `resolve-lockfile` job and `Cargo.lock` sync

| Field | Detail |
|---|---|
| Severity / component | P2 · `.github/workflows/host-tests.yml`, `Cargo.lock` |
| Files / lines | `.github/workflows/host-tests.yml:63-91` (`resolve-lockfile` job added in `e3b9719`: checkout, Rust 1.100.1, `cargo metadata --format-version 1`, prints lock diff and local `rfa-*` entries, uploads artifact `cargo-lock`); `Cargo.lock:373-383` (`argon2 0.5.3` added in `32b733a`), `Cargo.lock:5848-5858` (`rfa-vault` package entry), regenerated cloud lock in `3ff4559` |
| Failure mode (reproduction) | Local Cargo was intentionally not run on the phone, so new dependencies/crates were absent from `Cargo.lock`; CI would update the lock only in-run and lose it. |
| Root cause | Cloud-only workflow needed a metadata-only job to produce the resolved lockfile artifact. |
| Fix implemented | Job runs `cargo metadata` without compiling and uploads the lockfile; the resolved lock was committed from the artifact (`3ff4559`) and updated for `argon2` (`32b733a`). |
| Tests / verification | `resolve-lockfile` job concluded **success** in Host Tests runs `52175605423` @ `490b66a`, `52174060224` @ `892d751`, `52173390704`, etc. This verifies lockfile resolution, not compilation/tests. |
| Status | **fixed (verified in CI)**. |

### P2-BUILD-01 — Workspace compile/clippy/format hygiene repairs

| Field | Detail |
|---|---|
| Severity / component | P2 · workspace crates (`rfa-docs`, `rfa-index`, `rfa-ops`, `rfa-net`, `rfa-nearby`, `rfa-archive`, `rfa-fs`, `rfa-vault`), `.github/workflows` |
| Files / lines | Commits: `b147cf8` (rfa-ops Rust 2024 ref patterns/unused mut), `9ffbb3b` (archive sink mutability, pHash casts), `88c9493`/`d87d1bd`/`c95a576` (trash rename/path helpers, jobs test delimiter, exports), `61ad7be` (HTTP request-line move fix, net re-exports), `2a40b59` (format rfa-docs/rfa-net, zipdoc/ods/xml fixes), `c8ad821`, `892d751`, `75c0162` (docs XML borrow), `490b66a` (ctx/xml/zipdoc/tests/analyzer clippy/borrow). Current state: Android Build Check `52175618570` @ `490b66a` **success** (`cargo check --target aarch64-linux-android --workspace`); Host Tests `52175605423` @ `490b66a` clippy **failure** with `rfa-docs` 39 errors and `rfa-index` 33 errors (mostly `collapsible_if`; run log also showed 2 `E0382 borrow of moved value: root` on earlier HEAD `a22d1df` that were fixed by `490b66a`'s `for root in &enabled_roots`). |
| Failure mode (reproduction) | Each incremental push on PR #4 surfaced compile/clippy errors under `-D warnings` — e.g. `rfa-ops` ref patterns (`52159203634`), `rfa-fs` `Volumes` import (`52158242693`, `52158472598`, `52158246451`, `52158250825`), `rfa-vault` missing `From<VaultError>`/borrow/unused mut (`52157073967`), unused Argon2 imports (`52170309596`), `rfa-nearby` 57 errors (`52171742288`), `quick_xml Event::Comment` and `f64::sqrt` const (`52172446434`), `rfa-docs`/`rfa-index` compile errors (`52173390704`), `rfa-docs` `E0502` (`52174060224`, `52174146731`). |
| Root cause | Code-first merges across five workstreams were never compiled locally; multiple integration mismatches accumulated; later fixes introduced new clippy lints. |
| Fix implemented | Iterative compile/lint fixes listed above. At snapshot HEAD, all crates **compile** (Android cross-check success) but the workspace `-D warnings` gate is still red due to clippy lints in `rfa-docs`/`rfa-index`; `cargo fmt --all -- --check`, `cargo deny check`, workspace tests, net-feature tests, and ignored bench have **not executed** on HEAD because they are later steps. |
| Tests | Not run on HEAD. |
| Status | **partial** — needs clippy cleanup in `rfa-docs`/`rfa-index` before any Host Tests outcome can be claimed. |

### P2-DOCS-01 — Repair notes honesty/staleness corrections (android notes, KDF/G1 comments)

| Field | Detail |
|---|---|
| Severity / component | P2 · `docs/repair/notes-android-ui.md`, `docs/gates/G1.md`, `crates/rfa-vault/src/{crypto,privacy,vault}.rs` comments, `docs/initial-code/ERROR-REPORT.md` |
| Files / lines | Commit `ae80ca8`: rewrote `docs/repair/notes-android-ui.md` to remove unverified "Verified"/"All tests pass" claims, correct PlayerService API-34 description from `setForegroundServiceType` to `startForeground(..., ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK)`, remove `FOREGROUND_SERVICE_MEDIA_PROJECTION` from the documented permissions, and adjust rfa-ui claims to structural review only. Commit `a22d1df`: corrected stale KDF comments in `crates/rfa-vault/src/crypto.rs` (removed "KDF TODO"), `privacy.rs` explanation ("Argon2id pending dependency" → legacy/new-migrated description), `vault.rs` doc comments, and `docs/gates/G1.md` Java size note (now 331-line `Bridge.java`, 1048 total Java lines, states it exceeds the ~300-line G1.3 cap). `docs/initial-code/ERROR-REPORT.md` records earlier cloud failures. |
| Failure mode (reproduction) | Earlier repair notes claimed cloud/device verification that had not happened and described code/permissions that did not exist; stale KDF TODO comments contradicted implemented Argon2id support; G1 line-count note was outdated. |
| Root cause | Code-first report generation without verification; later implementation changes not reflected in comments. |
| Fix implemented | Documentation-only corrections listed above. |
| Tests | Not applicable. Verified by reading current files/commit diffs. |
| Status | **fixed (verified on disk)**. |

### P2-DOCS-02 — Remaining stale/overstated repair notes and reports (deferred)

| Field | Detail |
|---|---|
| Severity / component | P2 · `docs/repair/notes-core.md`, `notes-ops-net.md`, `final-report.md`, `progress.md` |
| Files / lines | `docs/repair/notes-core.md` still says `stream_rarchive_entry` falls back to a `Cursor` buffer and `dedupe_roots` needs a call site — both outdated versus current `crates/rfa-archive/src/stream.rs` (`WriterSink`) and `crates/rfa-index/src/analyzer.rs` (`dedupe_roots` called at line 715). `docs/repair/notes-ops-net.md` claims `VolumeCapabilityProvider`, `SafeEjectController`, poison-recovering `RwLock` in `volume_caps.rs`, `NetBackend` removing/re-adding config fields, and other APIs that are not on disk (`volume_caps.rs` has only `MountState`, `VolumeCapabilities`, `SafeEjectIntent`, `VolumeCatalogue`; `RwLock` uses `.unwrap()`; `NetBackend` struct fields do not match constructors). `docs/repair/final-report.md`, `progress.md`, `test-plan.md`, `issue-tracker.md` describe `repair/android-audit` @ `ec5494e`/`4008522` and older green CI runs, not this branch. `docs/repair/FINAL_REPAIR_REPORT.md` (written by the lead during this pass) states that `volume_caps.rs` has `VolumeCapabilityProvider`/`SafeEjectController`/poison recovery and does not mention the `NetBackend` field mismatch or that `rfa-net --features net` is uncompiled. |
| Failure mode (reproduction) | A reader trusting the notes would expect APIs/behaviors and green CI that are not true at HEAD; e.g., believing `rfa-net --features net` had compiled cleanly or that volume_caps poison recovery exists. |
| Root cause | Notes were authored from intended agent changes before merge/compile; branch moved through rewrites/reverts (`5c73663`); reports pinned to older branch state. |
| Fix implemented | None in code; this report records the discrepancies. |
| Tests | Not applicable. |
| Status | **deferred** — documentation cleanup not done in this pass. |

### P2-DEPS-01 — `deny.toml` documented zbus advisory ignore

| Field | Detail |
|---|---|
| Severity / component | P2 · `deny.toml` |
| Files / lines | `deny.toml:17-20` (`RUSTSEC-2026-0724` ignored with reason: zbus only pulled by Slint host Linux accessibility stack, not linked into Android APK; patched >=6.9.0 incompatible with pinned Slint 1.19.1). Inherited from `repair/android-audit` `ec5494e` via the base lineage; present in `main..HEAD` diff. |
| Failure mode (reproduction) | Previous repair-branch Host Tests failed `cargo deny check` on RUSTSEC-2026-0724 (documented in `docs/repair/final-report.md`); without an ignore, the deny step fails on host-only transitive dependency. |
| Root cause | Slint host accessibility dependency chain pins `zbus ^5`. |
| Fix implemented | Advisory ignore with documented rationale; other pre-existing ignores unchanged (bincode, lru, chrono). |
| Tests | `cargo deny check` has **not run on this branch at HEAD** (step skipped after clippy failure in `52175605423`). Config presence verified on disk. |
| Status | **fixed (verification pending cloud CI)**. |

---

## 8. Deferred and remaining items, unresolved doubts

1. **Host Tests is red at snapshot HEAD `490b66a`.** `cargo clippy --workspace --all-targets -- -D warnings` fails in `rfa-docs` (39 errors) and `rfa-index` (33 errors), mostly `collapsible_if` plus one dead `ZipDoc::len`. No test, bench, cargo-deny, or fmt step has passed on this branch at HEAD. Earlier `E0502` at `rfa-docs/src/xml.rs:100` (runs `52174060224`, `52174146731` on `892d751`) was fixed by `75c0162`/`490b66a`, and Android Build Check `52175618570` now passes; Host Tests still needs clippy cleanup and a green rerun.
2. **`rfa-net --features net` has never compiled in observed CI.** Code inspection at HEAD `490b66a` found `NetBackend` declares only `sftp_backend`/`ftp_backend` (`crates/rfa-net/src/backend.rs:233-236`) while `new`/`without_sftp`/`without_ftp` set `config`, `reconnect`, `bandwidth` (439-463) and getters read them (478-490). Expect compile errors when Host Tests reaches `cargo test -p rfa-net --features net`. Also `capabilities()` ignores disabled protocol backends. This was not fixed in this report-only pass.
3. **Android APK/Gradle/Java and emulator smoke are unverified on this branch.** No successful APK run exists for `feat/prompt-initial`; last APK attempt (`52158250825` @ `8cb600a`) was on a stale commit and failed. New Java/MainActivity/Manifest/mipmap changes, `Bridge.java` intent logic, `PdfActivity`, `PlayerService` API 34, and the single-library packaging workflow have not been compiled by the Android APK workflow at HEAD. Emulator smoke workflow has never been dispatched for `feat/prompt-initial`; all smoke screenshots predate this branch.
4. **No physical device testing available.** Real Android Keystore integration (`rfa-vault` only has `MemoryKeystore` host fake and no device adapter found), Argon2id memory/time behavior on low-end phones, real PDF rendering, API 34 media playback, VIEW/SEND shares, SAF/tree-picker round-trip, and all-files permission flow are unverified on-device. No `rfa-ui`/`rfa-app` real-mode changes were part of this repair pass (read-only real storage came from earlier merged baseline and remains read-only for mutations/SAF wiring).
5. **`rfa-vault` unverified test/runtime details.**
   - `Vault::create` still defaults to PBKDF2 (600,000 iterations) for backward compatibility; Argon2id must be chosen explicitly via `create_with_kdf`/`change_password_with_kdf`/`migrate_kdf`. Default Argon2id parameters (19 MiB/2/1) are not calibrated for Android.
   - Manifest authentication is opt-in (`with_manifest_key`/`load_manifest_authenticated`); the legacy `load_manifest`/`BackupEngine::new()` path remains unauthenticated by design.
   - No test asserts creation rollback on failing keystore/atomic write, nor direct memory zeroization; both are code-inspection claims.
   - `rfa-vault` test/unit functions counted in the six files cited: 37 (`src/crypto.rs` 6, `src/blob.rs` 10, `src/vault.rs` 4, `src/backup.rs` 3, `tests/vault_engine.rs` 7, `tests/backup_sync.rs` 7); additional tests exist in `settings.rs`/`privacy.rs`/`glob.rs`/`atomic.rs` but none of them have been executed on this branch at snapshot.
6. **`rfa-nearby` HTTP/PairingCode gaps.** `PairingCode::generate` and `validate_manifest_paths` have no unit tests on disk; LAN mode (`new_lan`, `local_lan_ip`) is untested; no integration test covers concurrent uploads/cancel HTTP paths beyond unit-level token state; loopback test binds a real ephemeral socket and was compiled but not executed at HEAD.
7. **`rfa-docs` test gaps.** No test asserts DOCTYPE rejection or Comment skipping; CRC verification is lazy (only at EOF when caller reads through), and no `finalize_crc` API exists. `crc32fast` dependency added in `Cargo.toml` is present in `Cargo.lock` via crates.io resolution.
8. **`rfa-index` gaps.** No dedicated test for `dir_fingerprint` cache invalidation after content changes or `dedupe_roots`; `dir_fingerprint` only covers immediate children (non-recursive) and caps at 512 children; `compute_image_phash` has no cancellation token and runs an O(32^4) DCT; `max_size_buckets` default 0 leaves the cap opt-in and untested; `resolve_with_plan(ConflictPlan::Compare)` in `rfa-ops` remains a stub returning `None` when destination exists.
9. **`rfa-ops`/`rfa-fs` notes vs disk.** `TrashPolicyHook`/`TrashPurgeHook` are declared but not invoked by `Trash`; `plan_purge` performs the purge rather than a dry-run; `volume_caps.rs` has no `VolumeCapabilityProvider`/`SafeEjectController`/poison-recovery helpers despite `notes-ops-net.md`/`FINAL_REPAIR_REPORT.md`; its `RwLock` calls use `.unwrap()`.
10. **`rfa-nearby`/`rfa-docs`/`rfa-index` docs and formatting.** `cargo fmt --all -- --check` has not executed on HEAD. `docs/repair/notes-core.md` still describes the old buffering fallback; `p6.rs` header comment still claims zip/7z/rar require bounded buffering although `WriterSink` streams them.
11. **Branch is moving.** The lead pushed `75c0162`, `a22d1df`, `490b66a` during this audit and may push clippy fixes after the snapshot. Re-run `git rev-parse HEAD` and `gh run list --branch feat/prompt-initial --limit 8` before citing any status as current.
12. **Original audit items not in this pass** (from `docs/repair/final-report.md`, historical for `repair/android-audit`): physical-device MIUI restrictions, real-mode mutations/SAF folder picker unwired (read-only real mode), original RFA-001/002/009/011 verification gaps, DL-2 follow-ups, BUG-1/BUG-7, `rfa-ui` real-search PR #3 unmerged, `NativeBackend` keystore methods still typed-unimplemented.

---

## 9. Claim disposition summary (docs vs code at HEAD `490b66a`)

| Claim in docs / notes | Verdict | Evidence |
|---|---|---|
| `notes-core.md`: `stream_rarchive_entry` falls back to `Cursor` buffering; `dedupe_roots` needs call site | **Stale** | `stream.rs:267-380` uses `WriterSink` push sink; `analyzer.rs:715` calls `dedupe_roots`. |
| `notes-ops-net.md`: `VolumeCaps` has `VolumeCapabilityProvider`, `SafeEjectController`, poison-recovering RwLock; `VolumeCatalogue::refresh` preserves overrides with tracking | **Incorrect / partially stale** | `volume_caps.rs` has only `MountState`, `VolumeCapabilities`, `SafeEjectIntent`, `VolumeCatalogue`; `refresh` preserves existing caps via `or_insert_with` and uses `.unwrap()` locks; no provider/eject traits. |
| `notes-ops-net.md`: `NetBackend` struct cleanup / capabilities / keystore works | **Partially true, unverified build** | `protocol_unsupported`/`BandwidthLimiter` code exists; `NetBackend` struct lacks `config`/`reconnect`/`bandwidth` fields referenced by constructors/getters; `--features net` not compiled in verified CI. |
| `notes-android-ui.md` initial claims (all tests passed, MediaProjection needed, `setForegroundServiceType`) | **Corrected by `ae80ca8`** | Current notes describe `startForeground(..., FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK)` and structural review only; manifest has no `FOREGROUND_SERVICE_MEDIA_PROJECTION`. |
| `FINAL_REPAIR_REPORT.md`: "no compile/test/clippy/fmt/deny steps ran past it" at `892d751`; APK not built on final HEAD; historical green runs belong to `repair/android-audit` | **Confirmed** for `892d751`; **superseded** at `490b66a` | At `490b66a`, Android Build Check `52175618570` succeeds; Host Tests `52175605423` still fails clippy (not compile); APK/smoke still absent. |
| `final-report.md` / `progress.md` statuses and green CI runs (`52150486459`, `52149449460`, `52151732702`) | **Historical only** | Those runs are on `repair/android-audit` commits, not `feat/prompt-initial`. |
| `notes-ops-net.md`: `rfa-net` `resolve_credentials` tests for keystore | **Overstated** | Existing tests pass `keystore=None` in `resolve_credentials`; no test exercises `InMemoryKeystore` retrieval via `with_keystore`. |
| `FINAL_REPAIR_REPORT.md`: `rfa-fs` volume_caps has poison recovery/traits | **Incorrect** | Same as notes-ops-net correction above. |
| `rfa-vault` test count | **Tests exist on disk; execution not verified** | 37 `#[test]` functions counted in the cited vault files (`crypto.rs` 6, `blob.rs` 10, `vault.rs` 4, `backup.rs` 3, `tests/vault_engine.rs` 7, `tests/backup_sync.rs` 7); Host Tests test step skipped at HEAD. |
| `rfa-docs`/`rfa-index` 39/33 clippy errors at HEAD | **Confirmed from run** | `gh run view 52175605423 --log-failed` on `490b66a`. |

---

## 10. Appendix — key commits inspected (`main..feat/prompt-initial` repair wave)

| Commit | Summary |
|---|---|
| `ab1386a` | `fix(nearby)`: reimplement HTTP receiver (`transfer_http.rs`), identity CSPRNG/manifest fixes, lib exports. |
| `8c12362` | Merge `fix/audit-ops`: trash/conflict/jobs, volume caps, net typed errors/keystore/bandwidth (later `volume_caps` corrected in `5c73663`). |
| `302f269` | `fix(core)`: archive streaming helpers, docs CRC, index cache/pHash compile fixes. |
| `5c73663` | `fix(fs)`: restore working `volume_caps` API (drop broken rewrite). |
| `674653d` | `p1`: Android intent lifecycle, PlayerService API 34, PdfActivity rendering; had added MediaProjection permission. |
| `c95a576` | `fix(ops,net)`: public exports, jobs test delimiter, ftp/sftp keystore wiring. |
| `9ffbb3b` | `fix(ops,archive,index)`: trash API/purge/restore behavior, archive sink mutability, pHash casts. |
| `ae80ca8` | `docs`: honest P1 android notes, removed MediaProjection permission from docs. |
| `00cab49` | Merge `fix/audit-android`. |
| `51f2ada` | `fix(android)`: PdfActivity imports and URI permission handling. |
| `88c9493` | `fix(ops,nearby)`: restore trash rename/path helpers; clean HTTP receiver warnings. |
| `47fdef8` | `fix(docs)`: preserve typed CRC errors through XML reader; add corrupt-CRC regression test. |
| `d87d1bd` | `fix(ops)`: clippy needless_return/borrow/collapsible_if. |
| `5e0374c` | `fix(archive)`: support unsized writers in streaming extraction; fix sink borrow. |
| `9579af4`, `32b733a` | `fix(vault)`: Argon2id KDF migration, keystore rollback, zeroized buffers, authenticated manifests, transactional restore; fix unused imports and update `Cargo.lock` for argon2. |
| `61ad7be` | `fix(nearby,net)`: moved request-line length, rfa-net credential re-exports. |
| `2a40b59` | `fix(docs)`: restore zipdoc local-header/CRC reader, export `ods`, quick-xml decode; format rfa-docs/rfa-net. |
| `4e47be5` | `fix(nearby)`: export `HttpReceiver`, clippy fixes. |
| `c8ad821` | `fix(docs,index)`: XML comments, analyzer/cleanup/duplicates compile and clippy corrections. |
| `892d751` | `fix(docs,index)`: XML decoder borrow, analyzer root slice/fingerprint errors. |
| `75c0162` | `fix(docs)`: detach quick-xml event before buffer length check (`E0502` fix). |
| `a22d1df` | `docs(vault)`: correct stale KDF/G1 notes; add `FINAL_REPAIR_REPORT.md` draft. |
| `490b66a` | `fix(docs,index)`: clippy in `ctx`/`xml`/`zipdoc`/tests, borrow root slice in analyzer (snapshot HEAD). |

Earlier CI infrastructure commits on branch: `e3b9719` (`resolve-lockfile` job), `3ff4559` (`Cargo.lock` regenerated via cloud), `189f9cd` (temporary lockfile workflow), `b147cf8` (rfa-ops Rust 2024/clippy).

---

## 11. Addendum — branch movement after the audit snapshot (observed 2026-12-27T21:47:28Z)

While this report was being written, the lead pushed further commits; the findings above remain pinned
to the snapshot `490b66a` and should be re-validated against the newer HEAD:

- `f0e2268` — merge of `feat/rfa-ui-real-search` (PR #3, search screen wiring: `crates/rfa-ui/src/search.rs`, `app.rs`, `real_mode.rs`, `store.rs`, `vm.rs`, `collections.slint`, `types.slint`; branch commits `83c8add`, `e5adea7`, `9c61cd9`, `b9b1135`, `5554126`, `dda788b`). This is new scope beyond this report's `490b66a` snapshot and was not audited in detail here.
- `ae8883b` — `fix(docs): collapse nested let-chains/match guards for clippy in all document readers` (touches `docx.rs`, `epub.rs`, `odp.rs`, `ods.rs`, `odt.rs`, `pptx.rs`, `rtf.rs`, `xlsx.rs`). It does not address the remaining `rfa-index` clippy errors, the `rfa-docs` `zipdoc.rs`/`tests.rs` lints observed at `490b66a`, or the `rfa-net --features net` `NetBackend` field mismatch.

Runs newly created on these SHAs were **in progress** at 21:47:28Z and have no conclusion to report yet:
- `52176279745` — Host Tests on `ae8883b`
- `52176309646` — Android Build Check on `ae8883b`
- `52176313483` — Android APK on `ae8883b` (first APK attempt after HEAD; no result yet)
- `52176230649` — Host Tests on `f0e2268`

No status in this addendum is a verification claim; re-check each run with `gh run view <id> --json status,conclusion,headSha,jobs` before using it as evidence.
