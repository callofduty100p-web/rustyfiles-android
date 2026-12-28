//! Direct filesystem backend over `std` (no per-entry stat in the directory read).
//!
//! `list` emits name + file type batches using `read_dir` (on Linux/Android the
//! type comes from `d_type`; `std` only falls back to `lstat` for `DT_UNKNOWN`).
//! Metadata is fetched lazily in a background thread *after* every name batch
//! has been delivered. `with_metadata(false)` skips the metadata pass for the
//! names-only benchmark and for callers that stat rows on demand.

use std::ffi::{OsStr, OsString};
use std::fs::{self, File, FileType};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{RecvTimeoutError, SyncSender, sync_channel};
use std::time::Duration;

use rfa_api::{
    BackendId, CancelToken, FsBackend, FsError, Kind, ListingSink, Location, Meta, RawEntry,
    ReadAt, WriteAt,
};

use crate::error::{invalid_name, map_io};
use crate::util::{
    child_location, direct_attributes, fallback_meta, guess_mime, join_path, system_time_ms,
    validate_name,
};

/// Backend id reserved for the direct backend when the caller does not assign one.
pub const DIRECT_BACKEND_ID: BackendId = BackendId(1);

const DEFAULT_BATCH_SIZE: usize = 512;
const METADATA_CHUNK: usize = 256;

/// Direct-path backend for Android shared storage and host filesystems.
#[derive(Clone, Debug)]
pub struct DirectFs {
    backend: BackendId,
    batch_size: usize,
    fetch_metadata: bool,
}

impl Default for DirectFs {
    fn default() -> Self {
        Self::new(DIRECT_BACKEND_ID)
    }
}

impl DirectFs {
    pub fn new(backend: BackendId) -> Self {
        Self {
            backend,
            batch_size: DEFAULT_BATCH_SIZE,
            fetch_metadata: true,
        }
    }

    pub fn backend_id(&self) -> BackendId {
        self.backend
    }

    /// Sets the number of entries emitted per `ListingSink::batch` call (clamped to >= 1).
    pub fn with_batch_size(mut self, batch_size: usize) -> Self {
        self.batch_size = batch_size.max(1);
        self
    }

    /// Enables or disables the lazy metadata pass after the name batches.
    pub fn with_metadata(mut self, fetch_metadata: bool) -> Self {
        self.fetch_metadata = fetch_metadata;
        self
    }

    /// Builds a validated child location under `parent`.
    pub fn child_location(&self, parent: &Location, name: &OsStr) -> Result<Location, FsError> {
        child_location(parent, name)
    }

    /// Reads metadata for one entry (lstat: symlinks are reported, not followed).
    pub fn stat_path(&self, path: &Path) -> Result<Meta, FsError> {
        let metadata = map_io(fs::symlink_metadata(path))?;
        let name = path.file_name().unwrap_or(path.as_os_str());
        Ok(metadata_from_std(name, &metadata))
    }
}

impl FsBackend for DirectFs {
    fn list(
        &self,
        at: &Location,
        sink: &mut dyn ListingSink,
        cancel: &CancelToken,
    ) -> Result<(), FsError> {
        if cancel.is_cancelled() {
            return Err(FsError::Cancelled);
        }
        let dir = PathBuf::from(&at.path);
        let reader = map_io(fs::read_dir(&dir))?;

        let mut names: Vec<OsString> = Vec::with_capacity(self.batch_size);
        let mut kinds: Vec<Kind> = Vec::with_capacity(self.batch_size);
        let mut collected: Vec<OsString> = Vec::new();
        let mut total: u64 = 0;

        for entry in reader {
            if cancel.is_cancelled() {
                return Err(FsError::Cancelled);
            }
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    let mapped = crate::error::map_io_error(&error);
                    if mapped == FsError::NotFound {
                        continue;
                    }
                    return Err(mapped);
                }
            };
            let name = entry.file_name();
            let kind = match entry.file_type() {
                Ok(file_type) => kind_from_file_type(file_type),
                Err(error) => {
                    let mapped = crate::error::map_io_error(&error);
                    if mapped == FsError::NotFound {
                        continue;
                    }
                    return Err(mapped);
                }
            };
            if total > u32::MAX as u64 {
                return Err(FsError::Other("too many entries".into()));
            }
            total += 1;
            if self.fetch_metadata {
                collected.push(name.clone());
            }
            names.push(name);
            kinds.push(kind);
            if names.len() >= self.batch_size {
                emit_batch(sink, &names, &kinds);
                names.clear();
                kinds.clear();
                if cancel.is_cancelled() {
                    return Err(FsError::Cancelled);
                }
            }
        }
        if !names.is_empty() {
            emit_batch(sink, &names, &kinds);
            names.clear();
            kinds.clear();
        }
        if cancel.is_cancelled() {
            return Err(FsError::Cancelled);
        }
        if self.fetch_metadata && !collected.is_empty() {
            fill_metadata(&dir, &collected, sink, cancel)?;
        }
        Ok(())
    }

    fn stat(&self, at: &Location) -> Result<Meta, FsError> {
        self.stat_path(Path::new(&at.path))
    }

    fn open_read(&self, at: &Location) -> Result<Box<dyn ReadAt>, FsError> {
        let path = PathBuf::from(&at.path);
        // On Unix `File::open` succeeds on a directory; detect it first and
        // also surface symlink loops as typed errors.
        let metadata = map_io(fs::metadata(&path))?;
        if metadata.is_dir() {
            return Err(FsError::IsADirectory);
        }
        let file = map_io(File::open(&path))?;
        Ok(Box::new(FileReader { file }))
    }

    fn create(&self, at: &Location, kind: Kind) -> Result<Box<dyn WriteAt>, FsError> {
        let path = PathBuf::from(&at.path);
        match kind {
            Kind::Dir => {
                validate_create_target(&path)?;
                map_io(fs::create_dir(&path))?;
                Ok(Box::new(DirWriteHandle))
            }
            Kind::File => {
                validate_create_target(&path)?;
                let file = map_io(File::create(&path))?;
                Ok(Box::new(FileWriter { file }))
            }
            Kind::Symlink | Kind::Other => Err(FsError::Unsupported),
        }
    }

    fn rename(&self, from: &Location, to: &Location) -> Result<(), FsError> {
        let from_path = PathBuf::from(&from.path);
        let to_path = PathBuf::from(&to.path);
        validate_create_target(&to_path)?;
        map_io(fs::rename(&from_path, &to_path))
    }

    fn remove(&self, at: &Location) -> Result<(), FsError> {
        let path = PathBuf::from(&at.path);
        let metadata = map_io(fs::symlink_metadata(&path))?;
        let kind = kind_from_file_type(metadata.file_type());
        if kind == Kind::Dir {
            map_io(fs::remove_dir(&path))
        } else {
            match fs::remove_file(&path) {
                Ok(()) => Ok(()),
                Err(_error) if cfg!(windows) && kind == Kind::Symlink => {
                    map_io(fs::remove_dir(&path))
                }
                Err(error) => Err(crate::error::map_io_error(&error)),
            }
        }
    }
}

fn validate_create_target(path: &Path) -> Result<(), FsError> {
    match path.file_name() {
        Some(name) => validate_name(name),
        None => Err(invalid_name()),
    }
}

fn emit_batch(sink: &mut dyn ListingSink, names: &[OsString], kinds: &[Kind]) {
    let raw: Vec<RawEntry<'_>> = names
        .iter()
        .zip(kinds.iter())
        .map(|(name, kind)| RawEntry::new(name.as_os_str(), *kind))
        .collect();
    sink.batch(&raw);
}

/// Fetches metadata on a scoped background thread and forwards chunks to the
/// listing sink on the calling (worker) thread. Cancellation stops both sides
/// promptly.
fn fill_metadata(
    dir: &Path,
    names: &[OsString],
    sink: &mut dyn ListingSink,
    cancel: &CancelToken,
) -> Result<(), FsError> {
    if cancel.is_cancelled() {
        return Err(FsError::Cancelled);
    }
    let (tx, rx) = sync_channel::<Vec<(u32, Meta)>>(4);
    let dir = dir.to_path_buf();
    let worker_cancel = cancel.clone();
    std::thread::scope(|scope| -> Result<(), FsError> {
        let worker = std::thread::Builder::new()
            .name("rfa-fs-meta".into())
            .spawn_scoped(scope, move || {
                let mut chunk: Vec<(u32, Meta)> = Vec::with_capacity(METADATA_CHUNK);
                for (index, name) in names.iter().enumerate() {
                    if worker_cancel.is_cancelled() {
                        return;
                    }
                    let path = join_path(&dir, name);
                    let meta = match fs::symlink_metadata(&path) {
                        Ok(metadata) => metadata_from_std(name, &metadata),
                        Err(error) => {
                            let mapped = crate::error::map_io_error(&error);
                            if mapped == FsError::NotFound {
                                continue;
                            }
                            fallback_meta(Kind::Other)
                        }
                    };
                    chunk.push((index as u32, meta));
                    if chunk.len() >= METADATA_CHUNK {
                        let batch =
                            std::mem::replace(&mut chunk, Vec::with_capacity(METADATA_CHUNK));
                        if worker_cancel.is_cancelled() {
                            return;
                        }
                        if send_metadata_chunk(&tx, batch, &worker_cancel).is_err() {
                            return;
                        }
                    }
                }
                if !chunk.is_empty() {
                    let _ = send_metadata_chunk(&tx, chunk, &worker_cancel);
                }
            })
            .map_err(|error| FsError::Other(format!("metadata worker: {error}").into()))?;

        loop {
            if cancel.is_cancelled() {
                return Err(FsError::Cancelled);
            }
            match rx.recv_timeout(Duration::from_millis(20)) {
                Ok(chunk) => {
                    for (index, meta) in chunk {
                        if cancel.is_cancelled() {
                            return Err(FsError::Cancelled);
                        }
                        sink.metadata(index, &meta);
                    }
                }
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        match worker.join() {
            Ok(()) => Ok(()),
            Err(_) => Err(FsError::Other("metadata worker failed".into())),
        }
    })
}

fn send_metadata_chunk(
    tx: &SyncSender<Vec<(u32, Meta)>>,
    mut chunk: Vec<(u32, Meta)>,
    cancel: &CancelToken,
) -> Result<(), ()> {
    loop {
        if cancel.is_cancelled() {
            return Err(());
        }
        match tx.try_send(chunk) {
            Ok(()) => return Ok(()),
            Err(std::sync::mpsc::TrySendError::Full(returned)) => {
                chunk = returned;
                std::thread::sleep(Duration::from_millis(1));
            }
            Err(std::sync::mpsc::TrySendError::Disconnected(_)) => return Err(()),
        }
    }
}

fn kind_from_file_type(file_type: FileType) -> Kind {
    if file_type.is_dir() {
        Kind::Dir
    } else if file_type.is_file() {
        Kind::File
    } else if file_type.is_symlink() {
        Kind::Symlink
    } else {
        Kind::Other
    }
}

fn metadata_from_std(name: &OsStr, metadata: &fs::Metadata) -> Meta {
    let kind = kind_from_file_type(metadata.file_type());
    let modified_ms = metadata.modified().map(system_time_ms).unwrap_or(0);
    let created_ms = metadata
        .created()
        .map(system_time_ms)
        .unwrap_or(modified_ms);
    let readonly = metadata.permissions().readonly();
    #[cfg(unix)]
    let executable = {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    };
    #[cfg(not(unix))]
    let executable = false;
    let mime = if kind == Kind::File {
        guess_mime(name)
    } else {
        None
    };
    Meta {
        kind,
        size: metadata.len(),
        modified_ms,
        created_ms,
        attributes: direct_attributes(name, kind, readonly, executable),
        mime,
    }
}

struct FileReader {
    file: File,
}

impl ReadAt for FileReader {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<usize, FsError> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::FileExt;
            map_io(self.file.read_at(buf, offset))
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::FileExt;
            map_io(self.file.seek_read(buf, offset))
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = (&self.file, offset, buf);
            Err(FsError::Unsupported)
        }
    }
}

struct FileWriter {
    file: File,
}

impl WriteAt for FileWriter {
    fn write_at(&mut self, offset: u64, buf: &[u8]) -> Result<usize, FsError> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::FileExt;
            map_io(self.file.write_at(buf, offset))
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::FileExt;
            map_io(self.file.seek_write(buf, offset))
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = (&self.file, offset, buf);
            Err(FsError::Unsupported)
        }
    }

    fn flush(&mut self) -> Result<(), FsError> {
        map_io(self.file.sync_data())
    }

    fn finish(self: Box<Self>) -> Result<(), FsError> {
        map_io(self.file.sync_all())
    }
}

/// No-op handle returned by `create(.., Kind::Dir)`.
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
