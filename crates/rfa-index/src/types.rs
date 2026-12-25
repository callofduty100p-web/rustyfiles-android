//! Core types for the name index.

use rfa_api::{BackendId, Location};
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::path::PathBuf;

/// Wrapper for BackendId that implements Serialize/Deserialize.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct SerBackendId(pub u16);

impl From<BackendId> for SerBackendId {
    fn from(id: BackendId) -> Self {
        SerBackendId(id.0)
    }
}

impl From<SerBackendId> for BackendId {
    fn from(id: SerBackendId) -> Self {
        BackendId(id.0)
    }
}

/// Unique identifier for a node in the index (file or directory).
/// NodeId(0) is always the root of a rooted index.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct NodeId(pub u32);

/// Unique identifier for a deduplicated name in the name table.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct NameId(pub u32);

/// Root node ID constant.
pub const ROOT_NODE_ID: NodeId = NodeId(0);

/// Flags for an index entry (1 byte).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct IndexFlags(pub u8);

impl std::ops::BitOr for IndexFlags {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

impl std::ops::BitOrAssign for IndexFlags {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

impl std::ops::BitAnd for IndexFlags {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self::Output {
        Self(self.0 & rhs.0)
    }
}

impl std::ops::BitAndAssign for IndexFlags {
    fn bitand_assign(&mut self, rhs: Self) {
        self.0 &= rhs.0;
    }
}

impl IndexFlags {
    /// Entry is a directory.
    pub const IS_DIR: Self = Self(1 << 0);
    /// Entry is hidden (dotfile on Unix, hidden attribute on Windows).
    pub const IS_HIDDEN: Self = Self(1 << 1);
    /// Entry has system attribute.
    pub const IS_SYSTEM: Self = Self(1 << 2);
    /// Entry is a symlink.
    pub const IS_SYMLINK: Self = Self(1 << 3);
    /// Entry is marked as removed (tombstone for incremental updates).
    pub const IS_REMOVED: Self = Self(1 << 4);
    /// Entry's parent is hidden/removed (suppresses search hits).
    pub const PARENT_SUPPRESSED: Self = Self(1 << 5);

    pub fn is_dir(self) -> bool {
        (self.0 & Self::IS_DIR.0) != 0
    }

    pub fn is_hidden(self) -> bool {
        (self.0 & Self::IS_HIDDEN.0) != 0
    }

    pub fn is_system(self) -> bool {
        (self.0 & Self::IS_SYSTEM.0) != 0
    }

    pub fn is_symlink(self) -> bool {
        (self.0 & Self::IS_SYMLINK.0) != 0
    }

    pub fn is_removed(self) -> bool {
        (self.0 & Self::IS_REMOVED.0) != 0
    }

    pub fn parent_suppressed(self) -> bool {
        (self.0 & Self::PARENT_SUPPRESSED.0) != 0
    }

    pub fn set_dir(&mut self, v: bool) {
        if v {
            self.0 |= Self::IS_DIR.0;
        } else {
            self.0 &= !Self::IS_DIR.0;
        }
    }

    pub fn set_hidden(&mut self, v: bool) {
        if v {
            self.0 |= Self::IS_HIDDEN.0;
        } else {
            self.0 &= !Self::IS_HIDDEN.0;
        }
    }

    pub fn set_system(&mut self, v: bool) {
        if v {
            self.0 |= Self::IS_SYSTEM.0;
        } else {
            self.0 &= !Self::IS_SYSTEM.0;
        }
    }

    pub fn set_symlink(&mut self, v: bool) {
        if v {
            self.0 |= Self::IS_SYMLINK.0;
        } else {
            self.0 &= !Self::IS_SYMLINK.0;
        }
    }

    pub fn set_removed(&mut self, v: bool) {
        if v {
            self.0 |= Self::IS_REMOVED.0;
        } else {
            self.0 &= !Self::IS_REMOVED.0;
        }
    }

    pub fn set_parent_suppressed(&mut self, v: bool) {
        if v {
            self.0 |= Self::PARENT_SUPPRESSED.0;
        } else {
            self.0 &= !Self::PARENT_SUPPRESSED.0;
        }
    }
}

/// A single entry in the name index (struct-of-arrays layout).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexEntry {
    /// Parent node ID (ROOT_NODE_ID for root).
    pub parent: NodeId,
    /// Name ID into the deduplicated name table.
    pub name_id: NameId,
    /// Flags (directory, hidden, system, symlink, removed, parent_suppressed).
    pub flags: IndexFlags,
}

/// A location tracked by the index (backend + path).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexLocation {
    pub backend: SerBackendId,
    pub path: PathBuf,
}

impl IndexLocation {
    pub fn new(backend: BackendId, path: PathBuf) -> Self {
        Self {
            backend: backend.into(),
            path,
        }
    }

    pub fn to_location(&self) -> Location {
        Location::new(self.backend.into(), OsString::from(&self.path))
    }
}

/// Configuration for a single root to be indexed.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RootConfig {
    /// The location to index.
    pub location: IndexLocation,
    /// Whether this root is enabled for crawling.
    pub enabled: bool,
    /// Last known mtime of the root directory (for invalidation).
    #[serde(default)]
    pub last_mtime_ms: i64,
    /// Last known mtime nanoseconds for finer comparison.
    #[serde(default)]
    pub last_mtime_ns: i128,
}

impl RootConfig {
    pub fn new(location: IndexLocation) -> Self {
        Self {
            location,
            enabled: true,
            last_mtime_ms: 0,
            last_mtime_ns: 0,
        }
    }
}
