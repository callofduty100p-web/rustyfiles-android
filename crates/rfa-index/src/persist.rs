//! Persistence format for the name index (RFAIDX01).
//!
//! File layout:
//! ```text
//! HEADER (128 bytes)
//!   magic: [u8; 8] = b"RFAIDX01"
//!   version: u32 = 1
//!   flags: u32
//!   entry_count: u32 (total nodes including removed)
//!   valid_count: u32 (non-removed nodes)
//!   name_count: u32 (distinct names)
//!   names_bytes: u32 (total UTF-8 bytes in name table)
//!   root_count: u32 (number of rooted subtrees)
//!   created_ms: i64 (index creation timestamp)
//!   modified_ms: i64 (last modification timestamp)
//!   checksum: u64 (xxHash64 of all sections)
//!   reserved: [u64; 8] (future use)
//! NODES SECTION (entry_count * 9 bytes, 8-byte aligned)
//!   parents: [u32; entry_count]
//!   name_ids: [u32; entry_count]
//!   flags: [u8; entry_count]
//!   padding: 3 bytes (to 8-byte boundary)
//! NAMES SECTION (variable, 8-byte aligned)
//!   name_count: u32
//!   name_offsets: [u32; name_count] (offsets into string data)
//!   string_data: [u8; names_bytes] (concatenated UTF-8 names)
//! ROOTS SECTION (variable, 8-byte aligned)
//!   root_count: u32
//!   for each root: backend_id (u16), flags (u16, bit 0 = enabled),
//!                  path_len (u32), path_bytes, mtime_ms (i64), mtime_ns (i128)
//! ```

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use xxhash_rust::xxh64::xxh64;

use crate::index::NameIndex;
use crate::types::{
    IndexFlags, IndexLocation, NameId, NodeId, RootConfig, SerBackendId,
};

/// Magic bytes for the index file.
pub const MAGIC: [u8; 8] = *b"RFAIDX01";
/// Format version.
pub const VERSION: u32 = 1;
/// Header size in bytes (128).
pub const HEADER_SIZE: usize = 128;
/// Section alignment (8 bytes).
pub const SECTION_ALIGN: usize = 8;

/// Index file header.
#[derive(Clone, Debug, Default)]
pub struct IndexHeader {
    pub magic: [u8; 8],
    pub version: u32,
    pub flags: u32,
    pub entry_count: u32,
    pub valid_count: u32,
    pub name_count: u32,
    pub names_bytes: u32,
    pub root_count: u32,
    pub created_ms: i64,
    pub modified_ms: i64,
    pub checksum: u64,
    pub reserved: [u64; 8],
}

impl IndexHeader {
    /// Creates a new header for the given index.
    pub fn new(index: &NameIndex, roots: &[RootConfig], created_ms: i64, modified_ms: i64) -> Self {
        Self {
            magic: MAGIC,
            version: VERSION,
            flags: 0,
            entry_count: index.len() as u32,
            valid_count: index.valid_len(),
            name_count: index.name_count() as u32,
            names_bytes: index.names.iter().map(|s| s.len() as u32).sum(),
            root_count: roots.len() as u32,
            created_ms,
            modified_ms,
            checksum: 0,
            reserved: [0; 8],
        }
    }

    /// Writes the header to a writer (checksum will be 0).
    pub fn write<W: Write>(&self, writer: &mut W) -> std::io::Result<()> {
        writer.write_all(&self.magic)?;
        writer.write_all(&self.version.to_le_bytes())?;
        writer.write_all(&self.flags.to_le_bytes())?;
        writer.write_all(&self.entry_count.to_le_bytes())?;
        writer.write_all(&self.valid_count.to_le_bytes())?;
        writer.write_all(&self.name_count.to_le_bytes())?;
        writer.write_all(&self.names_bytes.to_le_bytes())?;
        writer.write_all(&self.root_count.to_le_bytes())?;
        writer.write_all(&self.created_ms.to_le_bytes())?;
        writer.write_all(&self.modified_ms.to_le_bytes())?;
        writer.write_all(&self.checksum.to_le_bytes())?;
        for &r in &self.reserved {
            writer.write_all(&r.to_le_bytes())?;
        }
        Ok(())
    }

    /// Reads the header from a reader.
    pub fn read<R: Read>(reader: &mut R) -> std::io::Result<Self> {
        let mut magic = [0u8; 8];
        reader.read_exact(&mut magic)?;
        let mut buf = [0u8; 4];
        reader.read_exact(&mut buf)?;
        let version = u32::from_le_bytes(buf);
        reader.read_exact(&mut buf)?;
        let flags = u32::from_le_bytes(buf);
        reader.read_exact(&mut buf)?;
        let entry_count = u32::from_le_bytes(buf);
        reader.read_exact(&mut buf)?;
        let valid_count = u32::from_le_bytes(buf);
        reader.read_exact(&mut buf)?;
        let name_count = u32::from_le_bytes(buf);
        reader.read_exact(&mut buf)?;
        let names_bytes = u32::from_le_bytes(buf);
        reader.read_exact(&mut buf)?;
        let root_count = u32::from_le_bytes(buf);
        let mut buf8 = [0u8; 8];
        reader.read_exact(&mut buf8)?;
        let created_ms = i64::from_le_bytes(buf8);
        reader.read_exact(&mut buf8)?;
        let modified_ms = i64::from_le_bytes(buf8);
        reader.read_exact(&mut buf8)?;
        let checksum = u64::from_le_bytes(buf8);
        let mut reserved = [0u64; 8];
        for r in &mut reserved {
            reader.read_exact(&mut buf8)?;
            *r = u64::from_le_bytes(buf8);
        }
        Ok(Self {
            magic,
            version,
            flags,
            entry_count,
            valid_count,
            name_count,
            names_bytes,
            root_count,
            created_ms,
            modified_ms,
            checksum,
            reserved,
        })
    }

    /// Reads the header from a byte slice (for mmap).
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, PersistError> {
        if bytes.len() < HEADER_SIZE {
            return Err(PersistError::Truncated);
        }
        let mut offset = 0;
        let magic = bytes[offset..offset + 8].try_into().unwrap();
        offset += 8;
        let version = u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
        offset += 4;
        let flags = u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
        offset += 4;
        let entry_count = u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
        offset += 4;
        let valid_count = u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
        offset += 4;
        let name_count = u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
        offset += 4;
        let names_bytes = u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
        offset += 4;
        let root_count = u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
        offset += 4;
        let created_ms = i64::from_le_bytes(bytes[offset..offset + 8].try_into().unwrap());
        offset += 8;
        let modified_ms = i64::from_le_bytes(bytes[offset..offset + 8].try_into().unwrap());
        offset += 8;
        let checksum = u64::from_le_bytes(bytes[offset..offset + 8].try_into().unwrap());
        offset += 8;
        let mut reserved = [0u64; 8];
        for r in &mut reserved {
            *r = u64::from_le_bytes(bytes[offset..offset + 8].try_into().unwrap());
            offset += 8;
        }
        Ok(Self {
            magic,
            version,
            flags,
            entry_count,
            valid_count,
            name_count,
            names_bytes,
            root_count,
            created_ms,
            modified_ms,
            checksum,
            reserved,
        })
    }

    /// Validates the header magic and version.
    pub fn validate_magic(&self) -> Result<(), PersistError> {
        if self.magic != MAGIC {
            return Err(PersistError::InvalidMagic);
        }
        if self.version != VERSION {
            return Err(PersistError::UnsupportedVersion(self.version));
        }
        Ok(())
    }

    /// Validates the full file checksum.
    pub fn validate(&self, data: &[u8]) -> Result<(), PersistError> {
        self.validate_magic()?;
        // Compute checksum of everything after the checksum field
        let checksum_start = 8 + 4 * 7 + 8 * 2 + 8; // up to checksum field
        let checksum_bytes = &data[checksum_start..];
        let computed = xxh64(checksum_bytes, 0);
        if computed != self.checksum {
            return Err(PersistError::ChecksumMismatch);
        }
        Ok(())
    }

    /// Returns section descriptors: (offset, count) for nodes and names sections.
    pub fn sections(&self) -> [Section; 2] {
        let nodes_offset = align_up(HEADER_SIZE, SECTION_ALIGN);
        let nodes_size = self.entry_count as usize * 9; // 4 + 4 + 1
        let nodes_aligned = align_up(nodes_size, SECTION_ALIGN);
        let names_offset = nodes_offset + nodes_aligned;
        [
            Section {
                offset: nodes_offset,
                count: self.entry_count as usize,
            },
            Section {
                offset: names_offset,
                count: (4 + self.name_count as usize * 4 + self.names_bytes as usize),
            },
        ]
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Section {
    pub offset: usize,
    pub count: usize,
}

fn align_up(offset: usize, align: usize) -> usize {
    (offset + align - 1) & !(align - 1)
}

fn checked_align_up(offset: usize, align: usize) -> Option<usize> {
    debug_assert!(align.is_power_of_two());
    offset.checked_add(align - 1).map(|v| v & !(align - 1))
}

/// Offsets validated against the actual file length. Every section access uses
/// these bounds so malformed or malicious index files can never panic, slice
/// out of range, or trigger an unbounded allocation (BUG-3).
#[derive(Clone, Copy, Debug)]
struct ValidatedLayout {
    nodes_offset: usize,
    entry_count: usize,
    names_offset: usize,
    name_count: usize,
    strings_start: usize,
    names_bytes: usize,
    roots_offset: usize,
    root_count: usize,
}

fn validate_layout(header: &IndexHeader, data: &[u8]) -> Result<ValidatedLayout, PersistError> {
    let data_len = data.len();
    if data_len < HEADER_SIZE {
        return Err(PersistError::Truncated);
    }
    if header.valid_count > header.entry_count {
        return Err(PersistError::InvalidNameData(
            "valid_count exceeds entry_count".into(),
        ));
    }
    let nodes_offset =
        checked_align_up(HEADER_SIZE, SECTION_ALIGN).ok_or(PersistError::Truncated)?;
    let entry_count = usize::try_from(header.entry_count).map_err(|_| PersistError::Truncated)?;
    let max_entries = (data_len.saturating_sub(nodes_offset)) / 9;
    if entry_count > max_entries {
        return Err(PersistError::Truncated);
    }
    let nodes_size = entry_count.checked_mul(9).ok_or(PersistError::Truncated)?;
    let nodes_end = nodes_offset
        .checked_add(nodes_size)
        .ok_or(PersistError::Truncated)?;
    if nodes_end > data_len {
        return Err(PersistError::Truncated);
    }
    let names_offset = checked_align_up(nodes_end, SECTION_ALIGN).ok_or(PersistError::Truncated)?;
    let names_count_end = names_offset.checked_add(4).ok_or(PersistError::Truncated)?;
    if names_count_end > data_len {
        return Err(PersistError::Truncated);
    }
    let stored_name_count = u32::from_le_bytes(
        data[names_offset..names_count_end]
            .try_into()
            .map_err(|_| PersistError::Truncated)?,
    ) as usize;
    if stored_name_count != header.name_count as usize {
        return Err(PersistError::InvalidNameData(format!(
            "name count mismatch: header {}, section {}",
            header.name_count, stored_name_count
        )));
    }
    let name_count = stored_name_count;
    let offsets_bytes = name_count.checked_mul(4).ok_or(PersistError::Truncated)?;
    let max_names = (data_len.saturating_sub(names_count_end)) / 4;
    if name_count > max_names {
        return Err(PersistError::Truncated);
    }
    let strings_start = names_count_end
        .checked_add(offsets_bytes)
        .ok_or(PersistError::Truncated)?;
    if strings_start > data_len {
        return Err(PersistError::Truncated);
    }
    let names_bytes = usize::try_from(header.names_bytes).map_err(|_| PersistError::Truncated)?;
    let strings_end = strings_start
        .checked_add(names_bytes)
        .ok_or(PersistError::Truncated)?;
    if strings_end > data_len {
        return Err(PersistError::Truncated);
    }
    let roots_offset = checked_align_up(strings_end, SECTION_ALIGN).ok_or(PersistError::Truncated)?;
    let roots_count_end = roots_offset
        .checked_add(4)
        .ok_or(PersistError::Truncated)?;
    if roots_count_end > data_len {
        return Err(PersistError::Truncated);
    }
    let stored_root_count = u32::from_le_bytes(
        data[roots_offset..roots_count_end]
            .try_into()
            .map_err(|_| PersistError::Truncated)?,
    ) as usize;
    let root_count = header.root_count as usize;
    if stored_root_count != root_count {
        return Err(PersistError::InvalidRootData(format!(
            "root count mismatch: header {root_count}, section {stored_root_count}"
        )));
    }
    // Minimum root entry: backend u16 + flags u16 + path_len u32 + mtime i64 + mtime_ns i128.
    const MIN_ROOT_ENTRY: usize = 8 + 8 + 16;
    let max_roots = data_len.saturating_sub(roots_count_end) / MIN_ROOT_ENTRY;
    if root_count > max_roots {
        return Err(PersistError::Truncated);
    }
    Ok(ValidatedLayout {
        nodes_offset,
        entry_count,
        names_offset,
        name_count,
        strings_start,
        names_bytes,
        roots_offset,
        root_count,
    })
}

/// Fully parsed, bounds-checked index payload shared by both loaders.
pub(crate) struct ParsedIndex {
    pub header: IndexHeader,
    pub parents: Vec<NodeId>,
    pub name_ids: Vec<NameId>,
    pub flags: Vec<IndexFlags>,
    pub name_offsets: Vec<u32>,
    pub name_strings: Arc<str>,
    pub roots: Vec<RootConfig>,
}

#[cfg(unix)]
fn path_to_bytes(path: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    path.as_os_str().as_bytes().to_vec()
}

#[cfg(not(unix))]
fn path_to_bytes(path: &Path) -> Vec<u8> {
    path.to_string_lossy().into_owned().into_bytes()
}

#[cfg(unix)]
fn path_from_bytes(bytes: &[u8]) -> Result<PathBuf, PersistError> {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;
    Ok(PathBuf::from(OsString::from_vec(bytes.to_vec())))
}

#[cfg(not(unix))]
fn path_from_bytes(bytes: &[u8]) -> Result<PathBuf, PersistError> {
    Ok(PathBuf::from(String::from_utf8_lossy(bytes).into_owned()))
}

pub(crate) fn parse_index(data: &[u8]) -> Result<ParsedIndex, PersistError> {
    let header = IndexHeader::from_bytes(data)?;
    header.validate(data)?;
    let layout = validate_layout(&header, data)?;

    let mut parents = Vec::with_capacity(layout.entry_count);
    let mut name_ids = Vec::with_capacity(layout.entry_count);
    let mut flags = Vec::with_capacity(layout.entry_count);
    for i in 0..layout.entry_count {
        let base = layout.nodes_offset + i * 9;
        let parent = u32::from_le_bytes(
            data[base..base + 4]
                .try_into()
                .map_err(|_| PersistError::Truncated)?,
        );
        let name_id = u32::from_le_bytes(
            data[base + 4..base + 8]
                .try_into()
                .map_err(|_| PersistError::Truncated)?,
        );
        parents.push(NodeId(parent));
        name_ids.push(NameId(name_id));
        flags.push(IndexFlags(data[base + 8]));
    }

    let offsets_ptr = layout.names_offset + 4;
    let mut name_offsets = Vec::with_capacity(layout.name_count);
    let mut previous = 0usize;
    for i in 0..layout.name_count {
        let base = offsets_ptr + i * 4;
        let off = u32::from_le_bytes(
            data[base..base + 4]
                .try_into()
                .map_err(|_| PersistError::Truncated)?,
        ) as usize;
        if off > layout.names_bytes || (i > 0 && off < previous) {
            return Err(PersistError::InvalidNameData(
                "name offset out of range or unsorted".into(),
            ));
        }
        previous = off;
        name_offsets.push(off as u32);
    }

    let strings_end = layout.strings_start + layout.names_bytes;
    let strings = &data[layout.strings_start..strings_end];
    let name_strings: Arc<str> = Arc::from(
        std::str::from_utf8(strings).map_err(|e| PersistError::InvalidNameData(e.to_string()))?,
    );
    for i in 0..name_offsets.len() {
        let start = name_offsets[i] as usize;
        let end = if i + 1 < name_offsets.len() {
            name_offsets[i + 1] as usize
        } else {
            layout.names_bytes
        };
        if start > end
            || end > layout.names_bytes
            || !name_strings.is_char_boundary(start)
            || !name_strings.is_char_boundary(end)
        {
            return Err(PersistError::InvalidNameData(format!(
                "invalid name span {start}..{end}"
            )));
        }
    }

    let mut roots = Vec::with_capacity(layout.root_count);
    let mut off = layout.roots_offset + 4;
    for _ in 0..layout.root_count {
        let header_end = off.checked_add(8).ok_or(PersistError::Truncated)?;
        if header_end > data.len() {
            return Err(PersistError::Truncated);
        }
        let backend = u16::from_le_bytes(
            data[off..off + 2]
                .try_into()
                .map_err(|_| PersistError::Truncated)?,
        );
        let root_flags = u16::from_le_bytes(
            data[off + 2..off + 4]
                .try_into()
                .map_err(|_| PersistError::Truncated)?,
        );
        let path_len = u32::from_le_bytes(
            data[off + 4..off + 8]
                .try_into()
                .map_err(|_| PersistError::Truncated)?,
        ) as usize;
        off = header_end;
        let path_end = off
            .checked_add(path_len)
            .ok_or(PersistError::Truncated)?;
        if path_end > data.len() {
            return Err(PersistError::Truncated);
        }
        let path = path_from_bytes(&data[off..path_end])?;
        off = path_end;
        let mtime_end = off.checked_add(24).ok_or(PersistError::Truncated)?;
        if mtime_end > data.len() {
            return Err(PersistError::Truncated);
        }
        let mtime_ms = i64::from_le_bytes(
            data[off..off + 8]
                .try_into()
                .map_err(|_| PersistError::Truncated)?,
        );
        let mut ns_bytes = [0u8; 16];
        ns_bytes.copy_from_slice(&data[off + 8..off + 24]);
        let mtime_ns = i128::from_le_bytes(ns_bytes);
        off = mtime_end;
        roots.push(RootConfig {
            location: IndexLocation {
                backend: SerBackendId(backend),
                path,
            },
            enabled: (root_flags & 1) != 0,
            last_mtime_ms: mtime_ms,
            last_mtime_ns: mtime_ns,
        });
    }

    Ok(ParsedIndex {
        header,
        parents,
        name_ids,
        flags,
        name_offsets,
        name_strings,
        roots,
    })
}

fn unique_temp_path(path: &Path) -> PathBuf {
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "index".into());
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    parent.join(format!(".{file_name}.tmp-{}-{nanos}", std::process::id()))
}

/// Errors during index persistence.
#[derive(Debug, thiserror::Error)]
pub enum PersistError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("File truncated")]
    Truncated,
    #[error("Invalid magic bytes")]
    InvalidMagic,
    #[error("Unsupported version: {0}")]
    UnsupportedVersion(u32),
    #[error("Checksum mismatch")]
    ChecksumMismatch,
    #[error("Invalid name data: {0}")]
    InvalidNameData(String),
    #[error("Invalid root data: {0}")]
    InvalidRootData(String),
    #[error("Invalid UTF-8: {0}")]
    Utf8(#[from] std::str::Utf8Error),
}

/// Index loaded together with its persisted root configuration.
#[derive(Clone, Debug)]
pub struct LoadedIndex {
    pub index: NameIndex,
    pub roots: Vec<RootConfig>,
}

/// Handles saving and loading the index to/from disk.
pub struct IndexPersistence;

impl IndexPersistence {
    /// Saves the index atomically: the full payload (with checksum) is built in
    /// memory, written to a unique temp file in the target directory, fsynced,
    /// and renamed over the destination. A failed save never truncates an
    /// existing index file (BUG-9).
    pub fn save(index: &NameIndex, path: &Path) -> Result<(), PersistError> {
        Self::save_with_roots(index, &[], path)
    }

    /// Saves the index and its root configurations atomically.
    pub fn save_with_roots(
        index: &NameIndex,
        roots: &[RootConfig],
        path: &Path,
    ) -> Result<(), PersistError> {
        let now = crate::current_time_ms();
        let root_count = u32::try_from(roots.len()).map_err(|_| PersistError::Truncated)?;
        let mut header = IndexHeader::new(index, roots, now, now);
        header.root_count = root_count;
        let mut buf: Vec<u8> = Vec::new();

        header.write(&mut buf)?;
        // Pad from the 124-byte serialized header to the 128-byte HEADER_SIZE/section alignment.
        let nodes_start =
            checked_align_up(buf.len(), SECTION_ALIGN).ok_or(PersistError::Truncated)?;
        buf.resize(nodes_start, 0);

        for i in 0..index.len() {
            let parent = index.parents[i];
            let name_id = index.name_ids[i];
            let flags = index.flags[i];
            buf.extend_from_slice(&parent.0.to_le_bytes());
            buf.extend_from_slice(&name_id.0.to_le_bytes());
            buf.push(flags.0);
        }
        let nodes_aligned =
            checked_align_up(buf.len(), SECTION_ALIGN).ok_or(PersistError::Truncated)?;
        buf.resize(nodes_aligned, 0);

        let name_count = u32::try_from(index.name_count()).map_err(|_| PersistError::Truncated)?;
        buf.extend_from_slice(&name_count.to_le_bytes());
        let mut offsets = Vec::with_capacity(index.names.len());
        let mut current_offset = 0u32;
        for name in &index.names {
            offsets.push(current_offset);
            let len = u32::try_from(name.len()).map_err(|_| PersistError::Truncated)?;
            current_offset = current_offset
                .checked_add(len)
                .ok_or(PersistError::Truncated)?;
        }
        for off in &offsets {
            buf.extend_from_slice(&off.to_le_bytes());
        }
        for name in &index.names {
            buf.extend_from_slice(name.as_bytes());
        }
        let roots_aligned =
            checked_align_up(buf.len(), SECTION_ALIGN).ok_or(PersistError::Truncated)?;
        buf.resize(roots_aligned, 0);
        buf.extend_from_slice(&root_count.to_le_bytes());
        for root in roots {
            buf.extend_from_slice(&root.location.backend.0.to_le_bytes());
            let root_flags: u16 = if root.enabled { 1 } else { 0 };
            buf.extend_from_slice(&root_flags.to_le_bytes());
            let path_bytes = path_to_bytes(&root.location.path);
            let path_len =
                u32::try_from(path_bytes.len()).map_err(|_| PersistError::Truncated)?;
            buf.extend_from_slice(&path_len.to_le_bytes());
            buf.extend_from_slice(&path_bytes);
            buf.extend_from_slice(&root.last_mtime_ms.to_le_bytes());
            buf.extend_from_slice(&root.last_mtime_ns.to_le_bytes());
        }

        // Checksum covers every byte after the checksum field (offset 60..).
        let checksum_start = 8 + 4 * 7 + 8 * 2 + 8;
        if buf.len() < checksum_start {
            return Err(PersistError::Truncated);
        }
        header.checksum = xxh64(&buf[checksum_start..], 0);
        buf[checksum_start - 8..checksum_start].copy_from_slice(&header.checksum.to_le_bytes());

        let parent = path.parent().unwrap_or_else(|| Path::new("."));
        if !parent.as_os_str().is_empty() && !parent.exists() {
            fs::create_dir_all(parent)?;
        }
        let tmp = unique_temp_path(path);
        let write_result = (|| -> std::io::Result<()> {
            let mut file = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
            file.write_all(&buf)?;
            file.sync_all()?;
            Ok(())
        })();
        if let Err(error) = write_result {
            let _ = fs::remove_file(&tmp);
            return Err(error.into());
        }
        if let Err(error) = fs::rename(&tmp, path) {
            let _ = fs::remove_file(&tmp);
            return Err(error.into());
        }
        if let Ok(dir) = File::open(parent) {
            let _ = dir.sync_all();
        }
        Ok(())
    }

    /// Loads the index from a file. All counts and offsets are validated
    /// against the file length before any allocation or slicing (BUG-3).
    pub fn load(path: &Path) -> Result<NameIndex, PersistError> {
        Ok(Self::load_with_roots(path)?.index)
    }

    /// Loads the index together with its persisted root configuration.
    pub fn load_with_roots(path: &Path) -> Result<LoadedIndex, PersistError> {
        let mut file = File::open(path)?;
        let mut data = Vec::new();
        file.read_to_end(&mut data)?;
        let parsed = parse_index(&data)?;

        let mut names = Vec::with_capacity(parsed.name_offsets.len());
        let mut name_to_id = std::collections::HashMap::with_capacity(parsed.name_offsets.len());
        for (i, &off) in parsed.name_offsets.iter().enumerate() {
            let start = off as usize;
            let end = if i + 1 < parsed.name_offsets.len() {
                parsed.name_offsets[i + 1] as usize
            } else {
                parsed.name_strings.len()
            };
            let name_str = &parsed.name_strings[start..end];
            let arc: Arc<str> = Arc::from(name_str);
            names.push(arc.clone());
            name_to_id.insert(arc, NameId(i as u32));
        }

        let valid_count = parsed
            .parents
            .iter()
            .zip(parsed.flags.iter())
            .filter(|(_, f)| !f.is_removed())
            .count() as u32;

        Ok(LoadedIndex {
            index: NameIndex {
                parents: parsed.parents,
                name_ids: parsed.name_ids,
                flags: parsed.flags,
                names,
                name_to_id,
                valid_count,
            },
            roots: parsed.roots,
        })
    }
}

pub fn current_time_ms() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::NameIndex;
    use crate::types::{IndexFlags, IndexLocation, ROOT_NODE_ID, SerBackendId};
    use tempfile::tempdir;

    #[test]
    fn save_and_load_roundtrip() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("test.rfidx");

        let mut idx = NameIndex::new();
        let a_id = idx.intern_name("a");
        let b_id = idx.intern_name("b");
        let c_id = idx.intern_name("c");
        let a = idx.add_node(ROOT_NODE_ID, a_id, IndexFlags::IS_DIR);
        let b = idx.add_node(a, b_id, IndexFlags::IS_DIR);
        idx.add_node(b, c_id, IndexFlags::default());

        idx.save(&path).unwrap();

        let loaded = NameIndex::load(&path).unwrap();
        assert_eq!(loaded.len(), idx.len());
        assert_eq!(loaded.valid_len(), idx.valid_len());
        assert_eq!(loaded.name_count(), idx.name_count());
        assert_eq!(loaded.path(a), idx.path(a));
        assert_eq!(loaded.path(b), idx.path(b));
    }

    #[test]
    fn header_magic_validation() {
        let mut header = IndexHeader {
            magic: *b"WRONG!!!",
            ..Default::default()
        };
        assert!(header.validate_magic().is_err());
        header.magic = MAGIC;
        header.version = VERSION;
        assert!(header.validate_magic().is_ok());
    }

    #[test]
    fn section_alignment() {
        assert_eq!(align_up(128, 8), 128);
        assert_eq!(align_up(129, 8), 136);
        assert_eq!(align_up(136, 8), 136);
    }

    fn valid_index_bytes() -> Vec<u8> {
        let dir = tempdir().unwrap();
        let path = dir.path().join("valid.rfidx");
        let mut idx = NameIndex::new();
        let a_id = idx.intern_name("alpha.txt");
        let b_id = idx.intern_name("beta");
        let a = idx.add_node(ROOT_NODE_ID, a_id, IndexFlags::IS_DIR);
        idx.add_node(a, b_id, IndexFlags::default());
        idx.save(&path).unwrap();
        fs::read(&path).unwrap()
    }

    fn resign(mut bytes: Vec<u8>) -> Vec<u8> {
        let checksum_start = 8 + 4 * 7 + 8 * 2 + 8;
        let checksum = xxh64(&bytes[checksum_start..], 0);
        bytes[checksum_start - 8..checksum_start].copy_from_slice(&checksum.to_le_bytes());
        bytes
    }

    #[test]
    fn malformed_index_files_are_rejected_without_panicking() {
        let valid = valid_index_bytes();
        assert!(parse_index(&valid).is_ok());

        // Exaggerated entry count (would otherwise over-allocate/slice OOB).
        let mut bytes = valid.clone();
        bytes[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
        let bytes = resign(bytes);
        let result = std::panic::catch_unwind(|| parse_index(&bytes));
        assert!(
            matches!(result, Ok(Err(_))),
            "huge entry_count must be rejected"
        );

        // Exaggerated valid_count relative to entry_count.
        let mut bytes = valid.clone();
        bytes[20..24].copy_from_slice(&u32::MAX.to_le_bytes());
        let bytes = resign(bytes);
        assert!(parse_index(&bytes).is_err());

        // Mismatched name count between header and names section.
        let mut bytes = valid.clone();
        bytes[24..28].copy_from_slice(&u32::MAX.to_le_bytes());
        let bytes = resign(bytes);
        assert!(parse_index(&bytes).is_err());

        // Exaggerated names_bytes.
        let mut bytes = valid.clone();
        bytes[28..32].copy_from_slice(&u32::MAX.to_le_bytes());
        let bytes = resign(bytes);
        assert!(parse_index(&bytes).is_err());

        // Truncated file.
        assert!(parse_index(&valid[..valid.len() - 1]).is_err());
        assert!(parse_index(&valid[..40]).is_err());

        // Name offset out of range (checksum resealed so layout validation must catch it).
        let parsed = parse_index(&valid).unwrap();
        let names_offset = checked_align_up(HEADER_SIZE, SECTION_ALIGN).unwrap()
            + parsed.header.entry_count as usize * 9;
        let names_offset = checked_align_up(names_offset, SECTION_ALIGN).unwrap();
        let offsets_ptr = names_offset + 4;
        let mut bytes = valid.clone();
        bytes[offsets_ptr..offsets_ptr + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        let bytes = resign(bytes);
        assert!(parse_index(&bytes).is_err());

        // Unsorted name offsets.
        let mut idx = NameIndex::new();
        let a = idx.intern_name("aa");
        let b = idx.intern_name("bb");
        idx.add_node(ROOT_NODE_ID, a, IndexFlags::IS_DIR);
        idx.add_node(ROOT_NODE_ID, b, IndexFlags::default());
        let dir = tempdir().unwrap();
        let path = dir.path().join("two.rfidx");
        idx.save(&path).unwrap();
        let mut bytes = fs::read(&path).unwrap();
        // offsets start: layout of two 2-byte names => offsets [0, 2]
        let names_offset = checked_align_up(HEADER_SIZE, SECTION_ALIGN).unwrap() + idx.len() * 9;
        let names_offset = checked_align_up(names_offset, SECTION_ALIGN).unwrap();
        let first = names_offset + 4;
        let second = first + 4;
        bytes[first..first + 4].copy_from_slice(&2u32.to_le_bytes());
        bytes[second..second + 4].copy_from_slice(&0u32.to_le_bytes());
        let bytes = resign(bytes);
        assert!(parse_index(&bytes).is_err());

        // OwnedNameIndex uses the same validated parser and errors cleanly on disk input.
        let bad_path = dir.path().join("bad.rfidx");
        let mut bad = valid.clone();
        bad[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
        bad = resign(bad);
        fs::write(&bad_path, bad).unwrap();
        assert!(crate::index::OwnedNameIndex::load(&bad_path).is_err());
    }

    #[test]
    fn atomic_save_preserves_existing_file_on_failure() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("atomic.rfidx");
        let mut idx = NameIndex::new();
        let a = idx.intern_name("keep.txt");
        idx.add_node(ROOT_NODE_ID, a, IndexFlags::default());
        idx.save(&path).unwrap();
        let original = fs::read(&path).unwrap();
        assert!(parse_index(&original).is_ok());

        // A second save replaces the file completely and leaves no temp files.
        let b = idx.intern_name("new.txt");
        idx.add_node(ROOT_NODE_ID, b, IndexFlags::default());
        idx.save(&path).unwrap();
        let updated = fs::read(&path).unwrap();
        assert!(parse_index(&updated).is_ok());
        assert_ne!(original, updated);
        let entries: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries, vec!["atomic.rfidx".to_string()]);

        // Simulate a failed save: destination is a directory, so the atomic
        // rename fails and nothing is left behind; existing files stay intact.
        let target_dir = dir.path().join("as-dir");
        fs::create_dir(&target_dir).unwrap();
        assert!(idx.save(&target_dir).is_err());
        assert_eq!(fs::read(&path).unwrap(), updated);
        let leftovers: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains(".tmp-"))
            .collect();
        assert!(leftovers.is_empty(), "leftover temp files: {leftovers:?}");
    }

    #[test]
    fn roots_roundtrip_and_malformed_root_sections_are_rejected() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("roots.rfidx");
        let mut idx = NameIndex::new();
        let name = idx.intern_name("file.txt");
        idx.add_node(ROOT_NODE_ID, name, IndexFlags::default());
        let roots = vec![
            RootConfig {
                location: IndexLocation {
                    backend: SerBackendId(7),
                    path: std::path::PathBuf::from("/storage/emulated/0"),
                },
                enabled: true,
                last_mtime_ms: 111,
                last_mtime_ns: 222,
            },
            RootConfig {
                location: IndexLocation {
                    backend: SerBackendId(3),
                    path: std::path::PathBuf::from("/sdcard/\u{00dc}n\u{00ef}code"),
                },
                enabled: false,
                last_mtime_ms: -5,
                last_mtime_ns: -9,
            },
        ];
        idx.save_with_roots(&path, &roots).unwrap();
        let loaded = NameIndex::load_with_roots(&path).unwrap();
        assert_eq!(loaded.index.len(), idx.len());
        assert_eq!(loaded.index.valid_len(), idx.valid_len());
        assert_eq!(loaded.roots.len(), 2);
        assert_eq!(loaded.roots[0].location.backend, SerBackendId(7));
        assert_eq!(
            loaded.roots[0].location.path,
            std::path::PathBuf::from("/storage/emulated/0")
        );
        assert!(loaded.roots[0].enabled);
        assert_eq!(loaded.roots[0].last_mtime_ms, 111);
        assert_eq!(loaded.roots[0].last_mtime_ns, 222);
        assert_eq!(loaded.roots[1].location.backend, SerBackendId(3));
        assert_eq!(
            loaded.roots[1].location.path,
            std::path::PathBuf::from("/sdcard/\u{00dc}n\u{00ef}code")
        );
        assert!(!loaded.roots[1].enabled);
        assert_eq!(loaded.roots[1].last_mtime_ms, -5);
        assert_eq!(loaded.roots[1].last_mtime_ns, -9);
        // Legacy load still returns just the index.
        let index_only = NameIndex::load(&path).unwrap();
        assert_eq!(index_only.len(), idx.len());

        // Saving without roots stores an empty roots list.
        let no_roots_path = dir.path().join("noroots.rfidx");
        idx.save(&no_roots_path).unwrap();
        let no_roots = IndexPersistence::load_with_roots(&no_roots_path).unwrap();
        assert!(no_roots.roots.is_empty());

        // Header root_count larger than stored section count is rejected.
        let bytes = fs::read(&path).unwrap();
        let mut bad = bytes.clone();
        bad[32..36].copy_from_slice(&999u32.to_le_bytes());
        let bad = resign(bad);
        assert!(parse_index(&bad).is_err());

        // Truncated root entry is rejected (checksum resealed so bounds must catch it).
        let mut truncated = bytes[..bytes.len() - 5].to_vec();
        // Recompute checksum over the now-shortened payload.
        let checksum_start = 8 + 4 * 7 + 8 * 2 + 8;
        let checksum = xxh64(&truncated[checksum_start..], 0);
        truncated[checksum_start - 8..checksum_start].copy_from_slice(&checksum.to_le_bytes());
        assert!(parse_index(&truncated).is_err());
    }
}
