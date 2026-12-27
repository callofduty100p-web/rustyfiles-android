//! Typed, cloneable error type for `rfa-docs`.
//!
//! `Io`/`Zip`/`Xml` carry human-readable messages instead of foreign error
//! values so the error is `Clone + PartialEq + Eq` and can cross channels.

use std::fmt;

/// Errors returned by document readers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocsError {
    /// Filesystem error (message only).
    Io(String),
    /// ZIP container error.
    Zip(String),
    /// XML tokenizer / well-formedness error.
    Xml(String),
    /// Format is known but this reader cannot handle it (or is not a document).
    Unsupported(String),
    /// File is damaged or structurally invalid.
    Malformed(String),
    /// Text encoding could not be decoded.
    InvalidEncoding(String),
    /// File or ZIP entry is encrypted / password protected.
    Encrypted,
    /// A ZIP entry name tries to escape the package root (zip-slip).
    UnsafeEntry(String),
    /// Requested file does not exist.
    NotFound,
    /// A configured (or hard) limit was exceeded.
    LimitExceeded {
        /// Which budget was hit, e.g. `"entry_bytes"`, `"blocks"`, `"rows"`.
        what: &'static str,
        /// The limit that was exceeded.
        limit: u64,
    },
    /// The caller cancelled the operation through the `CancelToken`.
    Cancelled,
    /// CRC checksum mismatch between declared and actual decompressed bytes.
    Checksum {
        /// Expected CRC32 from the central directory.
        expected: u32,
        /// Actual CRC32 computed over decompressed bytes.
        actual: u32,
    },
}

impl DocsError {
    /// Convenience constructor for [`DocsError::LimitExceeded`].
    pub fn limit(what: &'static str, limit: u64) -> Self {
        Self::LimitExceeded { what, limit }
    }

    /// True when this error is [`DocsError::Cancelled`].
    pub fn is_cancelled(&self) -> bool {
        matches!(self, Self::Cancelled)
    }
}

impl fmt::Display for DocsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(m) => write!(f, "I/O error: {m}"),
            Self::Zip(m) => write!(f, "ZIP error: {m}"),
            Self::Xml(m) => write!(f, "XML error: {m}"),
            Self::Unsupported(m) => write!(f, "unsupported: {m}"),
            Self::Malformed(m) => write!(f, "malformed document: {m}"),
            Self::InvalidEncoding(m) => write!(f, "invalid text encoding: {m}"),
            Self::Encrypted => f.write_str("document is encrypted or password protected"),
            Self::UnsafeEntry(name) => write!(f, "unsafe archive entry path: {name}"),
            Self::NotFound => f.write_str("file not found"),
            Self::LimitExceeded { what, limit } => {
                write!(f, "document limit exceeded ({what}: {limit})")
            }
            Self::Cancelled => f.write_str("cancelled"),
            Self::Checksum { expected, actual } => {
                write!(
                    f,
                    "CRC checksum mismatch: expected={expected}, actual={actual}"
                )
            }
        }
    }
}

impl std::error::Error for DocsError {}

impl From<std::io::Error> for DocsError {
    fn from(error: std::io::Error) -> Self {
        match error.kind() {
            std::io::ErrorKind::NotFound => Self::NotFound,
            _ => Self::Io(error.to_string()),
        }
    }
}
