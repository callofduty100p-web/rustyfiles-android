use std::fmt;

/// Backend-neutral filesystem error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FsError {
    NotFound,
    PermissionDenied,
    AlreadyExists,
    NotADirectory,
    IsADirectory,
    OutOfSpace,
    ReadOnly,
    Unsupported,
    Cancelled,
    /// Raw errno / mapped platform code.
    Io(i32),
    Other(Box<str>),
}

impl fmt::Display for FsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => f.write_str("not found"),
            Self::PermissionDenied => f.write_str("permission denied"),
            Self::AlreadyExists => f.write_str("already exists"),
            Self::NotADirectory => f.write_str("not a directory"),
            Self::IsADirectory => f.write_str("is a directory"),
            Self::OutOfSpace => f.write_str("out of space"),
            Self::ReadOnly => f.write_str("read-only filesystem"),
            Self::Unsupported => f.write_str("unsupported operation"),
            Self::Cancelled => f.write_str("cancelled"),
            Self::Io(code) => write!(f, "I/O error {code}"),
            Self::Other(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for FsError {}

impl From<std::io::Error> for FsError {
    fn from(error: std::io::Error) -> Self {
        match error.kind() {
            std::io::ErrorKind::NotFound => Self::NotFound,
            std::io::ErrorKind::PermissionDenied => Self::PermissionDenied,
            std::io::ErrorKind::AlreadyExists => Self::AlreadyExists,
            std::io::ErrorKind::NotADirectory => Self::NotADirectory,
            std::io::ErrorKind::IsADirectory => Self::IsADirectory,
            _ => match error.raw_os_error() {
                Some(code) => Self::Io(code),
                None => Self::Other(error.to_string().into()),
            },
        }
    }
}
