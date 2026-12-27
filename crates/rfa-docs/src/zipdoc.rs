//! Bounded ZIP package access.
//!
//! `zip::ZipArchive` parses and validates the central directory. Entry data is
//! then streamed through an owned `File` handle + `flate2` decoder so readers
//! can keep a decompressor alive across `next_block` calls without
//! self-referential borrows.
//!
//! Safety checks performed here:
//! * entry count bounded by `max_entries`;
//! * every entry name validated on open (zip-slip / absolute / `..` rejected);
//! * encrypted entries rejected with [`DocsError::Encrypted`];
//! * declared uncompressed size bounded, and actual bytes produced are bounded
//!   while decompressing (so a lying header cannot exhaust memory);
//! * CRC32 verified for Stored and Deflate entries (computed over decompressed
//!   bytes, compared to central-directory CRC32 at EOF);
//! * only Stored and Deflate methods are streamed (others are `Unsupported`).

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crc32fast::Hasher;
use flate2::read::DeflateDecoder;

use crate::ctx::{Ctx, LimitedRead, ReadBudget, check_cancel};
use crate::error::DocsError;
use crate::limits::DocumentLimits;
use rfa_api::CancelToken;

/// Convert a `zip` error into a typed [`DocsError`].
pub(crate) fn map_zip_error(error: zip::result::ZipError) -> DocsError {
    use zip::result::ZipError;
    match error {
        ZipError::Io(io) => DocsError::Io(io.to_string()),
        ZipError::FileNotFound => DocsError::Malformed("zip entry not found".into()),
        ZipError::InvalidPassword => DocsError::Encrypted,
        other => {
            let message = other.to_string();
            let lower = message.to_ascii_lowercase();
            if lower.contains("password") || lower.contains("encrypt") {
                DocsError::Encrypted
            } else {
                DocsError::Zip(message)
            }
        }
    }
}

/// True when an entry name is a safe, relative package path.
pub(crate) fn safe_entry_name(name: &str) -> bool {
    if name.is_empty() || name.contains('\0') {
        return false;
    }
    if name.starts_with('/') || name.starts_with('\\') {
        return false;
    }
    if name.as_bytes().get(1) == Some(&b':') {
        return false;
    }
    name.split(['/', '\\']).all(|component| component != "..")
}

/// Opened ZIP document package.
pub(crate) struct ZipDoc {
    path: PathBuf,
    archive: zip::ZipArchive<BufReader<File>>,
    limits: DocumentLimits,
    cancel: CancelToken,
    budget: ReadBudget,
}

impl ZipDoc {
    /// Open a ZIP package, validate every entry name and reject encrypted or
    /// overly large directories.
    pub(crate) fn open(path: &Path, ctx: &Ctx) -> Result<Self, DocsError> {
        check_cancel(&ctx.cancel)?;
        let file = File::open(path)?;
        let mut archive = zip::ZipArchive::new(BufReader::new(file)).map_err(map_zip_error)?;
        let count = archive.len();
        if count as u64 > ctx.limits.max_entries {
            return Err(DocsError::limit("entries", ctx.limits.max_entries));
        }
        for index in 0..count {
            check_cancel(&ctx.cancel)?;
            let entry = archive.by_index_raw(index).map_err(map_zip_error)?;
            let name = entry
                .name()
                .map_err(|_| DocsError::Malformed("zip entry name is not valid UTF-8".into()))?
                .into_owned();
            if entry.encrypted() {
                return Err(DocsError::Encrypted);
            }
            if entry.enclosed_name().is_none() || !safe_entry_name(&name) {
                return Err(DocsError::UnsafeEntry(name));
            }
        }
        Ok(Self {
            path: path.to_path_buf(),
            archive,
            limits: ctx.limits.clone(),
            cancel: ctx.cancel.clone(),
            budget: ctx.budget.clone(),
        })
    }

    pub(crate) fn len(&self) -> usize {
        self.archive.len()
    }

    pub(crate) fn has_entry(&self, name: &str) -> bool {
        self.archive.index_for_name(name).is_some()
    }

    pub(crate) fn index_of(&self, name: &str) -> Option<usize> {
        self.archive.index_for_name(name)
    }

    /// List every entry name in central-directory order.
    pub(crate) fn list_names(&mut self) -> Result<Vec<String>, DocsError> {
        let count = self.archive.len();
        let mut names = Vec::with_capacity(count);
        for index in 0..count {
            check_cancel(&self.cancel)?;
            let entry = self.archive.by_index_raw(index).map_err(map_zip_error)?;
            names.push(
                entry
                    .name()
                    .map_err(|_| DocsError::Malformed("zip entry name is not valid UTF-8".into()))?
                    .into_owned(),
            );
        }
        Ok(names)
    }

    /// Uncompressed size of an entry from the central directory.
    pub(crate) fn entry_size(&mut self, index: usize) -> Result<u64, DocsError> {
        check_cancel(&self.cancel)?;
        let entry = self.archive.by_index_raw(index).map_err(map_zip_error)?;
        Ok(entry.size())
    }

    /// Uncompressed size of a named entry, `None` when absent.
    pub(crate) fn entry_size_by_name(&mut self, name: &str) -> Result<Option<u64>, DocsError> {
        let Some(index) = self.index_of(name) else {
            return Ok(None);
        };
        Ok(Some(self.entry_size(index)?))
    }

    /// Open a named entry stream, `None` when absent.
    pub(crate) fn open_entry_by_name(
        &mut self,
        name: &str,
    ) -> Result<Option<ZipEntryStream>, DocsError> {
        let Some(index) = self.index_of(name) else {
            return Ok(None);
        };
        Ok(Some(self.open_entry(index)?))
    }

    /// Open an entry stream by index.
    pub(crate) fn open_entry(&mut self, index: usize) -> Result<ZipEntryStream, DocsError> {
        check_cancel(&self.cancel)?;
        if index >= self.archive.len() {
            return Err(DocsError::Malformed("zip entry index out of range".into()));
        }
        let (header_start, compressed_size, uncompressed_size, method, name, expected_crc) = {
            let entry = self.archive.by_index_raw(index).map_err(map_zip_error)?;
            let name = entry
                .name()
                .map_err(|_| DocsError::Malformed("zip entry name is not valid UTF-8".into()))?
                .into_owned();
            if entry.encrypted() {
                return Err(DocsError::Encrypted);
            }
            if entry.enclosed_name().is_none() || !safe_entry_name(&name) {
                return Err(DocsError::UnsafeEntry(name));
            }
            let method = entry.compression();
            let method_tag = if matches!(method, zip::CompressionMethod::Stored) {
                0u8
            } else if matches!(method, zip::CompressionMethod::Deflated) {
                8u8
            } else {
                return Err(DocsError::Unsupported(format!(
                    "zip compression method {method:?} for entry '{name}'"
                )));
            };
            (
                entry.header_start(),
                entry.compressed_size(),
                entry.size(),
                method_tag,
                name,
                entry.crc32(),
            )
        };
        if uncompressed_size > self.limits.max_entry_bytes {
            return Err(DocsError::limit("entry_bytes", self.limits.max_entry_bytes));
        }

        // Start file at the local header data position.
        let mut file = File::open(&self.path)?;
        let file_len = file.metadata()?.len();
        if header_start
            .checked_add(30)
            .is_none_or(|end| end > file_len)
        {
            return Err(DocsError::Malformed(format!(
                "zip local header for '{name}' lies outside the file"
            )));
        }
        file.seek(SeekFrom::Start(header_start))?;
        let mut local = [0u8; 30];
        file.read_exact(&mut local).map_err(|_| {
            DocsError::Malformed(format!("truncated zip local header for '{name}'"))
        })?;
        if local[0..4] != [0x50, 0x4b, 0x03, 0x04] {
            return Err(DocsError::Malformed(format!(
                "bad zip local header signature for '{name}'"
            )));
        }
        let name_len = u16::from_le_bytes([local[26], local[27]]) as u64;
        let extra_len = u16::from_le_bytes([local[28], local[29]]) as u64;
        let data_start = header_start
            .checked_add(30)
            .and_then(|v| v.checked_add(name_len))
            .and_then(|v| v.checked_add(extra_len))
            .ok_or_else(|| DocsError::Malformed("zip entry offset overflow".into()))?;
        if data_start > file_len {
            return Err(DocsError::Malformed(format!(
                "zip data for '{name}' lies outside the file"
            )));
        }
        file.seek(SeekFrom::Start(data_start))?;
        let taken = file.take(compressed_size);
        let max = self.limits.max_entry_bytes;
        let source = if method == 0 {
            EntrySource::Stored(Crc32Reader::new(
                LimitedRead::new(
                    taken,
                    max,
                    self.cancel.clone(),
                    Some(self.budget.clone()),
                    "entry_bytes",
                ),
                expected_crc,
            ))
        } else {
            let compressed = LimitedRead::new(
                taken,
                u64::MAX,
                self.cancel.clone(),
                None,
                "compressed_bytes",
            );
            let decoder = DeflateDecoder::new(compressed);
            EntrySource::Deflate(Crc32Reader::new(
                LimitedRead::new(
                    decoder,
                    max,
                    self.cancel.clone(),
                    Some(self.budget.clone()),
                    "entry_bytes",
                ),
                expected_crc,
            ))
        };
        Ok(ZipEntryStream { source })
    }
}

type FileTake = io::Take<File>;
type StoredSource = Crc32Reader<LimitedRead<FileTake>>;
type DeflateSource = Crc32Reader<LimitedRead<DeflateDecoder<LimitedRead<FileTake>>>>;

enum EntrySource {
    Stored(StoredSource),
    Deflate(DeflateSource),
}

/// Reader wrapper that computes CRC32 over decompressed bytes and verifies it
/// against the central-directory value at EOF. Returns an `io::Error` carrying
/// `DocsError::Checksum` on mismatch so existing error mapping surfaces it.
struct Crc32Reader<R> {
    inner: R,
    hasher: Hasher,
    expected: u32,
    finished: bool,
}

impl<R> Crc32Reader<R> {
    fn new(inner: R, expected: u32) -> Self {
        Self {
            inner,
            hasher: Hasher::new(),
            expected,
            finished: false,
        }
    }
}

impl<R: Read> Read for Crc32Reader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.finished {
            return Ok(0);
        }
        let n = self.inner.read(buf)?;
        if n == 0 {
            self.finished = true;
            let hasher = std::mem::replace(&mut self.hasher, Hasher::new());
            let actual = hasher.finalize();
            if actual != self.expected {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    DocsError::Checksum {
                        expected: self.expected,
                        actual,
                    },
                ));
            }
            Ok(0)
        } else {
            self.hasher.update(&buf[..n]);
            Ok(n)
        }
    }
}

/// Owned, bounded, cancellable decompressed byte stream for one ZIP entry.
pub(crate) struct ZipEntryStream {
    source: EntrySource,
}

impl Read for ZipEntryStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match &mut self.source {
            EntrySource::Stored(inner) => inner.read(buf),
            EntrySource::Deflate(inner) => inner.read(buf),
        }
    }
}

/// Build a map of relationship Id -> Target from a `.rels` XML stream.
pub(crate) fn load_rels(
    zip: &mut ZipDoc,
    rels_path: &str,
    ctx: &Ctx,
) -> Result<HashMap<String, String>, DocsError> {
    let mut map = HashMap::new();
    let Some(stream) = zip.open_entry_by_name(rels_path)? else {
        return Ok(map);
    };
    let mut xml = crate::xml::XmlStream::new(stream, &ctx.limits, &ctx.cancel);
    loop {
        ctx.check_cancel()?;
        let Some(event) = xml.next_event()? else {
            break;
        };
        if let crate::xml::XmlEvent::Start { name, attrs }
        | crate::xml::XmlEvent::Empty { name, attrs } = event
        {
            if crate::xml::local(&name) == "Relationship" {
                let id = crate::xml::attr(&attrs, "Id");
                let target = crate::xml::attr(&attrs, "Target");
                if let (Some(id), Some(target)) = (id, target) {
                    let external = crate::xml::attr(&attrs, "TargetMode")
                        .is_some_and(|mode| mode.eq_ignore_ascii_case("External"));
                    if !external {
                        if map.len() as u64 >= ctx.limits.max_entries {
                            return Err(DocsError::limit("entries", ctx.limits.max_entries));
                        }
                        map.insert(id.to_string(), target.to_string());
                    }
                }
            }
        }
    }
    Ok(map)
}

/// Read up to `max` bytes from the start of a named entry (for magic sniffing);
/// returns `None` when the entry is absent.
pub(crate) fn read_entry_prefix(
    path: &Path,
    name: &str,
    max: usize,
) -> Result<Option<Vec<u8>>, DocsError> {
    let file = File::open(path)?;
    let mut archive = zip::ZipArchive::new(BufReader::new(file)).map_err(map_zip_error)?;
    let index = archive.index_for_name(name);
    let Some(index) = index else {
        return Ok(None);
    };
    let mut entry = archive.by_index(index).map_err(map_zip_error)?;
    let mut out = vec![0u8; max];
    let mut filled = 0;
    while filled < max {
        match entry.read(&mut out[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(err) => return Err(map_zip_error(zip::result::ZipError::Io(err))),
        }
    }
    out.truncate(filled);
    Ok(Some(out))
}
