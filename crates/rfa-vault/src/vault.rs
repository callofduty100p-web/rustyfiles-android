//! Encrypted vault engine (initial P13 implementation).
//!
//! # On-disk layout
//!
//! ```text
//! <root>/
//!   vault.json      KDF parameters, password/recovery wraps of the master key, keystore blob
//!   meta.dat        AES-256-GCM encrypted metadata: entry names, sizes, hashes, wrapped file keys
//!   blobs/<id>.rfav AES-256-GCM chunked file content (see `crate::blob`); `<id>` is random hex
//! ```
//!
//! # Keys
//!
//! - A random 256-bit **master key** is generated at vault creation.
//! - The master key is wrapped (AES-256-GCM) by:
//!   1. a key derived from the vault password via a versioned KDF + HKDF-SHA256
//!      (`pbkdf2-hmac-sha256` for legacy vaults, `argon2id` for new/migrated vaults;
//!      see `crate::crypto`);
//!   2. an injected [`Keystore`] (Android Keystore on device; `MemoryKeystore` in tests);
//!   3. optionally a separate recovery password (and/or an exported recovery file).
//! - HKDF-SHA256 derives a metadata key and a file-key-wrapping key from the master key.
//! - Every added file gets a fresh random 256-bit **file key**. Its key is wrapped by the
//!   file-key-wrapping key and stored inside the encrypted metadata; the file key itself is
//!   never written to `blobs/`.
//!
//! # File names
//!
//! Entry names exist only inside `meta.dat` (encrypted). Blob files are named by random ids,
//! and temporary files use random names. The plaintext length and chunk count are visible
//! from the blob header/size (size leakage is documented in the report).
//!
//! # Recovery policy
//!
//! - Password unlock and recovery-password unlock both unwrap the same master key, so changing
//!   either does not re-encrypt files.
//! - Losing the Android Keystore entry (for example after an app reinstall) does not lose data
//!   as long as the password or recovery password is known.
//! - There is **no backdoor**: if the password, recovery password and recovery file are all
//!   lost, the vault cannot be decrypted.
//! - `export_recovery_file` writes a password-protected JSON file containing the wrapped master
//!   key; store it separately from the vault. A recovery file only works with the matching
//!   `vault_id`.
//!
//! # Durability
//!
//! New blobs are written and fsynced to a temp file, renamed into `blobs/`, and only then is
//! `meta.dat` replaced atomically. If the metadata write fails the new blob is removed and the
//! previous metadata stays intact. `delete_file` commits metadata removal before unlinking the
//! blob, so a crash can at worst leave an unreferenced encrypted blob, never a dangling entry.
//! Extracted files are decrypted to a temp file next to the destination, synced and verified,
//! then committed without overwriting an existing destination.

use crate::atomic::{commit_new_file, create_temp_file, replace_file_atomic, write_atomic};
use crate::blob::{BlobReader, BlobWriter, chunk_count};
use crate::crypto::{
    ARGON2_DEFAULT_ITERATIONS, ARGON2_DEFAULT_MEMORY_KIB, ARGON2_DEFAULT_PARALLELISM,
    ARGON2_MAX_MEMORY_KIB, ARGON2_MIN_MEMORY_KIB, KDF_ALGORITHM, KDF_ARGON2ID, KEY_LEN, KdfParams,
    Keystore, NONCE_LEN, PBKDF2_DEFAULT_ITERATIONS, PBKDF2_MAX_ITERATIONS, PBKDF2_MIN_ITERATIONS,
    SALT_LEN, SecretKey32, TAG_LEN, VAULT_FORMAT_VERSION, aead_open, aead_seal, decode_hex_array,
    derive_password_kek_with_params, hex_decode, hex_encode, hkdf_sha256, random_hex, random_nonce,
    random_salt, sha256_hex,
};
use crate::error::VaultError;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::{BufReader, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use zeroize::Zeroizing;

/// Header file name inside the vault root.
pub const VAULT_HEADER_FILE: &str = "vault.json";
/// Encrypted metadata file name inside the vault root.
pub const VAULT_META_FILE: &str = "meta.dat";
/// Directory holding encrypted blobs.
pub const VAULT_BLOBS_DIR: &str = "blobs";
/// Minimum accepted password length (characters).
pub const MIN_PASSWORD_LEN: usize = 8;
/// Maximum accepted entry name length in UTF-8 bytes.
pub const MAX_ENTRY_NAME_BYTES: usize = 255;
/// AES-GCM nonce (12) + wrapped key (32) + tag (16).
const WRAPPED_FILE_KEY_LEN: usize = NONCE_LEN + KEY_LEN + TAG_LEN;
const METADATA_MAGIC: &[u8; 4] = b"RFAM";
const METADATA_VERSION: u8 = 1;
const METADATA_HEADER_LEN: usize = 4 + 1 + NONCE_LEN;
const META_AAD_PREFIX: &str = "rfa-vault:meta:v1|";

const PASSWORD_WRAP_CONTEXT: &[u8] = b"rfa-vault:password-wrap:v1";
const RECOVERY_WRAP_CONTEXT: &[u8] = b"rfa-vault:recovery-wrap:v1";
const RECOVERY_FILE_CONTEXT: &[u8] = b"rfa-vault:recovery-file:v1";
const HKDF_META_INFO: &[u8] = b"rfa-vault:metadata-key:v1";
const HKDF_FILEKEY_INFO: &[u8] = b"rfa-vault:filekey-kek:v1";

/// Configuration for creating a new vault.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VaultConfig {
    /// Plaintext bytes per AES-GCM chunk.
    pub chunk_size: u32,
    /// PBKDF2-HMAC-SHA256 iterations for new password/recovery wraps.
    /// TODO(P13): replace with calibrated Argon2id parameters when approved.
    pub kdf_iterations: u32,
}

impl Default for VaultConfig {
    fn default() -> Self {
        Self {
            chunk_size: crate::blob::DEFAULT_CHUNK_SIZE as u32,
            kdf_iterations: PBKDF2_DEFAULT_ITERATIONS,
        }
    }
}

impl VaultConfig {
    fn validate(&self) -> Result<(), VaultError> {
        let chunk = self.chunk_size as usize;
        if !(crate::blob::MIN_CHUNK_SIZE..=crate::blob::MAX_CHUNK_SIZE).contains(&chunk) {
            return Err(VaultError::InvalidConfig(format!(
                "chunk size {} outside supported range {}..={}",
                self.chunk_size,
                crate::blob::MIN_CHUNK_SIZE,
                crate::blob::MAX_CHUNK_SIZE
            )));
        }
        if !(PBKDF2_MIN_ITERATIONS..=PBKDF2_MAX_ITERATIONS).contains(&self.kdf_iterations) {
            return Err(VaultError::InvalidConfig(format!(
                "KDF iterations {} outside allowed range {PBKDF2_MIN_ITERATIONS}..={PBKDF2_MAX_ITERATIONS}",
                self.kdf_iterations
            )));
        }
        Ok(())
    }
}

/// AES-256-GCM wrapped key envelope with its own KDF salt and iteration count.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyWrap {
    /// Hex-encoded 16-byte KDF salt.
    pub salt: String,
    /// KDF iteration count (PBKDF2 rounds or Argon2id time cost).
    pub iterations: u32,
    /// Hex-encoded 12-byte AES-GCM nonce.
    pub nonce: String,
    /// Hex-encoded `ciphertext || tag` of the 32-byte key.
    pub ciphertext: String,
    /// KDF algorithm id ("pbkdf2-hmac-sha256" or "argon2id"). Missing in legacy
    /// vaults written before versioning and treated as PBKDF2.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kdf: Option<String>,
    /// Argon2id memory cost in KiB (0 for PBKDF2).
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub memory_kib: u32,
    /// Argon2id parallelism lanes (0 for PBKDF2).
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub parallelism: u32,
}

fn is_zero_u32(value: &u32) -> bool {
    *value == 0
}

impl KeyWrap {
    /// Returns the validated KDF parameters encoded in this wrap.
    pub fn kdf_params(&self) -> Result<KdfParams, VaultError> {
        match self.kdf.as_deref() {
            None | Some(KDF_ALGORITHM) => Ok(KdfParams::Pbkdf2HmacSha256 {
                iterations: self.iterations,
            }),
            Some(KDF_ARGON2ID) => Ok(KdfParams::Argon2id {
                memory_kib: self.memory_kib,
                iterations: self.iterations,
                parallelism: self.parallelism,
            }),
            Some(other) => Err(VaultError::CorruptHeader(format!(
                "unsupported key-wrap KDF '{other}'"
            ))),
        }
    }
}

/// Plaintext vault header stored in `vault.json`.
///
/// It contains no file names or file contents. The master key is only present in wrapped form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultHeader {
    /// Format version (currently 1).
    pub format: u32,
    /// Random 16-byte vault identifier, hex encoded.
    pub vault_id: String,
    /// KDF identifier (currently `pbkdf2-hmac-sha256`; Argon2id pending approval).
    pub kdf: String,
    /// Master key wrapped by the password-derived key.
    pub password_wrap: KeyWrap,
    /// Optional master key wrapped by a separate recovery password.
    pub recovery_wrap: Option<KeyWrap>,
    /// Optional master key wrapped by the injected Keystore, hex encoded opaque blob.
    pub keystore_wrap: Option<String>,
    /// Default plaintext bytes per file chunk.
    pub chunk_size: u32,
}

/// Password-protected recovery file contents (JSON). Contains the wrapped master key only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoveryFile {
    pub format: u32,
    pub vault_id: String,
    pub kdf: String,
    pub wrap: KeyWrap,
}

/// Public information about one vault entry (safe to show after unlock).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultEntryInfo {
    /// Original file name (decrypted from encrypted metadata).
    pub name: String,
    /// Plaintext size in bytes.
    pub size: u64,
    /// Lower-case hex SHA-256 of the plaintext.
    pub sha256: String,
    /// Number of chunks in the encrypted blob.
    pub chunks: u32,
    /// Plaintext bytes per chunk.
    pub chunk_size: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct VaultEntry {
    id: String,
    size: u64,
    chunks: u32,
    chunk_size: u32,
    sha256: String,
    wrapped_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct VaultMetadata {
    format: u32,
    entries: BTreeMap<String, VaultEntry>,
}

impl VaultMetadata {
    fn empty() -> Self {
        Self {
            format: 1,
            entries: BTreeMap::new(),
        }
    }
}

/// Result of verifying every entry in the vault.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifyReport {
    pub verified: Vec<String>,
    pub failures: Vec<VerifyFailure>,
}

impl VerifyReport {
    /// True when no entry failed verification.
    pub fn is_ok(&self) -> bool {
        self.failures.is_empty()
    }
}

/// One failed entry from [`Vault::verify_all`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifyFailure {
    pub name: String,
    pub reason: String,
}

struct UnlockedVault {
    master_key: SecretKey32,
    meta_key: SecretKey32,
    file_kek: SecretKey32,
    meta: VaultMetadata,
}

/// Encrypted file vault.
///
/// The vault is locked until one of the `unlock_*` methods succeeds. Locking drops and
/// zeroizes the in-memory master key, metadata key, file-key wrapping key and cached metadata.
pub struct Vault {
    root: PathBuf,
    keystore: Arc<dyn Keystore>,
    header: VaultHeader,
    chunk_size: usize,
    state: Option<UnlockedVault>,
}

impl Vault {
    /// Creates a new vault at `root` and returns it unlocked.
    ///
    /// Fails if `vault.json` already exists at `root` (never overwrites an existing vault).
    /// The master key is wrapped by both the password and `keystore`; if `keystore.wrap_key`
    /// fails, creation fails rather than silently dropping Keystore protection.
    pub fn create(
        root: impl AsRef<Path>,
        password: &str,
        config: VaultConfig,
        keystore: Arc<dyn Keystore>,
    ) -> Result<Self, VaultError> {
        let kdf = KdfParams::Pbkdf2HmacSha256 {
            iterations: config.kdf_iterations,
        };
        Self::create_with_kdf(root, password, config, kdf, keystore)
    }

    /// Creates a new vault using explicitly selected KDF parameters.
    ///
    /// Existing vaults are not modified. For Argon2id use
    /// `KdfParams::Argon2id { memory_kib: ARGON2_DEFAULT_MEMORY_KIB, iterations: ARGON2_DEFAULT_ITERATIONS, parallelism: ARGON2_DEFAULT_PARALLELISM }`.
    pub fn create_with_kdf(
        root: impl AsRef<Path>,
        password: &str,
        config: VaultConfig,
        kdf: KdfParams,
        keystore: Arc<dyn Keystore>,
    ) -> Result<Self, VaultError> {
        config.validate()?;
        kdf.validate()?;
        validate_password(password)?;
        let root = root.as_ref().to_path_buf();
        let header_path = root.join(VAULT_HEADER_FILE);
        if header_path.exists() {
            return Err(VaultError::AlreadyExists(root));
        }
        fs::create_dir_all(root.join(VAULT_BLOBS_DIR))?;

        let vault_id = random_hex(16)?;
        let master_key = SecretKey32::generate()?;
        let password_wrap = make_key_wrap_with_params(
            &master_key,
            password,
            kdf,
            PASSWORD_WRAP_CONTEXT,
            &vault_id,
        )?;
        let alias = keystore_alias(&vault_id);
        let keystore_blob = keystore.wrap_key(&alias, &master_key)?;
        if keystore_blob.is_empty() {
            let _ = keystore.delete_alias(&alias);
            return Err(VaultError::Keystore(
                "keystore returned an empty wrapped-key blob".into(),
            ));
        }
        let header = VaultHeader {
            format: VAULT_FORMAT_VERSION,
            vault_id: vault_id.clone(),
            kdf: kdf.algorithm_id().to_string(),
            password_wrap,
            recovery_wrap: None,
            keystore_wrap: Some(hex_encode(&keystore_blob)),
            chunk_size: config.chunk_size,
        };
        if let Err(err) = validate_header(&header) {
            let _ = keystore.delete_alias(&alias);
            return Err(err);
        }

        let meta_key = derive_meta_key(&master_key, &vault_id)?;
        let file_kek = derive_file_kek(&master_key, &vault_id)?;
        let meta = VaultMetadata::empty();
        let meta_bytes = encrypt_meta(&meta_key, &vault_id, &meta)?;

        let header_bytes = serde_json::to_vec_pretty(&header)?;
        if let Err(err) = write_atomic(&header_path, &header_bytes) {
            let _ = keystore.delete_alias(&alias);
            return Err(err);
        }
        if let Err(err) = write_atomic(&root.join(VAULT_META_FILE), &meta_bytes) {
            // Roll back the header and keystore alias so a half-created vault is
            // not mistaken for a valid one and no orphan alias remains.
            let _ = fs::remove_file(&header_path);
            let _ = keystore.delete_alias(&alias);
            return Err(err);
        }

        Ok(Self {
            root,
            keystore,
            header,
            chunk_size: config.chunk_size as usize,
            state: Some(UnlockedVault {
                master_key,
                meta_key,
                file_kek,
                meta,
            }),
        })
    }

    /// Opens an existing vault in the locked state. No key material is loaded.
    pub fn open(root: impl AsRef<Path>, keystore: Arc<dyn Keystore>) -> Result<Self, VaultError> {
        let root = root.as_ref().to_path_buf();
        let header_path = root.join(VAULT_HEADER_FILE);
        let header_bytes = match fs::read(&header_path) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == ErrorKind::NotFound => {
                return Err(VaultError::NotInitialised(root));
            }
            Err(err) => return Err(VaultError::Io(err)),
        };
        let header: VaultHeader = serde_json::from_slice(&header_bytes)
            .map_err(|err| VaultError::CorruptHeader(format!("cannot parse vault.json: {err}")))?;
        validate_header(&header)?;
        let chunk_size = header.chunk_size as usize;
        Ok(Self {
            root,
            keystore,
            header,
            chunk_size,
            state: None,
        })
    }

    /// Returns true when no master key is loaded in memory.
    pub fn is_locked(&self) -> bool {
        self.state.is_none()
    }

    /// Random vault identifier (safe to display; used to match recovery files).
    pub fn vault_id(&self) -> &str {
        &self.header.vault_id
    }

    /// Plaintext bytes per chunk configured for this vault.
    pub fn chunk_size(&self) -> usize {
        self.chunk_size
    }

    /// True when a recovery password wrap is configured.
    pub fn has_recovery_password(&self) -> bool {
        self.header.recovery_wrap.is_some()
    }

    /// True when a keystore-wrapped master key is stored in the header.
    pub fn has_keystore_wrap(&self) -> bool {
        self.header.keystore_wrap.is_some()
    }

    /// Clears the cached header and metadata keys and zeroizes the master key.
    pub fn lock(&mut self) {
        self.state = None;
    }

    /// Unlocks with the vault password.
    pub fn unlock_with_password(&mut self, password: &str) -> Result<(), VaultError> {
        let master = open_key_wrap(
            &self.header.password_wrap,
            password,
            PASSWORD_WRAP_CONTEXT,
            &self.header.vault_id,
        )?;
        self.unlock_with_master(master)
    }

    /// Unlocks with the separate recovery password, if configured.
    pub fn unlock_with_recovery_password(&mut self, password: &str) -> Result<(), VaultError> {
        let wrap = self
            .header
            .recovery_wrap
            .as_ref()
            .ok_or(VaultError::RecoveryNotConfigured)?;
        let master = open_key_wrap(wrap, password, RECOVERY_WRAP_CONTEXT, &self.header.vault_id)?;
        self.unlock_with_master(master)
    }

    /// Unlocks with the injected Keystore (Android Keystore on device).
    pub fn unlock_with_keystore(&mut self) -> Result<(), VaultError> {
        let wrapped_hex = self
            .header
            .keystore_wrap
            .as_deref()
            .ok_or(VaultError::KeystoreNotConfigured)?;
        let wrapped = hex_decode(wrapped_hex)
            .map_err(|_| VaultError::CorruptHeader("keystore_wrap is not valid hex".into()))?;
        let alias = keystore_alias(&self.header.vault_id);
        let master = self.keystore.unwrap_key(&alias, &wrapped)?;
        self.unlock_with_master(master)
    }

    /// Unlocks with the contents of a recovery file exported by [`Vault::export_recovery_file`].
    pub fn unlock_with_recovery_file(
        &mut self,
        file_password: &str,
        recovery_json: &str,
    ) -> Result<(), VaultError> {
        let file: RecoveryFile = serde_json::from_str(recovery_json).map_err(|err| {
            VaultError::CorruptHeader(format!("recovery file is not valid JSON: {err}"))
        })?;
        if file.format != VAULT_FORMAT_VERSION {
            return Err(VaultError::UnsupportedFormat(file.format));
        }
        let wrap_params = file.wrap.kdf_params()?;
        if file.kdf != wrap_params.algorithm_id() {
            return Err(VaultError::CorruptHeader(format!(
                "recovery file uses unsupported KDF '{}'",
                file.kdf
            )));
        }
        if file.vault_id != self.header.vault_id {
            return Err(VaultError::RecoveryMismatch);
        }
        let master = open_key_wrap(
            &file.wrap,
            file_password,
            RECOVERY_FILE_CONTEXT,
            &self.header.vault_id,
        )?;
        self.unlock_with_master(master)
    }

    fn unlock_with_master(&mut self, master_key: SecretKey32) -> Result<(), VaultError> {
        let meta_key = derive_meta_key(&master_key, &self.header.vault_id)?;
        let file_kek = derive_file_kek(&master_key, &self.header.vault_id)?;
        let meta_path = self.root.join(VAULT_META_FILE);
        let meta_bytes = match fs::read(&meta_path) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == ErrorKind::NotFound => {
                return Err(VaultError::CorruptMetadata(
                    "meta.dat is missing from the vault".into(),
                ));
            }
            Err(err) => return Err(VaultError::Io(err)),
        };
        let meta = decrypt_meta(&meta_key, &self.header.vault_id, &meta_bytes)?;
        validate_metadata(&meta, self.header.chunk_size)?;
        self.state = Some(UnlockedVault {
            master_key,
            meta_key,
            file_kek,
            meta,
        });
        Ok(())
    }

    /// Changes the vault password by re-wrapping the master key.
    ///
    /// `current_password` is verified even when the vault is already unlocked. Files are not
    /// re-encrypted. The existing KDF iteration count is preserved.
    pub fn change_password(
        &mut self,
        current_password: &str,
        new_password: &str,
    ) -> Result<(), VaultError> {
        validate_password(new_password)?;
        let master = open_key_wrap(
            &self.header.password_wrap,
            current_password,
            PASSWORD_WRAP_CONTEXT,
            &self.header.vault_id,
        )?;
        let params = self.header.password_wrap.kdf_params()?;
        let new_wrap = make_key_wrap_with_params(
            &master,
            new_password,
            params,
            PASSWORD_WRAP_CONTEXT,
            &self.header.vault_id,
        )?;
        let mut new_header = self.header.clone();
        new_header.password_wrap = new_wrap;
        self.persist_header(&new_header)?;
        self.header = new_header;
        Ok(())
    }

    /// Changes the vault password and explicitly migrates the password-wrap KDF
    /// parameters (for example PBKDF2 -> Argon2id). Only the master key is
    /// re-wrapped; encrypted blobs and metadata are not re-encrypted. The header is
    /// updated atomically, so a failure leaves the previous wrap intact.
    pub fn change_password_with_kdf(
        &mut self,
        current_password: &str,
        new_password: &str,
        kdf: KdfParams,
    ) -> Result<(), VaultError> {
        validate_password(new_password)?;
        kdf.validate()?;
        let master = open_key_wrap(
            &self.header.password_wrap,
            current_password,
            PASSWORD_WRAP_CONTEXT,
            &self.header.vault_id,
        )?;
        let new_wrap = make_key_wrap_with_params(
            &master,
            new_password,
            kdf,
            PASSWORD_WRAP_CONTEXT,
            &self.header.vault_id,
        )?;
        let mut new_header = self.header.clone();
        new_header.password_wrap = new_wrap;
        new_header.kdf = kdf.algorithm_id().to_string();
        self.persist_header(&new_header)?;
        self.header = new_header;
        Ok(())
    }

    /// Re-wraps the master key with new KDF parameters without changing the password.
    pub fn migrate_kdf(
        &mut self,
        current_password: &str,
        kdf: KdfParams,
    ) -> Result<(), VaultError> {
        self.change_password_with_kdf(current_password, current_password, kdf)
    }

    /// Sets or replaces the recovery password by re-wrapping the master key.
    ///
    /// `current_password` is the primary vault password and is always verified. Works whether
    /// the vault is currently locked or unlocked.
    pub fn set_recovery_password(
        &mut self,
        current_password: &str,
        recovery_password: &str,
    ) -> Result<(), VaultError> {
        validate_password(recovery_password)?;
        let master = open_key_wrap(
            &self.header.password_wrap,
            current_password,
            PASSWORD_WRAP_CONTEXT,
            &self.header.vault_id,
        )?;
        let params = self.header.password_wrap.kdf_params()?;
        let wrap = make_key_wrap_with_params(
            &master,
            recovery_password,
            params,
            RECOVERY_WRAP_CONTEXT,
            &self.header.vault_id,
        )?;
        let mut new_header = self.header.clone();
        new_header.recovery_wrap = Some(wrap);
        self.persist_header(&new_header)?;
        self.header = new_header;
        Ok(())
    }

    /// Removes the recovery password after verifying the primary password.
    pub fn clear_recovery_password(&mut self, current_password: &str) -> Result<(), VaultError> {
        let _master = open_key_wrap(
            &self.header.password_wrap,
            current_password,
            PASSWORD_WRAP_CONTEXT,
            &self.header.vault_id,
        )?;
        let mut new_header = self.header.clone();
        new_header.recovery_wrap = None;
        self.persist_header(&new_header)?;
        self.header = new_header;
        Ok(())
    }

    /// Exports a password-protected recovery file (JSON) containing the wrapped master key.
    ///
    /// Requires the vault to be unlocked. `file_password` may be the vault password or a
    /// separate password; there is no minimum strength check beyond [`MIN_PASSWORD_LEN`].
    pub fn export_recovery_file(&self, file_password: &str) -> Result<String, VaultError> {
        validate_password(file_password)?;
        let unlocked = self.state.as_ref().ok_or(VaultError::Locked)?;
        let params = self.header.password_wrap.kdf_params()?;
        let wrap = make_key_wrap_with_params(
            &unlocked.master_key,
            file_password,
            params,
            RECOVERY_FILE_CONTEXT,
            &self.header.vault_id,
        )?;
        let file = RecoveryFile {
            format: VAULT_FORMAT_VERSION,
            vault_id: self.header.vault_id.clone(),
            kdf: params.algorithm_id().to_string(),
            wrap,
        };
        Ok(serde_json::to_string_pretty(&file)?)
    }

    fn persist_header(&self, header: &VaultHeader) -> Result<(), VaultError> {
        let bytes = serde_json::to_vec_pretty(header)?;
        write_atomic(&self.root.join(VAULT_HEADER_FILE), &bytes)
    }

    /// Lists entries sorted by name. Requires an unlocked vault.
    pub fn list(&self) -> Result<Vec<VaultEntryInfo>, VaultError> {
        let unlocked = self.state.as_ref().ok_or(VaultError::Locked)?;
        Ok(unlocked
            .meta
            .entries
            .iter()
            .map(|(name, entry)| VaultEntryInfo {
                name: name.clone(),
                size: entry.size,
                sha256: entry.sha256.clone(),
                chunks: entry.chunks,
                chunk_size: entry.chunk_size,
            })
            .collect())
    }

    /// Encrypts a file from disk into the vault under `name`.
    ///
    /// The source file is only read, never modified. Fails with [`VaultError::EntryExists`] if
    /// `name` already exists (no silent overwrite) and [`VaultError::InvalidName`] for unsafe
    /// names. Data is streamed in `chunk_size` pieces.
    pub fn add_file(&mut self, source: &Path, name: &str) -> Result<VaultEntryInfo, VaultError> {
        validate_entry_name(name)?;
        if self.state.is_none() {
            return Err(VaultError::Locked);
        }
        let mut file = File::open(source)?;
        let metadata = file.metadata()?;
        if !metadata.is_file() {
            return Err(VaultError::Io(std::io::Error::new(
                ErrorKind::InvalidInput,
                "vault source must be a regular file",
            )));
        }
        let plaintext_len = metadata.len();
        self.add_stream(&mut file, name, plaintext_len)
    }

    /// Encrypts bytes from a reader whose total length is known in advance.
    ///
    /// If the reader yields fewer or more than `plaintext_len` bytes, the operation fails
    /// with [`VaultError::SourceChanged`] and the vault is left unchanged.
    pub fn add_reader<R: Read>(
        &mut self,
        mut reader: R,
        name: &str,
        plaintext_len: u64,
    ) -> Result<VaultEntryInfo, VaultError> {
        validate_entry_name(name)?;
        self.add_stream(&mut reader, name, plaintext_len)
    }

    fn add_stream<R: Read>(
        &mut self,
        reader: &mut R,
        name: &str,
        plaintext_len: u64,
    ) -> Result<VaultEntryInfo, VaultError> {
        let vault_id = self.header.vault_id.clone();
        let chunk_size = self.chunk_size;
        let blobs_dir = self.root.join(VAULT_BLOBS_DIR);
        let meta_path = self.root.join(VAULT_META_FILE);

        let unlocked = self.state.as_mut().ok_or(VaultError::Locked)?;
        if unlocked.meta.entries.contains_key(name) {
            return Err(VaultError::EntryExists(name.to_string()));
        }
        let chunk_size_u32 = u32::try_from(chunk_size)
            .map_err(|_| VaultError::InvalidConfig("chunk size exceeds u32".into()))?;
        let chunks = chunk_count(plaintext_len, chunk_size_u32)?;
        let file_id = random_hex(12)?;
        let file_key = SecretKey32::generate()?;
        let wrapped_key = wrap_file_key(&unlocked.file_kek, &vault_id, &file_id, &file_key)?;

        fs::create_dir_all(&blobs_dir)?;
        let final_path = blobs_dir.join(format!("{file_id}.rfav"));
        let (temp_file, mut temp_guard) = create_temp_file(&final_path, "blob")?;

        // Encrypt into the temp file. Any error drops `temp_guard`, removing the temp file.
        let sha256 =
            encrypt_reader_to_temp(reader, temp_file, file_key, chunk_size, plaintext_len, name)?;
        replace_file_atomic(temp_guard.path(), &final_path)?;
        temp_guard.disarm();

        let entry = VaultEntry {
            id: file_id,
            size: plaintext_len,
            chunks,
            chunk_size: chunk_size_u32,
            sha256: sha256.clone(),
            wrapped_key,
        };
        let mut new_meta = unlocked.meta.clone();
        new_meta.entries.insert(name.to_string(), entry);
        let meta_bytes = encrypt_meta(&unlocked.meta_key, &vault_id, &new_meta)?;
        if let Err(err) = write_atomic(&meta_path, &meta_bytes) {
            // The previous metadata is still intact. The new blob was never referenced, so
            // removing it restores the prior state; if removal fails, only an unreferenced
            // encrypted blob remains (never plaintext).
            let _ = fs::remove_file(&final_path);
            return Err(err);
        }
        unlocked.meta = new_meta;
        Ok(VaultEntryInfo {
            name: name.to_string(),
            size: plaintext_len,
            sha256,
            chunks,
            chunk_size: chunk_size_u32,
        })
    }

    /// Decrypts `name` to `destination` atomically. Never overwrites an existing destination.
    ///
    /// Plaintext is written to a temp file next to `destination`, fsynced, verified against
    /// the authenticated SHA-256 from the metadata, and only then committed.
    pub fn extract_file(&self, name: &str, destination: &Path) -> Result<(), VaultError> {
        let unlocked = self.state.as_ref().ok_or(VaultError::Locked)?;
        let entry = unlocked
            .meta
            .entries
            .get(name)
            .ok_or_else(|| VaultError::EntryNotFound(name.to_string()))?;
        if destination.exists() {
            return Err(VaultError::DestinationExists(destination.to_path_buf()));
        }
        let file_key = unwrap_file_key(
            &unlocked.file_kek,
            &self.header.vault_id,
            &entry.id,
            &entry.wrapped_key,
        )?;
        let blob_path = self.blob_path(&entry.id);
        let blob_file = File::open(&blob_path).map_err(|err| {
            if err.kind() == ErrorKind::NotFound {
                VaultError::BlobNotFound(name.to_string())
            } else {
                VaultError::Io(err)
            }
        })?;
        let (mut temp_file, guard) = create_temp_file(destination, "extract")?;
        let mut reader = BlobReader::new(BufReader::new(blob_file), file_key, name)?;
        stream_decrypt_verify(
            &mut reader,
            Some(&mut temp_file),
            entry.size,
            &entry.sha256,
            name,
        )?;
        temp_file.sync_all()?;
        drop(temp_file);
        // On success the guard still removes the temp link/name after commit.
        commit_new_file(guard.path(), destination)?;
        Ok(())
    }

    /// Verifies that `name` decrypts, authenticates every chunk, and matches the metadata
    /// size and SHA-256. Plaintext is discarded, not returned.
    pub fn verify_file(&self, name: &str) -> Result<(), VaultError> {
        let unlocked = self.state.as_ref().ok_or(VaultError::Locked)?;
        let entry = unlocked
            .meta
            .entries
            .get(name)
            .ok_or_else(|| VaultError::EntryNotFound(name.to_string()))?;
        self.verify_entry(unlocked, name, entry)
    }

    /// Verifies every entry, collecting per-entry failures instead of stopping at the first.
    /// Returns [`VaultError::Locked`] when locked.
    pub fn verify_all(&self) -> Result<VerifyReport, VaultError> {
        let unlocked = self.state.as_ref().ok_or(VaultError::Locked)?;
        let mut verified = Vec::new();
        let mut failures = Vec::new();
        for (name, entry) in &unlocked.meta.entries {
            match self.verify_entry(unlocked, name, entry) {
                Ok(()) => verified.push(name.clone()),
                Err(err) => failures.push(VerifyFailure {
                    name: name.clone(),
                    reason: err.to_string(),
                }),
            }
        }
        Ok(VerifyReport { verified, failures })
    }

    fn verify_entry(
        &self,
        unlocked: &UnlockedVault,
        name: &str,
        entry: &VaultEntry,
    ) -> Result<(), VaultError> {
        let file_key = unwrap_file_key(
            &unlocked.file_kek,
            &self.header.vault_id,
            &entry.id,
            &entry.wrapped_key,
        )?;
        let blob_path = self.blob_path(&entry.id);
        let blob_file = File::open(&blob_path).map_err(|err| {
            if err.kind() == ErrorKind::NotFound {
                VaultError::BlobNotFound(name.to_string())
            } else {
                VaultError::Io(err)
            }
        })?;
        let mut reader = BlobReader::new(BufReader::new(blob_file), file_key, name)?;
        stream_decrypt_verify(&mut reader, None, entry.size, &entry.sha256, name)
    }

    /// Removes an entry from the vault and deletes its encrypted blob.
    ///
    /// The metadata update is committed atomically first; the blob is unlinked afterwards.
    /// A failure to unlink the blob after the commit is reported as an I/O error, and the
    /// entry is already gone from the index (only an unreferenced encrypted blob can remain).
    pub fn delete_file(&mut self, name: &str) -> Result<(), VaultError> {
        let vault_id = self.header.vault_id.clone();
        let blobs_dir = self.root.join(VAULT_BLOBS_DIR);
        let meta_path = self.root.join(VAULT_META_FILE);
        let unlocked = self.state.as_mut().ok_or(VaultError::Locked)?;
        let entry = unlocked
            .meta
            .entries
            .get(name)
            .cloned()
            .ok_or_else(|| VaultError::EntryNotFound(name.to_string()))?;
        let mut new_meta = unlocked.meta.clone();
        new_meta.entries.remove(name);
        let meta_bytes = encrypt_meta(&unlocked.meta_key, &vault_id, &new_meta)?;
        write_atomic(&meta_path, &meta_bytes)?;
        unlocked.meta = new_meta;
        let blob_path = blobs_dir.join(format!("{}.rfav", entry.id));
        match fs::remove_file(&blob_path) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == ErrorKind::NotFound => Ok(()),
            Err(err) => Err(VaultError::Io(err)),
        }
    }

    /// Removes unreferenced blob files left behind by interrupted adds/deletes.
    ///
    /// Only files inside `blobs/` that are not referenced by the authenticated metadata are
    /// removed. Returns the number of orphan blobs deleted. Requires an unlocked vault.
    pub fn remove_orphan_blobs(&mut self) -> Result<usize, VaultError> {
        let unlocked = self.state.as_ref().ok_or(VaultError::Locked)?;
        let referenced: HashSet<String> = unlocked
            .meta
            .entries
            .values()
            .map(|entry| format!("{}.rfav", entry.id))
            .collect();
        let blobs_dir = self.root.join(VAULT_BLOBS_DIR);
        let mut removed = 0usize;
        let entries = match fs::read_dir(&blobs_dir) {
            Ok(entries) => entries,
            Err(err) if err.kind() == ErrorKind::NotFound => return Ok(0),
            Err(err) => return Err(VaultError::Io(err)),
        };
        for entry in entries {
            let entry = entry?;
            let file_name = entry.file_name();
            let Some(file_name) = file_name.to_str() else {
                continue;
            };
            if !file_name.ends_with(".rfav") || referenced.contains(file_name) {
                continue;
            }
            match fs::remove_file(entry.path()) {
                Ok(()) => removed += 1,
                Err(err) if err.kind() == ErrorKind::NotFound => {}
                Err(err) => return Err(VaultError::Io(err)),
            }
        }
        Ok(removed)
    }

    fn blob_path(&self, id: &str) -> PathBuf {
        self.root.join(VAULT_BLOBS_DIR).join(format!("{id}.rfav"))
    }
}

fn keystore_alias(vault_id: &str) -> String {
    format!("rfa-vault-{vault_id}")
}

fn validate_password(password: &str) -> Result<(), VaultError> {
    if password.chars().count() < MIN_PASSWORD_LEN {
        return Err(VaultError::InvalidConfig(format!(
            "password must be at least {MIN_PASSWORD_LEN} characters"
        )));
    }
    Ok(())
}

fn validate_entry_name(name: &str) -> Result<(), VaultError> {
    if name.is_empty() {
        return Err(VaultError::InvalidName("name is empty".into()));
    }
    if name.len() > MAX_ENTRY_NAME_BYTES {
        return Err(VaultError::InvalidName(format!(
            "name is longer than {MAX_ENTRY_NAME_BYTES} bytes"
        )));
    }
    if name == "." || name == ".." {
        return Err(VaultError::InvalidName(
            "'.' and '..' are not valid entry names".into(),
        ));
    }
    if name.contains('/') || name.contains('\\') {
        return Err(VaultError::InvalidName(
            "name must not contain path separators".into(),
        ));
    }
    if name.chars().any(|ch| ch == '\0' || ch.is_control()) {
        return Err(VaultError::InvalidName(
            "name must not contain control characters".into(),
        ));
    }
    Ok(())
}

fn validate_key_wrap(wrap: &KeyWrap, field: &str) -> Result<(), VaultError> {
    let params = wrap
        .kdf_params()
        .map_err(|err| VaultError::CorruptHeader(format!("{field}: {err}")))?;
    params.validate().map_err(|err| {
        VaultError::CorruptHeader(format!("{field}: invalid KDF parameters: {err}"))
    })?;
    if params.algorithm_id() != wrap.kdf.as_deref().unwrap_or(KDF_ALGORITHM) {
        return Err(VaultError::CorruptHeader(format!(
            "{field}: kdf field and parameters disagree"
        )));
    }
    decode_hex_array::<SALT_LEN>(&wrap.salt, field)
        .map_err(|err| VaultError::CorruptHeader(format!("{field}: {err}")))?;
    decode_hex_array::<NONCE_LEN>(&wrap.nonce, field)
        .map_err(|err| VaultError::CorruptHeader(format!("{field}: {err}")))?;
    let ciphertext = hex_decode(&wrap.ciphertext)
        .map_err(|err| VaultError::CorruptHeader(format!("{field}: {err}")))?;
    if ciphertext.len() != KEY_LEN + TAG_LEN {
        return Err(VaultError::CorruptHeader(format!(
            "{field}: wrapped key must be {} bytes",
            KEY_LEN + TAG_LEN
        )));
    }
    Ok(())
}

fn validate_header(header: &VaultHeader) -> Result<(), VaultError> {
    if header.format != VAULT_FORMAT_VERSION {
        return Err(VaultError::UnsupportedFormat(header.format));
    }
    if header.kdf != KDF_ALGORITHM && header.kdf != KDF_ARGON2ID {
        return Err(VaultError::CorruptHeader(format!(
            "unsupported KDF '{}'; supported: '{KDF_ALGORITHM}', '{KDF_ARGON2ID}'",
            header.kdf
        )));
    }
    let password_params = header
        .password_wrap
        .kdf_params()
        .map_err(|_| VaultError::CorruptHeader("password_wrap uses an unsupported KDF".into()))?;
    let declared_wrap_kdf = header.password_wrap.kdf.as_deref().unwrap_or(KDF_ALGORITHM);
    if header.kdf != declared_wrap_kdf || header.kdf != password_params.algorithm_id() {
        return Err(VaultError::CorruptHeader(
            "header kdf does not match password_wrap KDF".into(),
        ));
    }
    let vault_id_bytes = hex_decode(&header.vault_id)
        .map_err(|_| VaultError::CorruptHeader("vault_id is not valid hexadecimal".into()))?;
    if vault_id_bytes.len() != 16 {
        return Err(VaultError::CorruptHeader(
            "vault_id must encode 16 bytes".into(),
        ));
    }
    let chunk = header.chunk_size as usize;
    if !(crate::blob::MIN_CHUNK_SIZE..=crate::blob::MAX_CHUNK_SIZE).contains(&chunk) {
        return Err(VaultError::CorruptHeader(format!(
            "chunk size {} outside supported range {}..={}",
            header.chunk_size,
            crate::blob::MIN_CHUNK_SIZE,
            crate::blob::MAX_CHUNK_SIZE
        )));
    }
    validate_key_wrap(&header.password_wrap, "password_wrap")?;
    if let Some(wrap) = &header.recovery_wrap {
        validate_key_wrap(wrap, "recovery_wrap")?;
    }
    if let Some(keystore_wrap) = &header.keystore_wrap {
        let bytes = hex_decode(keystore_wrap).map_err(|_| {
            VaultError::CorruptHeader("keystore_wrap is not valid hexadecimal".into())
        })?;
        if bytes.is_empty() {
            return Err(VaultError::CorruptHeader("keystore_wrap is empty".into()));
        }
    }
    Ok(())
}

fn validate_metadata(meta: &VaultMetadata, expected_chunk_size: u32) -> Result<(), VaultError> {
    if meta.format != 1 {
        return Err(VaultError::UnsupportedFormat(meta.format));
    }
    let mut seen_ids = HashSet::new();
    for (name, entry) in &meta.entries {
        validate_entry_name(name)
            .map_err(|err| VaultError::CorruptMetadata(format!("invalid entry name: {err}")))?;
        let id_bytes = hex_decode(&entry.id)
            .map_err(|_| VaultError::CorruptMetadata(format!("entry '{name}' has a non-hex id")))?;
        if id_bytes.len() != 12 {
            return Err(VaultError::CorruptMetadata(format!(
                "entry '{name}' id must encode 12 bytes"
            )));
        }
        if !seen_ids.insert(entry.id.clone()) {
            return Err(VaultError::CorruptMetadata(format!(
                "entry '{name}' duplicates another entry id"
            )));
        }
        if entry.chunk_size != expected_chunk_size {
            return Err(VaultError::CorruptMetadata(format!(
                "entry '{name}' chunk size does not match the vault header"
            )));
        }
        let expected_chunks = chunk_count(entry.size, entry.chunk_size).map_err(|_| {
            VaultError::CorruptMetadata(format!("entry '{name}' has an invalid size"))
        })?;
        if entry.chunks != expected_chunks {
            return Err(VaultError::CorruptMetadata(format!(
                "entry '{name}' chunk count does not match its size"
            )));
        }
        let sha = hex_decode(&entry.sha256).map_err(|_| {
            VaultError::CorruptMetadata(format!("entry '{name}' sha256 is not hex"))
        })?;
        if sha.len() != 32 {
            return Err(VaultError::CorruptMetadata(format!(
                "entry '{name}' sha256 must encode 32 bytes"
            )));
        }
        let wrapped = hex_decode(&entry.wrapped_key).map_err(|_| {
            VaultError::CorruptMetadata(format!("entry '{name}' wrapped key is not hex"))
        })?;
        if wrapped.len() != WRAPPED_FILE_KEY_LEN {
            return Err(VaultError::CorruptMetadata(format!(
                "entry '{name}' wrapped key must be {WRAPPED_FILE_KEY_LEN} bytes"
            )));
        }
    }
    Ok(())
}

fn wrap_aad(context: &[u8], vault_id: &str) -> Vec<u8> {
    let mut aad = Vec::with_capacity(context.len() + 1 + vault_id.len());
    aad.extend_from_slice(context);
    aad.push(b'|');
    aad.extend_from_slice(vault_id.as_bytes());
    aad
}

fn make_key_wrap_with_params(
    master_key: &SecretKey32,
    secret: &str,
    params: KdfParams,
    context: &[u8],
    vault_id: &str,
) -> Result<KeyWrap, VaultError> {
    params.validate()?;
    let salt = random_salt()?;
    let kek = derive_password_kek_with_params(secret, &salt, params, context)?;
    let nonce = random_nonce()?;
    let aad = wrap_aad(context, vault_id);
    let ciphertext = aead_seal(kek.expose(), &nonce, &aad, master_key.expose())?;
    let (iterations, memory_kib, parallelism) = match params {
        KdfParams::Pbkdf2HmacSha256 { iterations } => (iterations, 0, 0),
        KdfParams::Argon2id {
            memory_kib,
            iterations,
            parallelism,
        } => (iterations, memory_kib, parallelism),
    };
    Ok(KeyWrap {
        salt: hex_encode(&salt),
        iterations,
        nonce: hex_encode(&nonce),
        ciphertext: hex_encode(&ciphertext),
        kdf: Some(params.algorithm_id().to_string()),
        memory_kib,
        parallelism,
    })
}

fn open_key_wrap(
    wrap: &KeyWrap,
    secret: &str,
    context: &[u8],
    vault_id: &str,
) -> Result<SecretKey32, VaultError> {
    let salt: [u8; SALT_LEN] = decode_hex_array(&wrap.salt, "kdf salt")?;
    let nonce: [u8; NONCE_LEN] = decode_hex_array(&wrap.nonce, "key wrap nonce")?;
    let ciphertext = hex_decode(&wrap.ciphertext)
        .map_err(|_| VaultError::CorruptData("key wrap ciphertext is not hexadecimal".into()))?;
    let params = wrap
        .kdf_params()
        .map_err(|_| VaultError::CorruptData("key wrap KDF is unsupported".into()))?;
    let kek = derive_password_kek_with_params(secret, &salt, params, context)
        .map_err(|_| VaultError::CorruptData("key wrap KDF parameters are invalid".into()))?;
    let aad = wrap_aad(context, vault_id);
    let plain =
        aead_open(kek.expose(), &nonce, &aad, &ciphertext).ok_or(VaultError::InvalidCredentials)?;
    SecretKey32::from_slice(&plain)
        .map_err(|_| VaultError::CorruptData("unwrapped key has the wrong length".into()))
}

fn derive_meta_key(master_key: &SecretKey32, vault_id: &str) -> Result<SecretKey32, VaultError> {
    let bytes = hkdf_sha256(master_key.expose(), vault_id.as_bytes(), HKDF_META_INFO)?;
    Ok(SecretKey32::from_bytes(bytes))
}

fn derive_file_kek(master_key: &SecretKey32, vault_id: &str) -> Result<SecretKey32, VaultError> {
    let bytes = hkdf_sha256(master_key.expose(), vault_id.as_bytes(), HKDF_FILEKEY_INFO)?;
    Ok(SecretKey32::from_bytes(bytes))
}

fn meta_aad(vault_id: &str) -> String {
    format!("{META_AAD_PREFIX}{vault_id}")
}

fn encrypt_meta(
    meta_key: &SecretKey32,
    vault_id: &str,
    meta: &VaultMetadata,
) -> Result<Vec<u8>, VaultError> {
    let plain = serde_json::to_vec(meta)?;
    let nonce = random_nonce()?;
    let aad = meta_aad(vault_id);
    let ciphertext = aead_seal(meta_key.expose(), &nonce, aad.as_bytes(), &plain)?;
    let mut out = Vec::with_capacity(METADATA_HEADER_LEN + ciphertext.len());
    out.extend_from_slice(METADATA_MAGIC);
    out.push(METADATA_VERSION);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

fn decrypt_meta(
    meta_key: &SecretKey32,
    vault_id: &str,
    bytes: &[u8],
) -> Result<VaultMetadata, VaultError> {
    if bytes.len() < METADATA_HEADER_LEN + TAG_LEN {
        return Err(VaultError::CorruptMetadata(
            "metadata file is too short".into(),
        ));
    }
    if &bytes[0..4] != METADATA_MAGIC {
        return Err(VaultError::CorruptMetadata("bad metadata magic".into()));
    }
    if bytes[4] != METADATA_VERSION {
        return Err(VaultError::UnsupportedFormat(u32::from(bytes[4])));
    }
    let mut nonce = [0u8; NONCE_LEN];
    nonce.copy_from_slice(&bytes[5..5 + NONCE_LEN]);
    let aad = meta_aad(vault_id);
    let plain = aead_open(
        meta_key.expose(),
        &nonce,
        aad.as_bytes(),
        &bytes[METADATA_HEADER_LEN..],
    )
    .ok_or(VaultError::MetadataAuthenticationFailed)?;
    let meta: VaultMetadata = serde_json::from_slice(&plain)
        .map_err(|err| VaultError::CorruptMetadata(format!("cannot parse metadata: {err}")))?;
    Ok(meta)
}

fn file_key_aad(vault_id: &str, file_id: &str) -> Vec<u8> {
    format!("rfa-vault:file-key:v1|{vault_id}|{file_id}").into_bytes()
}

fn wrap_file_key(
    file_kek: &SecretKey32,
    vault_id: &str,
    file_id: &str,
    file_key: &SecretKey32,
) -> Result<String, VaultError> {
    let nonce = random_nonce()?;
    let aad = file_key_aad(vault_id, file_id);
    let ciphertext = aead_seal(file_kek.expose(), &nonce, &aad, file_key.expose())?;
    let mut out = Vec::with_capacity(NONCE_LEN + ciphertext.len());
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ciphertext);
    Ok(hex_encode(&out))
}

fn unwrap_file_key(
    file_kek: &SecretKey32,
    vault_id: &str,
    file_id: &str,
    wrapped_hex: &str,
) -> Result<SecretKey32, VaultError> {
    let bytes = hex_decode(wrapped_hex)
        .map_err(|_| VaultError::CorruptMetadata("wrapped file key is not hexadecimal".into()))?;
    if bytes.len() != WRAPPED_FILE_KEY_LEN {
        return Err(VaultError::CorruptMetadata(
            "wrapped file key has the wrong length".into(),
        ));
    }
    let mut nonce = [0u8; NONCE_LEN];
    nonce.copy_from_slice(&bytes[..NONCE_LEN]);
    let aad = file_key_aad(vault_id, file_id);
    let plain = aead_open(file_kek.expose(), &nonce, &aad, &bytes[NONCE_LEN..])
        .ok_or_else(|| VaultError::CorruptMetadata("cannot unwrap a file key".into()))?;
    SecretKey32::from_slice(&plain)
        .map_err(|_| VaultError::CorruptMetadata("unwrapped file key has the wrong length".into()))
}

fn read_exact_strict<R: Read>(
    reader: &mut R,
    buf: &mut [u8],
    expected_total: u64,
) -> Result<(), VaultError> {
    let mut filled = 0usize;
    while filled < buf.len() {
        match reader.read(&mut buf[filled..]) {
            Ok(0) => {
                return Err(VaultError::SourceChanged {
                    expected: expected_total,
                });
            }
            Ok(n) => filled += n,
            Err(err) if err.kind() == ErrorKind::Interrupted => continue,
            Err(err) => return Err(VaultError::Io(err)),
        }
    }
    Ok(())
}

fn read_one_byte<R: Read>(reader: &mut R) -> Result<bool, VaultError> {
    let mut byte = [0u8; 1];
    loop {
        match reader.read(&mut byte) {
            Ok(0) => return Ok(false),
            Ok(_) => return Ok(true),
            Err(err) if err.kind() == ErrorKind::Interrupted => continue,
            Err(err) => return Err(VaultError::Io(err)),
        }
    }
}

fn encrypt_reader_to_temp<R: Read>(
    reader: &mut R,
    temp_file: File,
    file_key: SecretKey32,
    chunk_size: usize,
    plaintext_len: u64,
    label: &str,
) -> Result<String, VaultError> {
    let mut hasher = ring::digest::Context::new(&ring::digest::SHA256);
    let mut writer = BlobWriter::new(temp_file, file_key, chunk_size, plaintext_len, label)?;
    let mut buf = Zeroizing::new(vec![0u8; chunk_size]);
    let mut remaining = plaintext_len;
    while remaining > 0 {
        let want = remaining.min(chunk_size as u64) as usize;
        read_exact_strict(reader, &mut buf[..want], plaintext_len)?;
        hasher.update(&buf[..want]);
        writer.append(&buf[..want])?;
        remaining -= want as u64;
    }
    if read_one_byte(reader)? {
        return Err(VaultError::SourceChanged {
            expected: plaintext_len,
        });
    }
    let file = writer.finish()?;
    file.sync_all()?;
    Ok(hex_encode(hasher.finish().as_ref()))
}

fn stream_decrypt_verify<R: Read>(
    reader: &mut BlobReader<R>,
    mut output: Option<&mut File>,
    expected_size: u64,
    expected_sha256: &str,
    label: &str,
) -> Result<(), VaultError> {
    let mut hasher = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buf = Zeroizing::new(vec![0u8; 64 * 1024]);
    let mut total = 0u64;
    loop {
        let n = reader.read_plain(&mut buf[..])?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        total += n as u64;
        if let Some(writer) = output.as_mut() {
            writer.write_all(&buf[..n])?;
        }
    }
    if total != expected_size || reader.total_len() != expected_size {
        return Err(VaultError::LengthMismatch {
            file: label.to_string(),
            expected: expected_size,
            actual: total,
        });
    }
    let actual = hex_encode(hasher.finish().as_ref());
    if actual != expected_sha256 {
        return Err(VaultError::ChecksumMismatch {
            file: label.to_string(),
            expected: expected_sha256.to_string(),
            actual,
        });
    }
    Ok(())
}

/// Computes the SHA-256 of an in-memory slice as lower-case hex (re-export helper for tests).
pub fn content_digest_hex(data: &[u8]) -> String {
    sha256_hex(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_names_reject_paths_and_control_characters() {
        assert!(validate_entry_name("report.pdf").is_ok());
        assert!(validate_entry_name("résumé 2026.txt").is_ok());
        assert!(matches!(
            validate_entry_name(""),
            Err(VaultError::InvalidName(_))
        ));
        assert!(matches!(
            validate_entry_name("."),
            Err(VaultError::InvalidName(_))
        ));
        assert!(matches!(
            validate_entry_name(".."),
            Err(VaultError::InvalidName(_))
        ));
        assert!(matches!(
            validate_entry_name("a/b"),
            Err(VaultError::InvalidName(_))
        ));
        assert!(matches!(
            validate_entry_name("a\\b"),
            Err(VaultError::InvalidName(_))
        ));
        assert!(matches!(
            validate_entry_name("a\0b"),
            Err(VaultError::InvalidName(_))
        ));
        assert!(matches!(
            validate_entry_name("a\nb"),
            Err(VaultError::InvalidName(_))
        ));
        let long = "x".repeat(MAX_ENTRY_NAME_BYTES + 1);
        assert!(matches!(
            validate_entry_name(&long),
            Err(VaultError::InvalidName(_))
        ));
        let max = "x".repeat(MAX_ENTRY_NAME_BYTES);
        assert!(validate_entry_name(&max).is_ok());
    }

    #[test]
    fn password_policy_rejects_short_passwords() {
        assert!(validate_password("short").is_err());
        assert!(validate_password("long-enough-pw").is_ok());
    }

    #[test]
    fn key_wrap_rejects_wrong_secret_and_wrong_context() {
        let master = SecretKey32::generate().expect("key");
        let vault_id = "00112233445566778899aabbccddeeff";
        let wrap = make_key_wrap_with_params(
            &master,
            "correct horse battery",
            KdfParams::Pbkdf2HmacSha256 {
                iterations: PBKDF2_MIN_ITERATIONS,
            },
            PASSWORD_WRAP_CONTEXT,
            vault_id,
        )
        .expect("wrap");
        let opened = open_key_wrap(
            &wrap,
            "correct horse battery",
            PASSWORD_WRAP_CONTEXT,
            vault_id,
        )
        .expect("open");
        assert_eq!(opened.expose(), master.expose());
        assert!(matches!(
            open_key_wrap(
                &wrap,
                "wrong horse battery",
                PASSWORD_WRAP_CONTEXT,
                vault_id
            ),
            Err(VaultError::InvalidCredentials)
        ));
        assert!(matches!(
            open_key_wrap(
                &wrap,
                "correct horse battery",
                RECOVERY_WRAP_CONTEXT,
                vault_id
            ),
            Err(VaultError::InvalidCredentials)
        ));
        assert!(matches!(
            open_key_wrap(
                &wrap,
                "correct horse battery",
                PASSWORD_WRAP_CONTEXT,
                "ffffffffffffffffffffffffffffffff"
            ),
            Err(VaultError::InvalidCredentials)
        ));
    }

    #[test]
    fn wrapped_file_key_is_bound_to_id() {
        let kek = SecretKey32::generate().expect("kek");
        let file_key = SecretKey32::generate().expect("file key");
        let vault_id = "00112233445566778899aabbccddeeff";
        let wrapped =
            wrap_file_key(&kek, vault_id, "aabbccddeeff001122334455", &file_key).expect("wrap");
        let opened =
            unwrap_file_key(&kek, vault_id, "aabbccddeeff001122334455", &wrapped).expect("open");
        assert_eq!(opened.expose(), file_key.expose());
        assert!(matches!(
            unwrap_file_key(&kek, vault_id, "ffffffffffffffffffffffff", &wrapped),
            Err(VaultError::CorruptMetadata(_))
        ));
    }
}
