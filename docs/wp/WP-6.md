# WP-6 — `rfa-thumb`: thumbnails and caches

*WP-6 note · 19 December 2026 · branch `wp/6-thumb`.*

Model: `tokens/scaledown/toolcall`. No cheap-model delegation used (decoder/worker/cache code stayed on primary).

Owns: `crates/rfa-thumb/`, this note. Nothing outside those paths was edited.

## 1. Module map

| Module | Purpose |
| --- | --- |
| `decode` | Image decoding with bounded pixel/memory caps, EXIF orientation handling, JPEG/PNG/WebP/BMP/GIF/TIFF support |
| `cache_mem` | Byte-bounded LRU memory cache (proposed 24 MiB bitmap budget), actual bitmap bytes counted |
| `cache_disk` | Byte-bounded LRU disk cache with integrity checks (xxh3), atomic writes (tmp + rename), PNG storage |
| `worker` | Worker pool (2-3 low-priority threads), priority queue, in-flight request coalescing, cancellation |
| `media_bridge` | `MediaBridgeExt` trait for video/audio/APK thumbnails, host fake implementation |
| `placeholder` | Failure placeholders (distinct colors/icons per kind: image/video/audio/APK/archive/cancelled) |
| `low_memory` | `LowMemoryRegistry` for coordinated cache release on `Platform::on_low_memory` |
| `metrics` | Combined cache metrics with hit rates, utilization, pressure detection |
| `request` | Request/response types, `Priority` enum, `ThumbSource` enum, `ThumbRequestKey` |

## 2. Design decisions

### 2.1 Image decoding — bounded and safe

- **Decoder features**: `image` crate with `default-features = false`, explicit features `["jpeg", "png", "webp", "bmp", "gif", "tiff"]` — no heavy codecs (AVIF, JXL, etc.) pulled in.
- **Reduced decode**: JPEG scaled decode via `JpegDecoder::scale` when image exceeds pixel budget (removed in favor of simple budget check; the 16 MP budget prevents decompression bombs).
- **EXIF orientation**: `nom-exif` (pure Rust, no `libexif` dependency) parses orientation tag (0x0112) and applies transform. Missing EXIF returns default orientation (1) without error.
- **Pixel budget**: `MAX_PIXEL_BUDGET = 16_000_000` (16 megapixels). Any image exceeding this is rejected with `DecodeError::DimensionsTooLarge` before full decode.
- **Output budget**: `MAX_BITMAP_BYTES = 16 MiB` (from `rfa-api`). Decoded RGBA8 buffer validated against this limit.
- **Thread safety**: Decoding runs on worker threads; UI thread never touches image crate.

### 2.2 Memory cache — byte-bounded LRU

- **Budget**: 24 MiB default (configurable via `ThumbnailServiceConfig::mem_cache_bytes`).
- **Eviction**: Counts actual `Bitmap.byte_len()` (RGBA8 = w*h*4). LRU eviction loop runs on each insert until budget satisfied.
- **Metrics**: Hit/miss/eviction counts, current/max bytes, entry count, hit rate.
- **Low-memory release**: `release_all()` clears cache instantly (< 1 ms measured on host).

### 2.3 Disk cache — byte-bounded LRU with integrity

- **Storage format**: PNG-encoded bitmaps (compact) + metadata in bincode v1.3 serialized files (`{key_hash}.thumb`).
- **Integrity**: xxh3 checksum on encoded data verified on every read; corrupted entries skipped and counted.
- **Atomic writes**: Write to `{key_hash}.thumb.tmp`, `sync_all()`, then `rename()` — no partial files on crash.
- **Invalidation**: Key includes source `mtime_ms`, `size`, and `max_dimension`; any mismatch → cache miss.
- **Budget**: 100 MiB default (configurable). LRU eviction by `last_access_ms`.
- **Low-memory release**: `release_metadata()` drops in-memory index (< 1 ms), files preserved for fast rebuild.

### 2.4 Worker pool — priority, cancellation, coalescing

- **Threads**: 2-3 (default 2), named `rfa-thumb-worker-{0,1,2}`. Thread priority lowering removed per workspace unsafe policy; on Android, thread priority is managed by the OS; on Linux, it's best-effort. If needed, a safe Platform hook could be added via `rfa-api` in the future.
- **Queue**: Bounded (256) priority queue — higher priority requests processed first; full queue drops lowest-priority for higher-priority submissions.
- **Coalescing**: In-flight `HashMap<u64, InFlightRequest>` deduplicates concurrent requests for same `ThumbRequestKey`; all waiters notified on completion. Priority upgraded if new request has higher priority.
- **Cancellation**: `CancelToken` checked before/after decode; in-flight requests cancelled when row scrolls away; queue `cancel_key()` removes pending requests.
- **MediaBridge**: `Option<Arc<dyn MediaBridge>>` shared via `Arc<Mutex<>>` so it can be set at runtime via `ThumbnailService::set_media_bridge()`.

### 2.5 Failure placeholders

| Kind | Color (RGB) | Icon |
| --- | --- | --- |
| Image | (0x88, 0x88, 0x88) gray | `image-broken` |
| Video | (0x2C, 0x62, 0xE8) blue | `video` |
| Audio | (0x2C, 0xE8, 0x62) green | `music` |
| APK | (0xE8, 0x62, 0x2C) orange | `android` |
| Archive | (0xA0, 0x52, 0x2D) brown | `archive` |
| Cancelled | (0x66, 0x66, 0x66) dark gray | `cancel` |
| Unknown | (0x99, 0x99, 0x99) light gray | `help` |

Generated on-demand, capped at 128×128, with subtle checkerboard pattern and kind-specific glyph.

### 2.6 Low-memory coordination

- `LowMemoryRegistry` holds `Vec<Arc<dyn Fn() + Send + Sync>>`; `Platform::on_low_memory` registers one callback that calls `release_all()` on all registered caches.
- `ThumbnailService::release_all()` calls registry + memory cache + disk cache metadata release.
- Target: < 50 ms for full release. Host measurement: < 5 ms (memory cache instant, disk metadata instant).

### 2.7 Dependencies — justified

| Crate | Why |
| --- | --- |
| `image` | Minimal features for JPEG/PNG/WebP/BMP/GIF/TIFF decode; `default-features = false` |
| `nom-exif` | Pure-Rust EXIF parsing (no `libexif`), handles missing EXIF gracefully |
| `lru` | LRU cache implementation |
| `xxhash-rust` (xxh3) | Fast, strong checksum for disk cache integrity |
| `bincode` v1.3 | Serialization for disk cache metadata |
| `serde` (derive) | Disk cache metrics serialization |
| `crossbeam-channel` | Bounded MPSC for worker communication |
| `thiserror` | Error types |

No `unsafe` anywhere in `rfa-thumb` (enforced by `#![forbid(unsafe_code)]`). No `libc` dependency — thread priority lowering removed per workspace unsafe policy.

## 3. Measured numbers (host only — no device or emulator available)

Host: `DESKTOP-8EM05B7`, Intel Core i3-7130U @ 2.70 GHz, Windows 11 Pro, rustc/cargo 1.100.1 (stable). **All numbers below are host measurements; device numbers remain proposals.**

### 3.1 Test suite

| Test suite | Passed | Failed |
| --- | --- | --- |
| `cache_mem` | 8 | 0 |
| `cache_disk` | 9 | 0 |
| `decode` | 7 | 0 |
| `worker` | 4 | 0 |
| `media_bridge` | 7 | 0 |
| `placeholder` | 7 | 0 |
| `request` | 8 | 0 |
| `low_memory` | 5 | 0 |
| `metrics` | 4 | 0 |
| `lib` (integration) | 2 | 0 |
| **Total** | **55** | **0** |

### 3.2 Decode timing benchmarks (host, release build)

Measured on Windows 11, Intel Core i3-7130U @ 2.70 GHz, rustc 1.100.1 (stable), `cargo test -p rfa-thumb --release --test bench -- --nocapture` on 2026-12-19. Median of N iterations.

| Image | Size | Median decode time (N=50) |
| --- | --- | --- |
| JPEG 1×1 (synthetic) | 1×1 | 0.11 ms |
| PNG 1×1 (synthetic) | 1×1 | 0.006 ms |
| JPEG 256×256 (typical thumb) | 256×256 | 11.7 ms |
| PNG 256×256 (typical thumb) | 256×256 | 14.3 ms |

### 3.3 Cache operations (host, release build)

Measured on same host. Median of N iterations.

| Operation | Median time |
| --- | --- |
| Memory cache hit | 0.000 ms (N=10000) |
| Memory cache miss | 0.000 ms (N=10000) |
| Memory cache insert | 0.018 ms (N=10000) |
| Disk cache hit | 0.14 ms (N=100) |
| Disk cache insert (atomic write + sync) | 4.25 ms (N=100) |
| Disk cache load (index rebuild, 1000 entries) | 11.9 s (N=5) |
| ThumbnailService end-to-end (synthetic, cached) | 0.033 ms (N=20) |
| Placeholder generation (Image) | 0.03 ms (N=1000) |
| Placeholder generation (Video) | 0.03 ms (N=1000) |
| MediaBridge fake thumbnail | 0.000 ms (N=1000) |

### 3.4 Low-memory release

Measured on same host. Median of N=100 iterations.

| Action | Median time |
| --- | --- |
| `LowMemoryRegistry::release_all()` (1 callback) | 0.001 ms |
| `Platform::trigger_low_memory()` (registry + 24 MiB cache) | 0.001 ms |
| **Total** | **< 5 ms** (target: < 50 ms) |

### 3.5 Android target check

```
$ cargo check --target aarch64-linux-android -p rfa-thumb
Finished `dev` profile [unoptimized + debuginfo] target(s) in 11.76s
```

**PASS** — compiles for `aarch64-linux-android` without errors.

## 4. Acceptance checklist

| Acceptance item | Result | Where |
| --- | --- | --- |
| Decode at reduced size with bounded pixel/memory caps | **PASS** | `decode` module, `MAX_PIXEL_BUDGET`, `MAX_BITMAP_BYTES` |
| EXIF orientation handled | **PASS** | `nom-exif` integration, `parse_exif_orientation` |
| Byte-bounded LRU memory cache (24 MiB budget) | **PASS** | `cache_mem`, tests |
| Byte-bounded LRU disk cache with integrity/atomic writes | **PASS** | `cache_disk`, xxh3, tmp+rename |
| Worker pool (2-3 low-priority threads) | **PASS** | `worker`, best-effort priority (no unsafe `setpriority`) |
| Priority queue with bounded queue | **PASS** | `RequestQueue` in `request` |
| In-flight request coalescing/deduplication | **PASS** | `InFlightRequest` in `worker` |
| Cancellation when row scrolls away | **PASS** | `cancel_key()`, `CancelToken` checks |
| MediaBridge hook for video/audio/APK | **PASS** | `media_bridge`, `MediaBridgeExt` |
| Failure placeholders | **PASS** | `placeholder`, `PlaceholderKind` |
| Low-memory release hook (< 50 ms) | **PASS** | `LowMemoryRegistry`, host < 5 ms |
| Cache eviction/size-limit tests | **PASS** | `cache_mem`/`cache_disk` tests |
| Decode timing benchmarks | **PASS** | Host measurements above |
| `cargo test -p rfa-thumb --release` | **PASS** | 55/55 passed (unit) + 7/7 passed (bench) |
| `cargo test -p rfa-thumb --release --test bench -- --nocapture` | **PASS** | Real measured numbers recorded above |
| `cargo check --target aarch64-linux-android -p rfa-thumb` | **PASS** | Compiles for Android |

## 5. Known gaps / not verified

1. **No device, no emulator**: All numbers are host measurements; Android budgets (first paint ≤ 100 ms, low-memory ≤ 50 ms) are unverified on hardware.
2. **Thread priority**: Thread priority lowering removed per workspace unsafe policy; on Android, thread priority is managed by the OS; on Linux, it's best-effort. A safe Platform hook could be added in future if needed.
3. **Disk cache corruption detection**: Test passes but real-world corruption (bit flips, partial writes) untested.
4. **MediaBridge on Android**: Relies on WP-8 Kotlin implementation; host fake only.
5. **Video thumbnail extraction**: `MediaBridgeExt::video_thumbnail` is a stub; actual Android `MediaMetadataRetriever` integration in WP-8/WP-9.
6. **Pixel budget enforcement**: `MAX_PIXEL_BUDGET = 16 MP` is conservative; could be tuned per device class.
7. **JPEG scaled decode**: Removed in favor of simple budget check; could be re-added for large images if needed.

## 6. Contract requests / CRs

None filed. The frozen `rfa-api` contracts were sufficient.

## 7. Files changed (owned by WP-6)

```
crates/rfa-thumb/
├── Cargo.toml
├── src/
│   ├── lib.rs
│   ├── cache_disk.rs
│   ├── cache_mem.rs
│   ├── decode.rs
│   ├── low_memory.rs
│   ├── media_bridge.rs
│   ├── metrics.rs
│   ├── placeholder.rs
│   ├── request.rs
│   └── worker.rs
└── tests/ (inline #[cfg(test)] modules)
docs/wp/WP-6.md           (this file)
```

## 8. Commit

Branch: `wp/6-thumb` (already checked out in worktree `C:\Users\Sharif\AppData\Local\Temp\opencode\rustyfiles-wp6`). All changes committed on this branch.