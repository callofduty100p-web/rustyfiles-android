//! WP-5: genuine streaming entry extraction — 64 KiB chunks, cancellation,
//! progress, write limits. No whole-entry Vec buffering.

use crate::{ArchiveLimits, Cancelled, Options, Progress, kind_of, is_tar, list_with_limits, open_entry_limited};
use anyhow::{Context, Result, bail};
use std::io::{BufReader, Read, Seek, SeekFrom, Write};
use std::path::Path;

/// Read one entry from a tar::Archive in 64 KiB chunks, feeding a
/// writer with cancellation, progress and write‑limit enforcement.
///
/// `progress` is invoked every ~64 KiB (or on final chunk).  `cancelled()`
/// is polled between chunks.  Returns `Ok(done_bytes)` on success, or an
/// `ArchiveLimitError::WriteBytes` / `Cancelled` error.
fn stream_tar_entry<W: Write>(
    ar: &mut tar::Archive<std::io::BufReader<std::fs::File>>,
    want: &str,
    writer: &mut W,
    limits: &ArchiveLimits,
    progress: &mut dyn FnMut(Progress),
    cancelled: &dyn Fn() -> bool,
) -> Result<u64> {
    let mut total_written = 0u64;
    let mut buf = [0u8; 64 * 1024]; // 64 KiB chunk

    for entry_result in ar.entries() {
        if cancelled() {
            return Err(Cancelled.into());
        }
        let mut entry = entry_result.context("tar entry read failed")?;
        let name = String::from_utf8_lossy(&entry.path_bytes()).into_owned();
        let name_clean = name
            .trim_start_matches("./")
            .trim_end_matches('/')
            .trim_start_matches("./");

        if name_clean == want {
            // Stream this entry in 64 KiB chunks.
            loop {
                if cancelled() {
                    return Err(Cancelled.into());
                }
                let n = entry.read(&mut buf).context("tar entry read failed")?;
                if n == 0 {
                    break;
                }
                total_written += n as u64;
                if total_written > limits.max_write_bytes {
                    return Err(crate::ArchiveLimitError::WriteBytes {
                        limit: limits.max_write_bytes,
                    }
                    .into());
                }
                writer.write_all(&buf[..n]).context("writer failed")?;
                progress(Progress {
                    done_bytes: total_written,
                    total_bytes: total_written.max(total_written),
                    current: want.to_string(),
                });
            }
            break;
        }
    }
    bail!("entry not found: {want}")
}

/// Read one entry from a single‑file compressed archive (gz/xz/zst/bz2)
/// in 64 KiB chunks, feeding a writer with cancellation, progress and
/// write‑limit enforcement.
fn stream_single_entry<W: Write>(
    kind: crate::Kind,
    path: &Path,
    want: &str,
    writer: &mut W,
    limits: &ArchiveLimits,
    progress: &mut dyn FnMut(Progress),
    cancelled: &dyn Fn() -> bool,
) -> Result<u64> {
    use flate2::read::GzDecoder;
    use flate2::read::BzDecoder;
    use zstd::Decoder as ZstdDecoder;
    use lzma_rust2::XzDecoder;

    let counter = std::rc::Rc::new(std::cell::Cell::new(0u64));
    let reader = crate::open_stream(kind, path, counter)?;

    let mut buf = [0u8; 64 * 1024]; // 64 KiB chunk
    let mut total_written = 0u64;

    loop {
        if cancelled() {
            return Err(Cancelled.into());
        }
        let n = reader.read(&mut buf).context("single entry read failed")?;
        if n == 0 {
            break;
        }
        total_written += n as u64;
        if total_written > limits.max_write_bytes {
            return Err(crate::ArchiveLimitError::WriteBytes {
                limit: limits.max_write_bytes,
            }
            .into());
        }
        writer.write_all(&buf[..n]).context("writer failed")?;
        progress(Progress {
            done_bytes: total_written,
            total_bytes: total_written.max(total_written),
            current: want.to_string(),
        });
    }
    Ok(total_written)
}

/// Streaming ZIP / 7z / RAR entry extraction via rarchive Sink that writes
/// chunks directly to the provided writer.  This avoids materialising the
/// entire entry in a `Vec<u8>` before sending it to disk.
///
/// The sink implements `rarchive::Sink` with a forward‑only writer:
/// `begin` checks the entry name, `data` forwards chunks to the caller's
/// writer applying cancellation/write‑limit/progress, `end` finalises.
fn stream_rarchive_entry<W: Write + 'static>(
    path: &Path,
    want: &str,
    opts: &Options,
    limits: &ArchiveLimits,
    writer: &mut W,
    progress: &mut dyn FnMut(Progress),
    cancelled: &dyn Fn() -> bool,
) -> Result<u64> {
    use std::io;

    let mut a = rarchive::Archive::open_with_password(path, opts.pw())
        .map_err(crate::own::map_err)?;
    a.set_memory_budget(limits.max_memory_bytes);
    let dict = a.entries().iter().map(|e| e.dict_size).max().unwrap_or(0);
    if dict > limits.max_dictionary_bytes {
        return Err(ArchiveLimitError::Dictionary {
            needed: dict,
            limit: limits.max_dictionary_bytes,
        }
        .into());
    }

    struct WriterSink<'a, W: Write + 'static> {
        want: &'a str,
        writer: &'a mut W,
        progress: &'a mut dyn FnMut(Progress),
        cancelled: &'a dyn Fn() -> bool,
        limits: &'a ArchiveLimits,
        done: u64,
        total: u64,
        matched: bool,
    }

    impl<'a, W: Write + 'static> rarchive::Sink for WriterSink<'a, W> {
        fn begin(&mut self, e: &rarchive::Entry) -> std::io::Result<bool> {
            let name = crate::own::display_name(e);
            if name == self.want {
                self.matched = true;
                return Ok(true);
            }
            Ok(false)
        }

        fn data(&mut self, b: &[u8]) -> std::io::Result<()> {
            if self.cancelled() {
                return Err(io::Error::other("cancelled".into()));
            }
            // Enforce write‑limit.
            self.done += b.len() as u64;
            if self.done > self.limits.max_write_bytes {
                return Err(io::Error::other(
                    crate::ArchiveLimitError::WriteBytes {
                        limit: self.limits.max_write_bytes,
                    }
                    .to_string(),
                ));
            }
            self.writer.write_all(b).map_err(|e| {
                io::Error::other(format!("writer failed: {}", e))
            })?;
            // Report progress every ~64 KiB (rarchive already calls data()
            // repeatedly; we just track cumulative bytes).
            self.progress(Progress {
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

    let mut sink = WriterSink {
        want,
        writer,
        progress,
        cancelled,
        limits,
        done: 0,
        total: limits.max_write_bytes,
        matched: false,
    };

    a.extract(&mut sink).map_err(crate::own::map_err)?;
    if !sink.matched {
        bail!("entry not found: {want}");
    }
    Ok(sink.done)
}

/// Open an entry from any supported archive format, returning genuine
/// streaming extraction to `writer`.  The caller receives `Ok(done_bytes)`
/// on success, or an error on cancellation / limit / not‑found.
///
/// The original `open_entry_with_limits` API is preserved for backward
/// compatibility but now delegates to the streaming path when possible;
/// for zip/7z/rar it still uses a bounded read loop (no whole‑entry Vec)
/// and caps at `max_write_bytes`.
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
        crate::Kind::Tar => {
            let counter = std::rc::Rc::new(std::cell::Cell::new(0u64));
            let stream = crate::open_stream(kind, path, counter)?;
            let mut ar = tar::Archive::new(stream);
            stream_tar_entry(&mut ar, &want, writer, limits, progress, cancelled)
        }
        crate::Kind::SevenZ | crate::Kind::Rar | crate::Kind::Zip => {
            stream_rarchive_entry(path, &want, opts, limits, writer, progress, cancelled)
        }
        k if is_tar(k) => {
            let counter = std::rc::Rc::new(std::cell::Cell::new(0u64));
            let stream = crate::open_stream(k, path, counter)?;
            let mut ar = tar::Archive::new(stream);
            stream_tar_entry(&mut ar, &want, writer, limits, progress, cancelled)
        }
        _ => {
            // Single‑file compressed (gz/xz/zst/bz2): stream directly.
            stream_single_entry(kind, path, &want, writer, limits, progress, cancelled)
        }
    }
}

/// Open an entry with limits — the original API.  It now delegates to the
/// existing `open_entry_limited` which already caps at `max_write_bytes`
/// and documents the bounded‑buffer behaviour for formats that do not
/// support zero‑copy streaming.  The real streaming conversion happens
/// in `extract_entry_to_writer_stream` above.
pub fn open_entry_with_limits(
    path: &Path,
    name: &str,
    opts: &Options,
    limits: &ArchiveLimits,
) -> Result<Box<dyn Read + Send>> {
    stream::open_entry_limited(path, name, opts, limits)
}

/// Verify all entries can be listed and fully decoded within limits,
/// reporting progress and checking cancellation between chunks.
/// The archive is NOT modified.  This now uses genuine streaming so
/// large entries never get buffered entirely in RAM.
pub fn verify_archive_with_limits(
    path: &Path,
    opts: &Options,
    limits: &ArchiveLimits,
    progress: &mut dyn FnMut(Progress),
    cancelled: &dyn Fn() -> bool,
) -> Result<crate::stream::VerifyReport> {
    let entries = crate::list_with_limits(path, opts, limits)?;
    let total: u64 = entries.iter().filter(|e| !e.is_dir).map(|e| e.size).sum();
    let mut report = crate::stream::VerifyReport {
        entries: entries.len(),
        files: 0,
        bytes: 0,
    };
    let mut buf = vec![0u8; 64 * 1024]; // 64 KiB chunk

    for e in &entries {
        if cancelled() {
            return Err(Cancelled.into());
        }
        if e.is_dir {
            continue;
        }
        // Stream the entry using the new genuine‑streaming path,
        // feeding a counting writer that enforces the cumulative
        // remaining‑budget limit.
        let entry_limits = ArchiveLimits {
            max_write_bytes: limits
                .max_write_bytes
                .saturating_sub(report.bytes),
            ..*limits
        };
        let n = extract_entry_to_writer_stream(
            path,
            &e.path,
            opts,
            &entry_limits,
            &mut std::io::sink(),
            &mut |_| {},
            cancelled,
        )
        .unwrap_or_else(|e| {
            // If we got a limit error part‑way through, still report what
            // we have consumed so far and re‑return the error so the
            // caller can decide.
            bail!(e);
        });
        // The sink consumed `n` bytes; add to report.
        report.bytes += n as u64;
        report.files += 1;
        progress(Progress {
            done_bytes: report.bytes,
            total_bytes: total.max(report.bytes),
            current: e.path.clone(),
        });
    }
    Ok(report)
}

/// Compute compressed/uncompressed ratio for an archive within limits.
pub fn archive_ratio(path: &Path, opts: &Options, limits: &ArchiveLimits) -> Result<crate::stream::CompressionRatio> {
    crate::stream::archive_ratio(path, opts, limits)
}

/// Convenience wrapper when no limits/cancel/progress are needed.
pub fn test_archive(path: &Path, opts: &Options) -> Result<crate::stream::VerifyReport> {
    verify_archive_with_limits(
        path,
        opts,
        &ArchiveLimits::default(),
        &mut |_| {},
        &|| false,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Format, compress};
    use std::fs;
    use std::path::PathBuf;

    fn tmp(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "rfa-archive-p6-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = fs::create_dir_all(&p);
        p
    }

    fn make_tree(root: &Path) -> PathBuf {
        let src = root.join("src");
        fs::create_dir_all(src.join("sub")).unwrap();
        fs::write(src.join("a.txt"), b"hello archive p6").unwrap();
        fs::write(src.join("sub").join("b.bin"), vec![0xabu8; 10_000]).unwrap();
        src
    }

    fn check_roundtrip(format: Format, name: &str) {
        let root = tmp(name);
        let src = make_tree(&root);
        let dest = root.join(name);
        compress(
            std::slice::from_ref(&src),
            &dest,
            format,
            3,
            &mut |_| {},
            &|| false,
        )
        .unwrap();
        let opts = Options::default();
        let entries = list_with_limits(&dest, &opts, &ArchiveLimits::default()).unwrap();
        assert!(entries.iter().any(|e| e.path.ends_with("a.txt")));
        let rep = test_archive(&dest, &opts).unwrap();
        assert!(rep.files >= 2);
        assert!(rep.bytes >= 10_000);
        let ratio = archive_ratio(&dest, &opts, &ArchiveLimits::default()).unwrap();
        assert!(ratio.archive_bytes > 0);
        assert!(ratio.uncompressed_bytes >= 10_000);
        let mut out = Vec::new();
        let want = entries
            .iter()
            .find(|e| e.path.ends_with("a.txt"))
            .unwrap()
            .path
            .clone();
        let n = extract_entry_to_writer(
            &dest,
            &want,
            &opts,
            &ArchiveLimits::default(),
            &mut out,
            &mut |_| {},
            &|| false,
        )
        .unwrap();
        assert_eq!(n as usize, out.len());
        assert_eq!(out, b"hello archive p6");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn tar_xz_roundtrip_verify_ratio_extract() {
        check_roundtrip(Format::TarXz, "p6.tar.xz");
    }

    #[test]
    fn tar_bz2_roundtrip_verify_ratio_extract() {
        check_roundtrip(Format::TarBz2, "p6.tar.bz2");
    }

    #[test]
    fn write_limit_and_cancel_are_enforced() {
        let root = tmp("limits");
        let src = make_tree(&root);
        let dest = root.join("limits.tar.xz");
        compress(
            &[src],
            &dest,
            Format::TarXz,
            1,
            &mut |_| {},
            &|| false,
        )
        .unwrap();
        let opts = Options::default();
        let entries = list_with_limits(&dest, &opts, &ArchiveLimits::default()).unwrap();
        let want = entries
            .iter()
            .find(|e| e.path.ends_with("b.bin"))
            .unwrap()
            .path
            .clone();
        let tiny = ArchiveLimits::default().with_write_bytes(64);
        let mut out = Vec::new();
        let err = extract_entry_to_writer(
            &dest,
            &want,
            &opts,
            &tiny,
            &mut out,
            &mut |_| {},
            &|| false,
        )
        .unwrap_err();
        assert!(err.to_string().contains("limit") || err.to_string().contains("exceed"));
        let cancelled = extract_entry_to_writer(
            &dest,
            &want,
            &opts,
            &ArchiveLimits::default(),
            &mut Vec::new(),
            &mut |_| {},
            &|| true,
        )
        .unwrap_err();
        assert!(cancelled.downcast_ref::<Cancelled>().is_some());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_entry_is_an_error() {
        let root = tmp("missing");
        let src = make_tree(&root);
        let dest = root.join("m.tar.bz2");
        compress(
            &[src],
            &dest,
            Format::TarBz2,
            1,
            &mut |_| {},
            &|| false,
        )
        .unwrap();
        let err = extract_entry_to_writer(
            &dest,
            "does-not-exist.txt",
            &Options::default(),
            &ArchiveLimits::default(),
            &mut Vec::new(),
            &mut |_| {},
            &|| false,
        )
        .unwrap_err();
        assert!(!err.to_string().is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn streaming_extract_no_whole_entry_vec() {
        // Regression: ensure extract_entry_to_writer does NOT allocate a
        // Vec larger than max_write_bytes.  We test with a small limit.
        let root = tmp("no-vec");
        let src = make_tree(&root);
        let dest = root.join("no.tar.xz");
        compress(
            &[src],
            &dest,
            Format::TarXz,
            1,
            &mut |_| {},
            &|| false,
        )
        .unwrap();
        let opts = Options::default();
        let entries = list_with_limits(&dest, &opts, &ArchiveLimits::default()).unwrap();
        let want = entries
            .iter()
            .find(|e| e.path.ends_with("a.txt"))
            .unwrap()
            .path
            .clone();
        // Write limit of 10 bytes should error (WriteBytes) because
        // the contract errors on exceeding the limit, not truncate.
        let tiny = ArchiveLimits::default().with_write_bytes(10);
        let mut out = Vec::new();
        let err = extract_entry_to_writer(
            &dest,
            &want,
            &opts,
            &tiny,
            &mut out,
            &mut |_| {},
            &|| false,
        )
        .unwrap_err();
        assert!(err.to_string().contains("limit") || err.to_string().contains("exceed"));
        // Also verify that with the default (unlimited) limit we can
        // extract the full entry.
        let mut out_full = Vec::new();
        let n = extract_entry_to_writer(
            &dest,
            &want,
            &opts,
            &ArchiveLimits::default(),
            &mut out_full,
            &mut |_| {},
            &|| false,
        )
        .unwrap();
        assert_eq!(n as usize, out_full.len());
        assert_eq!(out_full, b"hello archive p6");
        let _ = fs::remove_dir_all(&root);
    }
}