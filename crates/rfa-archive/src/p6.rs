//! P6 additions: bounded streaming entry extraction to a writer, archive integrity
//! verification and compression-ratio helpers. All work is blocking and cancellable.

use crate::{ArchiveLimits, Cancelled, Options, Progress, list_with_limits, open_entry_with_limits};
use anyhow::{Context, Result};
use std::io::{Read, Write};
use std::path::Path;

/// Result of [`verify_archive_with_limits`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VerifyReport {
    /// Entries listed (including directories).
    pub entries: usize,
    /// Regular file entries decoded.
    pub files: usize,
    /// Total uncompressed bytes decoded from files.
    pub bytes: u64,
}

/// Compression ratio for an archive.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompressionRatio {
    /// On-disk archive bytes (first/combined source length).
    pub archive_bytes: u64,
    /// Sum of listed uncompressed file sizes.
    pub uncompressed_bytes: u64,
    /// `archive_bytes / uncompressed_bytes`, or `1.0` when empty.
    pub ratio: f64,
    /// Percentage saved (0..100), `0.0` when empty.
    pub saved_percent: f64,
}

/// Extract one entry directly to `writer` in bounded chunks. The entry contents are never
/// written to `writer` beyond `limits.max_write_bytes`; cancellation is checked between chunks.
pub fn extract_entry_to_writer(
    path: &Path,
    name: &str,
    opts: &Options,
    limits: &ArchiveLimits,
    writer: &mut dyn Write,
    progress: &mut dyn FnMut(Progress),
    cancelled: &dyn Fn() -> bool,
) -> Result<u64> {
    let entries = list_with_limits(path, opts, limits)?;
    let want = name.trim_start_matches("./").trim_matches('/');
    let total = entries
        .iter()
        .find(|e| e.path.trim_start_matches("./").trim_matches('/') == want)
        .map(|e| if e.is_dir { 0 } else { e.size })
        .unwrap_or(0);
    let mut reader = open_entry_with_limits(path, name, opts, limits)?;
    let mut buf = vec![0u8; 64 * 1024];
    let mut done = 0u64;
    loop {
        if cancelled() {
            return Err(Cancelled.into());
        }
        let n = reader.read(&mut buf).context("archive entry read failed")?;
        if n == 0 {
            break;
        }
        done += n as u64;
        if done > limits.max_write_bytes {
            return Err(crate::ArchiveLimitError::WriteBytes {
                limit: limits.max_write_bytes,
            }
            .into());
        }
        writer.write_all(&buf[..n]).context("writer failed")?;
        progress(Progress {
            done_bytes: done,
            total_bytes: total.max(done),
            current: name.to_string(),
        });
    }
    writer.flush().context("writer flush failed")?;
    Ok(done)
}

/// Verify all entries can be listed and fully decoded within `limits`, reporting progress and
/// checking cancellation between chunks. The archive is not modified.
pub fn verify_archive_with_limits(
    path: &Path,
    opts: &Options,
    limits: &ArchiveLimits,
    progress: &mut dyn FnMut(Progress),
    cancelled: &dyn Fn() -> bool,
) -> Result<VerifyReport> {
    let entries = list_with_limits(path, opts, limits)?;
    let total: u64 = entries.iter().filter(|e| !e.is_dir).map(|e| e.size).sum();
    let mut report = VerifyReport {
        entries: entries.len(),
        files: 0,
        bytes: 0,
    };
    let mut buf = vec![0u8; 64 * 1024];
    for e in &entries {
        if cancelled() {
            return Err(Cancelled.into());
        }
        if e.is_dir {
            continue;
        }
        let mut reader = open_entry_with_limits(path, &e.path, opts, limits)?;
        loop {
            if cancelled() {
                return Err(Cancelled.into());
            }
            let n = reader
                .read(&mut buf)
                .with_context(|| format!("verifying {}", e.path))?;
            if n == 0 {
                break;
            }
            report.bytes += n as u64;
            if report.bytes > limits.max_write_bytes {
                return Err(crate::ArchiveLimitError::WriteBytes {
                    limit: limits.max_write_bytes,
                }
                .into());
            }
            progress(Progress {
                done_bytes: report.bytes,
                total_bytes: total.max(report.bytes),
                current: e.path.clone(),
            });
        }
        report.files += 1;
    }
    Ok(report)
}

/// Compute compressed/uncompressed ratio for an archive within `limits`.
pub fn archive_ratio(path: &Path, opts: &Options, limits: &ArchiveLimits) -> Result<CompressionRatio> {
    let entries = list_with_limits(path, opts, limits)?;
    let uncompressed_bytes: u64 = entries.iter().filter(|e| !e.is_dir).map(|e| e.size).sum();
    let archive_bytes = std::fs::metadata(path)
        .map(|m| m.len())
        .or_else(|_| crate::volume::source_len(path))
        .context("archive metadata failed")?;
    let (ratio, saved_percent) = if uncompressed_bytes == 0 {
        (1.0, 0.0)
    } else {
        let r = archive_bytes as f64 / uncompressed_bytes as f64;
        (r, ((uncompressed_bytes.saturating_sub(archive_bytes)) as f64 * 100.0
            / uncompressed_bytes as f64)
            .clamp(0.0, 100.0))
    };
    Ok(CompressionRatio {
        archive_bytes,
        uncompressed_bytes,
        ratio,
        saved_percent,
    })
}

/// Convenience wrapper when no limits/cancel/progress are needed.
pub fn test_archive(path: &Path, opts: &Options) -> Result<VerifyReport> {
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
}
