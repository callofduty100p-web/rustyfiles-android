//! Typed errors for the encrypted vault engine.

use std::path::PathBuf;
use thiserror::Error;

/// Errors returned by vault creation, unlock and file operations.
///
/// Every failure mode is explicit: wrong credentials are distinct from tampered
/// data, truncated files, trailing data and per-chunk authentication failures.
#[derive(Debug, Error)]
pub enum VaultError {
    #[error("vault is locked")]
    Locked,
    #[error("a vault already exists at {0}")]
    AlreadyExists(PathBuf),
    #[error("no vault found at {0}")]
    NotInitialised(PathBuf),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("invalid password or recovery key")]
    InvalidCredentials,
    #[error("the keystore is not configured for this vault")]
    KeystoreNotConfigured,
    #[error("no recovery password is configured for this vault")]
    RecoveryNotConfigured,
    #[error("the recovery file does not belong to this vault")]
    RecoveryMismatch,
    #[error("keystore error: {0}")]
    Keystore(String),
    #[error("unsupported vault format version {0}")]
    UnsupportedFormat(u32),
    #[error("invalid vault configuration: {0}")]
    InvalidConfig(String),
    #[error("corrupt vault header: {0}")]
    CorruptHeader(String),
    #[error("corrupt vault metadata: {0}")]
    CorruptMetadata(String),
    #[error("vault metadata authentication failed (tampered or wrong key)")]
    MetadataAuthenticationFailed,
    #[error("encrypted file not found for entry: {0}")]
    BlobNotFound(String),
    #[error("corrupt blob header in {file}: {reason}")]
    CorruptBlobHeader { file: String, reason: String },
    #[error("authentication failed for {file} chunk {chunk} (tampered, reordered or wrong key)")]
    ChunkAuthenticationFailed { file: String, chunk: u32 },
    #[error("encrypted file {file} is truncated: expected {expected} bytes, got {actual}")]
    Truncated {
        file: String,
        expected: u64,
        actual: u64,
    },
    #[error("encrypted file {file} has unexpected trailing data")]
    TrailingData { file: String },
    #[error("decrypted length mismatch for {file}: expected {expected} bytes, got {actual}")]
    LengthMismatch {
        file: String,
        expected: u64,
        actual: u64,
    },
    #[error("checksum mismatch for {file}: expected {expected}, got {actual}")]
    ChecksumMismatch {
        file: String,
        expected: String,
        actual: String,
    },
    #[error("source length changed while encrypting (expected {expected} bytes)")]
    SourceChanged { expected: u64 },
    #[error("file is too large for the vault chunk counter")]
    FileTooLarge,
    #[error("entry already exists: {0}")]
    EntryExists(String),
    #[error("entry not found: {0}")]
    EntryNotFound(String),
    #[error("destination already exists: {0}")]
    DestinationExists(PathBuf),
    #[error("invalid entry name: {0}")]
    InvalidName(String),
    #[error("corrupt vault data: {0}")]
    CorruptData(String),
    #[error("cryptographic operation failed")]
    Crypto,
}
