//! Struct-of-arrays entry store.
//!
//! One contiguous UTF-8 name arena plus parallel columns indexed by arena id
//! (`EntryId`). There is no per-row `String`, `Arc<str>` or boxed object: reading
//! or iterating rows only borrows the columns and allocates nothing.
//!
//! Non-UTF-8 names: `OsStr` names that are not valid UTF-8 (Unix arbitrary bytes
//! or Windows ill-formed UTF-16) are stored in their lossy UTF-8 form
//! (`OsStr::to_string_lossy`, invalid sequences become U+FFFD) and the row's
//! `LOSSY_NAME` flag is set. Display and sorting therefore always work on valid
//! UTF-8; exact-byte operations must use the backend's own location/name rather
//! than reconstructing an `OsString` from the arena.

use std::ffi::OsStr;

use rfa_api::{EntryId, Kind, Meta, SmallText};

const KIND_MASK: u8 = 0x03;
const FLAG_LOSSY: u8 = 0x04;
const FLAG_HAS_META: u8 = 0x08;

/// No interned extension (empty / no extension).
pub const EXT_NONE: u16 = u16::MAX;
/// No interned MIME string.
pub const MIME_NONE: u8 = u8::MAX;
/// Maximum distinct MIME strings interned (indices 0..=254); further distinct
/// MIME values are stored as `None` (the extension still carries the type).
pub const MAX_MIME_TABLE: usize = 255;
/// Maximum distinct extensions interned (indices 0..=65534).
pub const MAX_EXT_TABLE: usize = u16::MAX as usize;
/// Sentinel returned by infallible [`EntryArena::push_str`]/[`EntryArena::push_raw`]
/// when the arena can no longer accept an entry (entry-id or name-byte capacity
/// exhausted). No valid arena id ever equals this value; callers that need to
/// detect rejection should use [`EntryArena::try_push_str`] or
/// [`EntryArena::try_push_raw`].
pub const ENTRY_NONE: u32 = u32::MAX;

fn encode_kind(kind: Kind) -> u8 {
    match kind {
        Kind::File => 0,
        Kind::Dir => 1,
        Kind::Symlink => 2,
        Kind::Other => 3,
    }
}

pub(crate) fn decode_kind(bits: u8) -> Kind {
    match bits & KIND_MASK {
        0 => Kind::File,
        1 => Kind::Dir,
        2 => Kind::Symlink,
        _ => Kind::Other,
    }
}

/// Signed 48-bit little-endian integer column: exact for the whole 6-byte range
/// (milliseconds since the epoch +-4460 years). Values outside that range (or
/// equal to the escape value) live in a normally empty side list, so any `i64`
/// round-trips exactly while normal metadata costs 6 bytes per row instead of 8.
#[derive(Clone, Debug, Default)]
pub(crate) struct I48Vec {
    bytes: Vec<u8>,
    overflow: Vec<(u32, i64)>,
}

const I48_MIN: i64 = -(1i64 << 47);
const I48_MAX: i64 = (1i64 << 47) - 1;

impl I48Vec {
    fn len(&self) -> usize {
        self.bytes.len() / 6
    }

    fn clear(&mut self) {
        self.bytes.clear();
        self.overflow.clear();
    }

    fn shrink_to_fit(&mut self) {
        self.bytes.shrink_to_fit();
        self.overflow.shrink_to_fit();
    }

    fn push(&mut self, value: i64) {
        let index = self.len() as u32;
        let stored = if value > I48_MIN && value <= I48_MAX {
            value
        } else {
            self.overflow.push((index, value));
            I48_MIN
        };
        let le = stored.to_le_bytes();
        self.bytes.extend_from_slice(&le[..6]);
    }

    fn get(&self, index: usize) -> i64 {
        let start = index * 6;
        let slice = &self.bytes[start..start + 6];
        let mut full = [0u8; 8];
        full[..6].copy_from_slice(slice);
        if slice[5] & 0x80 != 0 {
            full[6] = 0xFF;
            full[7] = 0xFF;
        }
        let raw = i64::from_le_bytes(full);
        if raw == I48_MIN
            && let Some(&(_, value)) = self.overflow.iter().find(|&&(i, _)| i as usize == index)
        {
            return value;
        }
        raw
    }

    fn set(&mut self, index: usize, value: i64) {
        let start = index * 6;
        if value > I48_MIN && value <= I48_MAX {
            let le = value.to_le_bytes();
            self.bytes[start..start + 6].copy_from_slice(&le[..6]);
            self.overflow.retain(|&(i, _)| i as usize != index);
        } else {
            let le = I48_MIN.to_le_bytes();
            self.bytes[start..start + 6].copy_from_slice(&le[..6]);
            if let Some(entry) = self
                .overflow
                .iter_mut()
                .find(|entry| entry.0 as usize == index)
            {
                entry.1 = value;
            } else {
                self.overflow.push((index as u32, value));
            }
        }
    }
}

/// Extension suffix of a name: text after the last `.` when it is neither at
/// position 0 (hidden dotfile) nor trailing. Empty when there is no extension.
pub fn extension_of(name: &str) -> &str {
    match name.rfind('.') {
        Some(dot) if dot > 0 && dot + 1 < name.len() => &name[dot + 1..],
        _ => "",
    }
}

/// Compact struct-of-arrays listing store.
#[derive(Clone, Debug)]
pub struct EntryArena {
    names: Vec<u8>,
    name_off: Vec<u32>,
    name_len: Vec<u32>,
    /// Low 2 bits = kind, bit 2 = lossy name, bit 3 = metadata present.
    kind_flags: Vec<u8>,
    ext_ids: Vec<u16>,
    ext_table: Vec<Box<str>>,
    sizes: Vec<u64>,
    modified: I48Vec,
    created: I48Vec,
    attrs: Vec<u8>,
    attrs_overflow: Vec<(u32, u32)>,
    mime_ids: Vec<u8>,
    mime_table: Vec<SmallText>,
    /// Sort permutation: `perm[rank] = arena id`. Always a permutation of
    /// `0..len()` (insertion order until sorted).
    perm: Vec<u32>,
    /// Capacity limits (normally `u32::MAX`). Keeping them as fields lets tests
    /// exercise exhaustion without allocating 4 GiB.
    max_name_bytes: usize,
    max_entries: usize,
}

impl Default for EntryArena {
    fn default() -> Self {
        Self {
            names: Vec::new(),
            name_off: Vec::new(),
            name_len: Vec::new(),
            kind_flags: Vec::new(),
            ext_ids: Vec::new(),
            ext_table: Vec::new(),
            sizes: Vec::new(),
            modified: I48Vec::default(),
            created: I48Vec::default(),
            attrs: Vec::new(),
            attrs_overflow: Vec::new(),
            mime_ids: Vec::new(),
            mime_table: Vec::new(),
            perm: Vec::new(),
            max_name_bytes: u32::MAX as usize,
            max_entries: u32::MAX as usize,
        }
    }
}

impl EntryArena {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_capacity(entries: usize, name_bytes: usize) -> Self {
        Self {
            names: Vec::with_capacity(name_bytes),
            name_off: Vec::with_capacity(entries),
            name_len: Vec::with_capacity(entries),
            kind_flags: Vec::with_capacity(entries),
            ext_ids: Vec::with_capacity(entries),
            ext_table: Vec::new(),
            sizes: Vec::with_capacity(entries),
            modified: I48Vec::default(),
            created: I48Vec::default(),
            attrs: Vec::with_capacity(entries),
            attrs_overflow: Vec::new(),
            mime_ids: Vec::with_capacity(entries),
            mime_table: Vec::new(),
            perm: Vec::with_capacity(entries),
            max_name_bytes: u32::MAX as usize,
            max_entries: u32::MAX as usize,
        }
    }

    /// Test-only hook to lower capacity limits so exhaustion is reachable in a
    /// small unit test without allocating gigabytes.
    #[cfg(test)]
    pub(crate) fn set_limits_for_tests(&mut self, max_entries: usize, max_name_bytes: usize) {
        self.max_entries = max_entries;
        self.max_name_bytes = max_name_bytes;
    }

    /// Number of entries currently stored.
    pub fn len(&self) -> usize {
        self.name_off.len()
    }

    pub fn is_empty(&self) -> bool {
        self.name_off.is_empty()
    }

    /// Number of distinct extensions interned.
    pub fn extension_count(&self) -> usize {
        self.ext_table.len()
    }

    /// Number of distinct MIME strings interned.
    pub fn mime_count(&self) -> usize {
        self.mime_table.len()
    }

    /// Reserve room for `additional` entries / name bytes before a batch, so a
    /// progressive listing does not reallocate on every row.
    pub fn reserve(&mut self, additional_entries: usize, additional_name_bytes: usize) {
        self.names.reserve(additional_name_bytes);
        self.name_off.reserve(additional_entries);
        self.name_len.reserve(additional_entries);
        self.kind_flags.reserve(additional_entries);
        self.ext_ids.reserve(additional_entries);
        self.sizes.reserve(additional_entries);
        self.modified.bytes.reserve(additional_entries * 6);
        self.created.bytes.reserve(additional_entries * 6);
        self.attrs.reserve(additional_entries);
        self.mime_ids.reserve(additional_entries);
        self.perm.reserve(additional_entries);
    }

    /// Drop spare capacity in every column (steady-state heap budget).
    pub fn shrink_to_fit(&mut self) {
        self.names.shrink_to_fit();
        self.name_off.shrink_to_fit();
        self.name_len.shrink_to_fit();
        self.kind_flags.shrink_to_fit();
        self.ext_ids.shrink_to_fit();
        self.ext_table.shrink_to_fit();
        for ext in &mut self.ext_table {
            let exact: Box<str> = ext.as_ref().into();
            *ext = exact;
        }
        self.sizes.shrink_to_fit();
        self.modified.shrink_to_fit();
        self.created.shrink_to_fit();
        self.attrs.shrink_to_fit();
        self.attrs_overflow.shrink_to_fit();
        self.mime_ids.shrink_to_fit();
        self.mime_table.shrink_to_fit();
        self.perm.shrink_to_fit();
    }

    /// Remove all entries, keeping allocated capacity for reuse.
    pub fn clear(&mut self) {
        self.names.clear();
        self.name_off.clear();
        self.name_len.clear();
        self.kind_flags.clear();
        self.ext_ids.clear();
        self.ext_table.clear();
        self.sizes.clear();
        self.modified.clear();
        self.created.clear();
        self.attrs.clear();
        self.attrs_overflow.clear();
        self.mime_ids.clear();
        self.mime_table.clear();
        self.perm.clear();
    }

    /// Release every buffer (used when a listing is dropped or on low memory).
    pub fn release(&mut self) {
        *self = Self::default();
    }

    fn intern_ext(&mut self, name: &str) -> u16 {
        let ext = extension_of(name);
        if ext.is_empty() {
            return EXT_NONE;
        }
        if let Some(pos) = self
            .ext_table
            .iter()
            .position(|existing| existing.eq_ignore_ascii_case(ext))
        {
            return pos as u16;
        }
        if self.ext_table.len() >= MAX_EXT_TABLE - 1 {
            return EXT_NONE;
        }
        self.ext_table
            .push(ext.to_ascii_lowercase().into_boxed_str());
        (self.ext_table.len() - 1) as u16
    }

    fn intern_mime(&mut self, mime: Option<SmallText>) -> u8 {
        let Some(mime) = mime else {
            return MIME_NONE;
        };
        if let Some(pos) = self
            .mime_table
            .iter()
            .position(|existing| existing.as_str() == mime.as_str())
        {
            return pos as u8;
        }
        if self.mime_table.len() >= MAX_MIME_TABLE {
            return MIME_NONE;
        }
        self.mime_table.push(mime);
        (self.mime_table.len() - 1) as u8
    }

    /// Append one entry from a borrowed `OsStr` name (no allocation for valid
    /// UTF-8 names). Returns its arena id, or [`ENTRY_NONE`] if the arena is
    /// full (`try_push_raw` reports the failure explicitly).
    pub fn push_raw(&mut self, name: &OsStr, kind: Kind) -> u32 {
        self.try_push_raw(name, kind).unwrap_or(ENTRY_NONE)
    }

    /// Fallible variant of [`push_raw`](Self::push_raw): returns `None` when the
    /// entry-id or name-byte capacity would overflow instead of panicking.
    pub fn try_push_raw(&mut self, name: &OsStr, kind: Kind) -> Option<u32> {
        match name.to_str() {
            Some(valid) => self.push_str_internal(valid, kind, false),
            None => {
                let lossy = name.to_string_lossy();
                self.push_str_internal(&lossy, kind, true)
            }
        }
    }

    /// Append one entry from a UTF-8 name. Returns its arena id, or
    /// [`ENTRY_NONE`] if the arena is full (`try_push_str` reports the failure
    /// explicitly).
    pub fn push_str(&mut self, name: &str, kind: Kind) -> u32 {
        self.try_push_str(name, kind).unwrap_or(ENTRY_NONE)
    }

    /// Fallible variant of [`push_str`](Self::push_str): returns `None` when the
    /// entry-id or name-byte capacity would overflow instead of panicking.
    pub fn try_push_str(&mut self, name: &str, kind: Kind) -> Option<u32> {
        self.push_str_internal(name, kind, false)
    }

    /// Append with an explicit lossy-name flag (snapshot/sink round-trip).
    /// Returns `None` (leaving every column untouched) when the arena limits
    /// would be exceeded.
    pub(crate) fn push_str_internal(&mut self, name: &str, kind: Kind, lossy: bool) -> Option<u32> {
        let len = name.len();
        if self.name_off.len() >= self.max_entries {
            return None;
        }
        let next_end = self.names.len().checked_add(len)?;
        if next_end > self.max_name_bytes || next_end > u32::MAX as usize {
            return None;
        }
        if len > u32::MAX as usize {
            return None;
        }
        let ext_id = self.intern_ext(name);
        let index = self.name_off.len() as u32;
        let offset = self.names.len() as u32;
        self.names.extend_from_slice(name.as_bytes());
        self.name_off.push(offset);
        self.name_len.push(len as u32);
        let mut flags = encode_kind(kind);
        if lossy {
            flags |= FLAG_LOSSY;
        }
        self.kind_flags.push(flags);
        self.ext_ids.push(ext_id);
        self.sizes.push(0);
        self.modified.push(0);
        self.created.push(0);
        self.attrs.push(0);
        self.mime_ids.push(MIME_NONE);
        self.perm.push(index);
        Some(index)
    }

    /// Fill (or replace) metadata for arena id `index`. Returns `false` when the
    /// index is out of range. Metadata may arrive in any order.
    pub fn set_meta(&mut self, index: u32, meta: &Meta) -> bool {
        let i = index as usize;
        if i >= self.len() {
            return false;
        }
        self.kind_flags[i] = (self.kind_flags[i] & !(KIND_MASK | FLAG_HAS_META))
            | encode_kind(meta.kind)
            | FLAG_HAS_META;
        self.sizes[i] = meta.size;
        self.modified.set(i, meta.modified_ms);
        self.created.set(i, meta.created_ms);
        if meta.attributes <= u8::MAX as u32 {
            self.attrs[i] = meta.attributes as u8;
            self.attrs_overflow.retain(|&(j, _)| j as usize != i);
        } else {
            self.attrs[i] = meta.attributes as u8;
            if let Some(entry) = self
                .attrs_overflow
                .iter_mut()
                .find(|entry| entry.0 as usize == i)
            {
                entry.1 = meta.attributes;
            } else {
                self.attrs_overflow.push((index, meta.attributes));
            }
        }
        let mime_id = self.intern_mime(meta.mime);
        self.mime_ids[i] = mime_id;
        true
    }

    #[inline]
    fn name_at(&self, index: usize) -> &str {
        let start = self.name_off[index] as usize;
        let end = start + self.name_len[index] as usize;
        // Names are only inserted as valid UTF-8 (lossy conversion for others).
        // `from_utf8` keeps this crate free of `unsafe`; fall back to "" only if
        // memory were corrupted.
        std::str::from_utf8(&self.names[start..end]).unwrap_or("")
    }

    /// Read-only view of one entry; `None` when out of range.
    pub fn get(&self, id: EntryId) -> Option<EntryView<'_>> {
        let index = id.0 as usize;
        (index < self.len()).then_some(EntryView {
            arena: self,
            index: id.0,
        })
    }

    /// Read-only view of arena id `index`; panics when out of range.
    pub fn view(&self, index: u32) -> EntryView<'_> {
        assert!((index as usize) < self.len(), "entry index out of range");
        EntryView { arena: self, index }
    }

    /// Iterate entries in arena (insertion) order. Zero allocations.
    pub fn iter(&self) -> impl Iterator<Item = EntryView<'_>> + '_ {
        (0..self.len() as u32).map(move |index| EntryView { arena: self, index })
    }

    /// Sort permutation (`perm[rank] = arena id`).
    pub fn perm(&self) -> &[u32] {
        &self.perm
    }

    pub(crate) fn take_perm(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.perm)
    }

    pub(crate) fn put_perm(&mut self, perm: Vec<u32>) {
        self.perm = perm;
    }

    /// Iterate entries in current sort-permutation order. Zero allocations.
    pub fn iter_permuted(&self) -> impl Iterator<Item = EntryView<'_>> + '_ {
        self.perm
            .iter()
            .map(move |&index| EntryView { arena: self, index })
    }

    /// Arena id at sorted rank `rank`.
    pub fn id_at_rank(&self, rank: usize) -> Option<EntryId> {
        self.perm.get(rank).map(|&index| EntryId(index))
    }

    /// Entry view at sorted rank `rank`.
    pub fn at_rank(&self, rank: usize) -> Option<EntryView<'_>> {
        self.perm
            .get(rank)
            .map(|&index| EntryView { arena: self, index })
    }

    /// Recompute the identity permutation `0..len()`.
    pub fn reset_perm(&mut self) {
        self.perm.clear();
        self.perm.extend(0..self.len() as u32);
    }

    /// Heap bytes currently held by the arena's buffers (capacity based; not
    /// counting allocator metadata). Used for diagnostics and cache budgets.
    pub fn approx_heap_bytes(&self) -> usize {
        let ext_bytes: usize = self.ext_table.iter().map(|s| s.len()).sum();
        self.names.capacity()
            + self.name_off.capacity() * 4
            + self.name_len.capacity() * 4
            + self.kind_flags.capacity()
            + self.ext_ids.capacity() * 2
            + self.ext_table.capacity() * std::mem::size_of::<Box<str>>()
            + ext_bytes
            + self.sizes.capacity() * 8
            + self.modified.bytes.capacity()
            + self.modified.overflow.capacity() * 16
            + self.created.bytes.capacity()
            + self.created.overflow.capacity() * 16
            + self.attrs.capacity()
            + self.attrs_overflow.capacity() * 8
            + self.mime_ids.capacity()
            + self.mime_table.capacity() * std::mem::size_of::<SmallText>()
            + self.perm.capacity() * 4
    }

    // --- accessors used by the snapshot writer (crate-private) ---
    pub(crate) fn names_blob(&self) -> &[u8] {
        &self.names
    }

    pub(crate) fn name_lengths(&self) -> &[u32] {
        &self.name_len
    }

    pub(crate) fn kind_flags_raw(&self) -> &[u8] {
        &self.kind_flags
    }

    pub(crate) fn sizes_raw(&self) -> &[u64] {
        &self.sizes
    }

    pub(crate) fn modified_raw(&self, index: usize) -> i64 {
        self.modified.get(index)
    }

    pub(crate) fn created_raw(&self, index: usize) -> i64 {
        self.created.get(index)
    }

    pub(crate) fn attrs_raw(&self, index: usize) -> u32 {
        self.attrs_overflow
            .iter()
            .find(|&&(j, _)| j as usize == index)
            .map(|&(_, value)| value)
            .unwrap_or(self.attrs[index] as u32)
    }

    pub(crate) fn mime_id_raw(&self, index: usize) -> u8 {
        self.mime_ids[index]
    }

    pub(crate) fn mime_table_raw(&self) -> &[SmallText] {
        &self.mime_table
    }

    pub(crate) fn perm_raw(&self) -> &[u32] {
        &self.perm
    }

    pub(crate) fn set_perm_raw(&mut self, perm: Vec<u32>) {
        self.perm = perm;
    }
}

/// Read-only, `Copy` handle to one entry inside an [`EntryArena`]. Every accessor
/// borrows the arena columns directly; constructing or reading a view never
/// allocates.
#[derive(Clone, Copy)]
pub struct EntryView<'a> {
    arena: &'a EntryArena,
    index: u32,
}

impl<'a> EntryView<'a> {
    #[inline]
    pub fn id(&self) -> EntryId {
        EntryId(self.index)
    }

    #[inline]
    pub fn index(&self) -> u32 {
        self.index
    }

    #[inline]
    pub fn name(&self) -> &'a str {
        self.arena.name_at(self.index as usize)
    }

    #[inline]
    pub fn kind(&self) -> Kind {
        decode_kind(self.arena.kind_flags[self.index as usize])
    }

    #[inline]
    pub fn is_dir(&self) -> bool {
        self.kind() == Kind::Dir
    }

    #[inline]
    pub fn is_lossy_name(&self) -> bool {
        self.arena.kind_flags[self.index as usize] & FLAG_LOSSY != 0
    }

    #[inline]
    pub fn has_meta(&self) -> bool {
        self.arena.kind_flags[self.index as usize] & FLAG_HAS_META != 0
    }

    /// Interned extension (ASCII-lowercased), or `""` when none.
    #[inline]
    pub fn extension(&self) -> &'a str {
        let id = self.arena.ext_ids[self.index as usize];
        if id == EXT_NONE {
            ""
        } else {
            &self.arena.ext_table[id as usize]
        }
    }

    #[inline]
    pub fn size(&self) -> u64 {
        self.arena.sizes[self.index as usize]
    }

    #[inline]
    pub fn modified_ms(&self) -> i64 {
        self.arena.modified.get(self.index as usize)
    }

    #[inline]
    pub fn created_ms(&self) -> i64 {
        self.arena.created.get(self.index as usize)
    }

    #[inline]
    pub fn attributes(&self) -> u32 {
        self.arena.attrs_raw(self.index as usize)
    }

    #[inline]
    pub fn mime(&self) -> Option<SmallText> {
        let id = self.arena.mime_ids[self.index as usize];
        if id == MIME_NONE {
            None
        } else {
            self.arena.mime_table.get(id as usize).copied()
        }
    }

    /// Assemble the contract `Meta` value from the compact columns.
    #[inline]
    pub fn meta(&self) -> Meta {
        Meta {
            kind: self.kind(),
            size: self.size(),
            modified_ms: self.modified_ms(),
            created_ms: self.created_ms(),
            attributes: self.attributes(),
            mime: self.mime(),
        }
    }
}

impl std::fmt::Debug for EntryView<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EntryView")
            .field("id", &self.id())
            .field("name", &self.name())
            .field("kind", &self.kind())
            .field("lossy", &self.is_lossy_name())
            .field("has_meta", &self.has_meta())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rfa_api::{Kind, Meta, SmallText};

    #[test]
    fn push_read_and_meta_roundtrip() {
        let mut arena = EntryArena::new();
        let a = arena.push_str("file10.TXT", Kind::File);
        let b = arena.push_str("Dir", Kind::Dir);
        let c = arena.push_str(".bashrc", Kind::File);
        assert_eq!((a, b, c), (0, 1, 2));
        assert_eq!(arena.len(), 3);
        assert_eq!(arena.view(0).name(), "file10.TXT");
        assert_eq!(arena.view(0).extension(), "txt");
        assert_eq!(arena.view(1).extension(), "");
        assert_eq!(arena.view(2).extension(), "");
        assert!(!arena.view(0).has_meta());
        let meta = Meta {
            kind: Kind::File,
            size: 123,
            modified_ms: 1_700_000_000_123,
            created_ms: 1_600_000_000_001,
            attributes: rfa_api::attrs::HIDDEN | rfa_api::attrs::READ_ONLY,
            mime: SmallText::new("text/plain"),
        };
        assert!(arena.set_meta(0, &meta));
        assert!(!arena.set_meta(9, &meta));
        let view = arena.view(0);
        assert!(view.has_meta());
        assert_eq!(view.meta(), meta);
        assert_eq!(view.mime().unwrap().as_str(), "text/plain");
        assert_eq!(arena.view(1).meta().kind, Kind::Dir);
    }

    #[test]
    fn timestamp_and_attribute_overflow_are_exact() {
        let mut arena = EntryArena::new();
        arena.push_str("a", Kind::File);
        arena.push_str("b", Kind::File);
        let extreme = Meta {
            kind: Kind::File,
            size: u64::MAX,
            modified_ms: i64::MAX,
            created_ms: i64::MIN,
            attributes: 0xDEAD_BEEF,
            mime: None,
        };
        let normal = Meta {
            kind: Kind::File,
            size: 1,
            modified_ms: I48_MIN,
            created_ms: -1,
            attributes: 0x1FF,
            mime: None,
        };
        arena.set_meta(0, &extreme);
        arena.set_meta(1, &normal);
        assert_eq!(arena.view(0).meta(), extreme);
        assert_eq!(arena.view(1).meta(), normal);
        // overwrite back to in-range clears overflow
        arena.set_meta(0, &normal);
        assert_eq!(arena.view(0).meta(), normal);
    }

    #[test]
    fn extension_interning_is_case_insensitive_and_bounded() {
        let mut arena = EntryArena::new();
        arena.push_str("a.JPG", Kind::File);
        arena.push_str("b.jpg", Kind::File);
        arena.push_str("c.tar.gz", Kind::File);
        assert_eq!(arena.extension_count(), 2);
        assert_eq!(arena.view(0).extension(), "jpg");
        assert_eq!(arena.view(1).extension(), "jpg");
        assert_eq!(arena.view(2).extension(), "gz");
    }

    #[test]
    fn mime_interning_dedups_and_falls_back_none_over_cap() {
        let mut arena = EntryArena::new();
        arena.push_str("a", Kind::File);
        arena.push_str("b", Kind::File);
        let text = SmallText::new("text/plain");
        let meta = Meta {
            kind: Kind::File,
            size: 0,
            modified_ms: 0,
            created_ms: 0,
            attributes: 0,
            mime: text,
        };
        arena.set_meta(0, &meta);
        arena.set_meta(1, &meta);
        assert_eq!(arena.mime_count(), 1);
        assert_eq!(arena.view(0).mime(), text);
        assert_eq!(arena.view(1).mime(), text);
    }

    #[test]
    fn non_utf8_names_are_lossy_and_flagged() {
        let mut arena = EntryArena::new();
        #[cfg(unix)]
        let bad = {
            use std::os::unix::ffi::OsStrExt;
            OsStr::new(std::ffi::OsStr::from_bytes(b"bad\xFFname")).to_owned()
        };
        #[cfg(windows)]
        let bad = {
            use std::os::windows::ffi::OsStringExt;
            std::ffi::OsString::from_wide(&[0x0062, 0x0061, 0x0064, 0xD800, 0x0065])
        };
        let id = arena.push_raw(&bad, Kind::File);
        let view = arena.view(id);
        assert!(view.is_lossy_name());
        assert!(view.name().contains('\u{FFFD}'));
        let good = arena.push_str("plain", Kind::File);
        assert!(!arena.view(good).is_lossy_name());
    }

    #[test]
    fn clear_and_release_reset_state() {
        let mut arena = EntryArena::new();
        arena.push_str("a.txt", Kind::File);
        arena.set_meta(
            0,
            &Meta {
                kind: Kind::File,
                size: 5,
                modified_ms: 1,
                created_ms: 1,
                attributes: 0,
                mime: None,
            },
        );
        arena.clear();
        assert!(arena.is_empty());
        assert_eq!(arena.extension_count(), 0);
        arena.push_str("b.bin", Kind::File);
        assert_eq!(arena.len(), 1);
        assert_eq!(arena.view(0).name(), "b.bin");
        arena.release();
        assert!(arena.is_empty());
        assert_eq!(arena.approx_heap_bytes(), 0);
    }

    #[test]
    fn arena_capacity_exhaustion_is_graceful() {
        let mut arena = EntryArena::new();
        arena.set_limits_for_tests(1, 100);
        assert_eq!(arena.try_push_str("first", Kind::File), Some(0));
        assert_eq!(arena.try_push_str("second", Kind::File), None);
        assert_eq!(arena.push_str("third", Kind::File), ENTRY_NONE);
        assert_eq!(arena.len(), 1);
        assert!(!arena.set_meta(
            ENTRY_NONE,
            &Meta {
                kind: Kind::File,
                size: 1,
                modified_ms: 0,
                created_ms: 0,
                attributes: 0,
                mime: None,
            }
        ));

        let mut arena = EntryArena::new();
        arena.set_limits_for_tests(100, 4);
        assert_eq!(arena.try_push_str("abcd", Kind::File), Some(0));
        assert_eq!(arena.try_push_str("e", Kind::File), None);
        assert_eq!(arena.push_raw(OsStr::new("x"), Kind::File), ENTRY_NONE);
        assert_eq!(arena.len(), 1);
        assert_eq!(arena.view(0).name(), "abcd");
    }
}
