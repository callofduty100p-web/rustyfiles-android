#![forbid(unsafe_code)]
//! `rfa-vault` — initial P13 privacy, encrypted vault and backup/sync engines for RustyFiles
//! Android.
//!
//! The crate is pure Rust and platform independent (`#![forbid(unsafe_code)]`); Android
//! integrations are injected through traits:
//! - [`Keystore`] wraps/unwraps the vault master key (Android Keystore on device,
//!   [`MemoryKeystore`] for host tests only).
//! - [`TrashSink`] receives every mirror/two-way deletion; the backup engine never unlinks
//!   user files itself.
//! - [`Transform`] optionally compresses/encrypts stored backup payloads.
//! - [`JobScheduler`] receives plain schedule data for Android `JobScheduler`; no platform
//!   scheduling happens in this crate.
//!
//! Modules:
//! - [`vault`]: encrypted vault (per-file random keys, chunked AES-256-GCM, encrypted names,
//!   password + keystore + recovery wrapping, atomic commits, typed tamper errors).
//! - [`blob`]: chunked authenticated blob format used by vault files.
//! - [`crypto`]: AES-256-GCM, HKDF-SHA256, PBKDF2-HMAC-SHA256, Argon2id, SHA-256 and
//!   key helpers built on `ring` 0.17 and `argon2` 0.5.
//! - [`backup`]: manifests, include/exclude scans, one-way/two-way/mirror planning with
//!   conflict and deletion detection, verified atomic apply and byte-verified restore.
//! - [`settings`]: backup profiles, exportable/importable settings, scheduler hook.
//! - [`privacy`]: app-lock state machine, auto-lock timing, hidden-preview flag and honest
//!   explanation metadata ("hidden" is not "encrypted").
//!
//! # Known initial-code limits
//!
//! - Legacy vaults use PBKDF2-HMAC-SHA256 and stay readable. New vaults can be
//!   created with Argon2id (`Vault::create_with_kdf`), and existing vaults can be
//!   migrated explicitly with `Vault::change_password_with_kdf` / `Vault::migrate_kdf`;
//!   migration only re-wraps the master key (blobs are not re-encrypted).
//! - Vault entries are a flat name -> file map (no vault folders yet).
//! - A vault blob's plaintext length is visible from its header (size leakage).
//! - Backup scans hash every changed/new file; unchanged files reuse the manifest hash when
//!   size and side-specific mtime match. A transform must be implemented by the platform/app
//!   layer (no compression/encryption codec is bundled here).
//! - Non-UTF-8 file names and symlinks are skipped by the backup scanner (documented in
//!   `docs/initial-code/rfa-vault.md`).
//! - `unsafe` is forbidden; no async runtime is used.

mod atomic;
pub mod backup;
pub mod blob;
pub mod crypto;
pub mod error;
mod glob;
pub mod privacy;
pub mod settings;
pub mod vault;

pub use backup::{
    BACKUP_STATE_DIR, BackupEngine, BackupError, ConflictKind, ConflictPolicy, ConflictResolution,
    CopiedFile, MANIFEST_FILE_NAME, MANIFEST_FORMAT_VERSION, MANIFEST_MAC_FILE_NAME, Manifest,
    ManifestEntry, NoopRestoreControl, PlanAction, PlanSummary, RestoreControl, RestoreOptions,
    RestoreReport, RestoredFile, RunReport, Side, SyncPlan, Transform, TrashReason, TrashSink,
    load_manifest, load_manifest_authenticated, manifest_mac_path, manifest_path,
    validate_rel_path,
};
pub use blob::{
    BLOB_HEADER_LEN, BlobHeader, BlobInfo, BlobReader, BlobWriter, DEFAULT_CHUNK_SIZE,
    MAX_CHUNK_SIZE, MIN_CHUNK_SIZE, chunk_count,
};
pub use crypto::{
    ARGON2_DEFAULT_ITERATIONS, ARGON2_DEFAULT_MEMORY_KIB, ARGON2_DEFAULT_PARALLELISM,
    ARGON2_MAX_MEMORY_KIB, ARGON2_MIN_MEMORY_KIB, KDF_ALGORITHM, KDF_ARGON2ID, KdfParams, Keystore,
    MemoryKeystore, SecretKey32,
};
pub use error::VaultError;
pub use privacy::{
    AppLockController, PrivacyExplanation, PrivacySettings, PrivacyStatus, explanation_for,
    privacy_explanations,
};
pub use settings::{
    BackupKind, BackupProfile, BackupSettings, JobScheduler, ScheduleSpec, ScheduledJob, SyncMode,
    apply_schedules, cancel_schedule, export_settings, import_settings, job_id_for_profile,
    validate_settings,
};
pub use vault::{
    KeyWrap, MIN_PASSWORD_LEN, RecoveryFile, VAULT_BLOBS_DIR, VAULT_HEADER_FILE, VAULT_META_FILE,
    Vault, VaultConfig, VaultEntryInfo, VaultHeader, VerifyFailure, VerifyReport,
};
