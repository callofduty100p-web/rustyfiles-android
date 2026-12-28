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
//! ROOTS SECTION (root_count * (8 + 8 + path_len), 8-byte aligned)
//!   for each root: backend_id (u16), reserved (u16), path_len (u32), path_bytes, mtime_ms (i64), mtime_ns (i128)
//! ```

use std::fs::File;
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;

use xxhash_rust::xxh64::xxh64;

use crate::index::NameIndex;
use crate::types::{IndexFlags, NameId, NodeId, RootConfig};

/// Magic bytes for the index file.
pub const MAGIC: [u8; 8] = *b"RFAIDX01";
/// Format version.
pub const VERSION: u32 = 1;
/// Header size in bytes (128).
pub const HEADER_SIZE: usize = 128;
/// Section alignment (8 bytes).
pub const SECTION_ALIGN: usize = 8;

/// Defensive limits for parsing untrusted or corrupted cache files.
const MAX_ENTRIES: usize = 10_000_000;
const MAX_NAMES: usize = 2_000_000;
const MAX_NAMES_BYTES: usize = 256 * 1024 * 1024;
const MAX_ROOTS: usize = 100_000;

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
    pub fn write<W: Write + Seek>(&self, writer: &mut W) -> std::io::Result<()> {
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
        let mut offset = 0usize;
        let take = |bytes: &[u8], offset: &mut usize, len: usize| -> Result<&[u8], PersistError> {
            let end = offset.checked_add(len).ok_or_else(|| PersistError::InvalidStructure("header offset overflow".into()))?;
            let part = bytes.get(*offset..end).ok_or(PersistError::Truncated)?;
            *offset = end;
            Ok(part)
        };
        let magic: [u8; 8] = take(bytes, &mut offset, 8)?.try_into().map_err(|_| PersistError::Truncated)?;
        let version = u32::from_le_bytes(take(bytes, &mut offset, 4)?.try_into().map_err(|_| PersistError::Truncated)?);
        let flags = u32::from_le_bytes(take(bytes, &mut offset, 4)?.try_into().map_err(|_| PersistError::Truncated)?);
        let entry_count = u32::from_le_bytes(take(bytes, &mut offset, 4)?.try_into().map_err(|_| PersistError::Truncated)?);
        let valid_count = u32::from_le_bytes(take(bytes, &mut offset, 4)?.try_into().map_err(|_| PersistError::Truncated)?);
        let name_count = u32::from_le_bytes(take(bytes, &mut offset, 4)?.try_into().map_err(|_| PersistError::Truncated)?);
        let names_bytes = u32::from_le_bytes(take(bytes, &mut offset, 4)?.try_into().map_err(|_| PersistError::Truncated)?);
        let root_count = u32::from_le_bytes(take(bytes, &mut offset, 4)?.try_into().map_err(|_| PersistError::Truncated)?);
        let created_ms = i64::from_le_bytes(take(bytes, &mut offset, 8)?.try_into().map_err(|_| PersistError::Truncated)?);
        let modified_ms = i64::from_le_bytes(take(bytes, &mut offset, 8)?.try_into().map_err(|_| PersistError::Truncated)?);
        let checksum = u64::from_le_bytes(take(bytes, &mut offset, 8)?.try_into().map_err(|_| PersistError::Truncated)?);
        let mut reserved = [0u64; 8];
        for r in &mut reserved {
            *r = u64::from_le_bytes(take(bytes, &mut offset, 8)?.try_into().map_err(|_| PersistError::Truncated)?);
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
        let entry_count = self.entry_count as usize;
        let name_count = self.name_count as usize;
        let names_bytes = self.names_bytes as usize;
        let root_count = self.root_count as usize;
        if entry_count > MAX_ENTRIES { return Err(PersistError::ResourceLimit("entry_count".into())); }
        if name_count > MAX_NAMES { return Err(PersistError::ResourceLimit("name_count".into())); }
        if names_bytes > MAX_NAMES_BYTES { return Err(PersistError::ResourceLimit("names_bytes".into())); }
        if root_count > MAX_ROOTS { return Err(PersistError::ResourceLimit("root_count".into())); }
        if self.valid_count as usize > entry_count { return Err(PersistError::InvalidStructure("valid_count exceeds entry_count".into())); }

        let nodes_offset = align_up(HEADER_SIZE, SECTION_ALIGN);
        let nodes_size = entry_count.checked_mul(9).ok_or_else(|| PersistError::InvalidStructure("nodes size overflow".into()))?;
        let nodes_aligned = align_up(nodes_size, SECTION_ALIGN);
        let names_offset = nodes_offset.checked_add(nodes_aligned).ok_or_else(|| PersistError::InvalidStructure("names offset overflow".into()))?;
        let names_table = name_count.checked_mul(4).and_then(|n| n.checked_add(4)).ok_or_else(|| PersistError::InvalidStructure("names table size overflow".into()))?;
        let names_size = names_table.checked_add(names_bytes).ok_or_else(|| PersistError::InvalidStructure("names size overflow".into()))?;
        let names_aligned = align_up(names_size, SECTION_ALIGN);
        let roots_offset = names_offset.checked_add(names_aligned).ok_or_else(|| PersistError::InvalidStructure("roots offset overflow".into()))?;
        if roots_offset > data.len() { return Err(PersistError::Truncated); }

        // Compute checksum of everything after the checksum field
        let checksum_start = 8 + 4 * 7 + 8 * 2 + 8; // up to checksum field
        if checksum_start > data.len() { return Err(PersistError::Truncated); }
        let checksum_bytes = data.get(checksum_start..).ok_or(PersistError::Truncated)?;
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
    #[error("Invalid structure: {0}")]
    InvalidStructure(String),
    #[error("Resource limit exceeded: {0}")]
    ResourceLimit(String),
    #[error("Invalid UTF-8: {0}")]
    Utf8(#[from] std::str::Utf8Error),
}

/// Handles saving and loading the index to/from disk.
pub struct IndexPersistence;

impl IndexPersistence {
    /// Saves the index to a file.
    pub fn save(index: &NameIndex, path: &Path) -> Result<(), PersistError> {
        let file = File::create(path)?;
        let mut writer = BufWriter::new(file);

        // Placeholder header (checksum = 0)
        let roots: Vec<RootConfig> = vec![]; // TODO: pass roots
        let now = crate::current_time_ms();
        let header = IndexHeader::new(index, &roots, now, now);
        header.write(&mut writer)?;

        // Write nodes section
        let nodes_start = writer.stream_position()?;
        let aligned_start = align_up(nodes_start as usize, SECTION_ALIGN) as u64;
        if aligned_start > nodes_start {
            writer.write_all(&vec![0u8; (aligned_start - nodes_start) as usize])?;
        }

        for i in 0..index.len() {
            let parent = index.parents[i];
            let name_id = index.name_ids[i];
            let flags = index.flags[i];
            writer.write_all(&parent.0.to_le_bytes())?;
            writer.write_all(&name_id.0.to_le_bytes())?;
            writer.write_all(&[flags.0])?;
        }
        // Pad to 8-byte alignment
        let nodes_end = writer.stream_position()?;
        let nodes_aligned = align_up(nodes_end as usize, SECTION_ALIGN) as u64;
        if nodes_aligned > nodes_end {
            writer.write_all(&vec![0u8; (nodes_aligned - nodes_end) as usize])?;
        }

        // Write names section
        let names_start = writer.stream_position()?;
        let aligned_names_start = align_up(names_start as usize, SECTION_ALIGN) as u64;
        if aligned_names_start > names_start {
            writer.write_all(&vec![0u8; (aligned_names_start - names_start) as usize])?;
        }

        let name_count = index.name_count() as u32;
        writer.write_all(&name_count.to_le_bytes())?;

        // Compute offsets
        let mut offsets = Vec::with_capacity(name_count as usize);
        let mut current_offset = 0u32;
        for name in &index.names {
            offsets.push(current_offset);
            current_offset += name.len() as u32;
        }
        for &off in &offsets {
            writer.write_all(&off.to_le_bytes())?;
        }
        for name in &index.names {
            writer.write_all(name.as_bytes())?;
        }

        // Write roots section (empty for now)
        let roots_start = writer.stream_position()?;
        let aligned_roots_start = align_up(roots_start as usize, SECTION_ALIGN) as u64;
        if aligned_roots_start > roots_start {
            writer.write_all(&vec![0u8; (aligned_roots_start - roots_start) as usize])?;
        }
        writer.write_all(&0u32.to_le_bytes())?; // root_count = 0

        // Compute checksum and rewrite header
        let _end_pos = writer.stream_position()?;
        writer.flush()?;
        writer.seek(SeekFrom::Start(0))?;

        // Read all data after header checksum field to compute checksum
        let mut data = Vec::new();
        File::open(path)?.read_to_end(&mut data)?;
        let checksum_start = 8 + 4 * 7 + 8 * 2 + 8;
        let checksum = xxh64(&data[checksum_start..], 0);

        // Rewrite header with checksum
        let mut header = header;
        header.checksum = checksum;
        header.write(&mut writer)?;

        writer.flush()?;
        Ok(())
    }

    /// Loads the index from a file.
    pub fn load(path: &Path) -> Result<NameIndex, PersistError> {
        let mut file = File::open(path)?;
        let mut data = Vec::new();
        file.read_to_end(&mut data)?;

        let header = IndexHeader::from_bytes(&data)?;
        header.validate(&data)?;

        let sections = header.sections();
        let nodes_section = sections[0];
        let names_section = sections[1];

        // Parse nodes
        let nodes_ptr = nodes_section.offset;
        let entry_count = header.entry_count as usize;
        let mut parents = Vec::with_capacity(entry_count);
        let mut name_ids = Vec::with_capacity(entry_count);
        let mut flags = Vec::with_capacity(entry_count);

        for i in 0..entry_count {
            let base = nodes_ptr.checked_add(i.checked_mul(9).ok_or_else(|| PersistError::InvalidStructure("node offset overflow".into()))?).ok_or_else(|| PersistError::InvalidStructure("node offset overflow".into()))?;
            let parent_bytes = data.get(base..base.checked_add(4).ok_or_else(|| PersistError::InvalidStructure("node offset overflow".into()))?).ok_or(PersistError::Truncated)?;
            let name_bytes = data.get(base.checked_add(4).ok_or_else(|| PersistError::InvalidStructure("node offset overflow".into()))?..base.checked_add(8).ok_or_else(|| PersistError::InvalidStructure("node offset overflow".into()))?).ok_or(PersistError::Truncated)?;
            let parent = u32::from_le_bytes(parent_bytes.try_into().map_err(|_| PersistError::Truncated)?);
            let name_id = u32::from_le_bytes(name_bytes.try_into().map_err(|_| PersistError::Truncated)?);
            let flag = *data.get(base.checked_add(8).ok_or_else(|| PersistError::InvalidStructure("node offset overflow".into()))?).ok_or(PersistError::Truncated)?;
            parents.push(NodeId(parent));
            name_ids.push(NameId(name_id));
            flags.push(IndexFlags(flag));
        }

        // Parse names
        let names_ptr = names_section.offset;
        let name_count_bytes = data.get(names_ptr..names_ptr.checked_add(4).ok_or_else(|| PersistError::InvalidStructure("names offset overflow".into()))?).ok_or(PersistError::Truncated)?;
        let name_count = u32::from_le_bytes(name_count_bytes.try_into().map_err(|_| PersistError::Truncated)?) as usize;
        if name_count != header.name_count as usize { return Err(PersistError::InvalidStructure("name_count mismatch".into())); }
        let offsets_ptr = names_ptr.checked_add(4).ok_or_else(|| PersistError::InvalidStructure("names offset overflow".into()))?;
        let mut name_offsets = Vec::with_capacity(name_count);
        for i in 0..name_count {
            let base = offsets_ptr.checked_add(i.checked_mul(4).ok_or_else(|| PersistError::InvalidStructure("name offset overflow".into()))?).ok_or_else(|| PersistError::InvalidStructure("name offset overflow".into()))?;
            let bytes = data.get(base..base.checked_add(4).ok_or_else(|| PersistError::InvalidStructure("name offset overflow".into()))?).ok_or(PersistError::Truncated)?;
            name_offsets.push(u32::from_le_bytes(bytes.try_into().map_err(|_| PersistError::Truncated)?));
        }
        let strings_start = offsets_ptr.checked_add(name_count.checked_mul(4).ok_or_else(|| PersistError::InvalidStructure("name table overflow".into()))?).ok_or_else(|| PersistError::InvalidStructure("name table overflow".into()))?;
        let strings_end = strings_start.checked_add(header.names_bytes as usize).ok_or_else(|| PersistError::InvalidStructure("names data overflow".into()))?;
        let strings = data.get(strings_start..strings_end).ok_or(PersistError::Truncated)?;

        let mut names = Vec::with_capacity(name_count);
        let mut name_to_id = std::collections::HashMap::new();
        for (i, &off) in name_offsets.iter().enumerate() {
            let start = off as usize;
            let end = if i + 1 < name_offsets.len() {
                name_offsets[i + 1] as usize
            } else {
                header.names_bytes as usize
            };
            if start > header.names_bytes as usize || end < start || end > header.names_bytes as usize {
                return Err(PersistError::InvalidNameData("name offset outside string table".into()));
            }
            let name_bytes = strings.get(start..end).ok_or(PersistError::InvalidNameData("truncated name".into()))?;
            let name_str = std::str::from_utf8(name_bytes)
                .map_err(|e| PersistError::InvalidNameData(e.to_string()))?;
            let arc: std::sync::Arc<str> = std::sync::Arc::from(name_str);
            names.push(arc.clone());
            name_to_id.insert(arc, NameId(i as u32));
        }

        let valid_count = parents
            .iter()
            .zip(flags.iter())
            .filter(|(_, f)| !f.is_removed())
            .count() as u32;

        Ok(NameIndex {
            parents,
            name_ids,
            flags,
            names,
            name_to_id,
            valid_count,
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
    use crate::types::{IndexFlags, ROOT_NODE_ID};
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

    #[test]
    fn malformed_index_is_rejected_without_panicking() {
        for data in [&[][..], &b"RFAIDX00"[..], &vec![0u8; 127][..], &vec![0xffu8; 128][..]] {
            let result = IndexHeader::from_bytes(data).and_then(|header| header.validate(data));
            assert!(result.is_err());
        }
    }

    #[test]
    fn oversized_index_counts_are_rejected() {
        let mut data = vec![0u8; HEADER_SIZE];
        data[..8].copy_from_slice(&MAGIC);
        data[8..12].copy_from_slice(&VERSION.to_le_bytes());
        data[12..16].copy_from_slice(&0u32.to_le_bytes());
        data[16..20].copy_from_slice(&(MAX_ENTRIES as u32 + 1).to_le_bytes());
        let header = IndexHeader::from_bytes(&data).unwrap();
        assert!(matches!(header.validate(&data), Err(PersistError::ResourceLimit(_))));
    }
}
