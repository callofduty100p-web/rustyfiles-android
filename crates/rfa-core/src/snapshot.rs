//! Snapshot persistence: last listing per path as an mmap-friendly file.
//!
//! File layout (`RFASNP01`, version 1), all integers little-endian:
//!
//! - 128-byte header: magic `RFASNP01`, version, flags, entry count, name bytes,
//!   MIME count, reserved, location hash, payload FNV-1a checksum, and ten
//!   `u64` section offsets (names blob, name lengths, kind/flags, sizes,
//!   modified ms, created ms, attributes, MIME ids, MIME table, permutation).
//! - Every section starts on an 8-byte boundary; fixed-width columns are
//!   contiguous arrays, so a crate allowed `unsafe` (for example `rfa-fs` or
//!   `rfa-index`) can `mmap` the file read-only and borrow the columns without
//!   parsing. `rfa-core` forbids `unsafe` and memmap constructors are unsafe,
//!   so it reads the file with `std::fs` and decodes the same byte slices via
//!   [`decode_snapshot`] (a future mmap wrapper can pass its mapped slice there
//!   directly).
//!
//! [`SnapshotCache`] keeps snapshots under a directory with a byte bound and
//! LRU eviction, and implements [`ReleasableCache`] so a low-memory event
//! removes every snapshot file.

use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use rfa_api::{FsError, Location, Meta, SmallText};

use crate::arena::{EntryArena, MIME_NONE, decode_kind};
use crate::memory::ReleasableCache;

/// Magic bytes at the start of every snapshot.
pub const SNAPSHOT_MAGIC: [u8; 8] = *b"RFASNP01";
/// Snapshot format version understood by this build.
pub const SNAPSHOT_VERSION: u32 = 1;
/// Fixed header size in bytes.
pub const SNAPSHOT_HEADER_SIZE: usize = 128;
const HASH_OFF: usize = 32;
const CHECKSUM_OFF: usize = 40;
const OFFSETS_OFF: usize = 48;
const SECTION_COUNT: usize = 10;
const SECTION_ALIGN: usize = 8;
const MIME_RECORD_SIZE: usize = 33;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SnapshotError {
    InvalidMagic,
    UnsupportedVersion(u32),
    UnsupportedFlags(u32),
    Truncated,
    ChecksumMismatch,
    LocationMismatch,
    InvalidUtf8,
    InvalidSection,
    InvalidKindFlags(u8),
    InvalidMime,
    InvalidPermutation,
    TooLarge,
}

impl fmt::Display for SnapshotError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidMagic => f.write_str("not an rfa-core snapshot"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported snapshot version {v}"),
            Self::UnsupportedFlags(v) => write!(f, "unsupported snapshot flags {v:#x}"),
            Self::Truncated => f.write_str("truncated snapshot"),
            Self::ChecksumMismatch => f.write_str("snapshot checksum mismatch"),
            Self::LocationMismatch => f.write_str("snapshot belongs to a different location"),
            Self::InvalidUtf8 => f.write_str("snapshot contains invalid UTF-8"),
            Self::InvalidSection => f.write_str("snapshot section out of bounds"),
            Self::InvalidKindFlags(v) => write!(f, "invalid snapshot kind/flags byte {v:#x}"),
            Self::InvalidMime => f.write_str("snapshot MIME id out of range"),
            Self::InvalidPermutation => f.write_str("snapshot permutation is not a permutation"),
            Self::TooLarge => f.write_str("snapshot exceeds u32 limits"),
        }
    }
}

impl std::error::Error for SnapshotError {}

fn fnv1a64(data: &[u8]) -> u64 {
    let mut hash = 0xCBF2_9CE4_8422_2325u64;
    for &byte in data {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
    }
    hash
}

fn location_hash(location: &Location) -> u64 {
    let mut hash = 0xCBF2_9CE4_8422_2325u64;
    for byte in location.backend.0.to_le_bytes() {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
    }
    for byte in location.path.to_string_lossy().as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
    }
    hash
}

fn write_u32(buf: &mut [u8], offset: usize, value: u32) {
    buf[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn write_u64(buf: &mut [u8], offset: usize, value: u64) {
    buf[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, SnapshotError> {
    let slice = bytes
        .get(offset..offset + 4)
        .ok_or(SnapshotError::Truncated)?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_u64(bytes: &[u8], offset: usize) -> Result<u64, SnapshotError> {
    let slice = bytes
        .get(offset..offset + 8)
        .ok_or(SnapshotError::Truncated)?;
    let mut array = [0u8; 8];
    array.copy_from_slice(slice);
    Ok(u64::from_le_bytes(array))
}

fn read_i64(bytes: &[u8], offset: usize) -> Result<i64, SnapshotError> {
    Ok(read_u64(bytes, offset)? as i64)
}

fn pad_align(buf: &mut Vec<u8>, align: usize) {
    while !buf.len().is_multiple_of(align) {
        buf.push(0);
    }
}

/// Encode `arena` into snapshot bytes bound to `location`. Pure function, no
/// filesystem access; safe to use in tests and for mmap-writer crates.
pub fn encode_snapshot(arena: &EntryArena, location: &Location) -> Result<Vec<u8>, SnapshotError> {
    let entry_count = u32::try_from(arena.len()).map_err(|_| SnapshotError::TooLarge)?;
    let names = arena.names_blob();
    let name_bytes = u32::try_from(names.len()).map_err(|_| SnapshotError::TooLarge)?;
    let mime_table = arena.mime_table_raw();
    let mime_count = u32::try_from(mime_table.len()).map_err(|_| SnapshotError::TooLarge)?;

    let mut bytes = vec![0u8; SNAPSHOT_HEADER_SIZE];
    bytes[..8].copy_from_slice(&SNAPSHOT_MAGIC);
    write_u32(&mut bytes, 8, SNAPSHOT_VERSION);
    write_u32(&mut bytes, 12, 0); // flags
    write_u32(&mut bytes, 16, entry_count);
    write_u32(&mut bytes, 20, name_bytes);
    write_u32(&mut bytes, 24, mime_count);
    write_u32(&mut bytes, 28, 0); // reserved
    write_u64(&mut bytes, HASH_OFF, location_hash(location));
    let mut offsets = [0u64; SECTION_COUNT];

    // S0: names blob
    pad_align(&mut bytes, SECTION_ALIGN);
    offsets[0] = bytes.len() as u64;
    bytes.extend_from_slice(names);

    // S1: name lengths (u32 each)
    pad_align(&mut bytes, SECTION_ALIGN);
    offsets[1] = bytes.len() as u64;
    for &len in arena.name_lengths() {
        bytes.extend_from_slice(&len.to_le_bytes());
    }

    // S2: kind/flags (u8 each)
    pad_align(&mut bytes, SECTION_ALIGN);
    offsets[2] = bytes.len() as u64;
    bytes.extend_from_slice(arena.kind_flags_raw());

    // S3: sizes (u64 each)
    pad_align(&mut bytes, SECTION_ALIGN);
    offsets[3] = bytes.len() as u64;
    for &size in arena.sizes_raw() {
        bytes.extend_from_slice(&size.to_le_bytes());
    }

    // S4: modified ms (i64 each)
    pad_align(&mut bytes, SECTION_ALIGN);
    offsets[4] = bytes.len() as u64;
    for index in 0..arena.len() {
        bytes.extend_from_slice(&arena.modified_raw(index).to_le_bytes());
    }

    // S5: created ms (i64 each)
    pad_align(&mut bytes, SECTION_ALIGN);
    offsets[5] = bytes.len() as u64;
    for index in 0..arena.len() {
        bytes.extend_from_slice(&arena.created_raw(index).to_le_bytes());
    }

    // S6: attributes (u32 each)
    pad_align(&mut bytes, SECTION_ALIGN);
    offsets[6] = bytes.len() as u64;
    for index in 0..arena.len() {
        bytes.extend_from_slice(&arena.attrs_raw(index).to_le_bytes());
    }

    // S7: MIME ids (u8 each)
    pad_align(&mut bytes, SECTION_ALIGN);
    offsets[7] = bytes.len() as u64;
    for index in 0..arena.len() {
        bytes.push(arena.mime_id_raw(index));
    }

    // S8: MIME table (33-byte records: len u8 + 32 zero-padded bytes)
    pad_align(&mut bytes, SECTION_ALIGN);
    offsets[8] = bytes.len() as u64;
    for mime in mime_table {
        let text = mime.as_str();
        let mut record = [0u8; MIME_RECORD_SIZE];
        record[0] = text.len() as u8;
        record[1..1 + text.len()].copy_from_slice(text.as_bytes());
        bytes.extend_from_slice(&record);
    }

    // S9: sort permutation (u32 each)
    pad_align(&mut bytes, SECTION_ALIGN);
    offsets[9] = bytes.len() as u64;
    for &index in arena.perm_raw() {
        bytes.extend_from_slice(&index.to_le_bytes());
    }

    for (slot, offset) in offsets.iter().enumerate() {
        write_u64(&mut bytes, OFFSETS_OFF + slot * 8, *offset);
    }
    let checksum = fnv1a64(&bytes[SNAPSHOT_HEADER_SIZE..]);
    write_u64(&mut bytes, CHECKSUM_OFF, checksum);
    Ok(bytes)
}

fn section(bytes: &[u8], offset: u64, len: usize) -> Result<&[u8], SnapshotError> {
    let start = usize::try_from(offset).map_err(|_| SnapshotError::InvalidSection)?;
    let end = start
        .checked_add(len)
        .ok_or(SnapshotError::InvalidSection)?;
    if start < SNAPSHOT_HEADER_SIZE || !start.is_multiple_of(SECTION_ALIGN) || end > bytes.len() {
        return Err(SnapshotError::InvalidSection);
    }
    Ok(&bytes[start..end])
}

/// Decode snapshot bytes (for example a file read or a future read-only mmap
/// slice) back into an [`EntryArena`], validating checksum, location, UTF-8,
/// section bounds, MIME ids and permutation.
pub fn decode_snapshot(bytes: &[u8], location: &Location) -> Result<EntryArena, SnapshotError> {
    if bytes.len() < SNAPSHOT_HEADER_SIZE {
        return Err(SnapshotError::Truncated);
    }
    if bytes[..8] != SNAPSHOT_MAGIC {
        return Err(SnapshotError::InvalidMagic);
    }
    let version = read_u32(bytes, 8)?;
    if version != SNAPSHOT_VERSION {
        return Err(SnapshotError::UnsupportedVersion(version));
    }
    let flags = read_u32(bytes, 12)?;
    if flags != 0 {
        return Err(SnapshotError::UnsupportedFlags(flags));
    }
    let stored_hash = read_u64(bytes, HASH_OFF)?;
    if stored_hash != location_hash(location) {
        return Err(SnapshotError::LocationMismatch);
    }
    let checksum = read_u64(bytes, CHECKSUM_OFF)?;
    let actual_checksum = fnv1a64(&bytes[SNAPSHOT_HEADER_SIZE..]);
    if checksum != actual_checksum {
        return Err(SnapshotError::ChecksumMismatch);
    }
    let n = read_u32(bytes, 16)? as usize;
    let name_bytes_len = read_u32(bytes, 20)? as usize;
    let mime_count = read_u32(bytes, 24)? as usize;
    if mime_count > 255 {
        return Err(SnapshotError::InvalidMime);
    }
    let mut offsets = [0u64; SECTION_COUNT];
    for (slot, offset) in offsets.iter_mut().enumerate() {
        *offset = read_u64(bytes, OFFSETS_OFF + slot * 8)?;
    }
    let names = section(bytes, offsets[0], name_bytes_len)?;
    let name_lens_raw = section(
        bytes,
        offsets[1],
        n.checked_mul(4).ok_or(SnapshotError::InvalidSection)?,
    )?;
    let kind_flags_raw = section(bytes, offsets[2], n)?;
    let sizes_raw = section(
        bytes,
        offsets[3],
        n.checked_mul(8).ok_or(SnapshotError::InvalidSection)?,
    )?;
    let modified_raw = section(
        bytes,
        offsets[4],
        n.checked_mul(8).ok_or(SnapshotError::InvalidSection)?,
    )?;
    let created_raw = section(
        bytes,
        offsets[5],
        n.checked_mul(8).ok_or(SnapshotError::InvalidSection)?,
    )?;
    let attrs_raw = section(
        bytes,
        offsets[6],
        n.checked_mul(4).ok_or(SnapshotError::InvalidSection)?,
    )?;
    let mime_ids_raw = section(bytes, offsets[7], n)?;
    let mime_records = section(
        bytes,
        offsets[8],
        mime_count
            .checked_mul(MIME_RECORD_SIZE)
            .ok_or(SnapshotError::InvalidSection)?,
    )?;
    let perm_raw = section(
        bytes,
        offsets[9],
        n.checked_mul(4).ok_or(SnapshotError::InvalidSection)?,
    )?;

    let mut mime_table = Vec::with_capacity(mime_count);
    for record in mime_records.as_chunks::<MIME_RECORD_SIZE>().0 {
        let len = record[0] as usize;
        if len > 32 {
            return Err(SnapshotError::InvalidMime);
        }
        let text =
            std::str::from_utf8(&record[1..1 + len]).map_err(|_| SnapshotError::InvalidUtf8)?;
        let small = SmallText::new(text).ok_or(SnapshotError::InvalidMime)?;
        mime_table.push(small);
    }

    let mut arena = EntryArena::with_capacity(n, name_bytes_len);
    let mut name_offset = 0usize;
    for index in 0..n {
        let len = read_u32(name_lens_raw, index * 4)? as usize;
        let end = name_offset
            .checked_add(len)
            .ok_or(SnapshotError::InvalidSection)?;
        if end > names.len() {
            return Err(SnapshotError::InvalidSection);
        }
        let name = std::str::from_utf8(&names[name_offset..end])
            .map_err(|_| SnapshotError::InvalidUtf8)?;
        name_offset = end;
        let flags = kind_flags_raw[index];
        if flags & !0x0F != 0 {
            return Err(SnapshotError::InvalidKindFlags(flags));
        }
        let kind = decode_kind(flags);
        let lossy = flags & 0x04 != 0;
        let has_meta = flags & 0x08 != 0;
        let id = arena
            .push_str_internal(name, kind, lossy)
            .ok_or(SnapshotError::InvalidSection)?;
        if has_meta {
            let size = read_u64(sizes_raw, index * 8)?;
            let modified_ms = read_i64(modified_raw, index * 8)?;
            let created_ms = read_i64(created_raw, index * 8)?;
            let attributes = read_u32(attrs_raw, index * 4)?;
            let mime_id = mime_ids_raw[index];
            let mime = if mime_id == MIME_NONE {
                None
            } else {
                Some(
                    *mime_table
                        .get(mime_id as usize)
                        .ok_or(SnapshotError::InvalidMime)?,
                )
            };
            let meta = Meta {
                kind,
                size,
                modified_ms,
                created_ms,
                attributes,
                mime,
            };
            arena.set_meta(id, &meta);
        } else if mime_ids_raw[index] != MIME_NONE {
            return Err(SnapshotError::InvalidMime);
        }
    }
    if name_offset != names.len() {
        return Err(SnapshotError::InvalidSection);
    }

    let mut perm = Vec::with_capacity(n);
    let mut seen = vec![false; n];
    for rank in 0..n {
        let value = read_u32(perm_raw, rank * 4)?;
        let idx = value as usize;
        if idx >= n || seen[idx] {
            return Err(SnapshotError::InvalidPermutation);
        }
        seen[idx] = true;
        perm.push(value);
    }
    arena.set_perm_raw(perm);
    Ok(arena)
}

// --- file cache -----------------------------------------------------------

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn snapshot_file_name(location: &Location) -> String {
    format!(
        "snap-{:04x}-{:016x}.rfsnap",
        location.backend.0,
        location_hash(location)
    )
}

struct CacheEntry {
    bytes: u64,
    last_used: u64,
}

#[derive(Default)]
struct CacheInner {
    entries: HashMap<Location, CacheEntry>,
    total_bytes: u64,
    clock: u64,
}

impl CacheInner {
    fn touch(&mut self, location: Location, bytes: u64) -> u64 {
        self.clock = self.clock.wrapping_add(1);
        let stamp = self.clock;
        if let Some(entry) = self.entries.get_mut(&location) {
            self.total_bytes = self.total_bytes.saturating_sub(entry.bytes);
            entry.bytes = bytes;
            entry.last_used = stamp;
        } else {
            self.entries.insert(
                location,
                CacheEntry {
                    bytes,
                    last_used: stamp,
                },
            );
        }
        self.total_bytes = self.total_bytes.saturating_add(bytes);
        stamp
    }

    fn remove_index(&mut self, location: &Location, dir: &Path) -> u64 {
        if let Some(entry) = self.entries.remove(location) {
            self.total_bytes = self.total_bytes.saturating_sub(entry.bytes);
            let path = dir.join(snapshot_file_name(location));
            if fs::remove_file(path).is_ok() {
                entry.bytes
            } else {
                0
            }
        } else {
            0
        }
    }
}

/// Bounded on-disk snapshot cache with LRU eviction and low-memory release.
pub struct SnapshotCache {
    dir: PathBuf,
    max_bytes: u64,
    inner: Mutex<CacheInner>,
}

impl SnapshotCache {
    pub fn new(dir: impl Into<PathBuf>, max_bytes: u64) -> Self {
        Self {
            dir: dir.into(),
            max_bytes,
            inner: Mutex::new(CacheInner::default()),
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn max_bytes(&self) -> u64 {
        self.max_bytes
    }

    /// Total bytes of snapshots indexed in this process.
    pub fn cached_bytes(&self) -> u64 {
        self.inner
            .lock()
            .map(|inner| inner.total_bytes)
            .unwrap_or(0)
    }

    pub fn cached_count(&self) -> usize {
        self.inner
            .lock()
            .map(|inner| inner.entries.len())
            .unwrap_or(0)
    }

    fn evict_overflow_locked(&self, inner: &mut CacheInner, keep: Option<&Location>) {
        while inner.total_bytes > self.max_bytes && !inner.entries.is_empty() {
            let victim = inner
                .entries
                .iter()
                .filter(|(location, _)| keep.is_none_or(|keep| *location != keep))
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(location, _)| location.clone())
                .or_else(|| {
                    // Everything is `keep`: only evict it if it alone breaks the bound.
                    if inner.total_bytes > self.max_bytes {
                        inner
                            .entries
                            .iter()
                            .min_by_key(|(_, entry)| entry.last_used)
                            .map(|(location, _)| location.clone())
                    } else {
                        None
                    }
                });
            let Some(victim) = victim else {
                break;
            };
            let removed = inner.remove_index(&victim, &self.dir);
            let _ = removed;
        }
    }

    /// Save the listing for `location` as a snapshot file, then evict the
    /// least-recently-used snapshots until the byte bound holds. Returns the
    /// snapshot file size, or `0` when it exceeds `max_bytes` and was not kept.
    pub fn save(&self, location: &Location, arena: &EntryArena) -> Result<u64, FsError> {
        let bytes = encode_snapshot(arena, location)
            .map_err(|error| FsError::Other(error.to_string().into()))?;
        let size = bytes.len() as u64;
        let file_name = snapshot_file_name(location);
        let target = self.dir.join(&file_name);
        if size > self.max_bytes {
            if let Ok(mut inner) = self.inner.lock() {
                inner.remove_index(location, &self.dir);
            }
            let _ = fs::remove_file(&target);
            return Ok(0);
        }
        fs::create_dir_all(&self.dir)?;
        let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let temp = self.dir.join(format!(
            ".{file_name}.{}.{}.tmp",
            std::process::id(),
            counter
        ));
        fs::write(&temp, &bytes)?;
        if target.exists() {
            let _ = fs::remove_file(&target);
        }
        if let Err(error) = fs::rename(&temp, &target) {
            let _ = fs::remove_file(&temp);
            return Err(error.into());
        }
        if let Ok(mut inner) = self.inner.lock() {
            inner.touch(location.clone(), size);
            self.evict_overflow_locked(&mut inner, Some(location));
        }
        Ok(size)
    }

    /// Load a snapshot for `location` into a fresh arena. Works across process
    /// restarts (the file name is derived from the location, not from the index).
    /// Missing or corrupt files return `None` (corrupt files are removed).
    pub fn load(&self, location: &Location) -> Option<EntryArena> {
        let path = self.dir.join(snapshot_file_name(location));
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(_) => {
                if let Ok(mut inner) = self.inner.lock()
                    && let Some(entry) = inner.entries.remove(location)
                {
                    inner.total_bytes = inner.total_bytes.saturating_sub(entry.bytes);
                }
                return None;
            }
        };
        match decode_snapshot(&bytes, location) {
            Ok(arena) => {
                let size = bytes.len() as u64;
                if let Ok(mut inner) = self.inner.lock() {
                    inner.touch(location.clone(), size);
                    self.evict_overflow_locked(&mut inner, None);
                }
                Some(arena)
            }
            Err(_) => {
                let _ = fs::remove_file(&path);
                if let Ok(mut inner) = self.inner.lock()
                    && let Some(entry) = inner.entries.remove(location)
                {
                    inner.total_bytes = inner.total_bytes.saturating_sub(entry.bytes);
                }
                None
            }
        }
    }

    /// Remove the snapshot for one location.
    pub fn remove(&self, location: &Location) -> u64 {
        self.inner
            .lock()
            .map(|mut inner| inner.remove_index(location, &self.dir))
            .unwrap_or(0)
    }

    /// Remove every snapshot file (indexed or left from an earlier process) and
    /// return the bytes released.
    pub fn release_all(&self) -> usize {
        let mut freed: u64 = 0;
        if let Ok(mut inner) = self.inner.lock() {
            let entries: Vec<(Location, CacheEntry)> = inner.entries.drain().collect();
            inner.total_bytes = 0;
            for (location, entry) in entries {
                let path = self.dir.join(snapshot_file_name(&location));
                if fs::remove_file(path).is_ok() {
                    freed = freed.saturating_add(entry.bytes);
                }
            }
        }
        if let Ok(read_dir) = fs::read_dir(&self.dir) {
            for entry in read_dir.flatten() {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if name.starts_with("snap-") && name.ends_with(".rfsnap") {
                    let len = entry.metadata().map(|meta| meta.len()).unwrap_or(0);
                    if fs::remove_file(entry.path()).is_ok() {
                        freed = freed.saturating_add(len);
                    }
                }
            }
        }
        usize::try_from(freed).unwrap_or(usize::MAX)
    }
}

impl ReleasableCache for SnapshotCache {
    fn cached_bytes(&self) -> usize {
        usize::try_from(self.cached_bytes()).unwrap_or(usize::MAX)
    }

    fn release(&self) -> usize {
        self.release_all()
    }
}
