# ARCHITECTURE — Stage 1 target design

*Stage 1 design · 2026-12-26 · proposed only; Stage 3 is not authorized and no production code is
changed in Stage 1.* Every claim below is **(verified)** against the current tree unless marked
**(assumed)** or explicitly proposed. This is a design to be challenged in Stage 2.

## 1. Goal and constraints

Keep the product intent (all-Rust core + Slint UI + minimal Android Java shim, low memory, fast
response) and the existing behavior of every implemented library and the seeded UI. Do **not** add
features, redesign UI, migrate frameworks, upgrade dependencies, or wire the currently missing
live-engine integration inside a refactor phase. The target separates:

1. **Platform-independent core**: models, listing/sort/arena pipeline, file operations, archive,
   thumbnails, index, preview, nearby/network, all testable on a desktop host.
2. **Application layer**: owns domain/session state, backend routing, jobs, cancellation, persistence
   paths and command/event reduction; depends inward on core, never on Slint or JNI.
3. **Platform adapter (Android)**: alone owns JNI/NDK/platform APIs and implements narrow `rfa-api`
   traits; no business state.
4. **UI shell**: Slint views + view state + view-model projection only; sends commands/events and
   never performs blocking I/O or holds JNI.

Current state (verified): `rfa-ui` is a standalone desktop Slint demo with **no** dependency on any
engine crate (`crates/rfa-ui/Cargo.toml`); `rfa-android` is a JNI adapter/self-test harness whose
`MainActivity` shows `Bridge.nativeSelfTest()` text; domain crates are host-tested but unwired; the
only cross-boundary violation is `rfa-net`'s optional dependency on `rfa-android`.

## 2. Target component diagram

```mermaid
flowchart TB
  subgraph Shells[Composition roots / shells]
    Desktop["rfa-ui desktop binary\nSlint AppWindow + winit"]
    AndroidShell["rfa-ui Android target (future wiring)\nSlint android-activity backend"]
  end

  subgraph UI["rfa-ui — presentation only"]
    Views["ui/*.slint views"]
    ViewState["View state + view models\nVM projection, focus, dialogs, gestures"]
  end

  subgraph App["rfa-app — application layer (NEW crate)"]
    Router["Backend router / Location registry\n(Direct, SAF trees, archive, mock, optional net)"]
    Session["Session & tab/pane domain state\ncommand/event reducer"]
    Jobs["Job queue, CancelToken, JobHost progress\noperation/copy/move/trash/undo orchestration"]
    Services["Thumb / Index / Preview / Nearby services"]
    Persistence["App data dir layout\n(journal, trash coords, settings, caches)"]
  end

  subgraph Core["Platform-independent domain crates (KEEP; split god files internally)"]
    API["rfa-api — contracts & traits"]
    CORE["rfa-core\narena, sort, listing pipeline, snapshot, tabs"]
    FS["rfa-fs\nDirectFs, SafFs, volumes, watcher"]
    OPS["rfa-ops\noperations, conflicts, trash, journal"]
    ARCH["rfa-archive\nlist/extract/compress/convert/edit"]
    THUMB["rfa-thumb\ndecode, caches, worker pool"]
    INDEX["rfa-index\nname index, search, crawl, persist"]
    PREVIEW["rfa-preview\ntext/image/archive preview"]
    NEARBY["rfa-nearby\nFerry QUIC/TLS/mDNS"]
    NET["rfa-net\nSFTP/FTP (feature net)"]
    MOCK["rfa-mock\ntest fixtures/fakes"]
  end

  subgraph Adapter["rfa-android — Android adapter only"]
    JNI["jni/ exports + panic guard + refs/exception"]
    Native["NativeBackend / ShellBackend impl\n(thin Java Bridge calls)"]
    Codec["codec.rs wire format"]
  end

  subgraph JavaShim["android/ Java shim (~300 lines)"]
    Bridge["Bridge.java JNI surface\n(thread-safe SAF sessions)"]
    Activity["MainActivity / Activity, lifecycle"]
    FGS["JobService foreground dataSync"]
    Provider["RfaProvider cache/shared provider"]
  end

  Desktop --> ViewState
  AndroidShell --> ViewState
  Views --> ViewState
  ViewState --> Session
  ViewState --> Router
  Session --> API
  Router --> API
  Jobs --> API
  Services --> API
  Persistence --> API
  App --> CORE
  App --> FS
  App --> OPS
  App --> ARCH
  App --> THUMB
  App --> INDEX
  App --> PREVIEW
  App -. optional .-> NEARBY
  App -. optional .-> NET
  CORE --> API
  FS --> API
  OPS --> API
  ARCH --> API
  THUMB --> API
  INDEX --> API
  INDEX --> FS
  PREVIEW --> API
  PREVIEW --> ARCH
  NEARBY --> API
  NET --> API
  MOCK -. dev/test only .-> API
  JNI --> Native
  Native --> Codec
  Native --> API
  JNI --> Bridge
  Bridge --> Activity
  Bridge --> FGS
  Bridge --> Provider
  Native -. injected as Arc<dyn rfa-api traits> .-> App
```

Dependency direction is **inward**: `UI → rfa-app → domain crates → rfa-api`; the Android adapter
implements `rfa-api` traits and is injected into `rfa-app` by the composition root. `rfa-app` never
imports `rfa-android` or `slint`; `rfa-android` never imports `rfa-app`/`rfa-ui`; `rfa-net` no longer
imports `rfa-android` (see §5).

## 3. Module responsibilities, interfaces, ownership, errors

| Module / crate | Responsibility | Public interface (target) | Allowed dependencies | State owner | Error propagation |
|---|---|---|---|---|---|
| `rfa-api` | Frozen-ish platform-neutral contracts: `FsBackend`, `ListingSink`, `ReadAt`/`WriteAt`, `SafBridge`, `MediaBridge`, `JobHost`, `Platform`, `VolumeProvider`, `Location`, `Meta`, `FsError`, `CancelToken`, protocol events/commands, channels | Existing traits/types; optional approved CRs only (e.g. SAF document-id capability; backend id in journal path if needed) | none (zero external deps, `forbid(unsafe_code)`) | none (values/tokens only) | `FsError` for storage; protocol `Event` variants |
| `rfa-core` | SoA `EntryArena`, sort/collation, `ListingPipeline` (one cancellable worker per navigation), snapshot encode/cache, tab state, low-memory hub | Existing public API (`EntryArena`, `ListingPipeline`, `SnapshotCache`, `TabSet`, `LowMemoryHub`) | `rfa-api` only | `ListingPipeline` owns current job/generation + arena `RwLock`; caller owns `EntryArena`/tab/caches | `FsError` via listing events; `SnapshotError`; poison/overflow converted to errors (no `expect`) |
| `rfa-fs` | Direct-path backend, SAF backend over `SafBridge`, volume catalogue, direct/inotify watcher | `FsBackend` impls (`DirectFs`, `SafFs`), `Volumes`, `watch*`, location encode/decode | `rfa-api` (+ `libc` on Unix); no backend-to-UI deps | watcher thread + `WatchGuard`; per-call SAF sessions guarded; volume provider injected | `FsError` via `map_io_error`/`map_saf_error`; cancellation via `CancelToken`; never swallow revoked grants |
| `rfa-ops` | Copy/move/delete/rename/mkdir, conflict policies, per-volume trash, persistent undo/redo journal, progress | `OperationsEngine`, operations fns, `Journal`, `Trash`, `OpError`/`ConflictPolicy` | `rfa-api` (+ `std::fs` only for direct-path trash/journal in target; no `rfa-fs`/adapter) | `OperationsEngine` owns job ids/backend/trash/journal handles; `Journal` owns entries + persist lock; `Trash` owns root/count cache | `OpError` wraps `FsError`/conflict/trash/journal errors; job result/error exposed to `rfa-app` (no lost errors) |
| `rfa-archive` | Archive list/open-stream/extract/compress/convert/edit with `ArchiveLimits` and path sanitization | Existing public `list*`, `extract*`, `compress*`, `convert`, `open_entry*`, `ArchiveLimits`; internal modules split | `rfa-api` + compression/crypto crates | per-call options/progress/cancel; no globals except translator/codepage config | `anyhow` at crate boundary mapped by `rfa-app`; `Cancelled`/`PasswordError` typed |
| `rfa-thumb` | Bounded image decode, byte-bounded memory/disk caches, worker pool, placeholders, low-memory hooks | `WorkerPool`, `MemCache`, `DiskCache`, `LowMemoryRegistry`, request/response types | `rfa-api` + image/exif/hash/cache crates | `WorkerPool` owns threads/channels/in-flight map; caches own `Mutex` state; low-memory registry | `DecodeError`/`DiskCacheError`/`WorkerPoolError`; poison recovered or surfaced, no panic |
| `rfa-index` | In-memory/on-disk name index, crawler/watcher integration, search/ranking/matching, persistence | `NameIndex`, `OwnedNameIndex`, `IndexManager`, `Crawler`, `Searcher`, `IndexPersistence` | `rfa-api`, `rfa-fs` (watcher), parking_lot/crossbeam/serde/etc | `IndexManager`/`Crawler` own index locks/watchers; searcher per query | `PersistError`/search errors; validation before allocation/slicing |
| `rfa-preview` | Bounded image/text/code preview, archive entry summary, external handoff classification | `ImagePreview`, `TextPreview`, `classify_extension`, `preview_archive_entries` | `rfa-api`, `rfa-archive` (archive listing), encoding/image/highlight crates | per-preview value state; explicit `release()`/Drop | `PreviewError` (wraps `FsError`, limits, decode) |
| `rfa-nearby` | Ferry v1 mDNS discovery/pairing/trust + QUIC/TLS transfer; upstream port | `Nearby`, `Config`, `NearbyListener`, `Offer`, `Peer`, `NetStatus`, `Platform`/`JobHost` hooks | `rfa-api` + tokio/quinn/rustls/mdns-sd/ring etc | `Nearby`/`Inner` owns 2-worker runtime, trust store, discovery, peers, conns, transfer tasks | `NearbyError`/`anyhow` normalized; callbacks via `NearbyListener`; no panic across runtime tasks |
| `rfa-net` | Feature-gated SFTP/FTP `FsBackend`; credential redaction/zeroize | `NetBackend`, `NetLocation`, `NetScheme`, `Keystore`, `FakeKeystore`, credential types | `rfa-api` only; optional network crates behind `net`; **no `rfa-android` dep** (keystore injected as `dyn Keystore`) | per-connection state owned inside backend/reader; runtime per backend instance (target improvement), not global | `NetError` mapped to `FsError` at trait boundary; explicit `Unsupported` not silent |
| `rfa-app` **(NEW, one crate)** | Application/session layer: backend router (`BackendId → Arc<dyn FsBackend>` plus trait objects for SAF/media/platform/job host), tab/pane/listing orchestration, job manager + progress/cancel, operation/undo/trash wiring, services (thumb/index/preview/ferry/net), settings/data-dir layout | `AppState` reducer; `Command`/`AppEvent` API; `AppHandle` start/stop; `VmSnapshot`-neutral queries; injectable platform traits | `rfa-api`, domain crates (`core`, `fs`, `ops`, `archive`, `thumb`, `index`, `preview`, optional `nearby`, `net`), std; **never** `slint`, `jni`, `rfa-android`, `rfa-ui` | owns domain/session state (tabs, pane locations, jobs, caches, services, persistence handles); UI owns ephemeral view state; adapter owns only platform handles | single `AppError`/`Event::Notice/ListingError/JobDone` surface; converts domain errors at boundary; no unwrap on I/O |
| `rfa-ui` | Slint presentation: `.slint` views, `AppVm` building, input/action dispatch to `rfa-app` commands, ephemeral view state (focus/dialog/scroll/hover/animation), accessibility/theme | Slint globals `VmStore`/`AppActions`; `bind_app(window, app_handle)`; no engine imports | `slint`, `rfa-app` only (no `rfa-fs`/`rfa-ops`/`rfa-android`/`rfa-net`) | view state in UI (per window); application state projected from `rfa-app` | receives typed errors as `Notice`/VM error fields; never blocks UI thread; no file/network calls |
| `rfa-android` | Android adapter: JNI exports (thin, panic-safe), `JniBackend`, `AndroidBridge`, `Shell`, codec, event/callback registry; implements `rfa-api`/`ShellBackend` traits; Java shim uses it | `JniBackend`, `AndroidBridge`, `Shell`, `NativeBackend`, `ShellBackend`, `EventBus`, codec; `JniBackend` passed to `rfa-app` at composition root | `rfa-api`, `jni`, (domain `rfa-net` trait only if `AndroidKeystore` lives here — see §5); **never** `rfa-ui`/`rfa-app` | only JVM/global-ref cache and Java handle state; no business state; Java `SESSIONS` made thread-safe inside shim | Java exceptions → `FsError` with pending exception cleared; panic guard at every export; returns safe defaults/errors, never unwinds |
| `rfa-mock` | Test/dev fixtures: synthetic listings, fake backends, in-memory demo dataset source | existing synthetic/fake APIs; optional memory backend for seeded UI | `rfa-api` only | per-instance fixture state | `FsError` |
| `android/` Java shim | Activity lifecycle, SAF picker/permissions, `DocumentsContract` cursor sessions, clipboard/keyboard, FGS notifications, cache/shared `ContentProvider` | `Bridge` static JNI surface; manifest components | Android framework only | Activity + Java platform handles; must be thread-safe where called from worker threads | Java exceptions mapped by JNI layer; no business logic |

## 4. State ownership and concurrency rules

- **rfa-app** owns domain/session state and all background work. UI state (focused node, open modal,
  hover, scroll offset, animation, text-field buffer) stays in `rfa-ui` view models. Adapter state
  is limited to JNI refs/caches and Java platform handles.
- **Never block the UI thread**: every `FsBackend`/SAF/direct/archive/index/thumb/net call runs on an
  `rfa-app` worker (existing `ListingPipeline` thread, job thread, or thumb pool); UI consumes
  `AppEvent`/snapshot updates on the UI thread. Commands/events use bounded channels
  (`DEFAULT_COMMAND_CHANNEL_CAPACITY=256`, `DEFAULT_EVENT_CHANNEL_CAPACITY=1024`).
- **Cancellation**: one `CancelToken` per listing generation/job, checked by domain crates; UI
  cancellation flips the token and does not join on the UI thread. Metadata/worker paths must be
  cancellation-safe and must not block scope exits on a full channel (fixes BUG-2 class).
- **Locks**: prefer per-instance `Mutex`/`RwLock` with poison recovery or typed errors; no lock held
  across JNI/Java callbacks or user callbacks; no process-wide mutable state outside `rfa-core`
  collation config (or move collation into app config later if needed) and `rfa-android` JVM caches.
- **JNI boundary**: each `extern "system"` export wraps its body in `catch_unwind` (unwind strategy)
  or is proven panic-free if abort strategy is chosen; clears pending Java exceptions; only one
  tracked global ref to `Bridge.class`; all Java cursor session maps/ids synchronized/atomic; no
  Java callbacks while holding Rust mutexes. `panic=abort` proposal conflicts with `catch_unwind` —
  decide strategy explicitly (target: **unwind for the Android cdylib** with panic guards, or abort
  only after auditing every export; Stage 2/owner decision).
- **Undo/journal and trash**: journal/trash are owned by `rfa-app` job orchestration, but their
  formats/engines stay in `rfa-ops`; multi-backend identity is carried by `Location`/`BackendId` (not
  hardcoded `BackendId(1)`). Trash remains direct-path-only unless a future approved feature adds a
  SAF trash backend; operations must fail explicitly (`Unsupported`) rather than fall back to host
  paths.
- **Platform behind narrow interfaces**: `SafBridge`, `MediaBridge`, `VolumeProvider`, `JobHost`,
  `Platform`, storage permission/shell calls, keystore trait. `rfa-app` receives
  `Arc<dyn ...>`/generic platform bundle; never imports JNI or Android types.

## 5. Dependency rules (enforceable)

- **R1**: `rfa-api` has zero external dependencies and no dependency on any workspace crate.
- **R2**: domain crates (`rfa-core`, `rfa-fs`, `rfa-ops`, `rfa-archive`, `rfa-thumb`, `rfa-index`,
  `rfa-preview`, `rfa-nearby`, `rfa-net`) depend only on `rfa-api` and domain crates inward of them
  (approved edges: `rfa-index → rfa-fs`, `rfa-preview → rfa-archive`); no domain crate depends on
  `rfa-app`, `rfa-ui`, `rfa-android`, or `slint`.
- **R3**: `rfa-app` depends on `rfa-api` + domain crates + std/approved runtime crates only; no
  `slint`, no `jni`, no `rfa-android`, no `rfa-ui`, no Java/Android APIs.
- **R4**: `rfa-ui` depends on `rfa-app` + `slint` (+ existing pure regex/i-slint-core as needed); no
  `rfa-fs`/`rfa-ops`/`rfa-android`/`rfa-net`/JNI imports; no file/network I/O in UI modules.
- **R5**: `rfa-android` depends on `rfa-api` + `jni` only (plus, if owner approves moving
  `AndroidKeystore` there, the `rfa-net` trait crate without enabling its `net` features, or better a
  narrow keystore trait in `rfa-api` — contract change requires approval). No dependency on
  `rfa-app`/`rfa-ui`.
- **R6**: `rfa-net` does not depend on `rfa-android`; its keystore is injected via its existing
  `Keystore` trait (`crates/rfa-net/src/credentials.rs`). `net` remains default-off.
- **R7**: `rfa-mock` is a dev/test dependency only and is never linked into production app crates.
- **R8**: only `rfa-fs` and `rfa-android` may use `unsafe`; every block has `// SAFETY:`;
  other crates use `#![forbid(unsafe_code)]` (or documented Slint `deny` exception in `rfa-ui`).
- **R9**: no path-dependency cycles; enforce R1–R8 in CI with a small dependency-rules check over
  `cargo metadata` (Phase 1).

```mermaid
flowchart LR
  UI[rfa-ui] --> APP[rfa-app]
  APP --> CORE[rfa-core]
  APP --> FS[rfa-fs]
  APP --> OPS[rfa-ops]
  APP --> ARCH[rfa-archive]
  APP --> THUMB[rfa-thumb]
  APP --> INDEX[rfa-index]
  APP --> PREV[rfa-preview]
  APP -. optional .-> NEAR[rfa-nearby]
  APP -. optional .-> NET[rfa-net]
  UI -. only in Android composition root .-> ADAPTER[rfa-android]
  ADAPTER --> API[rfa-api]
  CORE --> API
  FS --> API
  OPS --> API
  ARCH --> API
  THUMB --> API
  INDEX --> API
  INDEX --> FS
  PREV --> API
  PREV --> ARCH
  NEAR --> API
  NET --> API
  MOCK[rfa-mock] -. dev only .-> API
```

Note: the Android composition root (not yet implemented) is the only place that constructs both
`rfa-app` and `rfa-android` and passes the adapter's trait objects into `rfa-app`; it may be a thin
target inside `rfa-ui`'s Android binary/cdylib or a small shell crate only if Stage 2 finds that
necessary. No new composition crate is proposed now.

## 6. Crates vs plain modules decision

- **Keep the existing domain crate split.** `rfa-core`, `rfa-fs`, `rfa-ops`, `rfa-archive`,
  `rfa-thumb`, `rfa-index`, `rfa-preview`, `rfa-nearby`, `rfa-net` each have a clear single domain
  and host tests; merging them would enlarge compile/test surface and blur ownership. `rfa-archive`
  and `rfa-ui` god files are split into **modules inside the crate first** (no new crates for those
  splits).
- **Add exactly one crate, `rfa-app`.** Concrete reasons: (1) both the desktop UI and the future
  Android UI target need the same application/session/job logic without dragging Slint/JNI into
  tests; (2) a crate boundary lets `cargo metadata` enforce R3–R5; (3) it lets the seeded desktop
  demo and future live engine share one reducer/state model over `rfa-api` traits using `rfa-mock`
  fixtures, preserving behavior. If Stage 2 judges extraction premature before live wiring, the
  fallback is a plain `rfa-ui` module boundary now (no crate) until wiring starts; do not add both.
- **No new trait crate / VFS framework** beyond `rfa-api`. Existing `FsBackend`, `SafBridge`,
  `MediaBridge`, `JobHost`, `Platform` and `Keystore` are sufficient; add a trait only with a
  concrete caller and approved contract change.
- **No new async runtime**: keep std threads + `crossbeam-channel` + bounded `mpsc` for app/core/
  ops/fs/thumb/index/archive; `rfa-nearby` keeps its 2-worker tokio runtime; `rfa-net` keeps
  current-thread tokio behind its feature (target: one runtime per backend instance, not per call).

## 7. Error propagation

- Domain crates return typed errors: `FsError` from `rfa-api`/`rfa-fs`/`SafBridge`;
  `OpError`/`ConflictError`/`TrashError`/`JournalError` from `rfa-ops`; `PersistError` from
  `rfa-index`; `DecodeError`/`DiskCacheError`/`WorkerPoolError` from `rfa-thumb`; `PreviewError`;
  `NetError`; `NearbyError`; `SnapshotError`; `rfa-archive` maps `anyhow`/`PasswordError`/`Cancelled`.
- `rfa-app` maps all of these to one `AppError` (with `Cancelled`, `PermissionDenied`, `NotFound`,
  `Conflict`, `OutOfSpace`, `Unsupported`, `Io`, `Internal`) and emits bounded `Event`s
  (`ListingError`, `JobDone { result }`, `Notice`) — never unwraps I/O errors or drops a job error.
- `rfa-android` maps Java exceptions ↔ `FsError` in `exception.rs`/`jni_call`; catches panics at
  every export (panic strategy decision above) and clears pending Java exceptions before returning;
  `Bridge` callbacks emit `ShellEvent`s with bounded listener behavior (do not let a panicking
  listener abort the process; with unwind, isolate; with abort, forbid panics in listeners).
- UI displays errors from VM/events; no `Result`/panic escapes into Slint callbacks.

## 8. Rejected alternatives

1. **Monolithic single-crate rewrite** — rejected: loses crate-level boundaries/test isolation and
   would be a rewrite, not an incremental refactor.
2. **Splitting `rfa-archive` into several crates** — rejected for now: module split inside
   `rfa-archive` achieves readability without Cargo/publish overhead; revisit only if API boundaries
   prove stable.
3. **New generic VFS abstraction layer/trait crate** — rejected: `rfa-api` traits already provide
   the narrow interfaces; extra abstraction adds boundary crossings/clones without a caller.
4. **Making `rfa-ui` depend directly on `rfa-fs`/`rfa-ops`/`rfa-android` for speed** — rejected:
   would keep UI coupled to I/O/platform and prevent desktop testing; use `rfa-app`.
5. **Putting app state in `rfa-android` or exposing JNI types to `rfa-app`** — rejected: adapter
   must remain thin and replaceable/testable with host fakes.
6. **Moving all seeded UI logic into `rfa-core` immediately** — rejected: behavior risk and
   coupling; extract `rfa-app` first, keep `rfa-core` focused on arena/sort/listing/snapshot.
7. **UniFFI/Kotlin rewrite or UI toolkit migration** — rejected: outside refactor scope and
   contradicts owner decisions G1.1/G1.3.
8. **Adding a second async runtime or global event bus** — rejected: existing bounded
   channels/cancel tokens suffice; tokio stays confined to `rfa-nearby`/`rfa-net`.
9. **`panic=abort` plus `catch_unwind`** — rejected as currently proposed: `catch_unwind` cannot
   catch under abort; if abort is chosen, every JNI export must be audited panic-free instead.
10. **Changing `rfa-api` contracts in Stage 1/early phases** — deferred: any contract change needs
    a written CR with affected crates and tester-data impact (see `MIGRATION.md`).
