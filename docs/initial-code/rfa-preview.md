# Initial P4/P7 preview/thumbnail engine code — report

Branch: `feat/init-preview-thumb` (base `16f55ef`)
Owner instruction: write all code first, skip compilation/testing for this phase.
Status: **built, not verified** (no cargo build/test/clippy run; no device; per repository rules no unmeasured numbers are reported).

## Scope

Additive changes only. Existing public APIs and existing unit tests in `rfa-preview` and `rfa-thumb` are preserved. No `viewer.rs` created (viewer registry is lead-owned). Root `Cargo.toml`/`Cargo.lock` untouched. Only crate-local `Cargo.toml` files were edited, using dependency versions already present in `Cargo.lock`.

## `rfa-preview` — new modules

### `src/hex.rs` — bounded windowed hex + ASCII dump (P7 §Hex)
- `load_hex_window(reader, total_size, offset, cap_bytes, bytes_per_row, cancel)` -> `HexWindow`: streams at most `cap_bytes` (clamped to `MAX_HEX_WINDOW_BYTES = 64 KiB`), clamps `offset` to `total_size`, aligns down to row width, builds `HexRow`s. Cancellation checked before every read.
- `HexRow`: `hex_text(bytes_per_row)`, `ascii_text()`, `format_row(index)`, `format_text()`, `row_for_offset(offset)`, `selected_bytes(selection)`, `copy_selection(selection)`.
- `HexWindow`: `window_bytes()`, `end_offset()`, `row_count()`, `is_empty()`, `truncated`.
- `HexSelection`: half-open range, `new(anchor, focus)`, `from_len(start, len)`, `len`, `is_empty`, `contains`, `clamp_to(total_size)`.
- Helpers: `clamp_offset`, `aligned_offset`, `offset_of`, `next_window_offset` (page up/down), `format_hex_bytes`.
- `find_bytes(reader, total_size, needle, start_offset, max_scan_bytes, cancel)` -> `Option<u64>`: streaming chunked search with `needle.len()-1` carry buffer for cross-chunk matches, capped at `MAX_HEX_SEARCH_SCAN_BYTES = 16 MiB`.
- `find_bytes_wrapped(...)` -> `Option<HexSearchResult>`: same search, then wraps to offset 0; reports `wrapped`.
- `read_hex_range(reader, range, max_bytes, cancel)` -> `Vec<u8>`: bounded range read with `LimitExceeded` on overflow.
- `HexDumpOptions` (row width clamped 1..=64), constants `DEFAULT_HEX_WINDOW_BYTES`, `MAX_HEX_WINDOW_BYTES`, `DEFAULT_HEX_BYTES_PER_ROW`, `MAX_HEX_BYTES_PER_ROW`.
- Tests: row formatting/offsets, alignment/cap, past-EOF empty window, limit clamping, cancel token, cross-chunk needle search, start/scan limits, wrapped search, selection/jump helpers, read-range limit. Synthetic/`BytesReader` only — no real files.

### `src/markdown.rs` — basic Markdown block renderer/preview (P7 §Markdown)
- Uses `pulldown-cmark 0.13.6` (already in `Cargo.lock`), parser-only, no HTML backend. `pulldown-cmark` version already exists in `Cargo.lock`, so no pure-Rust fallback was needed.
- `render_markdown(source)` / `render_markdown_with_limits(source, limits, cancel)` -> `MarkdownDocument` (blocks + `truncated`). Input truncated at UTF-8 boundary to `MAX_MARKDOWN_PREVIEW_BYTES (2 MiB)`; renderer caps blocks (`DEFAULT_MAX_MARKDOWN_BLOCKS = 4096`) and chars (`DEFAULT_MAX_MARKDOWN_CHARS = 512 KiB`).
- `MarkdownBlockKind`: `Heading { level }`, `Paragraph`, `CodeBlock { language }`, `Quote { depth }`, `ListItem { ordered, index, depth }`, `Rule`, `Table { headers, rows }`, `Html`.
- `MarkdownDocument::plain_text()` flattens blocks (tables joined with `|`, rules as `---`).
- Links render as `label (url)`, images as `![alt](url)`, inline emphasis markers stripped, tables require `Options::ENABLE_TABLES`, tasklists/strikethrough/footnotes enabled.
- `load_markdown_preview(reader, total_size, offset, cap_bytes, cancel)` -> `MarkdownPreview`: bounded window read, rejects NUL bytes as `BinaryContent`, detects encoding via `encoding.rs`.
- Cancellation checked each parser event; limits respected.
- Tests: headings/paragraphs/code/quotes, links/images/ordered+unordered lists, tables, block/char truncation, cancel, bounded window + binary rejection, plain-text flattening. Synthetic reader only.

### `src/editor.rs` — editing model (P7 §Editor), no UI
- `TextBuffer`: byte-offset `String` + `line_starts` index; `line`, `line_range`, `line_count`, `line_of_offset`, `line_col`, `offset_of` (line, char column), `validate_offset/range`, `is_char_boundary`, `insert`/`delete`/`replace`. Line index rebuilt on mutation; `line_index_bytes()` for memory accounting.
- `TextEditor`: `new` / `with_limits(max_bytes, max_undo_bytes)`; `is_dirty`, `mark_saved`, `read_only`, `undo`/`redo` (bounded range-edit history, `MAX_UNDO_ENTRIES = 256`, `DEFAULT_MAX_UNDO_BYTES = 4 MiB`), `find_next`/`find_all` (literal + regex, case, whole-word, wrap), `replace_all` (single undoable step, literal `$`-verbatim or regex `$n` expansion, `max_replacements` cap), `goto_line`, `line`, `line_count`, `encode(encoding, line_ending)`, `save_as(path, SaveOptions)`, `from_snapshot`.
- `FindOptions`: `case_sensitive`, `whole_word`, `use_regex`, `wrap`; `TextMatch { range, line }`.
- `TextEncoding`: `Utf8`, `Utf8Bom`, `Utf16Le`, `Utf16Be`, `Windows1252` via `encoding_rs`; `detect`, `decode`, `encode`, `label`; lossy flags reported.
- `LineEnding`: `Lf` / `CrLf`; `detect_line_ending`, `normalize_newlines`, `encode_text`.
- `load_document(bytes, read_only)` -> `LoadedDocument`: detect encoding/line-ending, normalize buffer to LF, remember original line ending for saves, `read_only` honored.
- Crash recovery / autosave:
  - `EditorSnapshot { original_path, encoding, line_ending, revision, saved_unix_ms, content }` with versioned checksummed binary format: `RFAESNP1` magic, u16 version, u8 encoding, u8 line ending, u16 reserved, u64 saved_ms, u64 revision, u32 path_len (u32::MAX = none), path bytes, u64 content_len, content bytes, trailing SHA-256. `to_bytes` / `from_bytes` verify magic + checksum, reject bad versions/truncation/trailing bytes/oversized content (`MAX_SNAPSHOT_BYTES = 32 MiB`).
  - `SnapshotStore`: `write` (atomic via `write_file_atomic`), `read`, `remove`, `list`, `snapshot_path` (SHA-256 hash of original path -> `edit-<16 hex>.snap`).
  - `AutosavePolicy { interval_ms, max_snapshot_bytes }`: `is_due(now_ms, last_save_ms, dirty)`, `snapshot(...)`.
- Atomic Save As (`write_file_atomic` / `save_text_atomic`): temp file via `OpenOptions::create_new` in destination dir, `write_all` + `flush` + `sync_all`, then hard-link (atomic no-replace) with rename fallback on filesystems without hard links; re-checks destination exists before rename; directory fsync best-effort; temp file removed on every error path. `SaveOptions.overwrite == false` refuses to overwrite existing file (`AlreadyExists`). Never truncates the original on encode/I/O failure. `UnmappableCharacters` error for encodings that cannot represent the text.
- `EditorError`: `Io`, `InvalidOffset`, `NotCharBoundary`, `ReadOnly`, `TooLarge`, `AlreadyExists`, `InvalidRegex`, `EmptyPattern`, `InvalidPosition`, `UnmappableCharacters`, `InvalidSnapshot`, `SnapshotTooLarge`.
- Tests: line index/positions incl. Unicode, insert/delete/replace, undo/redo/dirty tracking + read-only, byte limit + undo memory bounding, find/replace-all (literal + regex + capture expansion + max replacements + whole word + wrap + invalid regex + empty pattern), goto line, encoding round-trips + Windows-1252 lossy, line-ending detection/normalization, load_document, snapshot roundtrip + tamper + store, autosave policy, atomic save-as (no overwrite, overwrite, unmappable-chars, no temp leftovers, Unicode filename). `tempfile` only — no real user files.

### `src/properties.rs` — streaming hashing + properties (P4 §Properties, P7 detection)
- `HashAlgorithm`: `Md5`, `Sha1`, `Sha256`, `Sha512`; `FileHashes { bytes_hashed, md5, sha1, sha256, sha512 }`; `hash_selected` / `hash_selected_with_progress` / `hash_all` / `hash_reader`: one streaming pass over `ReadAt`, all selected hashes computed together, bounded `HASH_CHUNK_BYTES = 64 KiB`, cancel-checked each read, progress callback.
- `Md5`: small pure-Rust MD5 (RFC 1321) because `md-5` is NOT in `Cargo.lock`; documented with TODO-style note that it is not for cryptographic use. Tested against RFC 1321 known vectors incl. streaming in odd chunks.
- SHA-1 / SHA-256 / SHA-512 via `sha1 0.10` / `sha2 0.10` (both already in `Cargo.lock`).
- `compare_hashes`, `format_exact_bytes`, `format_readable_size` (Binary/Decimal), `format_size_with_exact`, `hex_preview`.
- `DetectedFormat` (Jpeg, Png, Gif, WebP, Bmp, Tiff, Pdf, Zip, Gzip, SevenZip, Rar, Ogg, Mp3, Mp4, Matroska, Sqlite, Elf, Wasm) + `detect_format_from_magic` magic-byte detection; `is_image()`; `guess_mime(extension)`.
- `image_dimensions_from_bytes`: PNG, GIF, BMP, JPEG (SOF scan), WebP (VP8/VP8L/VP8X) dimensions from header only, no decode. `image_dimensions_from_reader`: bounded header scan (`MAX_IMAGE_DIMENSION_SCAN_BYTES = 512 KiB`), cancel-checked.
- `FileProperties` + `properties_for_path` / `properties_from_metadata` (name, ext, MIME, size, dir/readonly/hidden, dates, unix permissions); `with_content_info`; `rows()` (omits absent values — no fake data); `rows_with_hashes`.
- Tests: MD5 known vectors + streaming, all-hashes single pass vs known vectors (incl. empty input + single-algorithm), large synthetic hash + cancel + progress, size formatting, format/mime detection, PNG/JPEG/BMP/GIF/WebP dimension parsing, reader bound + cancel, properties rows + hashes, hash compare/hex preview. `tempfile` + synthetic readers only.

### `src/image_view.rs` — extended with pure image edits
- `ImageEdit`: `RotateCw90`, `RotateCcw90`, `Rotate180`, `FlipHorizontal`, `FlipVertical`, `Crop { x, y, width, height }`, `ResizeToFit { max_edge }`.
- `ImagePreview::apply_edit(edit)`, `rotate_cw90/ccw90/180`, `flip_horizontal/vertical`, `crop`, `resize_to_fit`; bounds-validated, resets viewport, errors if buffer released (`InvalidEdit`).
- `fit_within(width, height, max_edge)` aspect-preserving target size.
- `PreviewError::InvalidEdit` variant added.
- `pixel_at(x, y)` accessor.
- Tests: `fit_within`, rotate/flip/crop/resize on a 2x2 RGBA buffer incl. bounds validation and post-release error.

### `src/lib.rs`
- Exports all new modules and their public items. Added `PreviewError::InvalidEdit`. Existing exports (`encoding`, `highlight`, `image_view`, `text`, `classify_extension`, `preview_archive_entries`, `PreviewKind`, `ArchivePreviewEntry`, and their tests) preserved unchanged.

### `crates/rfa-preview/Cargo.toml`
- Added `pulldown-cmark = { version = "0.13", default-features = false }`, `regex = { version = "1.13", default-features = false, features = ["std", "unicode", "perf"] }`, `sha1 = { version = "0.10", default-features = false }`, `sha2 = { version = "0.10", default-features = false }`; `dev-dependencies: tempfile = "3.10"`. All versions already in `Cargo.lock`. `default-features = false` retained.

## `rfa-thumb` — improved media/thumbnail code

### `src/media_bridge.rs`
- New URI prefixes: `VIDEO_PREFIX`, `VIDEO_FRAME_PREFIX`, `AUDIO_PREFIX`, `APK_PREFIX`, `DOCUMENT_PREFIX`.
- `MediaThumbnailSource` gains `VideoFrame` and `Document` (additive).
- `DocumentKind` (`Pdf`, `Office`, `Epub`, `Other`) with `code`/`from_code`/`label`/`from_uri`.
- Value types: `VideoFrameRequestSpec { timestamp_ms, max_px }`, `AudioCoverRequestSpec { max_px }`, `DocumentThumbnailSpec { page_index, max_px, kind }`.
- URI builders: `video_frame_uri`, `document_page_uri`, `audio_cover_uri`, `apk_icon_uri`.
- `MediaBridgeHooks` trait (default impl for any `MediaBridge + ?Sized`): `video_frame_thumbnail`, `audio_cover_thumbnail`, `document_thumbnail`, `apk_icon_thumbnail`.
- `TypedMediaUri` + `parse_media_uri(request_uri)` (scheme + `#t=`/`#p=`/`#w=`/`#k=` fragment parsing).
- `MediaThumbnailValue { source, uri, max_px, timestamp_ms, page_index, document_kind }` + `from_uri` / `request_uri` (normalized typed URI usable as cache key — frame/page differences are encoded in `source_id`, so `ThumbRequestKey` needs no struct change).
- `get_media_thumbnail` tries bare URI, typed prefixes, then normalized URI.
- Existing `MediaBridgeExt`, `FakeMediaBridgeExt`, `validate_bitmap`, `scale_bitmap_if_needed`, `compute_target_size`, and all existing tests preserved.
- New tests: `document_kind_from_uri`, `parse_typed_media_uris`, `media_thumbnail_value_roundtrip`, `hooks_use_typed_uri_schemes` (RecordingBridge), `get_media_thumbnail_falls_back_to_typed_prefix`. No temp files.

### `crates/rfa-thumb/src/lib.rs`
- Exports new `media_bridge` items additively (`DocumentKind`, `VideoFrameRequestSpec`, `AudioCoverRequestSpec`, `DocumentThumbnailSpec`, `MediaBridgeHooks`, `MediaThumbnailValue`, `TypedMediaUri`, URI builders, `parse_media_uri`). Existing exports unchanged.

### Cancellation / priority
- Already present in `request.rs` (`Priority`, `CancelToken`, `RequestQueue::push/pop/cancel_key/prioritize_key`, `InFlightRequest` coalescing) and `worker.rs` — no changes needed; hooks honor `CancelToken`/`max_px` bounds.

## Compile risks (to verify in next phase)
- `pulldown-cmark 0.13.6` `Parser::new_ext(text, Options)` and `Event`/`Tag`/`TagEnd`/`CodeBlockKind`/`Options` — verified present in vendored source; `default-features = false` disables `html`/`getopts`, but `Parser`, `Event`, `Options` are in the lib (not gated). `Event::InlineMath`/`DisplayMath` are gated behind `ENABLE_MATH` feature which is NOT enabled — I reference `Event::InlineMath`/`Event::DisplayMath` in the `Event` match arm. **RISK:** those variants only exist with the `math` feature; with `default-features = false` and no `math` feature, `Event::InlineMath` may not exist → compile error. Needs verification; if it fails, drop the `InlineMath`/`DisplayMath` arm.
- `regex::escape`, `RegexBuilder`, `find_at`, `captures_iter`, `Captures::expand` — present in `regex 1.13`.
- `image 0.25` codecs `png`, `jpeg`, `bmp`, `gif` enabled; `BmpEncoder::new`, `JpegEncoder::new_with_quality`, `write_with_encoder` used only in tests.
- `sha1 0.10` / `sha2 0.10` `::new()` associated constructors — no `Digest` trait needed for those.
- `image_view::apply_edit` uses `image::imageops::{rotate90, rotate270, rotate180, flip_horizontal, flip_vertical, crop, resize}` — present in `image 0.25`.
- `forbid(unsafe_code)` on `rfa-preview` — no `unsafe` used.
- Android target check blocked historically by missing NDK linker in Codespace (pre-existing environment limitation, not a code issue).

## Gaps / TODOs
- Verify `pulldown-cmark` `Event::InlineMath`/`DisplayMath` availability under `default-features = false` (see compile risk above).
- No real device/emulator testing; no APK build; no RSS/APK size numbers (repository rule: not reported unless measured).
- `rfa-thumb` video-frame/document decode (actual `MediaMetadataRetriever`/PDF first-page render) is platform-side, out of scope for this engine crate.
- HEIF/AVIF/SVG/RAW image dimensions and document page-count are follow-up hooks (`image_dimensions_from_bytes` returns `None` for those).
- `cargo-deny`/size recording pending lead review of new deps.

## Commit plan
Commit on `feat/init-preview-thumb`, then `git push -u origin feat/init-preview-thumb`. Do not merge. Files:
- `crates/rfa-preview/Cargo.toml` (modified)
- `crates/rfa-preview/src/hex.rs` (new)
- `crates/rfa-preview/src/markdown.rs` (new)
- `crates/rfa-preview/src/editor.rs` (new)
- `crates/rfa-preview/src/properties.rs` (new)
- `crates/rfa-preview/src/image_view.rs` (modified)
- `crates/rfa-preview/src/lib.rs` (modified)
- `crates/rfa-thumb/src/media_bridge.rs` (modified)
- `crates/rfa-thumb/src/lib.rs` (modified)
- `docs/initial-code/rfa-preview.md` (new, this report)
