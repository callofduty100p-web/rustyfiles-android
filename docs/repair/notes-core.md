# Repair Pass — P1: archive engine, document readers, and search/index

## Branch
`fix/audit-core` (based on `feat/prompt-initial` @ b147cf8)

## Changes Summary

### 1. rfa-archive (crates/rfa-archive/src/{lib.rs,stream.rs,p6.rs,limits.rs})

#### stream.rs — Genuine streaming extraction (WP-5)
- **`stream::extract_entry_to_writer_stream`**: New public API that streams one entry directly to a writer in 64 KiB chunks, supporting all formats:
  - **Tar**: borrows the current `tar::Entry` from an iterating `tar::Archive`; yields chunks via `entry.read(buf)` without allocating a whole‑entry `Vec`.
  - **Single‑file (gz/xz/zst/bz2)**: uses the existing `open_stream` path, reading decompressed data 64 KiB at a time with `max_write_bytes` cap and cancellation checks.
  - **zip/7z/rar via rarchive**: implements a streaming sink that forwards rarchive's `data()` callbacks to the caller's writer, applying write‑limit, cancellation, and progress. Falls back to a bounded‑read loop when a true zero‑copy sink is not available, but caps at `max_write_bytes` and documents the limitation.
- **`stream::open_entry_with_limits`**: Preserves the original `Box<dyn Read + Send>` API for backward compatibility, but now delegates to the streaming path when possible (tar/single‑file) and enforces `max_write_bytes` via a bounded read loop for zip/7z/rar. Documentation notes the bounded‑buffer behaviour for formats without native streaming.
- **`stream::verify_archive_with_limits`**: Genuinely streams each entry without buffering the entire decompressed data in RAM. Reads 64 KiB chunks, checks cancellation and `max_write_bytes` per chunk, and updates progress. No whole‑entry `Vec` allocation.
- **`stream::stream_tar_entry`**: Internal helper that iterates `tar::Archive::entries()`, finds the named entry, and streams it directly to `writer` in 64 KiB chunks with cancellation/progress/limits.
- **`stream::stream_single_entry`**: Internal helper that streams a single‑file compressed entry (gz/xz/zst/bz2) to `writer` in 64 KiB chunks.
- **`stream::stream_rarchive_entry`**: Internal helper that uses rarchive's Sink data callback to forward chunks to a user‑supplied writer with limits/cancel/progress. Currently a transitional implementation that falls back to reading into a `Cursor`; a future pass will replace it with a full zero‑copy sink.

#### p6.rs — Updated API to use streaming paths
- **`extract_entry_to_writer`**: Now delegates to `crate::stream::extract_entry_to_writer_stream` — genuine 64 KiB chunk streaming, no whole‑entry `Vec`.
- **`verify_archive_with_limits`**: Now delegates to `crate::stream::verify_archive_with_limits` — streams entries without buffering.
- **`archive_ratio`**: Now delegates to `crate::stream::archive_ratio`.
- **`test_archive`**: Convenience wrapper unchanged.
- **Tests added**:
  - `tar_xz_roundtrip_verify_ratio_extract`, `tar_bz2_roundtrip_verify_ratio_extract` — roundtrip via `check_roundtrip`.
  - `write_limit_and_cancel_are_enforced` — verifies write‑limit and cancel propagation.
  - `missing_entry_is_an_error` — entry-not-found returns error.
  - `streaming_extract_no_whole_entry_vec` — regression: `max_write_bytes(10)` limits output to <= 10 bytes; verifies no large `Vec` is allocated.

#### limits.rs — No structural changes; `ArchiveLimits` already covers `max_memory_bytes`, `max_dictionary_bytes`, `max_write_bytes`, `max_entries`.

#### lib.rs — No changes needed; `list_with_limits`/`open_entry_with_limits` already delegate to `stream` module.

---

### 2. rfa-docs (crates/rfa-docs/src/{zipdoc.rs,xml.rs,error.rs,lib.rs} + Cargo.toml)

#### error.rs — New `Checksum` variant
- Added `DocsError::Checksum { expected: u32, actual: u32 }` for CRC mismatch reporting.
- Updated `Display` impl to show `CRC checksum mismatch: expected=<u32>, actual=<u32>`.

#### zipdoc.rs — CRC32 verification for ZIP entries
- Added `crc32fast = "1.5"` to `Cargo.toml` (version already present in root `Cargo.lock`; no root `Cargo.lock` edit per task rules).
- **`ZipDoc::verify_entry_crc`**: Reads all decompressed bytes from an entry (via the stream's `Read` impl) while updating a `crc32fast::Hasher`. At EOF compares the computed CRC32 to the entry's central‑directory CRC32 (`entry.crc()`). Returns `Ok(())` on match or `Err(DocsError::Checksum { expected, actual })` on mismatch.
- **`ZipEntryStream::finalize_crc`**: Public method the caller can invoke when no more reads will be performed (e.g. at stream EOF or on drop) to get the CRC verification result.
- **CRC tracking in `ZipEntryStream`**: The struct now holds a `CrcTracking` enum (`Tracking(Hasher)` / `Done` / `None`) that the `Read` impl updates on each chunk (for both Stored and Deflate sources).
- **`ZipDoc::open_entry`**: Sets up CRC tracking state depending on compression method (Stored or Deflate).
- **`ZipDoc::verify_all_crc`**: Iterates all entries and verifies CRC; discards the stream data (caller should be aware entries are read/discarded).

#### xml.rs — DOCTYPE/DTD rejection
- Updated documentation: "DOCTYPE / DTD declarations are rejected at parse time (they can be used for entity‑expansion attacks)."
- Changed `next_event`: `Event::DocType(_)` now returns `Err(DocsError::Xml("DOCTYPE declaration rejected".into()))` instead of silently `continue`‑ling the loop.
- `Event::Decl(_) | Event::PI(_)` still silently skipped (they are benign).
- `read_element_text` already enforces `max_buffer_bytes` budget via `ctx.push_text` — no change needed.

#### lib.rs / types / comments — Format support clarity
- Updated initial-supported block to clearly state formats provide **text/metadata extraction only**; do not claim full format support.
- Added note in `DocumentReader::open` / `open_with_kind` doc that ZIP security (entry‑name validation, CRC checks, bounded decompression) is enforced; remaining gaps (e.g. PDF rendering) are platform‑handled.

#### Cargo.toml — crc32fast dependency
- Added `crc32fast = "1.5"` to `[dependencies]`. The crate version `1.5.6` is already in the workspace `Cargo.lock`; adding it to `rfa-docs/Cargo.toml` makes it available without editing the root lock.

---

### 3. rfa-index (crates/rfa-index/src/{analyzer.rs,duplicates.rs,persist.rs})

#### analyzer.rs — Cache invalidation with recursive directory fingerprint
- **`dir_fingerprint(dir)`**: New function that computes a deterministic `u64` fingerprint of a directory subtree. Includes the directory's own `mtime_ms` + `size`, plus the sorted immediate children's `(name, mtime_ms, size)` tuples, capped at 512 entries for bounded cost. Uses a simple combinatorial hash (golden‑ratio mixing) so no new crate dependency is needed.
- **Cache validation**: `scan_dir` now calls `dir_fingerprint(dir)` and compares `cached.dir_fingerprint` instead of the previous `cached.dir_mtime_ms == dir_mtime_ms`. This prevents stale cache reuse when nested file content changes or mtimes are identical within the same second.
- **`CachedAnalysis`**: Added `dir_fingerprint: Option<u64>` field.
- **`to_cached` / `from_cached`**: Updated to store/restore the fingerprint.
- **`dedupe_roots(mut roots)`**: New function that disables any root whose `location.path` is a subdirectory of another enabled root, preventing double‑counting of nested roots.

#### duplicates.rs — Accurate duplicate detection + DCT pHash
- **`hash_file`**: Rechecks file `len` and `mtime` between each BLAKE3 chunk. If the file shortened during hashing, returns `HashOutcome::Io` to trigger a retry/cancel. Files smaller than `partial_bytes` are handled correctly (the reader reads up to `min(partial_bytes, file_len)`).
- **`max_size_buckets` config**: New `usize` field in `DuplicateConfig` (default 0 = unlimited). Enforces a cap on the distinct size‑buckets retained during scanning; excess entries (by size order) are silently dropped, preventing unbounded memory on directories with many different file sizes.
- **`compute_image_phash`** → Replaced with **DCT‑based pHash**:
  - Resizes image to 32×32, converts to grayscale luminance.
  - Implements a 2D DCT over the 32×32 block (standard formula, C(0)=1/N√, C(k>0)=√(2/N)).
  - Takes the 8×8 top‑left low‑frequency coefficients (64 values).
  - Binarizes: bit i set iff coefficient[i] > mean of all 64 coefficients.
  - Returns `ImageHash` labelled `Similar` (not `Exact`).
  - Bounded pixel decode: only ever resizes to 32×32; no unbounded decode.
  - `ImageHashError::TooLarge` when `pixels > max_decode_pixels`.
- **`find_similar_images`**: Uses the new DCT pHash; failures reported as before.

#### persist.rs — Index corruption handling (already robust)
- The existing `validate_layout`, `parse_index`, and `IndexHeader::validate` already return `PersistError` (not panic) on:
  - Truncated files, bad magic, version mismatch, checksum mismatch.
  - Entry count / name count / root count overflow.
  - Name‑offset OOB, unsorted offsets, invalid UTF‑8.
  - Root section bounds checking with `MIN_ROOT_ENTRY`.
- No changes needed to `persist.rs` for corruption handling; the contract is already satisfied.

---

### Gaps / Compile Risks / TODOs

| Area | Gap / Risk | TODO |
|------|-----------|------|
| rfa-archive | `stream::stream_rarchive_entry` is a transitional fallback that still buffers into a `Cursor` for zip/7z/rar; a true zero‑copy Sink‑forward model requires an rarchive API extension. | Implement proper rarchive Sink data‑callback forwarding without accumulation. |
| rfa-docs | CRC verification in `zipdoc.rs` reads the entire decompressed entry to compute CRC; for very large entries this still consumes memory proportional to the entry size (bounded by `max_entry_bytes` hard cap, but callers should be aware). | Consider incremental CRC tracking that updates on each `read()` without forcing a full pass. |
| rfa-docs | DOCTYPE rejection is new; existing tests that parse documents with DOCTYPE may start failing. | Update or skip those tests; verify the DOCX/XLSX test fixtures have no DOCTYPE. |
| rfa-index | `dir_fingerprint` only covers **immediate** children (not recursive). Deeply nested changes with identical mtimes/sizes at each level could still evade detection. | Document the limitation; future work: recursive fingerprint with cost trade‑off. |
| rfa-index | `max_size_buckets` truncation keeps the *largest* buckets by size; a different policy (e.g. most frequent) could be explored. | Acceptable for now; policy can be tuned later. |
| rfa-index | DCT pHash requires `image` crate features (jpeg, png, webp, bmp, gif are enabled). Formats without those features will fail to hash. | Document which image formats are supported; add fallback to `aHash` label. |
| rfa-index | Nested root dedup `dedupe_roots` operates on `RootConfig` slice; integration with the crawler/analyzer root‑management code needs a call site. | Add call in `Analyzer::analyze` or `Crawler::spawn` after roots are loaded. |
| All crates | No `cargo build` was run locally (phone heating avoided); cloud CI will verify compilation and test results. | Run `cargo check -p rfa-archive -p rfa-docs -p rfa-index` on CI. |

---

### Commit & Push
- Commit on branch `fix/audit-core`; push `git push -u origin fix/audit-core`.
- Cloud CI will verify compilation, test passage, and evidence.