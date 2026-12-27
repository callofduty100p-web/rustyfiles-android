// WP-5: capped listing + streaming entry reads
use crate::{
    ArchiveEntry, ArchiveLimitError, ArchiveLimits, Cancelled, Options, Progress, is_tar, kind_of,
};
use anyhow::{Context, Result, bail};
use std::io::{Cursor, Read, Write};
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

/// Collects a single entry from `rarchive` (used by the legacy
/// `open_entry_limited` API, which must return an owned `Read`).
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
    let mut a = rarchive::Archive::open_with_password(path, opts.pw()).map_err(crate::own::map_err)?;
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
    let kind = kind_of(path).context("unsupported archive type")?;
    let want = name.trim_start_matches("./").trim_matches('/');
    match kind {
        crate::Kind::Zip | crate::Kind::SevenZ | crate::Kind::Rar => {
            open_via_rarchive(path, want, opts, limits)
        }
        k if is_tar(k) => open_from_tar(k, path, want, limits),
        crate::Kind::Gz | crate::Kind::Xz | crate::Kind::Zst | crate::Kind::Bz2 => {
            open_single(path, want, limits)
        }
        _ => bail!("unsupported archive type"),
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
    let kind = kind_of(path).context("unsupported archive type")?;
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

// ---------------------------------------------------------------------
// Genuine streaming extraction (no whole-entry Vec buffering).
// ---------------------------------------------------------------------

/// Stream one tar entry in 64 KiB chunks to `writer`.
fn stream_tar_entry<R: Read, W: Write>(
    ar: &mut tar::Archive<R>,
    want: &str,
    writer: &mut W,
    limits: &ArchiveLimits,
    progress: &mut dyn FnMut(Progress),
    cancelled: &dyn Fn() -> bool,
) -> Result<u64> {
    let mut buf = [0u8; 64 * 1024];
    let mut found = false;

    for entry_result in ar.entries().context("tar read failed")? {
        if cancelled() {
            return Err(Cancelled.into());
        }
        let mut entry = entry_result.context("tar entry failed")?;
        let name = String::from_utf8_lossy(&entry.path_bytes()).into_owned();
        let name_clean = name
            .trim_start_matches("./")
            .trim_end_matches('/')
            .trim_start_matches("./");
        if name_clean != want {
            continue;
        }
        found = true;
        let total = entry.size();
        let mut done = 0u64;
        loop {
            if cancelled() {
                return Err(Cancelled.into());
            }
            let n = entry.read(&mut buf).context("tar entry read failed")?;
            if n == 0 {
                break;
            }
            done = done.saturating_add(n as u64);
            if done > limits.max_write_bytes {
                return Err(ArchiveLimitError::WriteBytes {
                    limit: limits.max_write_bytes,
                }
                .into());
            }
            writer.write_all(&buf[..n]).context("writer failed")?;
            progress(Progress {
                done_bytes: done,
                total_bytes: total.max(done),
                current: want.to_string(),
            });
        }
        writer.flush().context("writer flush failed")?;
        return Ok(done);
    }

    if !found {
        bail!("entry not found: {want}");
    }
    unreachable!()
}

/// Stream one single-file compressed archive (gz/xz/zst/bz2) in 64 KiB
/// chunks to `writer`.
fn stream_single_entry<W: Write>(
    kind: crate::Kind,
    path: &Path,
    want: &str,
    writer: &mut W,
    limits: &ArchiveLimits,
    progress: &mut dyn FnMut(Progress),
    cancelled: &dyn Fn() -> bool,
) -> Result<u64> {
    if crate::single_name(path) != want {
        bail!("entry not found: {want}");
    }
    let counter = std::rc::Rc::new(std::cell::Cell::new(0u64));
    let mut reader = crate::open_stream(kind, path, counter)?;
    let mut buf = [0u8; 64 * 1024];
    let mut done = 0u64;

    loop {
        if cancelled() {
            return Err(Cancelled.into());
        }
        let n = reader.read(&mut buf).context("single entry read failed")?;
        if n == 0 {
            break;
        }
        done = done.saturating_add(n as u64);
        if done > limits.max_write_bytes {
            return Err(ArchiveLimitError::WriteBytes {
                limit: limits.max_write_bytes,
            }
            .into());
        }
        writer.write_all(&buf[..n]).context("writer failed")?;
        progress(Progress {
            done_bytes: done,
            total_bytes: done,
            current: want.to_string(),
        });
    }
    writer.flush().context("writer flush failed")?;
    Ok(done)
}

/// Push-based `rarchive::Sink` that forwards decompressed chunks straight to
/// the caller's writer with cancellation, write-limit and progress tracking.
struct WriterSink<'a, W: Write> {
    want: &'a str,
    writer: &'a mut W,
    progress: &'a mut dyn FnMut(Progress),
    cancelled: &'a dyn Fn() -> bool,
    limits: &'a ArchiveLimits,
    done: u64,
    total: u64,
    matched: bool,
}

impl<W: Write> rarchive::Sink for WriterSink<'_, W> {
    fn begin(&mut self, e: &rarchive::Entry) -> std::io::Result<bool> {
        if crate::own::display_name(e) == self.want {
            self.matched = true;
            self.total = e.size;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    fn data(&mut self, b: &[u8]) -> std::io::Result<()> {
        if (self.cancelled)() {
            return Err(std::io::Error::other(Cancelled.to_string()));
        }
        if b.is_empty() {
            return Ok(());
        }
        self.done = self.done.saturating_add(b.len() as u64);
        if self.done > self.limits.max_write_bytes {
            return Err(std::io::Error::other(
                ArchiveLimitError::WriteBytes {
                    limit: self.limits.max_write_bytes,
                }
                .to_string(),
            ));
        }
        self.writer.write_all(b).map_err(std::io::Error::other)?;
        (self.progress)(Progress {
            done_bytes: self.done,
            total_bytes: self.total.max(self.done),
            current: self.want.to_string(),
        });
        Ok(())
    }

    fn end(&mut self, _: &rarchive::Entry) -> std::io::Result<()> {
        Ok(())
    }
}

/// Stream one ZIP/7z/RAR entry via `rarchive` without buffering the whole
/// entry in memory.
fn stream_rarchive_entry<W: Write>(
    path: &Path,
    want: &str,
    opts: &Options,
    limits: &ArchiveLimits,
    writer: &mut W,
    progress: &mut dyn FnMut(Progress),
    cancelled: &dyn Fn() -> bool,
) -> Result<u64> {
    let mut a = rarchive::Archive::open_with_password(path, opts.pw()).map_err(crate::own::map_err)?;
    a.set_memory_budget(limits.max_memory_bytes);
    let dict = a.entries().iter().map(|e| e.dict_size).max().unwrap_or(0);
    if dict > limits.max_dictionary_bytes {
        return Err(ArchiveLimitError::Dictionary {
            needed: dict,
            limit: limits.max_dictionary_bytes,
        }
        .into());
    }
    let mut sink = WriterSink {
        want,
        writer,
        progress,
        cancelled,
        limits,
        done: 0,
        total: 0,
        matched: false,
    };
    a.extract(&mut sink).map_err(|e| {
        // Preserve cancellation/limit errors raised inside the sink; rarchive
        // wraps sink I/O errors, so surface our typed errors when present.
        let text = e.to_string();
        if text.contains("cancelled") {
            Cancelled.into()
        } else if text.contains("write limit") {
            ArchiveLimitError::WriteBytes {
                limit: limits.max_write_bytes,
            }
            .into()
        } else {
            crate::own::map_err(e)
        }
    })?;
    if !sink.matched {
        bail!("entry not found: {want}");
    }
    writer.flush().context("writer flush failed")?;
    Ok(sink.done)
}

/// Extract one entry directly to `writer` in 64 KiB chunks, polling
/// cancellation, reporting progress, and enforcing `limits.max_write_bytes`.
///
/// True streaming is used for tar, single-file compressed archives and
/// ZIP/7z/RAR (via a push-based `rarchive::Sink`); no whole-entry buffer is
/// materialised on these paths.
pub fn extract_entry_to_writer_stream(
    path: &Path,
    name: &str,
    opts: &Options,
    limits: &ArchiveLimits,
    writer: &mut dyn Write,
    progress: &mut dyn FnMut(Progress),
    cancelled: &dyn Fn() -> bool,
) -> Result<u64> {
    let kind = kind_of(path).context("unsupported archive type")?;
    let want = name.trim_start_matches("./").trim_matches('/');

    match kind {
        crate::Kind::Zip | crate::Kind::SevenZ | crate::Kind::Rar => {
            stream_rarchive_entry(path, want, opts, limits, writer, progress, cancelled)
        }
        k if is_tar(k) => {
            let counter = std::rc::Rc::new(std::cell::Cell::new(0u64));
            let stream = crate::open_stream(k, path, counter)?;
            let mut ar = tar::Archive::new(stream);
            stream_tar_entry(&mut ar, want, writer, limits, progress, cancelled)
        }
        crate::Kind::Gz | crate::Kind::Xz | crate::Kind::Zst | crate::Kind::Bz2 => {
            stream_single_entry(kind, path, want, writer, limits, progress, cancelled)
        }
        _ => bail!("unsupported archive type for streaming extraction"),
    }
}
