//! Struct-of-arrays entry arena for the S2 virtual-list spike.
//!
//! Reference only: the real arena belongs to `rfa-core` (WP-2). This spike
//! proves the Slint `Model` can read 100k entries from the `rfa-mock` 100k
//! folder without storing a heap object per row.

use std::time::{Duration, Instant};

use rfa_api::{CancelToken, FsBackend, FsError, Kind, ListingSink, Location, Meta, RawEntry, attrs};

pub const KIND_FILE: u8 = 0;
pub const KIND_DIR: u8 = 1;
pub const KIND_SYMLINK: u8 = 2;
pub const KIND_OTHER: u8 = 3;

pub const FLAG_HIDDEN: u8 = 1 << 0;
pub const FLAG_READ_ONLY: u8 = 1 << 1;
pub const FLAG_EXECUTABLE: u8 = 1 << 2;

/// A flat, struct-of-arrays listing of directory entries.
///
/// Per row fixed storage: `name_start` u32 (4 B; `len + 1` offsets) + kind u8 +
/// flags u8 + size u64 + modified_ms i64 = 22 bytes, plus the name bytes in one
/// contiguous UTF-8 buffer.
#[derive(Default)]
pub struct EntryArena {
    names: Vec<u8>,
    /// `name_start[row]..name_start[row + 1]` is row's UTF-8 name.
    name_start: Vec<u32>,
    kind: Vec<u8>,
    flags: Vec<u8>,
    size: Vec<u64>,
    modified_ms: Vec<i64>,
    pending_meta: usize,
}

impl EntryArena {
    /// Empty arena pre-reserved for `rows` entries and `name_bytes` of names.
    /// The reserve is what makes listing allocation-free on the steady path.
    pub fn with_capacity(rows: usize, name_bytes: usize) -> Self {
        let mut name_start = Vec::with_capacity(rows + 1);
        name_start.push(0);
        Self {
            names: Vec::with_capacity(name_bytes),
            name_start,
            kind: Vec::with_capacity(rows),
            flags: Vec::with_capacity(rows),
            size: Vec::with_capacity(rows),
            modified_ms: Vec::with_capacity(rows),
            pending_meta: 0,
        }
    }

    pub fn len(&self) -> usize {
        self.kind.len()
    }

    pub fn is_empty(&self) -> bool {
        self.kind.is_empty()
    }

    /// Number of metadata records still missing (0 after a complete listing).
    pub fn pending_meta(&self) -> usize {
        self.pending_meta
    }

    #[inline]
    pub fn name(&self, row: usize) -> &str {
        let start = self.name_start[row] as usize;
        let end = self.name_start[row + 1] as usize;
        std::str::from_utf8(&self.names[start..end]).unwrap_or("")
    }

    #[inline]
    pub fn kind(&self, row: usize) -> u8 {
        self.kind[row]
    }

    #[inline]
    pub fn flags(&self, row: usize) -> u8 {
        self.flags[row]
    }

    #[inline]
    pub fn size(&self, row: usize) -> u64 {
        self.size[row]
    }

    #[inline]
    pub fn modified_ms(&self, row: usize) -> i64 {
        self.modified_ms[row]
    }

    pub fn is_dir(&self, row: usize) -> bool {
        self.kind[row] == KIND_DIR
    }

    /// Fixed bytes per row (excluding name bytes and allocator slack).
    pub const fn fixed_bytes_per_row() -> usize {
        size_of::<u32>() + size_of::<u8>() + size_of::<u8>() + size_of::<u64>() + size_of::<i64>()
    }

    /// Heap bytes actually owned (capacity-based, includes the trailing sentinel offset).
    pub fn heap_bytes(&self) -> usize {
        self.names.capacity() * size_of::<u8>()
            + self.name_start.capacity() * size_of::<u32>()
            + self.kind.capacity() * size_of::<u8>()
            + self.flags.capacity() * size_of::<u8>()
            + self.size.capacity() * size_of::<u64>()
            + self.modified_ms.capacity() * size_of::<i64>()
    }

    /// Bytes logically used (len-based, excludes growth slack).
    pub fn used_bytes(&self) -> usize {
        self.names.len()
            + self.name_start.len() * size_of::<u32>()
            + self.kind.len()
            + self.flags.len()
            + self.size.len() * size_of::<u64>()
            + self.modified_ms.len() * size_of::<i64>()
    }

    pub fn name_bytes(&self) -> usize {
        self.names.len()
    }

    fn push_entry(&mut self, name: &str, kind: u8) {
        self.names.extend_from_slice(name.as_bytes());
        let end = u32::try_from(self.names.len()).expect("name arena exceeds 4 GiB");
        self.name_start.push(end);
        self.kind.push(kind);
        self.flags.push(0);
        self.size.push(0);
        self.modified_ms.push(0);
    }

    fn set_meta(&mut self, row: usize, meta: &Meta) {
        let kind = match meta.kind {
            Kind::File => KIND_FILE,
            Kind::Dir => KIND_DIR,
            Kind::Symlink => KIND_SYMLINK,
            Kind::Other => KIND_OTHER,
        };
        let mut flags = 0u8;
        if meta.attributes & attrs::HIDDEN != 0 {
            flags |= FLAG_HIDDEN;
        }
        if meta.attributes & attrs::READ_ONLY != 0 {
            flags |= FLAG_READ_ONLY;
        }
        if meta.attributes & attrs::EXECUTABLE != 0 {
            flags |= FLAG_EXECUTABLE;
        }
        self.kind[row] = kind;
        self.flags[row] = flags;
        self.size[row] = meta.size;
        self.modified_ms[row] = meta.modified_ms;
    }
}

impl ListingSink for EntryArena {
    fn batch(&mut self, raw: &[RawEntry<'_>]) {
        for entry in raw {
            let kind = match entry.kind {
                Kind::File => KIND_FILE,
                Kind::Dir => KIND_DIR,
                Kind::Symlink => KIND_SYMLINK,
                Kind::Other => KIND_OTHER,
            };
            // `to_str` succeeds for the mock's valid UTF-8 names (no allocation);
            // invalid bytes are replaced by '?', which keeps the arena copy trivial.
            let name = entry.name.to_str().unwrap_or("?");
            self.push_entry(name, kind);
            self.pending_meta += 1;
        }
    }

    fn metadata(&mut self, index: u32, meta: &Meta) {
        let row = index as usize;
        if row < self.kind.len() {
            self.set_meta(row, meta);
            self.pending_meta = self.pending_meta.saturating_sub(1);
        }
    }
}

/// Timing + arena produced by listing one folder.
pub struct Listed {
    pub arena: EntryArena,
    pub elapsed: Duration,
}

/// Lists `at` from `fs` into a fresh arena pre-reserved for `expected_rows` /
/// `expected_name_bytes`. Pre-reserving is a spike simplification so host tests
/// can assert zero allocator calls during `list`; production `rfa-core` grows
/// the arena in batches instead of trusting a count.
pub fn list_reserved(
    fs: &dyn FsBackend,
    at: &Location,
    expected_rows: usize,
    expected_name_bytes: usize,
) -> Result<Listed, FsError> {
    let mut arena = EntryArena::with_capacity(expected_rows, expected_name_bytes);
    let started = Instant::now();
    fs.list(at, &mut arena, &CancelToken::new())?;
    let elapsed = started.elapsed();
    Ok(Listed { arena, elapsed })
}
