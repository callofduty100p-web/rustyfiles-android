use std::ffi::OsString;
use std::fmt;

/// Stable backend id assigned by the router: direct, SAF tree, archive, mock, ...
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BackendId(pub u16);

impl BackendId {
    pub const fn new(id: u16) -> Self {
        Self(id)
    }
}

/// A location in a backend. SAF URIs and archive entry paths are stored as text in
/// `path`; direct filesystem paths use the host `OsString` representation.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Location {
    pub backend: BackendId,
    pub path: OsString,
}

impl Location {
    pub fn new(backend: BackendId, path: impl Into<OsString>) -> Self {
        Self {
            backend,
            path: path.into(),
        }
    }
}

/// File type from a directory listing. Metadata attributes carry extra detail.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    File,
    Dir,
    Symlink,
    Other,
}

/// Inline UTF-8 text of at most 32 bytes, used for MIME types so [`Meta`] stays
/// allocation-free. Longer values are rejected (callers store `None`) rather than
/// truncated; the full MIME string can be derived from the extension if needed.
pub const SMALL_TEXT_CAPACITY: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SmallText {
    len: u8,
    bytes: [u8; SMALL_TEXT_CAPACITY],
}

impl SmallText {
    /// Returns `None` when `text` is longer than [`SMALL_TEXT_CAPACITY`] bytes.
    pub fn new(text: &str) -> Option<Self> {
        let bytes = text.as_bytes();
        if bytes.len() > SMALL_TEXT_CAPACITY {
            return None;
        }
        let mut storage = [0u8; SMALL_TEXT_CAPACITY];
        storage[..bytes.len()].copy_from_slice(bytes);
        Some(Self {
            len: bytes.len() as u8,
            bytes: storage,
        })
    }

    pub fn as_str(&self) -> &str {
        // Only valid UTF-8 slices can be stored by the constructors, so failure
        // cannot happen; avoid `unsafe` and fall back to an empty string.
        std::str::from_utf8(&self.bytes[..self.len as usize]).unwrap_or("")
    }

    pub const fn len(&self) -> usize {
        self.len as usize
    }

    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }
}

impl Default for SmallText {
    fn default() -> Self {
        Self {
            len: 0,
            bytes: [0u8; SMALL_TEXT_CAPACITY],
        }
    }
}

impl fmt::Display for SmallText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Backend-neutral bits for [`Meta::attributes`].
pub mod attrs {
    pub const HIDDEN: u32 = 1 << 0;
    pub const READ_ONLY: u32 = 1 << 1;
    pub const SYSTEM: u32 = 1 << 2;
    pub const SYMLINK: u32 = 1 << 3;
    pub const EXECUTABLE: u32 = 1 << 4;
    pub const ARCHIVE: u32 = 1 << 5;
}

/// Entry metadata. Timestamps are milliseconds since the Unix epoch (UTC).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Meta {
    pub kind: Kind,
    pub size: u64,
    pub modified_ms: i64,
    pub created_ms: i64,
    /// Backend-neutral bits; see [`attrs`].
    pub attributes: u32,
    /// Optional short MIME type; see [`SmallText`].
    pub mime: Option<SmallText>,
}
