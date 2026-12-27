//! Cryptographic primitives for the vault, built on `ring` 0.17.
//!
//! - AES-256-GCM (`ring::aead`) for file chunks, metadata, file-key wrapping and password wrapping.
//! - HKDF-SHA256 (`ring::hkdf`) for domain-separated subkeys.
//! - PBKDF2-HMAC-SHA256 (`ring::pbkdf2`) and Argon2id (`argon2` crate) as versioned
//!   password KDFs.
//!
//! # Password KDFs
//!
//! Password-based keys support two versioned KDFs:
//! - `pbkdf2-hmac-sha256` (legacy vaults, 600,000 default iterations) — kept for
//!   backward compatibility; existing vaults are never silently re-derived.
//! - `argon2id` (OWASP-style 19 MiB / 2 iterations / 1 lane default) via the
//!   RustCrypto `argon2` crate. `Vault::create_with_kdf` and
//!   `Vault::change_password_with_kdf` allow explicit migration: only the
//!   master-key wrap is replaced, encrypted blobs are not re-encrypted.

use crate::error::VaultError;
use ring::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use ring::hkdf;
use ring::pbkdf2;
use ring::rand::{SecureRandom, SystemRandom};
use std::collections::HashMap;
use std::fmt;
use std::sync::Mutex;
use zeroize::Zeroize;

/// Symmetric key length in bytes (AES-256).
pub const KEY_LEN: usize = 32;
/// AES-GCM nonce length in bytes.
pub const NONCE_LEN: usize = 12;
/// AES-GCM authentication tag length in bytes.
pub const TAG_LEN: usize = 16;
/// Password KDF salt length in bytes.
pub const SALT_LEN: usize = 16;
/// Lowest accepted PBKDF2 iteration count. Rejects tampered headers that would
/// otherwise allow trivial offline brute force or absurd CPU cost.
pub const PBKDF2_MIN_ITERATIONS: u32 = 10_000;
/// Highest accepted PBKDF2 iteration count (DoS guard for tampered headers).
pub const PBKDF2_MAX_ITERATIONS: u32 = 10_000_000;
/// Default PBKDF2 iteration count for PBKDF2 wraps (OWASP 2023 guidance for
/// PBKDF2-HMAC-SHA256). New vaults can opt into Argon2id via `Vault::create_with_kdf`.
pub const PBKDF2_DEFAULT_ITERATIONS: u32 = 600_000;
/// Identifier stored in the vault header for the legacy PBKDF2 KDF.
pub const KDF_ALGORITHM: &str = "pbkdf2-hmac-sha256";
/// Identifier stored in the vault header for Argon2id.
pub const KDF_ARGON2ID: &str = "argon2id";
/// Default Argon2id memory cost in KiB (19 MiB, OWASP minimum recommendation).
pub const ARGON2_DEFAULT_MEMORY_KIB: u32 = 19 * 1024;
/// Default Argon2id time cost (iterations).
pub const ARGON2_DEFAULT_ITERATIONS: u32 = 2;
/// Default Argon2id parallelism (lanes).
pub const ARGON2_DEFAULT_PARALLELISM: u32 = 1;
/// Lowest accepted Argon2id memory cost in KiB.
pub const ARGON2_MIN_MEMORY_KIB: u32 = 8 * 1024;
/// Highest accepted Argon2id memory cost in KiB (guards against tampered headers).
pub const ARGON2_MAX_MEMORY_KIB: u32 = 1024 * 1024;
/// Current on-disk vault/header format version.
pub const VAULT_FORMAT_VERSION: u32 = 1;

/// Versioned password KDF parameters stored with each key wrap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KdfParams {
    /// Legacy PBKDF2-HMAC-SHA256 (existing vaults).
    Pbkdf2HmacSha256 { iterations: u32 },
    /// Argon2id (new/migrated vaults).
    Argon2id {
        memory_kib: u32,
        iterations: u32,
        parallelism: u32,
    },
}

impl KdfParams {
    pub fn algorithm_id(&self) -> &'static str {
        match self {
            Self::Pbkdf2HmacSha256 { .. } => KDF_ALGORITHM,
            Self::Argon2id { .. } => KDF_ARGON2ID,
        }
    }

    pub fn validate(&self) -> Result<(), VaultError> {
        match *self {
            Self::Pbkdf2HmacSha256 { iterations } => {
                if !(PBKDF2_MIN_ITERATIONS..=PBKDF2_MAX_ITERATIONS).contains(&iterations) {
                    return Err(VaultError::InvalidConfig(format!(
                        "KDF iterations {iterations} outside allowed range {PBKDF2_MIN_ITERATIONS}..={PBKDF2_MAX_ITERATIONS}"
                    )));
                }
            }
            Self::Argon2id {
                memory_kib,
                iterations,
                parallelism,
            } => {
                if !(1..=8).contains(&parallelism) {
                    return Err(VaultError::InvalidConfig(
                        "Argon2id parallelism must be in 1..=8".into(),
                    ));
                }
                let min_mem = ARGON2_MIN_MEMORY_KIB.max(8u32.saturating_mul(parallelism));
                if !(min_mem..=ARGON2_MAX_MEMORY_KIB).contains(&memory_kib) {
                    return Err(VaultError::InvalidConfig(format!(
                        "Argon2id memory_kib {memory_kib} outside allowed range {min_mem}..={ARGON2_MAX_MEMORY_KIB}"
                    )));
                }
                if !(1..=20).contains(&iterations) {
                    return Err(VaultError::InvalidConfig(format!(
                        "Argon2id iterations {iterations} outside allowed range 1..=20"
                    )));
                }
            }
        }
        Ok(())
    }
}

/// A 32-byte secret key that is redacted in `Debug` output and zeroized on drop.
pub struct SecretKey32([u8; KEY_LEN]);

impl SecretKey32 {
    /// Generates a fresh random 256-bit key from the operating system CSPRNG.
    pub fn generate() -> Result<Self, VaultError> {
        let mut bytes = [0u8; KEY_LEN];
        fill_random(&mut bytes)?;
        Ok(Self(bytes))
    }

    /// Wraps existing key bytes. Callers must only pass uniformly random keys.
    pub fn from_bytes(bytes: [u8; KEY_LEN]) -> Self {
        Self(bytes)
    }

    /// Copies key bytes from a slice, rejecting wrong lengths.
    pub fn from_slice(bytes: &[u8]) -> Result<Self, VaultError> {
        if bytes.len() != KEY_LEN {
            return Err(VaultError::CorruptData(format!(
                "expected {KEY_LEN}-byte key, got {} bytes",
                bytes.len()
            )));
        }
        let mut key = [0u8; KEY_LEN];
        key.copy_from_slice(bytes);
        Ok(Self(key))
    }

    /// Borrows the key bytes for a cryptographic call. Never log the result.
    pub fn expose(&self) -> &[u8; KEY_LEN] {
        &self.0
    }
}

impl Drop for SecretKey32 {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl fmt::Debug for SecretKey32 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretKey32(<redacted>)")
    }
}

fn system_random() -> SystemRandom {
    SystemRandom::new()
}

/// Fills `out` with cryptographically secure random bytes.
pub fn fill_random(out: &mut [u8]) -> Result<(), VaultError> {
    system_random().fill(out).map_err(|_| VaultError::Crypto)
}

/// Returns a fresh random 96-bit AES-GCM nonce.
///
/// Random nonces are used for one-off envelopes (metadata, key wraps). Bulk file
/// chunks use a per-file random 8-byte prefix plus a 32-bit chunk counter instead
/// (see `blob::chunk_nonce`), so nonce uniqueness within a file does not rely on
/// the birthday bound of random 96-bit values.
pub fn random_nonce() -> Result<[u8; NONCE_LEN], VaultError> {
    let mut nonce = [0u8; NONCE_LEN];
    fill_random(&mut nonce)?;
    Ok(nonce)
}

/// Returns a fresh random 16-byte KDF salt.
pub fn random_salt() -> Result<[u8; SALT_LEN], VaultError> {
    let mut salt = [0u8; SALT_LEN];
    fill_random(&mut salt)?;
    Ok(salt)
}

/// Lower-case hexadecimal encoding.
pub fn hex_encode(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(DIGITS[(byte >> 4) as usize] as char);
        out.push(DIGITS[(byte & 0x0f) as usize] as char);
    }
    out
}

fn hex_nibble(byte: u8) -> Result<u8, VaultError> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(VaultError::CorruptData("invalid hexadecimal digit".into())),
    }
}

/// Decodes a lower- or upper-case hexadecimal string.
pub fn hex_decode(input: &str) -> Result<Vec<u8>, VaultError> {
    let bytes = input.as_bytes();
    if !bytes.len().is_multiple_of(2) {
        return Err(VaultError::CorruptData(
            "hexadecimal string has odd length".into(),
        ));
    }
    let mut out = Vec::with_capacity(bytes.len() / 2);
    let mut i = 0;
    while i < bytes.len() {
        let hi = hex_nibble(bytes[i])?;
        let lo = hex_nibble(bytes[i + 1])?;
        out.push((hi << 4) | lo);
        i += 2;
    }
    Ok(out)
}

/// Returns `count` random bytes encoded as lower-case hex.
pub fn random_hex(count: usize) -> Result<String, VaultError> {
    let mut bytes = vec![0u8; count];
    fill_random(&mut bytes)?;
    Ok(hex_encode(&bytes))
}

/// Decodes a fixed-size hex field.
pub fn decode_hex_array<const N: usize>(input: &str, field: &str) -> Result<[u8; N], VaultError> {
    let bytes = hex_decode(input)
        .map_err(|_| VaultError::CorruptData(format!("{field}: invalid hexadecimal encoding")))?;
    if bytes.len() != N {
        return Err(VaultError::CorruptData(format!(
            "{field}: expected {N} bytes, got {}",
            bytes.len()
        )));
    }
    let mut out = [0u8; N];
    out.copy_from_slice(&bytes);
    Ok(out)
}

/// AES-256-GCM encryption with a unique nonce and associated data.
///
/// Returns `ciphertext || tag` (16-byte tag appended). Callers must never reuse
/// `(key, nonce)` for two different messages.
pub fn aead_seal(
    key: &[u8; KEY_LEN],
    nonce: &[u8; NONCE_LEN],
    aad: &[u8],
    plaintext: &[u8],
) -> Result<Vec<u8>, VaultError> {
    let unbound = UnboundKey::new(&AES_256_GCM, key).map_err(|_| VaultError::Crypto)?;
    let sealing_key = LessSafeKey::new(unbound);
    let mut in_out = Vec::with_capacity(plaintext.len() + TAG_LEN);
    in_out.extend_from_slice(plaintext);
    sealing_key
        .seal_in_place_append_tag(
            Nonce::assume_unique_for_key(*nonce),
            Aad::from(aad),
            &mut in_out,
        )
        .map_err(|_| VaultError::Crypto)?;
    Ok(in_out)
}

/// AES-256-GCM decryption of `ciphertext || tag`.
///
/// Returns `None` when the tag does not authenticate (wrong key, modified
/// ciphertext, modified AAD or nonce, or input shorter than the tag).
pub fn aead_open(
    key: &[u8; KEY_LEN],
    nonce: &[u8; NONCE_LEN],
    aad: &[u8],
    ciphertext: &[u8],
) -> Option<Vec<u8>> {
    if ciphertext.len() < TAG_LEN {
        return None;
    }
    let unbound = UnboundKey::new(&AES_256_GCM, key).ok()?;
    let opening_key = LessSafeKey::new(unbound);
    let mut in_out = ciphertext.to_vec();
    let plain_len = {
        let plain = opening_key
            .open_in_place(
                Nonce::assume_unique_for_key(*nonce),
                Aad::from(aad),
                &mut in_out,
            )
            .ok()?;
        plain.len()
    };
    in_out.truncate(plain_len);
    Some(in_out)
}

struct KeyLen32;

impl hkdf::KeyType for KeyLen32 {
    fn len(&self) -> usize {
        KEY_LEN
    }
}

/// HKDF-SHA256 extract-and-expand to a 32-byte subkey.
pub fn hkdf_sha256(
    ikm: &[u8; KEY_LEN],
    salt: &[u8],
    info: &[u8],
) -> Result<[u8; KEY_LEN], VaultError> {
    let hk_salt = hkdf::Salt::new(hkdf::HKDF_SHA256, salt);
    let prk = hk_salt.extract(ikm);
    let info_parts: [&[u8]; 1] = [info];
    let okm = prk
        .expand(&info_parts, KeyLen32)
        .map_err(|_| VaultError::Crypto)?;
    let mut out = [0u8; KEY_LEN];
    okm.fill(&mut out).map_err(|_| VaultError::Crypto)?;
    Ok(out)
}

/// Derives a password-based key-encryption key using PBKDF2-HMAC-SHA256 followed
/// by HKDF-SHA256 domain separation (`context`). Legacy/versioned wrapper.
pub fn derive_password_kek(
    password: &str,
    salt: &[u8; SALT_LEN],
    iterations: u32,
    context: &[u8],
) -> Result<SecretKey32, VaultError> {
    derive_password_kek_with_params(
        password,
        salt,
        KdfParams::Pbkdf2HmacSha256 { iterations },
        context,
    )
}

/// Derives a password-based key-encryption key with the given versioned KDF
/// parameters, followed by HKDF-SHA256 domain separation (`context`).
pub fn derive_password_kek_with_params(
    password: &str,
    salt: &[u8; SALT_LEN],
    params: KdfParams,
    context: &[u8],
) -> Result<SecretKey32, VaultError> {
    params.validate()?;
    let mut ikm = [0u8; KEY_LEN];
    match params {
        KdfParams::Pbkdf2HmacSha256 { iterations } => {
            let rounds = std::num::NonZeroU32::new(iterations).ok_or_else(|| {
                VaultError::InvalidConfig("KDF iterations must be non-zero".into())
            })?;
            pbkdf2::derive(
                pbkdf2::PBKDF2_HMAC_SHA256,
                rounds,
                salt,
                password.as_bytes(),
                &mut ikm,
            );
        }
        KdfParams::Argon2id {
            memory_kib,
            iterations,
            parallelism,
        } => {
            use argon2::{Algorithm, Argon2, Params, Version};
            let argon_params = Params::new(memory_kib, iterations, parallelism, Some(KEY_LEN))
                .map_err(|_| VaultError::InvalidConfig("invalid Argon2id parameters".into()))?;
            let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, argon_params);
            argon
                .hash_password_into(password.as_bytes(), salt, &mut ikm)
                .map_err(|_| VaultError::Crypto)?;
        }
    }
    let derived = hkdf_sha256(&ikm, salt, context);
    ikm.zeroize();
    derived.map(SecretKey32::from_bytes)
}

/// Computes the SHA-256 digest of a byte slice.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    let digest = ring::digest::digest(&ring::digest::SHA256, data);
    let mut out = [0u8; 32];
    out.copy_from_slice(digest.as_ref());
    out
}

/// Computes the lower-case hex SHA-256 digest of a byte slice.
pub fn sha256_hex(data: &[u8]) -> String {
    hex_encode(&sha256(data))
}

/// Platform key store abstraction injected into the vault.
///
/// On Android this is expected to be backed by `AndroidKeyStore` through
/// `rfa-android` (the vault crate itself has no Android dependency). `wrap_key`
/// must return an opaque blob protected by hardware-backed or OS-isolated key
/// material bound to `alias`; `unwrap_key` must only succeed for the same alias
/// and blob. Host tests use [`MemoryKeystore`], which is **not** secure storage.
pub trait Keystore: Send + Sync {
    /// Protects the 32-byte master key under `alias` and returns an opaque blob
    /// (stored hex-encoded in the vault header).
    fn wrap_key(&self, alias: &str, key: &SecretKey32) -> Result<Vec<u8>, VaultError>;
    /// Recovers the master key for `alias` from a blob returned by `wrap_key`.
    fn unwrap_key(&self, alias: &str, wrapped: &[u8]) -> Result<SecretKey32, VaultError>;

    /// Deletes the key stored under `alias`, returning `Ok(true)` when a key was
    /// removed. Implementations that cannot enumerate/delete keys may keep the
    /// default `Ok(false)` (vault creation rollback then relies on recovery).
    fn delete_alias(&self, alias: &str) -> Result<bool, VaultError> {
        let _ = alias;
        Ok(false)
    }

    /// Replaces the wrapped master key for `alias` with `new_key`, returning the
    /// previously wrapped key when it could be unwrapped. Used to rotate the
    /// keystore entry without touching encrypted blobs. Default returns a typed
    /// unsupported error rather than pretending rotation happened.
    fn rotate_key(&self, _alias: &str, _new_key: &SecretKey32) -> Result<(), VaultError> {
        Err(VaultError::Keystore(
            "keystore does not support in-place key rotation".into(),
        ))
    }
}

/// In-memory [`Keystore`] for host unit tests and local prototypes only.
///
/// This stores raw key bytes in process memory. It provides **no** hardware
/// protection, encryption at rest or tamper resistance and must never be used
/// for a user's real vault on a device.
#[derive(Default)]
pub struct MemoryKeystore {
    entries: Mutex<HashMap<String, Vec<u8>>>,
}

impl MemoryKeystore {
    /// Creates an empty in-memory keystore.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns true when a key is stored under `alias`.
    pub fn contains(&self, alias: &str) -> bool {
        self.entries
            .lock()
            .map(|guard| guard.contains_key(alias))
            .unwrap_or(false)
    }

    /// Forgets the key stored under `alias` (simulates keystore invalidation).
    pub fn remove(&self, alias: &str) -> bool {
        self.entries
            .lock()
            .map(|mut guard| guard.remove(alias).is_some())
            .unwrap_or(false)
    }
}

impl Keystore for MemoryKeystore {
    fn wrap_key(&self, alias: &str, key: &SecretKey32) -> Result<Vec<u8>, VaultError> {
        let mut guard = self
            .entries
            .lock()
            .map_err(|_| VaultError::Keystore("in-memory keystore lock poisoned".into()))?;
        if let Some(mut old) = guard.insert(alias.to_string(), key.expose().to_vec()) {
            old.zeroize();
        }
        Ok(b"memory-keystore-v1".to_vec())
    }

    fn unwrap_key(&self, alias: &str, _wrapped: &[u8]) -> Result<SecretKey32, VaultError> {
        let guard = self
            .entries
            .lock()
            .map_err(|_| VaultError::Keystore("in-memory keystore lock poisoned".into()))?;
        let bytes = guard
            .get(alias)
            .ok_or_else(|| VaultError::Keystore(format!("no key stored for alias '{alias}'")))?;
        SecretKey32::from_slice(bytes)
    }

    fn delete_alias(&self, alias: &str) -> Result<bool, VaultError> {
        let mut guard = self
            .entries
            .lock()
            .map_err(|_| VaultError::Keystore("in-memory keystore lock poisoned".into()))?;
        Ok(match guard.remove(alias) {
            Some(mut old) => {
                old.zeroize();
                true
            }
            None => false,
        })
    }

    fn rotate_key(&self, alias: &str, new_key: &SecretKey32) -> Result<(), VaultError> {
        let mut guard = self
            .entries
            .lock()
            .map_err(|_| VaultError::Keystore("in-memory keystore lock poisoned".into()))?;
        let existing = guard
            .get_mut(alias)
            .ok_or_else(|| VaultError::Keystore(format!("no key stored for alias '{alias}'")))?;
        existing.zeroize();
        *existing = new_key.expose().to_vec();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trip() {
        assert_eq!(hex_encode(&[0x00, 0x0f, 0xa5, 0xff]), "000fa5ff");
        assert_eq!(
            hex_decode("000FA5ff").expect("valid hex"),
            vec![0x00, 0x0f, 0xa5, 0xff]
        );
        assert!(hex_decode("abc").is_err());
        assert!(hex_decode("zz").is_err());
    }

    #[test]
    fn aead_round_trip_and_tamper() {
        let key = SecretKey32::generate().expect("key");
        let nonce = random_nonce().expect("nonce");
        let sealed = aead_seal(key.expose(), &nonce, b"aad", b"payload").expect("seal");
        assert_eq!(
            aead_open(key.expose(), &nonce, b"aad", &sealed).expect("open"),
            b"payload"
        );
        assert!(aead_open(key.expose(), &nonce, b"other-aad", &sealed).is_none());
        let mut tampered = sealed.clone();
        tampered[0] ^= 0x01;
        assert!(aead_open(key.expose(), &nonce, b"aad", &tampered).is_none());
        let other_nonce = random_nonce().expect("nonce");
        assert!(aead_open(key.expose(), &other_nonce, b"aad", &sealed).is_none());
    }

    #[test]
    fn secret_key_debug_is_redacted_and_rejects_wrong_length() {
        let key = SecretKey32::generate().expect("key");
        let rendered = format!("{key:?}");
        assert_eq!(rendered, "SecretKey32(<redacted>)");
        let key_hex = hex_encode(key.expose());
        assert!(!rendered.contains(key_hex.as_str()));
        assert!(SecretKey32::from_slice(&[1, 2, 3]).is_err());
    }

    #[test]
    fn password_kek_is_deterministic_and_context_separated() {
        let salt = *b"0123456789abcdef";
        let a = derive_password_kek("pw", &salt, PBKDF2_MIN_ITERATIONS, b"ctx-a").expect("kek");
        let b = derive_password_kek("pw", &salt, PBKDF2_MIN_ITERATIONS, b"ctx-a").expect("kek");
        let c = derive_password_kek("pw", &salt, PBKDF2_MIN_ITERATIONS, b"ctx-b").expect("kek");
        let d = derive_password_kek("pw2", &salt, PBKDF2_MIN_ITERATIONS, b"ctx-a").expect("kek");
        assert_eq!(a.expose(), b.expose());
        assert_ne!(a.expose(), c.expose());
        assert_ne!(a.expose(), d.expose());
    }

    #[test]
    fn password_kek_rejects_out_of_range_iterations() {
        let salt = *b"0123456789abcdef";
        assert!(matches!(
            derive_password_kek("pw", &salt, 0, b"ctx"),
            Err(VaultError::InvalidConfig(_))
        ));
        assert!(matches!(
            derive_password_kek("pw", &salt, PBKDF2_MIN_ITERATIONS - 1, b"ctx"),
            Err(VaultError::InvalidConfig(_))
        ));
        assert!(matches!(
            derive_password_kek("pw", &salt, PBKDF2_MAX_ITERATIONS + 1, b"ctx"),
            Err(VaultError::InvalidConfig(_))
        ));
    }
    #[test]
    fn memory_keystore_delete_and_rotate_round_trip() {
        let keystore = MemoryKeystore::new();
        let first = SecretKey32::from_bytes([0x11; KEY_LEN]);
        let second = SecretKey32::from_bytes([0x22; KEY_LEN]);
        let blob = keystore.wrap_key("alias-a", &first).expect("wrap");
        assert!(keystore.contains("alias-a"));
        assert_eq!(
            keystore
                .unwrap_key("alias-a", &blob)
                .expect("unwrap")
                .expose(),
            first.expose()
        );

        keystore.rotate_key("alias-a", &second).expect("rotate");
        assert_eq!(
            keystore
                .unwrap_key("alias-a", &blob)
                .expect("unwrap rotated")
                .expose(),
            second.expose()
        );
        assert!(keystore.rotate_key("missing", &second).is_err());

        assert!(keystore.delete_alias("alias-a").expect("delete"));
        assert!(!keystore.contains("alias-a"));
        assert!(!keystore.delete_alias("alias-a").expect("delete missing"));
        assert!(keystore.unwrap_key("alias-a", &blob).is_err());
    }
}
