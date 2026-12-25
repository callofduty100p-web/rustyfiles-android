use std::ffi::OsString;
use std::ops::Range;
use std::sync::mpsc::{self, Receiver, SyncSender};

use crate::{FsError, JobId, Kind, Location};

/// UI-assigned tab identifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TabId(pub u32);

/// Navigation generation; a newer navigation bumps this and cancels older tokens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GenerationId(pub u64);

/// Arena entry identifier (index into the `rfa-core` arena / view).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EntryId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SortKey {
    Name,
    Modified,
    Created,
    Size,
    Type,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SortDir {
    Ascending,
    Descending,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SortSpec {
    pub key: SortKey,
    pub dir: SortDir,
    pub dirs_first: bool,
}

impl Default for SortSpec {
    fn default() -> Self {
        Self {
            key: SortKey::Name,
            dir: SortDir::Ascending,
            dirs_first: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ViewMode {
    List,
    Grid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum JobKind {
    Copy,
    Move,
    Delete,
    Trash,
}

/// Commands sent from the UI to the engine over a bounded channel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Navigate {
        tab: TabId,
        location: Location,
        generation: GenerationId,
    },
    Sort {
        tab: TabId,
        spec: SortSpec,
    },
    Select {
        tab: TabId,
        ids: Vec<EntryId>,
    },
    Open {
        tab: TabId,
        id: EntryId,
    },
    StartJob {
        tab: TabId,
        kind: JobKind,
        sources: Vec<Location>,
        destination: Option<Location>,
    },
    CancelJob {
        job: JobId,
    },
    Rename {
        tab: TabId,
        id: EntryId,
        new_name: OsString,
    },
    Create {
        tab: TabId,
        parent: Location,
        name: OsString,
        kind: Kind,
    },
    Delete {
        tab: TabId,
        ids: Vec<EntryId>,
    },
    Trash {
        tab: TabId,
        ids: Vec<EntryId>,
    },
    Restore {
        tab: TabId,
        ids: Vec<EntryId>,
    },
    Search {
        tab: TabId,
        query: String,
    },
    SetView {
        tab: TabId,
        view: ViewMode,
    },
    OpenTab {
        tab: TabId,
        location: Location,
    },
    CloseTab {
        tab: TabId,
    },
    LowMemory,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IndexStatus {
    Idle,
    Scanning { entries: u64 },
    Ready { entries: u64 },
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NoticeLevel {
    Info,
    Warning,
    Error,
}

/// Events sent from the engine to the UI over a bounded channel.
///
/// A cancelled listing emits at most one final
/// `ListingDone { cancelled: true }` and never another batch for that generation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    ListingBatch {
        tab: TabId,
        generation: GenerationId,
        /// Range of arena entry ids added/changed by this batch.
        range: Range<u32>,
    },
    ListingMetadata {
        tab: TabId,
        generation: GenerationId,
        /// Range of arena entry ids whose metadata was filled in.
        range: Range<u32>,
    },
    ListingDone {
        tab: TabId,
        generation: GenerationId,
        cancelled: bool,
    },
    ListingError {
        tab: TabId,
        generation: GenerationId,
        error: FsError,
    },
    JobProgress {
        job: JobId,
        done: u64,
        total: u64,
    },
    JobDone {
        job: JobId,
        result: Result<(), FsError>,
    },
    UndoChanged {
        can_undo: bool,
        can_redo: bool,
    },
    IndexStatus(IndexStatus),
    ThumbReady {
        tab: TabId,
        id: EntryId,
    },
    Notice {
        level: NoticeLevel,
        message: String,
    },
}

/// Bounded channel defaults (capacity in messages).
pub const DEFAULT_COMMAND_CHANNEL_CAPACITY: usize = 256;
pub const DEFAULT_EVENT_CHANNEL_CAPACITY: usize = 1024;

/// Bounded UI -> engine command channel backed by `std::sync::mpsc::sync_channel`.
pub type CommandSender = SyncSender<Command>;
pub type CommandReceiver = Receiver<Command>;

/// Bounded engine -> UI event channel backed by `std::sync::mpsc::sync_channel`.
pub type EventSender = SyncSender<Event>;
pub type EventReceiver = Receiver<Event>;

/// Creates a bounded command channel. Capacity 0 has std rendezvous semantics.
pub fn command_channel(capacity: usize) -> (CommandSender, CommandReceiver) {
    mpsc::sync_channel(capacity)
}

/// Creates a bounded event channel. Capacity 0 has std rendezvous semantics.
pub fn event_channel(capacity: usize) -> (EventSender, EventReceiver) {
    mpsc::sync_channel(capacity)
}
