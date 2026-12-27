# rfa-archive P6 completion (initial code)

- TAR.XZ (`txz`) and TAR.BZ2 (`tbz2`) creation already existed in `write_tar_xz` /
  `write_tar_bz2` via `lzma-rust2` and `bzip2`; they share the existing split-volume
  (`Part::Split`) path and `compress_with` format mapping. Module docs updated accordingly.
- New `crates/rfa-archive/src/p6.rs` (exported from `lib.rs`):
  - `extract_entry_to_writer(path, name, opts, limits, writer, progress, cancelled) -> Result<u64>`
    streams an entry to a writer in 64 KiB chunks, polls cancellation between chunks, emits
    `Progress`, and enforces `ArchiveLimits::max_write_bytes`.
  - `verify_archive_with_limits(path, opts, limits, progress, cancelled) -> Result<VerifyReport>`
    lists entries within limits and fully decodes every file entry with cancellation checks.
  - `test_archive(path, opts)` convenience wrapper with default limits/no-op callbacks.
  - `archive_ratio(path, opts, limits) -> Result<CompressionRatio>` reports archive bytes,
    uncompressed bytes, ratio and saved percent.
  - `VerifyReport { entries, files, bytes }`, `CompressionRatio`.
- Tests build synthetic archives in temp dirs for TAR.XZ and TAR.BZ2, verify round-trip
  creation/list/extract/ratio, missing-entry errors, write limit and cancellation.
- Known gap: `open_entry_with_limits` (pre-existing stream module) buffers the selected
  entry in memory up to `max_write_bytes` before returning the reader; true zero-buffer
  streaming into the writer is a follow-up. Not compiled locally (code-first pass).
