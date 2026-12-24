//! Typed errors for file operations.

use std::path::PathBuf;
use thiserror::Error;
use rfa_api::FsError;

/// Result type for operations.
pub type OpResult<T> = Result<T, OpError>;

/// High-level operation errors with context.
#[derive(Debug, Error)]
pub enum OpError {
    #[error("source not found: {0}")]
    SourceNotFound(String),
    #[error("destination already exists: {0}")]
    DestinationExists(String),
    #[error("permission denied: {0}")]
    PermissionDenied(String),
    #[error("not a directory: {0}")]
    NotADirectory(String),
    #[error("is a directory: {0}")]
    IsADirectory(String),
    #[error("out of space: {0}")]
    OutOfSpace(String),
    #[error("read-only filesystem: {0}")]
    ReadOnly(String),
    #[error("operation cancelled")]
    Cancelled,
    #[error("I/O error ({code}): {context}")]
    Io { code: i32, context: String },
    #[error("unsupported operation: {0}")]
    Unsupported(String),
    #[error("invalid name: {0}")]
    InvalidName(String),
    #[error("conflict: {0}")]
    Conflict(ConflictError),
    #[error("trash error: {0}")]
    Trash(TrashError),
    #[error("journal error: {0}")]
    Journal(JournalError),
    #[error("invalid state: {0}")]
    InvalidState(String),
    #[error("cross-volume move requires copy+delete but source verification failed: {0}")]
    CrossVolumeVerificationFailed(String),
    #[error("max retries exceeded: {0}")]
    MaxRetriesExceeded(String),
}

impl From<FsError> for OpError {
    fn from(err: FsError) -> Self {
        match err {
            FsError::NotFound => OpError::Io { code: 2, context: "not found".into() },
            FsError::PermissionDenied => OpError::PermissionDenied("permission denied".into()),
            FsError::AlreadyExists => OpError::DestinationExists("already exists".into()),
            FsError::NotADirectory => OpError::NotADirectory("not a directory".into()),
            FsError::IsADirectory => OpError::IsADirectory("is a directory".into()),
            FsError::OutOfSpace => OpError::OutOfSpace("out of space".into()),
            FsError::ReadOnly => OpError::ReadOnly("read only".into()),
            FsError::Unsupported => OpError::Unsupported("backend unsupported".into()),
            FsError::Cancelled => OpError::Cancelled,
            FsError::Io(code) => OpError::Io { code, context: "I/O error".into() },
            FsError::Other(msg) => OpError::Io { code: -1, context: msg.to_string() },
        }
    }
}

impl From<std::io::Error> for OpError {
    fn from(err: std::io::Error) -> Self {
        OpError::Io {
            code: err.raw_os_error().unwrap_or(-1),
            context: err.to_string(),
        }
    }
}

/// Conflict resolution policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ConflictPolicy {
    /// Replace the existing file.
    Replace,
    /// Skip this file, keep the existing one.
    Skip,
    /// Keep both files by renaming the new one (e.g., "file (2).txt").
    KeepBoth,
    /// Ask the user (not used in automatic mode).
    Ask,
}

impl Default for ConflictPolicy {
    #[allow(clippy::derivable_impls)]
    // `Ask` is the safe default (prompt the user); `#[derive(Default)]` would pick `Replace`.
    fn default() -> Self {
        ConflictPolicy::Ask
    }
}

/// Conflict error with resolution options.
#[derive(Debug, Error, Clone, serde::Serialize, serde::Deserialize)]
pub enum ConflictError {
    #[error("file exists: {path}")]
    FileExists { path: PathBuf },
    #[error("directory exists: {path}")]
    DirectoryExists { path: PathBuf },
    #[error("cannot replace directory with file: {path}")]
    CannotReplaceDirWithFile { path: PathBuf },
    #[error("cannot replace file with directory: {path}")]
    CannotReplaceFileWithDir { path: PathBuf },
}

/// Trash-specific errors.
#[derive(Debug, Error, Clone, serde::Serialize, serde::Deserialize)]
pub enum TrashError {
    #[error("trash root not found for volume: {volume}")]
    TrashRootNotFound { volume: String },
    #[error("failed to create trash entry: {0}")]
    CreateFailed(String),
    #[error("trash entry not found: {id}")]
    EntryNotFound { id: String },
    #[error("restore failed: {0}")]
    RestoreFailed(String),
    #[error("trash is full (max entries: {max})")]
    TrashFull { max: usize },
    #[error("invalid trash metadata: {0}")]
    InvalidMetadata(String),
}

/// Journal-specific errors.
#[derive(Debug, Error, Clone, serde::Serialize, serde::Deserialize)]
pub enum JournalError {
    #[error("journal file not found: {path}")]
    NotFound { path: PathBuf },
    #[error("journal corruption: {0}")]
    Corruption(String),
    #[error("journal I/O error: {0}")]
    Io(String),
    #[error("journal entry not found: {id}")]
    EntryNotFound { id: String },
    #[error("journal full (max entries: {max})")]
    Full { max: usize },
    #[error("invalid journal state: {0}")]
    InvalidState(String),
}