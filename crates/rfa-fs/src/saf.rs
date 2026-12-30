//! SAF backend over the frozen `SafBridge` trait.
//!
//! # Location text format
//!
//! `Location.path` is a UTF-8 URI string:
//!
//! ```text
//! saf://tree/<percent-encoded tree id>/doc/<percent-encoded document id>
//! ```
//!
//! That string is internal and never reaches Android. `SafBridge::open_fd` gets
//! a document URI ([`document_uri`]) for existing documents and the
//! bridge-returned URI for freshly created ones.
//! Child document ids are hierarchical (`<parent document>/<name>`), matching
//! Android's `DocumentsContract` document-id convention (for example
//! `primary:DCIM/photo.jpg`).
//!
//! Errors from the bridge are normalised with `map_saf_error`: revoked grants
//! (`SecurityException`, "revoked", `EACCES`/`EPERM`) become
//! `FsError::PermissionDenied` and are never swallowed into an empty listing.

use std::ffi::{OsStr, OsString};
use std::sync::Arc;

use rfa_api::{
    BackendId, CancelToken, FsBackend, FsError, Kind, ListingSink, Location, Meta, Mode, ReadAt,
    SafBridge, WriteAt,
};

use crate::error::{invalid_name, map_saf_error};
use crate::util::validate_saf_name;

const PREFIX: &str = "saf://tree/";
const DOC_SEP: &str = "/doc/";

/// Encodes a SAF tree/document pair into the `Location.path` text format.
pub fn encode_saf_location(
    backend: BackendId,
    tree: &str,
    document: &str,
) -> Result<Location, FsError> {
    if tree.is_empty() || document.is_empty() {
        return Err(invalid_name());
    }
    let text = format!(
        "{PREFIX}{}{DOC_SEP}{}",
        percent_encode(tree),
        percent_encode(document)
    );
    Ok(Location::new(backend, OsString::from(text)))
}

/// Parses a SAF `Location.path` into `(tree, document)`.
pub fn decode_saf_location(at: &Location) -> Result<(String, String), FsError> {
    let text = at
        .path
        .to_str()
        .ok_or_else(|| FsError::Other("invalid SAF location".into()))?;
    parse_saf_uri(text).ok_or_else(|| FsError::Other("invalid SAF location".into()))
}

fn parse_saf_uri(text: &str) -> Option<(String, String)> {
    let rest = text.strip_prefix(PREFIX)?;
    let (tree_enc, doc_enc) = rest.split_once(DOC_SEP)?;
    let tree = percent_decode(tree_enc)?;
    let document = percent_decode(doc_enc)?;
    if tree.is_empty() || document.is_empty() {
        return None;
    }
    Some((tree, document))
}

/// Same shape as `DocumentsContract.buildDocumentUriUsingTree`; `tree` is the
/// tree URI returned by the system folder picker.
fn document_uri(tree: &str, document: &str) -> String {
    format!("{tree}/document/{}", percent_encode(document))
}

fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for &byte in text.as_bytes() {
        let keep = matches!(
            byte,
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~'
        );
        if keep {
            out.push(byte as char);
        } else {
            out.push('%');
            out.push(hex_digit(byte >> 4));
            out.push(hex_digit(byte & 0x0f));
        }
    }
    out
}

fn hex_digit(value: u8) -> char {
    match value {
        0..=9 => (b'0' + value) as char,
        10..=15 => (b'A' + (value - 10)) as char,
        _ => '0',
    }
}

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = hex_value(bytes[i + 1])?;
            let lo = hex_value(bytes[i + 2])?;
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// SAF backend backed by a `SafBridge` (JNI in WP-8, fake on host tests).
#[derive(Clone)]
pub struct SafFs {
    backend: BackendId,
    bridge: Arc<dyn SafBridge>,
}

impl SafFs {
    pub fn new(backend: BackendId, bridge: Arc<dyn SafBridge>) -> Self {
        Self { backend, bridge }
    }

    pub fn backend_id(&self) -> BackendId {
        self.backend
    }

    /// Location of a tree/document pair in this backend.
    pub fn location(&self, tree: &str, document: &str) -> Result<Location, FsError> {
        encode_saf_location(self.backend, tree, document)
    }

    /// Builds a child location whose document id is `<parent>/<name>`.
    pub fn child_location(&self, parent: &Location, name: &OsStr) -> Result<Location, FsError> {
        let (tree, parent_doc) = decode_saf_location(parent)?;
        let child_name = validate_saf_name(name)?;
        let document = join_document(&parent_doc, &child_name);
        encode_saf_location(parent.backend, &tree, &document)
    }

    /// Splits a location into `(tree, document)`.
    pub fn parts(&self, at: &Location) -> Result<(String, String), FsError> {
        decode_saf_location(at)
    }
}

fn join_document(parent: &str, name: &str) -> String {
    if parent.ends_with('/') {
        format!("{parent}{name}")
    } else {
        format!("{parent}/{name}")
    }
}

fn split_target(document: &str) -> Result<(&str, String), FsError> {
    match document.rsplit_once('/') {
        Some((parent, name)) => {
            let name = validate_saf_name(OsStr::new(name))?;
            Ok((parent, name))
        }
        None => Err(invalid_name()),
    }
}

impl FsBackend for SafFs {
    fn list(
        &self,
        at: &Location,
        sink: &mut dyn ListingSink,
        cancel: &CancelToken,
    ) -> Result<(), FsError> {
        if cancel.is_cancelled() {
            return Err(FsError::Cancelled);
        }
        let (tree, document) = decode_saf_location(at)?;
        self.bridge
            .list_children(&tree, &document, sink, cancel)
            .map_err(map_saf_error)
    }

    fn stat(&self, at: &Location) -> Result<Meta, FsError> {
        let (tree, document) = decode_saf_location(at)?;
        self.bridge.stat(&tree, &document).map_err(map_saf_error)
    }

    fn open_read(&self, at: &Location) -> Result<Box<dyn ReadAt>, FsError> {
        let (tree, document) = decode_saf_location(at)?;
        let uri = document_uri(&tree, &document);
        let owned = self
            .bridge
            .open_fd(&uri, Mode::Read)
            .map_err(map_saf_error)?;
        Ok(Box::new(FdReader {
            fd: FdGuard::new(owned.0),
        }))
    }

    fn create(&self, at: &Location, kind: Kind) -> Result<Box<dyn WriteAt>, FsError> {
        if !matches!(kind, Kind::File | Kind::Dir) {
            return Err(FsError::Unsupported);
        }
        let (tree, document) = decode_saf_location(at)?;
        let (parent, name) = split_target(&document)?;
        let uri = self
            .bridge
            .create(&tree, parent, &name, kind)
            .map_err(map_saf_error)?;
        if kind == Kind::Dir {
            return Ok(Box::new(DirWriteHandle));
        }
        let owned = match self.bridge.open_fd(&uri, Mode::WriteTruncate) {
            Ok(owned) => owned,
            Err(err) => {
                // Remove exactly the document just made. Its name may differ
                // from the one asked for, so go by the returned id.
                let id = uri
                    .rsplit_once("/document/")
                    .and_then(|(_, id)| percent_decode(id));
                if let Some(id) = id {
                    let _ = self.bridge.remove(&tree, &id);
                }
                return Err(map_saf_error(err));
            }
        };
        Ok(Box::new(FdWriter {
            fd: FdGuard::new(owned.0),
        }))
    }

    fn rename(&self, from: &Location, to: &Location) -> Result<(), FsError> {
        let (from_tree, from_doc) = decode_saf_location(from)?;
        let (to_tree, to_doc) = decode_saf_location(to)?;
        // Only a rename within one folder is possible here; reporting success
        // for a move would leave the entry where it was.
        let parent = |doc: &str| doc.rsplit_once('/').map(|(p, _)| p.to_owned());
        if from_tree != to_tree || parent(&from_doc) != parent(&to_doc) {
            return Err(FsError::Unsupported);
        }
        let new_name = match to_doc.rsplit_once('/') {
            Some((_, name)) => validate_saf_name(OsStr::new(name))?,
            None => validate_saf_name(OsStr::new(&to_doc))?,
        };
        self.bridge
            .rename(&from_tree, &from_doc, &new_name)
            .map_err(map_saf_error)?;
        Ok(())
    }

    fn remove(&self, at: &Location) -> Result<(), FsError> {
        let (tree, document) = decode_saf_location(at)?;
        // `deleteDocument` is recursive; `FsBackend::remove` must not be.
        if matches!(self.bridge.stat(&tree, &document), Ok(meta) if meta.kind == Kind::Dir) {
            let mut children = CountSink(0);
            self.bridge
                .list_children(&tree, &document, &mut children, &CancelToken::new())
                .map_err(map_saf_error)?;
            if children.0 != 0 {
                return Err(FsError::Other("directory is not empty".into()));
            }
        }
        self.bridge.remove(&tree, &document).map_err(map_saf_error)
    }
}

struct CountSink(usize);

impl ListingSink for CountSink {
    fn batch(&mut self, raw: &[rfa_api::RawEntry<'_>]) {
        self.0 += raw.len();
    }
    fn metadata(&mut self, _index: u32, _meta: &Meta) {}
}

/// Unique owner of a descriptor returned by `SafBridge::open_fd`.
///
/// `rfa-api::OwnedFd` has no `Drop` (unsafe is banned there), so `rfa-fs`
/// closes the descriptor exactly once here on Unix. On non-Unix host builds the
/// fake bridge returns synthetic integers that cannot be closed; the guard is a
/// no-op there and the read/write handles return `Unsupported`.
struct FdGuard {
    fd: i32,
}

impl FdGuard {
    fn new(fd: i32) -> Self {
        Self { fd }
    }

    #[cfg(unix)]
    fn raw(&self) -> i32 {
        self.fd
    }
}

impl Drop for FdGuard {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            // SAFETY: `fd` is an owned descriptor produced once by
            // SafBridge::open_fd and moved into this unique guard; Drop runs
            // once, so close(2) is called exactly once and no descriptor is
            // closed twice or used after close.
            unsafe {
                libc::close(self.fd);
            }
        }
        #[cfg(not(unix))]
        {
            let _ = self.fd;
        }
    }
}

struct FdReader {
    fd: FdGuard,
}

impl ReadAt for FdReader {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<usize, FsError> {
        #[cfg(unix)]
        {
            let offset =
                i64::try_from(offset).map_err(|_| FsError::Other("offset out of range".into()))?;
            if buf.is_empty() {
                return Ok(0);
            }
            loop {
                // SAFETY: `fd.raw()` is a live owned descriptor for the
                // duration of the borrow, `buf` is a valid writable slice of
                // `buf.len()` bytes, and pread(2) writes at most that many
                // bytes into it without moving the file offset.
                let result = unsafe {
                    libc::pread(
                        self.fd.raw(),
                        buf.as_mut_ptr().cast::<libc::c_void>(),
                        buf.len(),
                        offset,
                    )
                };
                if result >= 0 {
                    return Ok(result as usize);
                }
                let error = std::io::Error::last_os_error();
                if error.kind() == std::io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(crate::error::map_io_error(&error));
            }
        }
        #[cfg(not(unix))]
        {
            let _ = (&self.fd, offset, buf);
            Err(FsError::Unsupported)
        }
    }
}

struct FdWriter {
    fd: FdGuard,
}

impl WriteAt for FdWriter {
    fn write_at(&mut self, offset: u64, buf: &[u8]) -> Result<usize, FsError> {
        #[cfg(unix)]
        {
            let offset =
                i64::try_from(offset).map_err(|_| FsError::Other("offset out of range".into()))?;
            if buf.is_empty() {
                return Ok(0);
            }
            loop {
                // SAFETY: `fd.raw()` is a live owned descriptor for the
                // duration of the borrow, `buf` is a valid readable slice of
                // `buf.len()` bytes, and pwrite(2) reads at most that many
                // bytes from it without moving the file offset.
                let result = unsafe {
                    libc::pwrite(
                        self.fd.raw(),
                        buf.as_ptr().cast::<libc::c_void>(),
                        buf.len(),
                        offset,
                    )
                };
                if result >= 0 {
                    return Ok(result as usize);
                }
                let error = std::io::Error::last_os_error();
                if error.kind() == std::io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(crate::error::map_io_error(&error));
            }
        }
        #[cfg(not(unix))]
        {
            let _ = (&self.fd, offset, buf);
            Err(FsError::Unsupported)
        }
    }

    fn flush(&mut self) -> Result<(), FsError> {
        sync_fd(&self.fd)
    }

    fn finish(self: Box<Self>) -> Result<(), FsError> {
        sync_fd(&self.fd)
    }
}

fn sync_fd(fd: &FdGuard) -> Result<(), FsError> {
    #[cfg(unix)]
    {
        // SAFETY: `fd.raw()` is a live owned descriptor; fsync(2) only takes
        // the descriptor number and does not transfer ownership.
        let result = unsafe { libc::fsync(fd.raw()) };
        if result == 0 {
            Ok(())
        } else {
            Err(crate::error::map_io_error(&std::io::Error::last_os_error()))
        }
    }
    #[cfg(not(unix))]
    {
        let _ = fd;
        Err(FsError::Unsupported)
    }
}

struct DirWriteHandle;

impl WriteAt for DirWriteHandle {
    fn write_at(&mut self, _offset: u64, _buf: &[u8]) -> Result<usize, FsError> {
        Err(FsError::Unsupported)
    }

    fn flush(&mut self) -> Result<(), FsError> {
        Ok(())
    }

    fn finish(self: Box<Self>) -> Result<(), FsError> {
        Ok(())
    }
}
