//! `rfa-fs` — storage backends, volume discovery and folder watchers.
//!
//! * [`DirectFs`] lists host/Android paths with `std` (file type from the
//!   directory read, lazy metadata on a background thread), positional
//!   `ReadAt`/`WriteAt`, typed [`rfa_api::FsError`] mapping, non-UTF-8 names
//!   and symlink-loop handling.
//! * [`SafFs`] wraps the frozen [`rfa_api::SafBridge`] and defines the
//!   `saf://tree/<tree>/doc/<document>` location format.
//! * [`Volumes`] discovers volumes through [`rfa_api::VolumeProvider`].
//! * [`watch`] runs inotify on Linux/Android (or a polling fallback on other
//!   hosts) on a dedicated thread with debounce and a directory-mtime check
//!   for reopen.
//!
//! `unsafe` is confined to small FFI calls in `saf.rs` (descriptor I/O/close)
//! and `watch.rs` (inotify/eventfd/poll); every block has a `// SAFETY:`
//! comment. The library never runs filesystem work on the UI thread by itself:
//! callers invoke the blocking `FsBackend` methods on worker threads, and the
//! watcher owns its own background thread.

mod direct;
mod error;
mod saf;
mod util;
mod volume_caps;
mod volume_stats;
mod volumes;
mod watch;

pub use direct::{DIRECT_BACKEND_ID, DirectFs};
pub use error::{invalid_name, map_io_error, map_saf_error, symlink_loop};
pub use saf::{SafFs, decode_saf_location, encode_saf_location};
pub use util::{child_location, validate_name};
pub use volume_caps::{
    MountState, SafeEjectIntent, VolumeCapabilities, VolumeCapInfo, VolumeCatalogue,
    VolumeCapabilityProvider, SafeEjectController,
};
pub use volume_stats::{VolumeStats, parse_dfn_line, volume_stats, volume_stats_from_blocks};
pub use volumes::Volumes;
pub use watch::{DirStamp, WatchBatch, WatchGuard, watch, watch_with_poll};
