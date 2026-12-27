# Contracts — `rfa-api` (summary)

**Frozen source of truth:** `crates/rfa-api/src/` (no external deps, `#![forbid(unsafe_code)]`). This file is a reading aid, not the API. After freeze, changing types or traits requires an approved change request (`docs/cr/`); record deviations in `docs/wp/WP-0.md`.

## Boundary in one paragraph

`rfa-api` is the small platform-neutral boundary shared by `rfa-core`, `rfa-fs`, `rfa-ops`, `rfa-archive`, `rfa-thumb`, `rfa-index`, `rfa-preview`, `rfa-app`, `rfa-ui`, `rfa-android` and `rfa-mock`. Keep it minimal; do not add backend-owned types unless unavoidable.

## Shared types (`types.rs`, `error.rs`, `cancel.rs`, `io.rs`)

- `BackendId(u16)` — stable router id (direct, SAF tree, archive, mock…); `Location { backend, path: OsString }` with SAF/archive paths as text.
- `Kind { File, Dir, Symlink, Other }`; `Meta` (Copy) = kind, `size`, `modified_ms`, `created_ms`, `attributes` bitflags (`attrs::*`), optional inline `SmallText` MIME (bounded, no per-row heap); `SmallText` with `SMALL_TEXT_CAPACITY`.
- `FsError`: `NotFound`, `PermissionDenied`, `AlreadyExists`, `NotADirectory`, `IsADirectory`, `OutOfSpace`, `ReadOnly`, `Unsupported`, `Cancelled`, `Io(i32)`, `Other(Box<str>)`; maps from `std::io::Error`.
- `CancelToken`: cheap clone, shared cancellation flag.
- `ReadAt` / `WriteAt`: positional I/O traits for parallel copy/archive chunks; `WriteAt::flush`/`finish`.

## Backend (`backend.rs`)

- `RawEntry<'a>` — name + file type first; metadata may follow later.
- `ListingSink::batch(&[RawEntry])`, `metadata(index, &Meta)`.
- `FsBackend: Send + Sync` — `list`, `stat`, `open_read`, `create`, `rename`, `remove`, `copy` (optional fast-path hook). `list` must be cancellable between batches and must not allocate per-row metadata.
- `remove` is a hard remove; trash is an `rfa-ops` concept (move to trash folder).

## Android bridge traits (`bridge.rs`)

Implemented in Java over JNI and faked for host tests: `VolumeProvider` (`Volume`, `VolumeKind`), `SafBridge` (list tree children, open URI fd in `Mode` → `OwnedFd`), `MediaBridge::thumbnail` (`Bitmap`, `MAX_BITMAP_BYTES`), `JobHost` (started/progress/finished), `Platform` (`on_low_memory`, `multicast_lock`).

## Engine ↔ UI protocol (`protocol.rs`)

- Bounded channels: `command_channel`, `event_channel`, `DEFAULT_COMMAND_CHANNEL_CAPACITY = 256`, `DEFAULT_EVENT_CHANNEL_CAPACITY = 1024`; `CommandSender`/`Receiver`, `EventSender`/`Receiver`.
- Commands (`Command`): navigate/sort/open/close tabs, view mode, selection, jobs, file ops, search, low-memory, etc. Events (`Event`): listing batch/metadata/done/error, job progress/done, undo change, index status, thumbnail ready, notice.
- Identifiers: `TabId(u32)`, `GenerationId(u64)`, `EntryId(u32)` (arena id/handle). Batch events carry arena ids/ranges, never vectors of names.
- `SortKey`, `SortDir`, `SortSpec`, `ViewMode`, `JobKind`, `IndexStatus`, `NoticeLevel`.
- Cancellation: each navigation bumps the generation and cancels the old `CancelToken`; a cancelled listing may emit at most one final `ListingDone { cancelled: true }`. Drop events from old generations.
