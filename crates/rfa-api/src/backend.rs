use std::ffi::OsStr;

use crate::{CancelToken, FsError, Kind, Location, Meta, ReadAt, WriteAt};

/// First listing batch payload: name and file type only. Names are borrowed for
/// the duration of [`ListingSink::batch`]; the sink copies them into its arena
/// (or another bounded store) before returning, so backends do not allocate one
/// string per entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RawEntry<'a> {
    pub name: &'a OsStr,
    pub kind: Kind,
}

impl<'a> RawEntry<'a> {
    pub fn new(name: &'a OsStr, kind: Kind) -> Self {
        Self { name, kind }
    }

    pub fn from_str(name: &'a str, kind: Kind) -> Self {
        Self {
            name: OsStr::new(name),
            kind,
        }
    }
}

/// Receives a listing progressively.
///
/// Entries are numbered from zero in emission order for the duration of one
/// `FsBackend::list` call. Every entry emitted through [`batch`](Self::batch)
/// should eventually get a matching [`metadata`](Self::metadata) call; metadata
/// may arrive later and in any order. A listing cancelled mid-way may have
/// emitted some entries/metadata before returning [`FsError::Cancelled`].
pub trait ListingSink {
    /// Names and file type first; metadata may be filled incrementally later.
    fn batch(&mut self, raw: &[RawEntry<'_>]);

    /// Metadata for the entry at zero-based listing `index`.
    fn metadata(&mut self, index: u32, meta: &Meta);
}

/// Storage backend contract.
///
/// `list` must check `cancel` between batches, return [`FsError::Cancelled`]
/// promptly when cancelled, and may emit partial batches before cancelling.
/// `remove` is a hard remove; trash is an `rfa-ops` concern.
pub trait FsBackend: Send + Sync {
    fn list(
        &self,
        at: &Location,
        sink: &mut dyn ListingSink,
        cancel: &CancelToken,
    ) -> Result<(), FsError>;

    fn stat(&self, at: &Location) -> Result<Meta, FsError>;

    fn open_read(&self, at: &Location) -> Result<Box<dyn ReadAt>, FsError>;

    /// Creates/truncates a file, or creates a directory when `kind` is
    /// [`Kind::Dir`]. Directory creation ignores the returned write handle.
    fn create(&self, at: &Location, kind: Kind) -> Result<Box<dyn WriteAt>, FsError>;

    fn rename(&self, from: &Location, to: &Location) -> Result<(), FsError>;

    fn remove(&self, at: &Location) -> Result<(), FsError>;

    /// Optional copy fast path (SAF / direct-IO); default streams positional
    /// reads into positional writes and checks cancellation between chunks.
    /// Returns the number of bytes copied.
    fn copy(&self, from: &Location, to: &Location, cancel: &CancelToken) -> Result<u64, FsError> {
        if cancel.is_cancelled() {
            return Err(FsError::Cancelled);
        }
        let mut reader = self.open_read(from)?;
        let mut writer = self.create(to, Kind::File)?;
        let mut buffer = [0u8; 32 * 1024];
        let mut offset = 0u64;
        loop {
            if cancel.is_cancelled() {
                return Err(FsError::Cancelled);
            }
            let read = reader.read_at(offset, &mut buffer)?;
            if read == 0 {
                break;
            }
            let read = read.min(buffer.len());
            let mut written = 0usize;
            while written < read {
                if cancel.is_cancelled() {
                    return Err(FsError::Cancelled);
                }
                let n = writer.write_at(offset + written as u64, &buffer[written..read])?;
                if n == 0 {
                    return Err(FsError::Other("write_at made no progress".into()));
                }
                written += n.min(read - written);
            }
            offset += read as u64;
        }
        writer.flush()?;
        writer.finish()?;
        Ok(offset)
    }
}
