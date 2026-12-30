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
        let mut reader = bytes;
        Self::read(&mut reader).map_err(|_| PersistError::Truncated)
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
        let nodes_size = (self.entry_count as usize).saturating_mul(9); // 4 + 4 + 1
        let nodes_aligned = align_up(nodes_size.min(usize::MAX - SECTION_ALIGN), SECTION_ALIGN);
        let names_offset = nodes_offset.saturating_add(nodes_aligned);
        [
            Section {
                offset: nodes_offset,
                count: self.entry_count as usize,
            },
            Section {
                offset: names_offset,
                count: (self.name_count as usize)
                    .saturating_mul(4)
                    .saturating_add(4)
                    .saturating_add(self.names_bytes as usize),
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
    #[error("Inconsistent index structure: {0}")]
    InvalidStructure(&'static str),
    #[error("Index file too large: {0} bytes")]
    TooLarge(u64),
    #[error("Invalid UTF-8: {0}")]
    Utf8(#[from] std::str::Utf8Error),
}

/// Largest index file that will be read into memory (1 GiB, tens of millions of entries).
pub const MAX_INDEX_BYTES: u64 = 1 << 30;

/// Sections of an index file that passed every structural check.
#[derive(Debug)]
pub(crate) struct Parsed {
    pub header: IndexHeader,
    pub parents: Vec<NodeId>,
    pub name_ids: Vec<NameId>,
    pub flags: Vec<IndexFlags>,
    /// Non-decreasing, in bounds and on `char` boundaries of `strings`.
    pub name_offsets: Vec<u32>,
    pub strings: String,
    pub valid_count: u32,
}

impl Parsed {
    pub fn read_file(path: &Path) -> Result<Self, PersistError> {
        let file = File::open(path)?;
        let len = file.metadata()?.len();
        if len > MAX_INDEX_BYTES {
            return Err(PersistError::TooLarge(len));
        }
        let mut data = Vec::new();
        file.take(MAX_INDEX_BYTES).read_to_end(&mut data)?;
        Self::parse(&data)
    }

    /// Parses untrusted bytes. Header counts are not covered by the checksum, so
    /// every count is proven against the file length before anything is
    /// allocated from it.
    pub fn parse(data: &[u8]) -> Result<Self, PersistError> {
        let header = IndexHeader::from_bytes(data)?;
        header.validate(data)?;

        let entry_count = header.entry_count as u64;
        let name_count = header.name_count as u64;
        let names_bytes = header.names_bytes as u64;
        if entry_count == 0 || name_count == 0 {
            return Err(PersistError::InvalidStructure("missing root entry"));
        }
        if header.root_count != 0 {
            return Err(PersistError::InvalidStructure("unsupported root section"));
        }

        // u64 arithmetic on u32 inputs cannot overflow.
        let align = |v: u64| v.div_ceil(SECTION_ALIGN as u64) * SECTION_ALIGN as u64;
        let nodes_start = HEADER_SIZE as u64;
        let names_start = nodes_start + align(entry_count * 9);
        let strings_start = names_start + 4 + name_count * 4;
        let strings_end = strings_start + names_bytes;
        let file_end = align(strings_end) + 4;
        if (data.len() as u64) < file_end {
            return Err(PersistError::Truncated);
        }
        if data.len() as u64 != file_end {
            return Err(PersistError::InvalidStructure("unexpected trailing data"));
        }
        // All offsets are now <= data.len(), so they fit in usize.
        let range = |start: u64, end: u64| {
            data.get(start as usize..end as usize)
                .ok_or(PersistError::Truncated)
        };

        if read_u32(range(names_start, names_start + 4)?)? as u64 != name_count {
            return Err(PersistError::InvalidStructure("name count mismatch"));
        }
        if read_u32(range(file_end - 4, file_end)?)? != 0 {
            return Err(PersistError::InvalidStructure("unsupported root section"));
        }

        let strings = std::str::from_utf8(range(strings_start, strings_end)?)?;
        // File names cannot contain NUL and the writer pads with zeros, so this
        // catches a `names_bytes` that was shifted within the alignment padding.
        if strings.contains('\0') || range(strings_end, file_end - 4)?.iter().any(|&b| b != 0) {
            return Err(PersistError::InvalidStructure("bad name table length"));
        }
        let mut name_offsets = Vec::with_capacity(header.name_count as usize);
        let mut previous = 0u32;
        for (i, chunk) in range(names_start + 4, strings_start)?
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
        {
            let off = read_u32(chunk)?;
            if (i == 0 && off != 0) || off < previous || !strings.is_char_boundary(off as usize) {
                return Err(PersistError::InvalidNameData(format!(
                    "bad offset {off} for name {i}"
                )));
            }
            previous = off;
            name_offsets.push(off);
        }

        let count = header.entry_count as usize;
        let mut parents = Vec::with_capacity(count);
        let mut name_ids = Vec::with_capacity(count);
        let mut flags = Vec::with_capacity(count);
        let mut valid_count = 0u32;
        for (i, node) in range(nodes_start, nodes_start + entry_count * 9)?
            .as_chunks::<9>()
            .0
            .iter()
            .enumerate()
        {
            let (Some(parent), Some(name_id), Some(&flag)) =
                (node.get(0..4), node.get(4..8), node.get(8))
            else {
                return Err(PersistError::Truncated);
            };
            let parent = read_u32(parent)?;
            let name_id = read_u32(name_id)?;
            // Parents precede children, so path walks always terminate.
            // `u32::MAX` marks a child orphaned by compaction.
            let ok = if i == 0 {
                parent == 0 && name_id == u32::MAX
            } else {
                (parent == u32::MAX || (parent as usize) < i) && name_id < header.name_count
            };
            if !ok {
                return Err(PersistError::InvalidStructure("bad node reference"));
            }
            let flag = IndexFlags(flag);
            if !flag.is_removed() {
                valid_count += 1;
            }
            parents.push(NodeId(parent));
            name_ids.push(NameId(name_id));
            flags.push(flag);
        }

        let strings = strings.to_owned();
        Ok(Self {
            header,
            parents,
            name_ids,
            flags,
            name_offsets,
            strings,
            valid_count,
        })
    }
}

fn read_u32(bytes: &[u8]) -> Result<u32, PersistError> {
    bytes
        .try_into()
        .map(u32::from_le_bytes)
        .map_err(|_| PersistError::Truncated)
}

/// Handles saving and loading the index to/from disk.
pub struct IndexPersistence;

impl IndexPersistence {
    /// Saves the index, replacing `path` only once the new file is durable.
    pub fn save(index: &NameIndex, path: &Path) -> Result<(), PersistError> {
        let mut tmp = path.as_os_str().to_owned();
        tmp.push(".tmp");
        let tmp = std::path::PathBuf::from(tmp);
        let result = Self::write_to(index, &tmp)
            .and_then(|()| std::fs::rename(&tmp, path).map_err(PersistError::from));
        if result.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        result
    }

    fn write_to(index: &NameIndex, path: &Path) -> Result<(), PersistError> {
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
        writer.get_ref().sync_all()?;
        Ok(())
    }

    /// Loads the index from a file.
    pub fn load(path: &Path) -> Result<NameIndex, PersistError> {
        let parsed = Parsed::read_file(path)?;

        let mut names = Vec::with_capacity(parsed.name_offsets.len());
        let mut name_to_id = std::collections::HashMap::new();
        let ends = parsed
            .name_offsets
            .iter()
            .skip(1)
            .map(|&o| o as usize)
            .chain(std::iter::once(parsed.strings.len()));
        for (i, (&start, end)) in parsed.name_offsets.iter().zip(ends).enumerate() {
            let name = parsed
                .strings
                .get(start as usize..end)
                .ok_or(PersistError::InvalidStructure("bad name range"))?;
            let arc: std::sync::Arc<str> = std::sync::Arc::from(name);
            names.push(arc.clone());
            name_to_id.insert(arc, NameId(i as u32));
        }

        Ok(NameIndex {
            parents: parsed.parents,
            name_ids: parsed.name_ids,
            flags: parsed.flags,
            names,
            name_to_id,
            valid_count: parsed.valid_count,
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

    fn sample_bytes() -> Vec<u8> {
        let dir = tempdir().unwrap();
        let path = dir.path().join("i");
        let mut idx = NameIndex::new();
        let a_id = idx.intern_name("\u{e9}t\u{e9}");
        let b_id = idx.intern_name("b");
        let a = idx.add_node(ROOT_NODE_ID, a_id, IndexFlags::IS_DIR);
        idx.add_node(a, b_id, IndexFlags::default());
        idx.save(&path).unwrap();
        assert!(!dir.path().join("i.tmp").exists());
        std::fs::read(path).unwrap()
    }

    /// Re-signs the body so that structural checks, not the checksum, are tested.
    fn reseal(mut data: Vec<u8>) -> Vec<u8> {
        if data.len() >= HEADER_SIZE {
            let sum = xxh64(&data[60..], 0);
            data[52..60].copy_from_slice(&sum.to_le_bytes());
        }
        data
    }

    fn patched(offset: usize, value: u32) -> Vec<u8> {
        let mut data = sample_bytes();
        data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        reseal(data)
    }

    // Header field offsets.
    const VERSION_AT: usize = 8;
    const ENTRY_COUNT_AT: usize = 16;
    const NAME_COUNT_AT: usize = 24;
    const NAMES_BYTES_AT: usize = 28;
    const ROOT_COUNT_AT: usize = 32;

    #[test]
    fn truncation_at_every_length_is_an_error() {
        let data = sample_bytes();
        assert!(Parsed::parse(&data).is_ok());
        for len in 0..data.len() {
            assert!(Parsed::parse(&data[..len]).is_err(), "len {len}");
            assert!(
                Parsed::parse(&reseal(data[..len].to_vec())).is_err(),
                "resealed len {len}"
            );
        }
    }

    #[test]
    fn bad_magic_version_and_checksum() {
        let mut data = sample_bytes();
        data[0] ^= 1;
        assert!(matches!(
            Parsed::parse(&data),
            Err(PersistError::InvalidMagic)
        ));
        assert!(matches!(
            Parsed::parse(&patched(VERSION_AT, 9)),
            Err(PersistError::UnsupportedVersion(9))
        ));
        let mut data = sample_bytes();
        *data.last_mut().unwrap() ^= 1;
        assert!(matches!(
            Parsed::parse(&data),
            Err(PersistError::ChecksumMismatch)
        ));
    }

    #[test]
    fn hostile_header_counts() {
        for at in [ENTRY_COUNT_AT, NAME_COUNT_AT, NAMES_BYTES_AT, ROOT_COUNT_AT] {
            for value in [0, 1, 2, 7, 1000, u32::MAX / 4, u32::MAX] {
                let original = sample_bytes();
                if original[at..at + 4] == value.to_le_bytes() {
                    continue;
                }
                assert!(
                    Parsed::parse(&patched(at, value)).is_err(),
                    "field {at} = {value}"
                );
            }
        }
    }

    #[test]
    fn bad_node_and_name_references() {
        let node1 = HEADER_SIZE + 9;
        // Self-parent and forward parent would loop forever in `path`.
        assert!(Parsed::parse(&patched(node1, 1)).is_err());
        assert!(Parsed::parse(&patched(node1, 2)).is_err());
        assert!(Parsed::parse(&patched(node1 + 4, 99)).is_err());
        // Name offsets: out of order, out of bounds and inside a UTF-8 sequence.
        let offsets = HEADER_SIZE + 32 + 4;
        for value in [u32::MAX, 4, 1] {
            assert!(
                Parsed::parse(&patched(offsets + 8, value)).is_err(),
                "offset {value}"
            );
        }
    }

    #[test]
    fn random_and_mutated_input_never_panics() {
        let base = sample_bytes();
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for _ in 0..20_000 {
            let mut data = base.clone();
            for _ in 0..1 + next() % 8 {
                let at = next() as usize % data.len();
                data[at] = next() as u8;
            }
            let _ = Parsed::parse(&reseal(data));
            let junk: Vec<u8> = (0..next() % 300).map(|_| next() as u8).collect();
            let _ = Parsed::parse(&junk);
        }
    }

    #[test]
    fn compact_after_reload_keeps_orphans_safe() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("i");
        let mut idx = NameIndex::new();
        let a_id = idx.intern_name("a");
        let a = idx.add_node(ROOT_NODE_ID, a_id, IndexFlags::IS_DIR);
        idx.add_node(a, a_id, IndexFlags::default());
        idx.remove_node(a);
        idx.compact();
        idx.save(&path).unwrap();
        let mut loaded = NameIndex::load(&path).unwrap();
        let x = loaded.intern_name("x");
        let x = loaded.add_node(ROOT_NODE_ID, x, IndexFlags::default());
        loaded.remove_node(x);
        loaded.compact();
        assert_eq!(loaded.len(), 2);
    }
}
