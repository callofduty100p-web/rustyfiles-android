//! Network-specific errors and mapping to [`rfa_api::FsError`].

use rfa_api::FsError;
use std::fmt;
use thiserror::Error;

/// Internal network error with context for diagnostics (never exposed directly to UI).
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum NetError {
    #[error("connection failed: {0}")]
    Connection(String),

    #[error("authentication failed: {0}")]
    Authentication(String),

    #[error("timeout: {0}")]
    Timeout(String),

    #[error("protocol error: {0}")]
    Protocol(String),

    #[error("not found: {0}")]
    NotFound(String),

    #[error("permission denied: {0}")]
    PermissionDenied(String),

    #[error("cancelled")]
    Cancelled,

    #[error("unsupported operation: {0}")]
    Unsupported(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("TLS error: {0}")]
    Tls(String),

    #[error("keystore error: {0}")]
    Keystore(String),
}

impl From<NetError> for FsError {
    fn from(err: NetError) -> Self {
        match err {
            NetError::Connection(msg) => FsError::Other(format!("connection failed: {msg}").into()),
            NetError::Authentication(_) => FsError::PermissionDenied,
            NetError::Timeout(_) => FsError::Io(110), // ETIMEDOUT
            NetError::Protocol(msg) => FsError::Other(format!("protocol error: {msg}").into()),
            NetError::NotFound(_) => FsError::NotFound,
            NetError::PermissionDenied(_) => FsError::PermissionDenied,
            NetError::Cancelled => FsError::Cancelled,
            NetError::Unsupported(_) => FsError::Unsupported,
            NetError::Io(io_err) => FsError::from(io_err),
            NetError::Tls(msg) => FsError::Other(format!("TLS error: {msg}").into()),
            NetError::Keystore(msg) => FsError::Other(format!("keystore error: {msg}").into()),
        }
    }
}

/// Result type for network operations.
pub type NetResult<T> = Result<T, NetError>;