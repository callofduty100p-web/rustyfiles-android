// WP-5 additions: capped listing + streaming entry reads
use crate::{ArchiveEntry, ArchiveLimitError, ArchiveLimits, Options};
use anyhow::{Context, Result, bail};
use std::io::{Cursor, Read};
use std::path::Path;

pub(crate) fn list_limited(
    path: &Path,
    opts: &Options,
    limits: &ArchiveLimits,
) -> Result<Vec<ArchiveEntry>> {
    let e = crate::list_with(path, opts)?;
    if e.len() > limits.max_entries {
        return Err(ArchiveLimitError::Entries {
            limit: limits.max_entries,
        }
        .into());
    }
    Ok(e)
}

struct Collect {
    want: String,
    data: Vec<u8>,
    limit: u64,
    matched: bool,
}

impl rarchive::Sink for Collect {
    fn begin(&mut self, e: &rarchive::Entry) -> std::io::Result<bool> {
        let name = crate::own::display_name(e);
        if name == self.want {
            self.matched = true;
            return Ok(true);
        }
        Ok(false)
    }

    fn data(&mut self, b: &[u8]) -> std::io::Result<()> {
        if self.matched {
            if self.data.len() as u64 + b.len() as u64 > self.limit {
                return Err(std::io::Error::other(
                    ArchiveLimitError::WriteBytes { limit: self.limit }.to_string(),
                ));
            }
            self.data.extend_from_slice(b);
        }
        Ok(())
    }

    fn end(&mut self, _: &rarchive::Entry) -> std::io::Result<()> {
        Ok(())
    }
}

fn open_via_rarchive(
    path: &Path,
    want: &str,
    opts: &Options,
    limits: &ArchiveLimits,
) -> Result<Box<dyn Read + Send>> {
    let mut a =
        rarchive::Archive::open_with_password(path, opts.pw()).map_err(crate::own::map_err)?;
    a.set_memory_budget(limits.max_memory_bytes);
    let dict = a.entries().iter().map(|e| e.dict_size).max().unwrap_or(0);
    if dict > limits.max_dictionary_bytes {
        return Err(ArchiveLimitError::Dictionary {
            needed: dict,
            limit: limits.max_dictionary_bytes,
        }
        .into());
    }
    let mut sink = Collect {
        want: want.to_string(),
        data: Vec::new(),
        limit: limits.max_write_bytes,
        matched: false,
    };
    a.extract(&mut sink).map_err(crate::own::map_err)?;
    if !sink.matched {
        bail!("entry not found: {want}");
    }
    Ok(Box::new(Cursor::new(sink.data)))
}

pub(crate) fn open_entry_limited(
    path: &Path,
    name: &str,
    opts: &Options,
    limits: &ArchiveLimits,
) -> Result<Box<dyn Read + Send>> {
    let kind = crate::kind_of(path).context("unsupported archive type")?;
    let want = name.trim_start_matches("./").trim_matches('/');
    match kind {
        crate::Kind::Zip | crate::Kind::SevenZ | crate::Kind::Rar => {
            open_via_rarchive(path, want, opts, limits)
        }
        k if crate::is_tar(k) => open_from_tar(k, path, want, limits),
        _ => open_single(path, want, limits),
    }
}

fn open_from_tar(
    kind: crate::Kind,
    path: &Path,
    want: &str,
    limits: &ArchiveLimits,
) -> Result<Box<dyn Read + Send>> {
    let counter = std::rc::Rc::new(std::cell::Cell::new(0u64));
    let stream = crate::open_stream(kind, path, counter)?;
    let mut ar = tar::Archive::new(stream);
    for e in ar.entries().context("tar read failed")? {
        let mut e = e.context("tar entry failed")?;
        let n = String::from_utf8_lossy(&e.path_bytes()).into_owned();
        let n_clean = n
            .trim_start_matches("./")
            .trim_end_matches('/')
            .trim_start_matches("./");
        if n_clean == want {
            let mut data = Vec::new();
            let mut limited = (&mut e).take(limits.max_write_bytes.saturating_add(1));
            limited.read_to_end(&mut data)?;
            if data.len() as u64 > limits.max_write_bytes {
                return Err(ArchiveLimitError::WriteBytes {
                    limit: limits.max_write_bytes,
                }
                .into());
            }
            return Ok(Box::new(Cursor::new(data)));
        }
    }
    bail!("entry not found: {want}")
}

fn open_single(path: &Path, want: &str, limits: &ArchiveLimits) -> Result<Box<dyn Read + Send>> {
    if crate::single_name(path) != want {
        bail!("entry not found: {want}");
    }
    let kind = crate::kind_of(path).context("unsupported archive type")?;
    let counter = std::rc::Rc::new(std::cell::Cell::new(0u64));
    let mut s = crate::open_stream(kind, path, counter)?;
    let mut data = Vec::new();
    s.by_ref()
        .take(limits.max_write_bytes.saturating_add(1))
        .read_to_end(&mut data)?;
    if data.len() as u64 > limits.max_write_bytes {
        return Err(ArchiveLimitError::WriteBytes {
            limit: limits.max_write_bytes,
        }
        .into());
    }
    Ok(Box::new(Cursor::new(data)))
}
