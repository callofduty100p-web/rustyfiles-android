use std::ffi::OsString;
use std::time::Duration;

use rfa_api::{
    BackendId, CancelToken, FsBackend, FsError, Kind, ListingSink, Location, Meta, RawEntry,
    ReadAt, WriteAt,
};

use crate::synthetic::{emit_synthetic_entries, meta_from_name, pattern_for_name};

/// Reserved backend id for the mock backend (real routers assign their own ids).
pub const MOCK_BACKEND_ID: BackendId = BackendId(0xFFF0);

pub const FOLDER_1K: &str = "1k";
pub const FOLDER_10K: &str = "10k";
pub const FOLDER_100K: &str = "100k";
pub const FOLDER_1M: &str = "1m";

/// Standard mock folders and their entry counts.
pub const STANDARD_FOLDERS: [(&str, usize); 4] = [
    (FOLDER_1K, 1_000),
    (FOLDER_10K, 10_000),
    (FOLDER_100K, 100_000),
    (FOLDER_1M, 1_000_000),
];

pub const DEFAULT_BATCH_SIZE: usize = 512;

const ROOT_MS: i64 = 1_704_067_200_000;

enum Target<'a> {
    Root,
    Folder(usize),
    Entry(&'a str),
}

fn count_for_folder(name: &str) -> Option<usize> {
    STANDARD_FOLDERS
        .iter()
        .find(|(folder, _)| *folder == name)
        .map(|(_, count)| *count)
}

fn parse_path(path: &str) -> Option<Target<'_>> {
    if path.is_empty() || path == "/" {
        return Some(Target::Root);
    }
    let trimmed = path.trim_matches('/');
    if trimmed.is_empty() {
        return Some(Target::Root);
    }
    let mut parts = trimmed.split('/');
    let folder = parts.next()?;
    let count = count_for_folder(folder)?;
    match (parts.next(), parts.next()) {
        (None, None) => Some(Target::Folder(count)),
        (Some(name), None) if !name.is_empty() => Some(Target::Entry(name)),
        _ => None,
    }
}

fn dir_meta() -> Meta {
    Meta {
        kind: Kind::Dir,
        size: 0,
        modified_ms: ROOT_MS,
        created_ms: ROOT_MS,
        attributes: 0,
        mime: None,
    }
}

/// Read-only synthetic backend with standard folders of 1k, 10k, 100k and 1M
/// entries. Entries and bytes are generated on demand, so constructing the mock
/// is cheap and listing uses bounded scratch buffers instead of storing every
/// name.
///
/// Write operations (`create`, `rename`, `remove`) return [`FsError::Unsupported`];
/// use a real temporary directory or a dedicated fake when testing writes.
#[derive(Clone, Debug)]
pub struct MockFs {
    batch_size: usize,
    batch_delay: Duration,
}

impl Default for MockFs {
    fn default() -> Self {
        Self::new()
    }
}

impl MockFs {
    pub fn new() -> Self {
        Self {
            batch_size: DEFAULT_BATCH_SIZE,
            batch_delay: Duration::ZERO,
        }
    }

    pub fn with_batch_size(mut self, batch_size: usize) -> Self {
        self.batch_size = batch_size.max(1);
        self
    }

    /// Adds a fixed delay before every emitted batch (except the root listing) so
    /// cancellation tests can rely on predictable timing.
    pub fn with_batch_delay(mut self, delay: Duration) -> Self {
        self.batch_delay = delay;
        self
    }

    pub fn batch_size(&self) -> usize {
        self.batch_size
    }

    pub fn batch_delay(&self) -> Duration {
        self.batch_delay
    }

    pub fn root(&self) -> Location {
        Location::new(MOCK_BACKEND_ID, OsString::from("/"))
    }

    /// Location of a standard folder, e.g. `folder("100k")` -> `/100k`.
    pub fn folder(&self, name: &str) -> Location {
        Location::new(MOCK_BACKEND_ID, OsString::from(format!("/{name}")))
    }

    /// Location for a standard folder, or `None` for an unknown name.
    pub fn standard_folder_location(name: &str) -> Option<Location> {
        count_for_folder(name)
            .map(|_| Location::new(MOCK_BACKEND_ID, OsString::from(format!("/{name}"))))
    }
}

struct SyntheticReader {
    size: u64,
    pattern: [u8; 64],
}

impl ReadAt for SyntheticReader {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<usize, FsError> {
        if offset >= self.size || buf.is_empty() {
            return Ok(0);
        }
        let remaining = (self.size - offset).min(buf.len() as u64) as usize;
        let base = (offset % self.pattern.len() as u64) as usize;
        for (i, byte) in buf[..remaining].iter_mut().enumerate() {
            *byte = self.pattern[(base + i) % self.pattern.len()];
        }
        Ok(remaining)
    }
}

impl FsBackend for MockFs {
    fn list(
        &self,
        at: &Location,
        sink: &mut dyn ListingSink,
        cancel: &CancelToken,
    ) -> Result<(), FsError> {
        if at.backend != MOCK_BACKEND_ID {
            return Err(FsError::NotFound);
        }
        let path = at.path.to_str().ok_or(FsError::NotFound)?;
        match parse_path(path) {
            Some(Target::Root) => {
                if cancel.is_cancelled() {
                    return Err(FsError::Cancelled);
                }
                let entries: Vec<RawEntry<'_>> = STANDARD_FOLDERS
                    .iter()
                    .map(|(folder, _)| RawEntry::from_str(folder, Kind::Dir))
                    .collect();
                sink.batch(&entries);
                let meta = dir_meta();
                for index in 0..entries.len() {
                    sink.metadata(index as u32, &meta);
                }
                Ok(())
            }
            Some(Target::Folder(count)) => {
                emit_synthetic_entries(count, self.batch_size, self.batch_delay, sink, cancel)
            }
            Some(Target::Entry(_)) => Err(FsError::NotADirectory),
            None => Err(FsError::NotFound),
        }
    }

    fn stat(&self, at: &Location) -> Result<Meta, FsError> {
        if at.backend != MOCK_BACKEND_ID {
            return Err(FsError::NotFound);
        }
        let path = at.path.to_str().ok_or(FsError::NotFound)?;
        match parse_path(path) {
            Some(Target::Root) => Ok(dir_meta()),
            Some(Target::Folder(_)) => Ok(dir_meta()),
            Some(Target::Entry(name)) => Ok(meta_from_name(name)),
            None => Err(FsError::NotFound),
        }
    }

    fn open_read(&self, at: &Location) -> Result<Box<dyn ReadAt>, FsError> {
        if at.backend != MOCK_BACKEND_ID {
            return Err(FsError::NotFound);
        }
        let path = at.path.to_str().ok_or(FsError::NotFound)?;
        match parse_path(path) {
            Some(Target::Entry(name)) => {
                let meta = meta_from_name(name);
                match meta.kind {
                    Kind::File => Ok(Box::new(SyntheticReader {
                        size: meta.size,
                        pattern: pattern_for_name(name),
                    })),
                    Kind::Dir => Err(FsError::IsADirectory),
                    _ => Err(FsError::Unsupported),
                }
            }
            Some(Target::Root | Target::Folder(_)) => Err(FsError::IsADirectory),
            None => Err(FsError::NotFound),
        }
    }

    fn create(&self, _at: &Location, _kind: Kind) -> Result<Box<dyn WriteAt>, FsError> {
        Err(FsError::Unsupported)
    }

    fn rename(&self, _from: &Location, _to: &Location) -> Result<(), FsError> {
        Err(FsError::Unsupported)
    }

    fn remove(&self, _at: &Location) -> Result<(), FsError> {
        Err(FsError::Unsupported)
    }
}
