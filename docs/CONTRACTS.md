# Proposed contracts — `rfa-api`

*Status: PROPOSAL for WP-0 to finalize and freeze. Do not start Wave 1 code until WP-0 lands the
frozen crate. Any change after freeze requires a CR in `docs/cr/`.*

The goal is a tiny platform-neutral boundary shared by `rfa-core`, `rfa-fs`, `rfa-ops`,
`rfa-archive`, `rfa-thumb`, `rfa-index`, `rfa-ui` and the Android bridge. Keep it minimal; avoid
types owned by one backend unless necessary.

## 1. Shared types (shape)

```rust
pub struct BackendId(pub u16); // stable id assigned by the router: direct, saf tree, archive, mock, ...

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Location {
    pub backend: BackendId,
    /// SAF URIs / archive paths are stored as text in `path`.
    pub path: OsString,
}

pub enum Kind { File, Dir, Symlink, Other }

pub struct Meta {
    pub kind: Kind,
    pub size: u64,
    pub modified_ms: i64,
    pub created_ms: i64,
    pub attributes: u32, // backend-neutral bits; adapter maps SAF/direct flags
    pub mime: Option<SmallText>, // optional to avoid heap per row mentally; final type WP-0 decides
}

pub enum FsError {
    NotFound,
    PermissionDenied,
    AlreadyExists,
    NotADirectory,
    IsADirectory,
    OutOfSpace,
    ReadOnly,
    Unsupported,
    Cancelled,
    Io(i32),          // errno / mapped platform code
    Other(Box<str>),
}

pub struct CancelToken { /* generation id: cancelled when newer navigation starts */ }
impl CancelToken {
    pub fn cancel(&self);
    pub fn is_cancelled(&self) -> bool;
}

pub trait ReadAt: Send {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<usize, FsError>;
}
pub trait WriteAt: Send {
    fn write_at(&mut self, offset: u64, buf: &[u8]) -> Result<usize, FsError>;
    fn flush(&mut self) -> Result<(), FsError>;
    fn finish(self: Box<Self>) -> Result<(), FsError>;
}
```

## 2. Backend contract

```rust
pub struct RawEntry { /* name + file type first; metadata filled later by a separate batch */ }

pub trait ListingSink {
    /// Names and file type first; metadata may be filled incrementally later.
    fn batch(&mut self, raw: &[RawEntry]);
    fn metadata(&mut self, index: u32, meta: &Meta);
}

pub trait FsBackend: Send + Sync {
    fn list(&self, at: &Location, sink: &mut dyn ListingSink, cancel: &CancelToken) -> Result<(), FsError>;
    fn stat(&self, at: &Location) -> Result<Meta, FsError>;
    fn open_read(&self, at: &Location) -> Result<Box<dyn ReadAt>, FsError>;
    fn create(&self, at: &Location, kind: Kind) -> Result<Box<dyn WriteAt>, FsError>;
    fn rename(&self, from: &Location, to: &Location) -> Result<(), FsError>;
    fn remove(&self, at: &Location) -> Result<(), FsError>;
    /// Optional copy hook (SAF / direct-IO fast path); default is read+write.
    fn copy(&self, from: &Location, to: &Location, cancel: &CancelToken) -> Result<u64, FsError> { /* default */ }
}
```

Notes:

- `open_read` returning `ReadAt` (positional) is preferred over `Read` because `rfa-ops` and
  `rfa-archive` copy in parallel chunks; if `ReadAt` is awkward for SAF streams, add `Read`
  fallback in WP-0 and document it.
- `create` returns a writable handle plus caller knows the location; WP-0 finalizes whether
  `create` also returns the created `Location`.
- `remove` is a hard remove; trash is an `rfa-ops` concept (move into trash folder).
- `list` must be cancellable between batches; it must not allocate per-row metadata unless known.

## 3. Android bridge traits (implemented in Kotlin over JNI by WP-8, faked for host tests)

```rust
pub struct Volume { pub id: String, pub label: String, pub kind: VolumeKind }
pub enum VolumeKind { Internal, SdCard, Usb, Other }
pub struct OwnedFd(pub i32); // Rust owns and must close it
pub enum Mode { Read, WriteTruncate, WriteAppend, ReadWrite }
pub struct Bitmap { /* raw RGBA or encoded bytes + dimensions; WP-0 finalizes, bounded bytes */ }
pub struct JobId(pub u64);

pub trait VolumeProvider: Send + Sync {
    fn volumes(&self) -> Vec<Volume>;
}

pub trait SafBridge: Send + Sync {
    fn list_children(&self, tree: &str, doc: &str, sink: &mut dyn ListingSink) -> Result<(), FsError>;
    fn open_fd(&self, uri: &str, mode: Mode) -> Result<OwnedFd, FsError>;
    // WP-0 may add create/rename/delete/stat if rfa-fs needs them for SAF; keep minimal.
}

pub trait MediaBridge: Send + Sync {
    fn thumbnail(&self, uri: &str, max_px: u32) -> Option<Bitmap>;
}

pub trait JobHost: Send + Sync {
    fn job_started(&self, id: JobId, title: &str);
    fn job_progress(&self, id: JobId, done: u64, total: u64);
    fn job_finished(&self, id: JobId);
}

pub trait Platform: Send + Sync {
    fn on_low_memory(&self, f: Box<dyn Fn() + Send + Sync>);
    fn multicast_lock(&self, held: bool);
}
```

## 4. Engine ↔ UI protocol

- **Commands (UI → engine, bounded channel):** `Navigate { tab, location, generation }`,
  `Sort { tab, spec }`, `Select { tab, ids }`, `Open`, `StartJob`, `CancelJob`, `Rename`,
  `Create`, `Delete`, `Trash`, `Restore`, `Search`, `SetView`, `CloseTab`, `OpenTab`, `LowMemory`.
- **Events (engine → UI, bounded channel):** `ListingBatch { tab, generation, range }`,
  `ListingMetadata`, `ListingDone { tab, generation }`, `ListingError`, `JobProgress`,
  `JobDone`, `UndoChanged`, `IndexStatus`, `ThumbReady`, `Notice`.
- **Entry view:** UI holds an `EntryView` handle into the `rfa-core` arena (read-only). No copying
  of names per row. A batch event carries arena ids/ranges, not vectors of names.
- **Cancellation:** each new navigation bumps generation; old `CancelToken` is cancelled; a
  cancelled listing may emit one final `ListingDone{cancelled:true}` at most.

## 5. Freeze rule

WP-0 must publish the real Rust code in `crates/rfa-api` and a short `docs/wp/WP-0.md` stating any
deviation from this proposal. After freeze, only CRs approved per §8 of `AGENT_GUIDANCE.md` change
these types or traits.
