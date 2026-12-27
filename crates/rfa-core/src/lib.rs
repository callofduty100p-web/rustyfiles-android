#![forbid(unsafe_code)]
//! `rfa-core`: entry arena, natural sorting, progressive listing pipeline,
//! snapshot persistence, tab state and the low-memory cache hook.
//!
//! Design highlights:
//! - [`EntryArena`] is a struct-of-arrays store: one UTF-8 name arena, `u32`
//!   offsets/lengths, interned extensions and MIME strings, compact metadata
//!   columns and a `u32` sort permutation. No `String`/`Arc<str>` per row and
//!   no allocation on the read/iteration path.
//! - [`sort`] implements Explorer-like natural ordering (numeric digit runs,
//!   ASCII fast path) with folders-first, stable original-index ties and a
//!   [`CharCollator`] hook that Android can back with `java.text.Collator`.
//! - [`ListingPipeline`] runs one cancellable job per navigation, copies
//!   backend batches through [`ArenaSink`] into the shared arena, coalesces
//!   metadata ranges and emits protocol events over the bounded event channel.
//! - [`SnapshotCache`] saves the last listing per location as an mmap-friendly
//!   file for instant first paint, bounded by bytes with LRU eviction.
//! - [`TabState`] keeps only location, scroll, sort/view and selected names for
//!   background tabs; [`LowMemoryHub`] releases caches via `Platform` or the
//!   engine `LowMemory` command.
//!
//! No `unsafe` and no external dependencies beyond `rfa-api`.

mod arena;
mod memory;
mod pipeline;
mod sink;
mod snapshot;
pub mod sort;
mod tabs;

pub use arena::{
    ENTRY_NONE, EXT_NONE, EntryArena, EntryView, MAX_EXT_TABLE, MAX_MIME_TABLE, MIME_NONE,
    extension_of,
};
pub use memory::{LowMemoryHub, ReleasableCache};
pub use pipeline::ListingPipeline;
pub use sink::{ArenaSink, DEFAULT_METADATA_FLUSH};
pub use snapshot::{
    SNAPSHOT_HEADER_SIZE, SNAPSHOT_MAGIC, SNAPSHOT_VERSION, SnapshotCache, SnapshotError,
    decode_snapshot, encode_snapshot,
};
pub use sort::{
    CharCollator, compare_entries, natural_cmp, natural_cmp_opt, natural_cmp_with,
    set_char_collator, set_turkish_collation,
};
pub use tabs::{TabSet, TabState};
