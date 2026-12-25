// Thin `rfa-api` adapter exposing an archive as a read-only folder tree.
// Location.path syntax: `<archive_path>!<inner/path>`; `!` alone after the archive is the root.
use std::io::Read;
use std::path::PathBuf;

use rfa_api::{
    BackendId, CancelToken, FsBackend, Kind, ListingSink, Location, Meta, RawEntry, ReadAt, WriteAt,
};

use crate::{ArchiveEntry, ArchiveLimits, Options};

/// Read-only `FsBackend` over archives. Stateless: each call opens the archive by its path.
#[derive(Clone, Debug)]
pub struct ArchiveFs {
    pub backend: BackendId,
    pub limits: ArchiveLimits,
}

impl Default for ArchiveFs {
    fn default() -> Self {
        Self {
            backend: BackendId(0),
            limits: ArchiveLimits::default(),
        }
    }
}

impl ArchiveFs {
    pub fn new(backend: BackendId) -> Self {
        Self {
            backend,
            limits: ArchiveLimits::default(),
        }
    }
    pub fn with_limits(mut self, limits: ArchiveLimits) -> Self {
        self.limits = limits;
        self
    }
    fn split(&self, at: &Location) -> Result<(PathBuf, String), rfa_api::FsError> {
        if at.backend != self.backend {
            return Err(rfa_api::FsError::NotFound);
        }
        let text = at.path.to_str().ok_or(rfa_api::FsError::Unsupported)?;
        // Split at the last `!` so archive paths containing `!` still work in practice.
        let (archive, inner) = text.rsplit_once('!').ok_or(rfa_api::FsError::NotFound)?;
        Ok((PathBuf::from(archive), inner.trim_matches('/').to_string()))
    }
}

impl ArchiveFs {
    fn entries(&self, archive: &PathBuf) -> Result<Vec<ArchiveEntry>, rfa_api::FsError> {
        crate::list_with_limits(archive, &Options::default(), &self.limits)
            .map_err(|e| rfa_api::FsError::Other(e.to_string().into()))
    }
    fn meta_of(e: &ArchiveEntry) -> Meta {
        Meta {
            kind: if e.is_dir { Kind::Dir } else { Kind::File },
            size: e.size,
            modified_ms: e.modified_ms,
            created_ms: 0,
            attributes: 0,
            mime: None,
        }
    }
}

struct MemReadAt {
    data: Vec<u8>,
}
impl ReadAt for MemReadAt {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<usize, rfa_api::FsError> {
        let start = usize::try_from(offset).map_err(|_| rfa_api::FsError::Unsupported)?;
        if start >= self.data.len() {
            return Ok(0);
        }
        let n = buf.len().min(self.data.len() - start);
        buf[..n].copy_from_slice(&self.data[start..start + n]);
        Ok(n)
    }
}
struct NoWrite;
impl WriteAt for NoWrite {
    fn write_at(&mut self, _: u64, _: &[u8]) -> Result<usize, rfa_api::FsError> {
        Err(rfa_api::FsError::ReadOnly)
    }
    fn flush(&mut self) -> Result<(), rfa_api::FsError> {
        Err(rfa_api::FsError::ReadOnly)
    }
    fn finish(self: Box<Self>) -> Result<(), rfa_api::FsError> {
        Err(rfa_api::FsError::ReadOnly)
    }
}

impl FsBackend for ArchiveFs {
    fn list(
        &self,
        at: &Location,
        sink: &mut dyn ListingSink,
        cancel: &CancelToken,
    ) -> Result<(), rfa_api::FsError> {
        let (archive, inner) = self.split(at)?;
        let entries = self.entries(&archive)?;
        let mut kids: Vec<(String, bool, Meta)> = Vec::new();
        for e in &entries {
            if cancel.is_cancelled() {
                return Err(rfa_api::FsError::Cancelled);
            }
            let p = e.path.trim_matches('/');
            let rest = if inner.is_empty() {
                Some(p)
            } else {
                p.strip_prefix(&format!("{inner}/"))
            };
            let Some(rest) = rest else { continue };
            let (name, deeper) = match rest.split_once('/') {
                Some((a, b)) => (a, !b.is_empty()),
                None => (rest, false),
            };
            if name.is_empty() {
                continue;
            }
            let dir = deeper || e.is_dir;
            if let Some(k) = kids.iter_mut().find(|k| k.0 == name) {
                k.1 |= dir;
            } else {
                kids.push((name.to_string(), dir, Self::meta_of(e)));
            }
        }
        let raw: Vec<RawEntry> = kids
            .iter()
            .map(|(n, d, _)| RawEntry::from_str(n, if *d { Kind::Dir } else { Kind::File }))
            .collect();
        sink.batch(&raw);
        for (i, (_, d, m)) in kids.iter().enumerate() {
            let mut m = *m;
            if *d {
                m.kind = Kind::Dir;
            }
            sink.metadata(i as u32, &m);
        }
        Ok(())
    }
    fn stat(&self, at: &Location) -> Result<Meta, rfa_api::FsError> {
        let (archive, inner) = self.split(at)?;
        if inner.is_empty() {
            return Ok(Meta {
                kind: Kind::Dir,
                size: 0,
                modified_ms: 0,
                created_ms: 0,
                attributes: 0,
                mime: None,
            });
        }
        let entries = self.entries(&archive)?;
        let p = entries.iter().find(|e| e.path.trim_matches('/') == inner);
        p.map(Self::meta_of).ok_or(rfa_api::FsError::NotFound)
    }
    fn open_read(&self, at: &Location) -> Result<Box<dyn ReadAt>, rfa_api::FsError> {
        let (archive, inner) = self.split(at)?;
        let mut data = Vec::new();
        crate::open_entry_with_limits(&archive, &inner, &Options::default(), &self.limits)
            .and_then(|mut r| r.read_to_end(&mut data).map(|_| ()).map_err(Into::into))
            .map_err(|e: anyhow::Error| rfa_api::FsError::Other(e.to_string().into()))?;
        Ok(Box::new(MemReadAt { data }))
    }
    fn create(&self, _: &Location, _: Kind) -> Result<Box<dyn WriteAt>, rfa_api::FsError> {
        Ok(Box::new(NoWrite))
    }
    fn rename(&self, _: &Location, _: &Location) -> Result<(), rfa_api::FsError> {
        Err(rfa_api::FsError::Unsupported)
    }
    fn remove(&self, _: &Location) -> Result<(), rfa_api::FsError> {
        Err(rfa_api::FsError::Unsupported)
    }
}
