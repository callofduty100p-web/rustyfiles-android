# WP-2 — `rfa-core`: entry store and listing pipeline

*WP-2 note · 18 December 2026 · branch `wp/2-core`.*

Model: dispatched to `tokens/scaledown/toolcall` (route unavailable), executed on fallback
`tokens/deepseek/deepseek-v4.1-flash-1214`. No cheap-model delegation (arena, sort and pipeline
code stayed on the primary model).

Owns: `crates/rfa-core/`, this note. Nothing outside those paths was edited except the workspace
`Cargo.lock` entry that `cargo` writes automatically for the new workspace member (no root
`Cargo.toml` change: `members = ["crates/*"]` already picks the crate up).

## 1. Module map

| Module | Purpose |
| --- | --- |
| `arena` | struct-of-arrays entry store (`EntryArena`, `EntryView`), interned extensions/MIME, compact metadata columns, `u32` sort permutation |
| `sort` | natural comparison weights, collator hook, `SortSpec` comparison, permutation sort |
| `sink` | `ArenaSink` (`ListingSink` impl): batch copy into the arena, coalesced metadata ranges, bounded-channel event emission |
| `pipeline` | `ListingPipeline`: one cancellable job per navigation, generation tokens, terminal events |
| `snapshot` | `RFASNP01` snapshot format (encode/decode) and the byte-bounded `SnapshotCache` |
| `tabs` | `TabState` / `TabSet`: background tabs keep only path, scroll, sort/view and selected names |
| `memory` | `LowMemoryHub` + `ReleasableCache`: release caches on `Platform::on_low_memory` or `Command::LowMemory` |

## 2. Decisions

### 2.1 Arena layout (struct of arrays, no per-row objects)

One contiguous UTF-8 name arena plus parallel columns; a row is identified by its arena id
(`EntryId`). There is no `String`, `Arc<str>` or boxed object per row.

| Column | Type | Bytes/row (100k) |
| --- | --- | --- |
| names blob | `Vec<u8>` | 2,205,904 B (22.06 B/name average, mock names) |
| name offsets | `Vec<u32>` | 400,000 |
| name lengths | `Vec<u32>` | 400,000 |
| kind + flags | `Vec<u8>` (2 bits kind, 1 bit lossy name, 1 bit "metadata present") | 100,000 |
| extension id | `Vec<u16>` (interned, `u16::MAX` = none) | 200,000 |
| size | `Vec<u64>` | 800,000 |
| modified ms | 6-byte signed column | 600,000 |
| created ms | 6-byte signed column | 600,000 |
| attributes | `Vec<u8>` (overflow side list for bits above 8) | 100,000 |
| MIME id | `Vec<u8>` (interned, `u8::MAX` = none) | 100,000 |
| sort permutation | `Vec<u32>` | 400,000 |

* **Non-UTF-8 names**: `OsStr` names that are not valid UTF-8 (Unix arbitrary bytes, Windows
  ill-formed UTF-16) are stored in their lossy UTF-8 form (`OsStr::to_string_lossy`; invalid
  sequences become U+FFFD) and the row gets the `LOSSY_NAME` flag. Display and sorting always see
  valid UTF-8; byte-exact operations must use the backend's own name, not the arena.
* **48-bit timestamps**: milliseconds are stored in a 6-byte signed column (±4460 years). Values
  outside the range (or equal to the escape value) go to a normally empty overflow side list, so any
  `i64` round-trips exactly while normal metadata costs 6 instead of 8 bytes per row.
* **Interning bounds**: extensions are interned per arena (max 65 534 distinct, ASCII-lowercased,
  case-insensitive lookup); MIME strings are interned (max 255 distinct, further values stored as
  `None`; the extension still carries the type). Both tables are tiny next to the rows.
* `EntryView` is `Copy` and borrows the columns directly: reading a row or iterating the arena
  allocates nothing.

### 2.2 Sorting

Weights, digit-run handling and the collator-hook semantics are adapted from upstream
`crates/rf-core/src/sort.rs` (see §8). `rfa-core` differences: comparison runs on `EntryView`
rows, the `u32` permutation is sorted in place, ties fall back to the ascending arena id, and the
collator is an explicit `&dyn CharCollator` plus a process-wide install hook.

* Natural order: ASCII punctuation/symbols < digits < letters, case-insensitive, digit runs
  numeric ("file2" < "file10", no length limit, "file02" after "file2"), Turkish `ç ğ ı ö ş ü`
  beside their base letter, everything else by code point.
* Sort keys: `Name` (natural), `Size`, `Modified`, `Created`, `Type` (interned extension), plus
  the frozen `SortSpec` direction and `dirs_first` flag. Folders-first stays above the key in both
  directions (upstream semantics); the name tie-break follows the direction (upstream semantics);
  equal key *and* name keeps the insertion order (arena id tie-break) — the order is total and
  stable.
* Locale collator hook: `CharCollator` is asked **only** about two characters the built-in weights
  cannot place, so one source of order per pair and the order stays total. Android installs an
  implementation backed by `java.text.Collator` (pinyin/kana) once at startup with
  `set_char_collator(Arc<dyn CharCollator>)`; tests pass an explicit collator. `set_turkish_collation`
  switches the Turkish `I`/`i` rules.
* `sort_unstable_by` over the permutation plus the id tie-break is allocation-free here (measured:
  0 bytes for one 100k natural sort).

### 2.3 Listing pipeline

* One job per navigation: `ListingPipeline::navigate(tab, location, generation)` cancels the
  previous job's `CancelToken`, clears the shared arena (capacity kept) and starts one worker
  thread that calls `FsBackend::list` with an `ArenaSink`.
* Progressive: each backend batch becomes one `Event::ListingBatch { range }`; metadata is
  coalesced (256 pending items, or a batch boundary) into `Event::ListingMetadata { range }`
  instead of one event per row (100k rows → 196 batch events and ≤ 400 metadata events).
* Cancellation is checked between batches **and inside the arena write lock**, so a cancelled old
  job can never write into the arena after a newer navigation cleared it. Cancelling returns
  immediately (no join); the worker observes the token and emits exactly one terminal
  `ListingDone { cancelled: true }`. A successful listing emits `ListingDone { cancelled: false }`;
  a backend error emits `ListingError` (no `ListingDone`).
* Backpressure: the bounded event channel is polled with `try_send`; when it is full the worker
  waits and honours the cancel token, so a cancelled listing stops even if the UI is not draining.
  The terminal event is always delivered.

### 2.4 Snapshot persistence

* Format `RFASNP01` (version 1): a 128-byte header (magic, version, flags, entry count, name
  bytes, MIME count, location hash, payload checksum, ten `u64` section offsets) followed by ten
  8-byte-aligned fixed-width columns (names blob, name lengths, kind/flags, sizes, modified ms,
  created ms, attributes, MIME ids, MIME table, permutation).
* **Mmap-able, read safely here**: the layout is columnar and aligned so a crate allowed `unsafe`
  (`rfa-fs`, `rfa-index`) can `mmap` it read-only and borrow the columns. `rfa-core` forbids
  `unsafe`, and `memmap2`'s map constructors are `unsafe fn`, so this crate reads the file with
  `std::fs` and decodes the same byte slices through `decode_snapshot(bytes, location)` — a future
  mmap wrapper passes its mapped slice to the same function. **No `memmap2` dependency was added**
  (it would need `unsafe` in this crate).
* `SnapshotCache` keeps the last listing per location (file name derived from the location hash, so
  it survives process restarts), bounded by bytes with LRU eviction, and implements
  `ReleasableCache`: a low-memory event deletes every snapshot file.
* Flow: `ListingPipeline::show_snapshot` paints a cached listing for an instant first frame
  (batch + metadata + done events) and the caller then runs the rescan under the next generation;
  the file I/O happens on an engine worker, never on the UI thread.

### 2.5 Tab model and low memory

* `TabState` keeps only location, scroll offset, sort spec, view mode and the **selected names**;
  `TabSet` holds the tabs. A background tab holds no arena and no rows: the test measures
  < 1 KB for a tab with three selected names, independent of the listing size. Selection is kept by
  name so it survives after the arena is dropped and can be resolved again after a rescan.
* `LowMemoryHub` holds `Arc<dyn ReleasableCache>` entries; `attach_platform` installs the
  `Platform::on_low_memory` callback and `release_all()` is also called by the engine's
  `Command::LowMemory` handler. Released bytes are counted.

### 2.6 Dependencies, `unsafe`, concurrency

* `rfa-core` depends only on the frozen `rfa-api` (path dependency, `default-features = false`);
  `rfa-mock` is a **dev-dependency** for host tests and benchmarks. No new external crate, no
  licence change, no new root dependency.
* The library is `#![forbid(unsafe_code)]`. The only `unsafe` in this WP is the counting
  allocator in the integration test `tests/alloc_budget.rs` (a `GlobalAlloc` implementation
  requires `unsafe impl`/`unsafe fn`); it is a separate test crate with `SAFETY` comments and is
  never compiled into the library.
* One worker thread per active listing, std threads only, no async runtime; the UI thread never
  touches disk (snapshot I/O runs on an engine worker).

## 3. Measured numbers (host only — no device or emulator available)

Host: `DESKTOP-8EM05B7`, Intel Core i3-7130U @ 2.70 GHz, Windows 11 Pro, rustc/cargo 1.100.1
(pinned). **No Android device or emulator was available**, so every number below is a **host**
measurement; device numbers remain proposals. The host was shared with other agents' builds, so
timings varied between two benchmark runs (both are reported).

### 3.1 Heap budget, counting allocator (`tests/alloc_budget.rs`, debug test profile)

100 000 entries from the `rfa-mock` backend (22.06 B average name), metadata filled for every row:

| Measurement | Bytes | MiB |
| --- | --- | --- |
| Live arena heap after `shrink_to_fit` (**budget figure**) | 5 907 226 | 5.63 |
| Live arena heap before compaction (Vec growth slack) | 7 582 980 | 7.23 |
| Peak live bytes during the listing | 7 672 979 | 7.32 |
| `EntryArena::approx_heap_bytes()` (column capacities) | 5 907 226 | 5.63 |
| Allocations during the read/iteration path (100k rows) | **0** | 0 |
| Allocations during one 100k natural sort | **0** | 0 |

Steady state for 100k entries is **5.91 MB (5.63 MiB)**, below the "about 6 MB" target. The
transient peak during the listing is 7.32 MiB because `Vec` growth over-allocates; the pipeline
calls `shrink_to_fit()` when a listing completes, which returns the live figure to 5.63 MiB (the
compaction copies, so the peak above is the honest worst case).

### 3.2 Cancellation (mock backend, host)

`cancel` → terminal `ListingDone { cancelled: true }` on the event channel while a 100k mock
listing was running (event channel capacity 8): **95.9 µs** (assertion: < 10 ms). Cancelling does
not join the worker, so the call itself returns immediately.

### 3.3 Benchmark suite (`cargo test --release -p rfa-core --test bench -- --ignored --nocapture`)

Host, release build; two consecutive runs (run 1 / run 2):

| Benchmark | Run 1 | Run 2 |
| --- | --- | --- |
| Listing 1k through the pipeline (2 batches) | 54.0 ms | 76.5 ms |
| Listing 100k through the pipeline (196 batches) | 306.2 ms | 364.1 ms |
| Read/iterate 100k permuted rows (name + extension + meta) | 8.97 ms | 7.81 ms |
| Sort 100k, name ascending, dirs-first | 100.8 ms | 76.6 ms |
| Sort 100k, name descending, dirs-first | 114.2 ms | 86.1 ms |
| Sort 100k, size descending, dirs-first | 27.2 ms | 26.0 ms |
| Sort 100k, type ascending, dirs-first | 153.7 ms | 91.4 ms |
| Snapshot encode 100k (6 006 760 B = 5.73 MiB file) | 43.9 ms | 32.1 ms |
| Snapshot save 100k (file write) | 47.1 ms | 65.9 ms |
| Snapshot load 100k (decode into a fresh arena) | 228.7 ms | 176.4 ms |

The listing figures include thread start-up, event traffic and the final `shrink_to_fit`; the
spread between runs comes from the shared, loaded host.

## 4. Acceptance checklist

| Acceptance item | Result | Where |
| --- | --- | --- |
| 100k entries ≤ about 6 MB heap, counting allocator | **PASS** — 5 907 226 B (5.63 MiB) live | `tests/alloc_budget.rs` |
| No allocation per row on read/iteration path | **PASS** — 0 bytes over 100k rows read in three iteration styles | `tests/alloc_budget.rs` |
| Cancelling a listing returns in under 10 ms (mock backend) | **PASS** — 95.9 µs measured, assertion < 10 ms | `tests/pipeline.rs` |
| Property tests for sort stability/ordering incl. Unicode/numeric | **PASS** — antisymmetry/transitivity over a mixed Unicode+numeric alphabet, ASCII reference cross-check, permutation validity, dirs-first invariant, duplicate-row stability (30 random listings × 10 specs) | `tests/property_sort.rs` |
| Snapshot round-trip (save, reopen, rescan) | **PASS** — save → fresh cache instance loads from disk → pipeline rescan matches entry by entry; header alignment, checksum, wrong-location and truncation errors checked | `tests/snapshot.rs` |
| Low-memory release test | **PASS** — `FakePlatform::trigger_low_memory` and `LowMemoryHub::release_all` delete every snapshot file, `cached_bytes` → 0, released bytes counted | `tests/snapshot.rs` |
| Benchmarks + property tests | **PASS** — §3.3 suite, no criterion dependency | `tests/bench.rs` |
| `docs/wp/WP-2.md` with measured numbers | **PASS** — this note (host numbers labelled) | — |

### Commands run

From the WP-2 worktree `C:\Users\Sharif\AppData\Local\Temp\opencode\rustyfiles-wp2`, with
`C:\Users\Sharif\.cargo\bin` on PATH.

| Command | Result |
| --- | --- |
| `cargo test -p rfa-core` | PASS — 11 unit + 1 alloc-budget + 8 pipeline + 6 property + 4 snapshot tests, 0 failed, 1 bench ignored |
| `cargo test -p rfa-core --test pipeline -- --nocapture` | PASS — printed `cancel latency (mock backend, 100k listing): 95.9µs` |
| `cargo test --release -p rfa-core --test bench -- --ignored --nocapture` | PASS — numbers in §3.3 (run twice) |
| `cargo check --target aarch64-linux-android -p rfa-core` | PASS (exit 0; 2.00 s warm, 5.32 s first run) |
| `cargo clippy -p rfa-core --all-targets -- -D warnings` | PASS (no warnings) |
| `cargo fmt -p rfa-core` | applied (only inside the owned crate) |

## 5. Known gaps / not verified

* **No device, no emulator**: every number is a host number; the Android budgets (first paint
  ≤ 100 ms from a snapshot, low-memory release ≤ 50 ms) are unverified on hardware.
* `cargo check` for Android is compile-only: no APK link, no on-device run, no PSS measurement.
* The transient listing peak is 7.32 MiB until the listing completes and the arena is compacted. A
  backend that reported the entry count up front would allow exact pre-allocation, but the frozen
  `FsBackend::list` contract has no count — that would need a CR to `rfa-api`.
* Snapshot flow: the engine must call `show_snapshot` (preview generation) and then `navigate`
  (rescan generation). The frozen protocol has no "listing reset" event, so the rescan uses the next
  generation; a `ListingReset` event would be cleaner — possible CR for WP-0.
* Names that are not valid UTF-8 are stored lossily (U+FFFD) and flagged; exact-byte operations must
  use the backend's name, not the arena.
* Interning caps: 65 534 extensions and 255 distinct MIME strings per arena; further MIME values
  are stored as `None` (the extension still carries the type).
* The snapshot file stores the metadata columns in their 64-bit on-disk form, so the file
  (5.73 MiB for 100k) is larger than the in-memory arena (5.63 MiB).
* No mmap read path yet: reading is safe `std::fs`; a read-only mmap wrapper would have to live in
  a crate allowed `unsafe` (`rfa-fs`/`rfa-index`) and would call the same `decode_snapshot`.

## 6. Upstream usage

Adapted (not copied verbatim) from `gelenmedya/rustyfiles`, commit
`2fab328136c265ca2cedc6781af96cbe281e33af` (MIT, copyright (c) 2026 Özer Güzel (gelenmedya)):

| Local file | Upstream file | Changes |
| --- | --- | --- |
| `crates/rfa-core/src/sort.rs` | `crates/rf-core/src/sort.rs` | Comparison weights, digit-run handling, ASCII fast path, Turkish letters and the "collator only for unplaced characters" rule re-implemented for `EntryView` rows; explicit `CharCollator` trait plus a process-wide install hook; upstream's upper/lower/title helpers and multi-key chains dropped; stable arena-id tie-break added |
| `crates/rfa-core/src/sort.rs` (design) | `crates/rf-linux/src/collate.rs` | Collator-hook semantics kept (one source of order per pair, per-character sort keys cached by the platform crate); the glibc `strxfrm_l` implementation is not used — the Android `java.text.Collator` bridge belongs to WP-8/WP-9 |
| `crates/rfa-core/src/arena.rs` (design) | `crates/rf-core/src/entry.rs` | Upstream's `Arc<str>` rows replaced by the struct-of-arrays arena; upstream's thread-local extension interner replaced by per-arena interning with bounded tables |

**Action for WP-0 / orchestrator:** `UPSTREAM.md` is not owned by this WP, so the rows above were
not added there; please record them (file, upstream file, commit, changes) before merging.

## 7. Contract requests / CRs

None filed. Two optional CRs for `rfa-api` are noted in §5 (entry count in `FsBackend::list`,
`ListingReset` event); neither is needed for the current acceptance items.

## 8. Decisions summary for the reviewer

* Struct-of-arrays arena with a single UTF-8 name arena, `u32` offsets/lengths, interned
  extensions and MIME strings, compact metadata columns and a `u32` sort permutation; no
  `String`/`Arc<str>` per row; lossy-but-flagged representation for non-UTF-8 names.
* Natural sorting with the upstream weights and digit-run semantics, folders-first, direction-aware
  name tie-break, stable arena-id tie-break, and an Android-compatible collator hook that is only
  consulted for characters the built-in weights cannot place.
* One cancellable listing job per navigation, progressive batch events, coalesced metadata ranges,
  cancellation honoured between batches and inside the arena write lock, terminal event per
  generation.
* Snapshot format `RFASNP01`: columnar, 8-byte-aligned, checksummed, mmap-friendly, read safely in
  this crate; byte-bounded LRU cache; released on the low-memory event and on `Command::LowMemory`.
* Background tabs keep only path, scroll, sort/view and selected names (about 0 MB).
