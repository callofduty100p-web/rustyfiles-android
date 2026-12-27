# rfa-docs — initial streaming document readers (P8, code-first phase)

- **Branch:** `feat/init-rfa-docs` (base `16f55ef`), worktree `rustyfiles-wt/init-docs`
- **Crate:** `crates/rfa-docs` (`rfa-docs`, edition 2024, `#![forbid(unsafe_code)]`)
- **Agent model:** DeepSeek V4.1 Flash 1214
- **Status:** **built, not verified** — per owner instruction for this phase, **no cargo build/check/test/clippy/rustfmt was run** (phone heating). Code and unit tests were written and statically reviewed only.

## Files added

| File | Purpose |
|---|---|
| `crates/rfa-docs/Cargo.toml` | Crate manifest; deps: `rfa-api` (path), `zip 9.3` (`deflate-flate2-zlib-rs`, `deflate64`), `flate2 1.1` (`zlib-rs`), `quick-xml 0.41` (`encoding`), `encoding_rs 0.8` (`alloc`); dev-dep `tempfile 3`. All already present in root `Cargo.lock`. |
| `src/lib.rs` | Crate docs, module wiring, `DocumentReader` enum dispatch + `open` / `open_with_kind` / `next_block` / `meta` / `kind` / `cancel` / `release` / `Drop`, extension + content sniffing (`%PDF-`, `{\rtf`, OLE magic, ZIP package probing, UTF-8/UTF-16 BOM, binary detection). |
| `src/error.rs` | Manual `DocsError` enum (`Io`, `Zip`, `Xml`, `Unsupported`, `Malformed`, `InvalidEncoding`, `Encrypted`, `UnsafeEntry`, `NotFound`, `LimitExceeded { what, limit }`, `Cancelled`), `Display`/`Error`, `is_cancelled()`. |
| `src/limits.rs` | `DocumentLimits` + `HARD_MAX_*` absolute caps + `clamped()` + `read_chunk()`. |
| `src/types.rs` | `DocumentKind`, `Block`, `BlockKind` (`Paragraph`, `Heading{level,text}`, `ListItem{ordered,level,text}`, `TableRow{cells}`, `ImageRef{name,size}`, `SlideStart{index}`, `SheetStart{index,name}`, `PageBreak`), `DocumentMeta`. |
| `src/ctx.rs` | `Ctx` (limits/cancel/budget/block counter), `ReadBudget` (shared total-bytes budget), `LimitedRead` (per-read byte limit + cancel check + budget), `map_io_error` (recovers `DocsError` from `io::Error`), `collapse_ws`, `push_sep`, package path helpers (`resolve_part_path`, `dirname`, `basename`, percent decoding). |
| `src/zipdoc.rs` | `ZipDoc` over `zip::ZipArchive` for central-directory validation + `flate2`/stored owned entry streams via a second `File` handle and parsed local header offset (avoids self-referential borrows). Checks entry count, rejects zip-slip names and encrypted entries, rejects unsupported compression methods, bounds declared and actual decompressed size. `load_rels` helper, `read_entry_prefix`. |
| `src/xml.rs` | `XmlStream` over `quick-xml` (encoding feature) yielding owned `XmlEvent`s; depth, XML token buffer and cancellation guards; predefined + common HTML entities resolved, numeric refs resolved, unknown/custom entities kept literal (no DTD expansion); `local`, `attr`, `attr_exact`, `read_element_text`, `parse_dc_meta`. |
| `src/text.rs` | `TextStream` (BOM-aware incremental UTF-8/UTF-16 decode via `encoding_rs`, line/char/peek APIs) and `PlainTextReader` (plain text + Markdown heading/list heuristics). |
| `src/csv.rs` | `CsvReader` streaming CSV/TSV with quoted fields, doubled quotes, embedded newlines, CRLF, row/cell/column limits, unterminated-quote error. |
| `src/rtf.rs` | `RtfReader`: groups/destinations (`\*`, font/colour tables, `\info`, `\pict`, `\pntext`, ...), `\binN` raw skip, `\par`/`\sect`/`\page`, tabs/line breaks, hex escapes with `\ansicpgN` codepages + `encoding_rs`, `\uN` with fallback skip, basic typographic words, heading heuristic (`\outlinelevelN`, `\sN` 1..=6), list heuristic (`\lsN`, `\pntext`/`\listtext`). |
| `src/docx.rs` | `DocxReader`: streams `word/document.xml`; paragraphs, `pStyle`/`outlineLvl` headings, `numPr` list items, tables (`w:tbl/w:tr/w:tc`), `w:tab`/`w:br`, image refs via `a:blip`/`v:imagedata` + `word/_rels/document.xml.rels` + ZIP entry sizes, `docProps/core.xml` meta, `lastRenderedPageBreak`. |
| `src/odt.rs` | `OdtReader`: streams `content.xml`; `text:h` headings (outline-level), `text:p`, `text:list-item`, tables, `text:s`/`text:tab`/`text:line-break`, `draw:image` refs, `meta.xml` dc meta. |
| `src/xlsx.rs` | `XlsxReader`: parses `xl/workbook.xml` + rels for sheet list; lazy bounded `xl/sharedStrings.xml`; streams sheet XML rows/cells (shared strings, inline strings, booleans, raw values, sparse column refs, padding); emits `SheetStart` + `TableRow`; row/cell/shared limits. |
| `src/ods.rs` | `OdsReader`: streams `content.xml` tables; emits `SheetStart`/`TableRow`; handles `number-rows-repeated`, `number-columns-repeated` (lazy repeat emission, empty repeats skipped), typed value attrs (`office:value`, `date-value`, `time-value`, `boolean-value`, `string-value`), text paragraphs in cells. |
| `src/pptx.rs` | `PptxReader`: slide order from `ppt/presentation.xml` + rels, fallback listing `ppt/slides/slide*.xml` sorted numerically; emits `SlideStart`, paragraphs from `a:p`/`a:t`, image refs from `a:blip` + slide rels; `docProps/core.xml` meta. |
| `src/odp.rs` | `OdpReader`: streams `content.xml`; `SlideStart` per `draw:page`, headings/paragraphs/list items, image refs from `draw:image`, `meta.xml` meta. |
| `src/epub.rs` | `EpubReader`: `META-INF/container.xml` -> OPF (`dc:title`/`dc:creator`, manifest, spine) -> XHTML spine docs; emits `PageBreak` before each spine doc after the first; headings `h1`..`h6`, paragraphs, `li` (ordered/unordered tracking), quotes/definition/pre blocks, loose body text, `img` refs; skips `head`/`style`/`script`/`title`. |
| `src/fb2.rs` | `Fb2Reader`: streams FB2 XML from disk with entry-sized token cap; `<title>` -> level 1 heading, `<subtitle>` -> level 2 heading, `<p>`/`<v>` -> paragraphs; skips `<binary>`/`<stylesheet>` (large base64 tokens still tokenized up to entry cap but not accumulated). |
| `src/tests.rs` | Synthetic unit tests in `tempfile` dirs: plain text/Markdown/BOM/UTF-16, limits clamp/enforcement, cancellation, CSV/TSV (quoted, malformed, limits), DOCX (headings/paragraphs/lists/tables/images/meta, malformed/missing/depth/size), raw ZIP zip-slip/encrypted/entry-limit/stored, ODT, XLSX (shared strings, inline, sparse, limits), ODS (repeats, limits), PPTX (order + fallback), ODP, EPUB (container/OPF/spine/XHTML, missing/unsafe OPF), FB2 (binary skip + entity), RTF (destinations, codepage hex, `\uN`, list, page break, limit, cancel), sniffing (PDF/OLE/binary/unknown text/unknown ZIP/RTF), release idempotence. |

## Public API summary

```rust
pub enum DocumentKind { PlainText, Markdown, Docx, Odt, Rtf, Xlsx, Ods, Csv, Tsv, Pptx, Odp, Epub, Fb2 }
impl DocumentKind {
    pub fn from_extension(ext: &str) -> Option<Self>;
    pub fn from_path(path: impl AsRef<Path>) -> Option<Self>;
    pub fn as_str(&self) -> &'static str;
    pub fn is_spreadsheet(&self) -> bool;
    pub fn is_zip_package(&self) -> bool;
}

pub struct DocumentLimits {
    pub max_entry_bytes: u64,   // default 64 MiB, hard 256 MiB
    pub max_total_bytes: u64,   // default 256 MiB, hard 1 GiB
    pub max_buffer_bytes: u64,  // default 1 MiB, hard 8 MiB (XML token / block text / line)
    pub max_blocks: u64,        // default 1_000_000, hard 5_000_000
    pub max_entries: u64,       // default 10_000, hard 65_535
    pub max_depth: u64,         // default 128, hard 1024
    pub max_rows: u64,          // default 200_000, hard 2_000_000
    pub max_cells: u64,         // default 2_000_000, hard 20_000_000
    pub max_columns: u64,       // default 16_384, hard 65_536
    pub max_shared_bytes: u64,  // default 16 MiB, hard 128 MiB
}
impl DocumentLimits { pub fn clamped(self) -> Self; }
pub const HARD_MAX_*: u64;

pub struct Block { pub kind: BlockKind }
pub enum BlockKind {
    Paragraph(String),
    Heading { level: u8, text: String },
    ListItem { ordered: bool, level: u8, text: String },
    TableRow { cells: Vec<String> },
    ImageRef { name: String, size: u64 },
    SlideStart { index: usize },
    SheetStart { index: usize, name: String },
    PageBreak,
}
pub struct DocumentMeta { pub kind, pub title, pub author, pub sheets: Vec<String>, pub slide_count, pub chapter_count }

pub enum DocsError { Io, Zip, Xml, Unsupported, Malformed, InvalidEncoding, Encrypted, UnsafeEntry, NotFound, LimitExceeded{what,limit}, Cancelled }

pub enum DocumentReader { Docx(DocxReader), Odt(OdtReader), Rtf(RtfReader), Xlsx(XlsxReader), Ods(OdsReader), Csv(CsvReader), Pptx(PptxReader), Odp(OdpReader), Epub(EpubReader), Fb2(Fb2Reader), PlainText(PlainTextReader) }
impl DocumentReader {
    pub fn open(path: impl AsRef<Path>, limits: DocumentLimits, cancel: &CancelToken) -> Result<Self, DocsError>;
    pub fn open_with_kind(path: impl AsRef<Path>, kind: DocumentKind, limits: DocumentLimits, cancel: &CancelToken) -> Result<Self, DocsError>;
    pub fn kind(&self) -> DocumentKind;
    pub fn meta(&self) -> &DocumentMeta;
    pub fn next_block(&mut self) -> Result<Option<Block>, DocsError>;
    pub fn cancel(&self);
    pub fn is_cancelled(&self) -> bool;
    pub fn blocks_emitted(&self) -> usize;
    pub fn release(&mut self);
}
impl Drop for DocumentReader { fn drop(&mut self) { self.release(); } }
```

Each format reader struct is also public in its `pub mod` (`csv`, `docx`, `epub`, `fb2`, `odp`, `odt`, `pptx`, `rtf`, `text`, `xlsx`) with `meta()`, `cancel_token()`, `blocks_emitted()`, `release()`, `next_block()`; constructors are `pub(crate)` so `DocumentReader::open*` is the entry point.

## Behaviour / what works (by design)

- **Streaming, lazy parsing:** `open` only reads metadata (ZIP central directory, rels/OPF/workbook/container XML); body blocks are produced on demand from a persistent decoder/XML tokenizer. `next_block` reads only as many events as needed to produce the next block (or queue a small set).
- **Limits:** every reader shares `Ctx`; `open*` clamps limits. Enforced: entry bytes (declared + actual streamed), total bytes across all entries (shared `Arc<AtomicU64>` budget), XML token size, XML depth, block count, ZIP/manifest entries, rows, cells, columns, XLSX shared-string bytes, per-block text/line size. Failures are typed `LimitExceeded { what, limit }`.
- **Cancellation:** `CancelToken` checked on open, at every `next_block`, inside `LimitedRead::read` (so inside deflate/zip reads), inside `XmlStream::next_event`, inside text refill and RTF tokenization. Returns `DocsError::Cancelled`; `DocumentReader::cancel()` cancels the reader's token.
- **ZIP safety:** every entry name validated on open and on entry open (`enclosed_name` + explicit `/`, `\`, `..`, NUL, drive-prefix rejection) -> `UnsafeEntry(name)`; encrypted entries -> `Encrypted`; unsupported compression -> `Unsupported`; entry count > `max_entries` -> `LimitExceeded("entries")`.
- **No panics intended:** no indexing with untrusted indices without checks, no `unwrap`/`expect` in library code (only in tests), saturating arithmetic on sizes/indices, unknown entities never expanded, DTD ignored.
- **Drop/release:** `release()` drops stream handles/buffers and marks done; `Drop` calls it.
- **Sniffing:** extension first; unknown extension sniffs `%PDF-` (Unsupported; PDF is platform-rendered), OLE legacy Office magic (Unsupported), `{\rtf` -> Rtf, ZIP magic -> probes `word/document.xml`, `xl/workbook.xml`, `ppt/presentation.xml`, `META-INF/container.xml`, `content.xml`+`mimetype`; UTF-8/UTF-16 BOM or text-like bytes -> PlainText; NUL/control-heavy binary -> Unsupported.

## Known compile/test risks (must be checked by next agent on first `cargo test -p rfa-docs`)

1. **No compilation was run.** Most likely compile-risk spots:
   - `quick-xml 0.41` API details used with feature `encoding`: `Reader::decoder()`, `Attribute::decoded_and_normalized_value(XmlVersion::Implicit1_0, decoder)`, `BytesRef::resolve_char_ref()`, `BytesText::xml_content()`, `Reader::config_mut()` (not used). The code follows the 0.41 source in `~/.cargo/registry`, but a method signature mismatch is the top risk.
   - `zip 9.10` API: `ZipArchive::by_index_raw`, `ZipFile::{name, enclosed_name, encrypted, compression, header_start, size, compressed_size}`, `CompressionMethod::Deflated` gated on `_deflate-any` (our `deflate-flate2-zlib-rs` enables it; workspace unification also enables `aes-crypto` etc. via `rfa-archive`).
   - Raw ZIP test helper (`raw_stored_zip`) assumes `zip::ZipArchive::new` accepts a hand-built stored ZIP with encrypted flag / `../` names; if the zip crate rejects encrypted headers at open time the error variant could differ (`Zip` instead of `Encrypted`).
   - `zip` encrypted test expects `DocsError::Encrypted` from `ZipDoc::open`; if `zip::ZipArchive::new` itself refuses the archive, `map_zip_error` maps messages containing "password"/"encrypt" to `Encrypted`, otherwise it would be `Zip(...)` — adjust assertion/helper if needed.
2. **Root `Cargo.lock` was intentionally not edited.** Adding `rfa-docs` means the first `cargo build/test` will add the `rfa-docs` package entry (and possibly adjust `zip`/`quick-xml` feature edges) in `Cargo.lock`. All crate versions used already exist in the lockfile (`zip 9.10.1`, `flate2 1.1.11`, `quick-xml 0.41.0`, `encoding_rs 0.8.44`, `tempfile 3.27.0`). Lead/next agent must commit the lockfile update. `quick-xml` feature `encoding` pulls `encoding_rs` which is already in the lockfile; `quick-xml` is currently in `Cargo.lock` only as a `wayland-scanner` dependency.
3. **`cargo-deny`/license note:** new direct deps are `zip`, `flate2`, `quick-xml`, `encoding_rs` (all already used in the workspace or lockfile; MIT/Apache-2.0 style). No `thiserror`/`anyhow` added; manual error type.
4. **Test expectations that may need small tuning after running:**
   - `docx` malformed-XML test expects `DocsError::Xml` from quick-xml's end-tag mismatch check.
   - `epub` `&nbsp;` test expects our HTML-entity shim to map `nbsp` to U+00A0 and `collapse_ws` to a space.
   - `xlsx` shared-strings rich-run test expects concatenated `"World"`; `t="inlineStr"` cell at B2 with preceding empty A cell expects `["", "Inline", "TRUE", "a & b"]`.
   - `ods` repeat test expects lazy emission of 2 repeated rows and skipping the 1000×100 empty trailing row.
   - `rtf` tests rely on raw byte strings (`br#"..."#`) so RTF `\` sequences are literal.
   - `raw_stored_zip` CRC implementation is a small bitwise CRC-32 (polynomial `0xEDB88320`); zip crate does not verify CRC on streamed reads (we don't check it either — TODO).
5. **Memory notes / limitations to document for the UI:**
   - `XLSX` shared strings are loaded into memory (bounded by `max_shared_bytes`, default 16 MiB) on first sheet access because cells reference them randomly; sheet XML itself is streamed row by row.
   - `FB2` sets the XML token cap to `max_entry_bytes` so embedded `<binary>` base64 tokens can be tokenized and skipped; a single huge non-binary paragraph could therefore grow the tokenizer buffer up to the entry cap (then `text_bytes` limit rejects accumulation beyond `max_buffer_bytes`).
   - `quick-xml` buffer-size check happens after each event; worst case a single malformed/unclosed token can grow up to entry/buffer caps before rejection.
   - `ODS` sheet names are added to `meta.sheets` lazily as sheet starts are reached (not known at `open`).
   - `ODP` slide tables are flattened into paragraphs; `ODP`/`PPTX` slide count in meta is known up front for PPTX, grows lazily for ODP.
   - `DOCX`/`PPTX`/`XLSX` XML is matched by local tag names; unusual prefixes still work, but namespace collisions in exotic files are not disambiguated.

## TODOs for next agent

1. Run `cargo test -p rfa-docs` (and `cargo check -p rfa-docs`, `cargo clippy -p rfa-docs -- -D warnings`, `cargo fmt --check`) on a cool machine, fix compile/test issues, update `Cargo.lock`, then run `cargo deny check` and record results/device.
2. Add `rfa-docs` to root docs/status/memory notes as needed (lead-owned; no root files edited here).
3. Formatting enrichment: bold/italic/underline/font sizes/links in `BlockKind` (needs contract discussion in `rfa-api` or a style map on `Block`); DOCX styles.xml (`w:styles`) for heading/style names beyond `HeadingN`; ODT automatic styles; RTF formatting groups.
4. Spreadsheets: XLSX formulas + cached values flag, number/date formats, merged cells, defined names, hidden sheets, `sheetId` ordering; ODS formulas (`table:formula`), merged cells, multi-table docs; CSV dialect options (delimiter/quote override via `open_with_kind` or new options struct).
5. Presentations: PPTX title/slide-layout placeholder styling, notes (`ppt/notesSlides`), ODP structured tables; slide thumbnails live in UI layer.
6. EPUB: cover image, nav/NCX table of contents (`toc` blocks), better whitespace preservation (`pre`), CSS ignored by design; OPF guide/landmarks; encrypted/DRM EPUB detection (`META-INF/encryption.xml`) -> `Encrypted`/`Unsupported`.
7. FB2: emit `ImageRef` for `<image l:href="#id">` (decoding base64 size lazily or reporting 0), metadata (`<author>`, `<book-title>`), `<epigraph>`/`<cite>`/`<table>` structure, notes bodies.
8. RTF: `{\info{\title..}{\author..}}` metadata capture, `\pict` image refs, tables (`\trowd`/`\cell`/`\row`), codepage continuation bytes for multibyte `\'hh` sequences, `\bin` inside skipped groups already handled; verify `\uN` surrogate pairs.
9. ZIP: validate CRC32 while streaming (currently skipped), support `deflate64` entries if documents need them (currently `Unsupported`), consider `ZipArchive` local-header/central-header consistency checks.
10. Document limits tuning with real files and benchmark numbers (first-block latency, memory), plus fuzz/property tests for malformed XML/ZIP/RTF/CSV; add hostile-archive tests for zip bombs (lying sizes) and deeply nested XML, symlink entries, duplicate names.
11. Verify no panics on adversarial inputs under `cargo fuzz`/proptest and check `clippy::pedantic`-level arithmetic overflow paths (all size math currently saturating or checked).
