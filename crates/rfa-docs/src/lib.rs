#![forbid(unsafe_code)]
//! Streaming document readers for RustyFiles for Android (P8).
//!
//! `rfa-docs` turns supported document packages and text formats into a lazy
//! stream of [`Block`]s. Nothing is parsed eagerly: readers keep a bounded
//! decoder / XML tokenizer open and produce one block per
//! [`DocumentReader::next_block`] call. Every reader takes [`DocumentLimits`]
//! (clamped to hard upper bounds) and a shared [`CancelToken`], checks
//! cancellation frequently, and fails with a typed [`DocsError`] instead of
//! panicking.
//!
//! Supported initially:
//! * Word processing: DOCX, ODT, RTF
//! * Spreadsheets: XLSX, ODS, CSV, TSV
//! * Presentations: PPTX, ODP
//! * E-books: EPUB, FB2
//! * Plain text / Markdown fallback (plus content sniffing for unknown
//!   extensions and ZIP packages)
//!
//! Not handled here: PDF (rendered by Android's `PdfRenderer`), legacy binary
//! DOC/XLS/PPT, and image decoding (only [`BlockKind::ImageRef`] metadata).
//!
//! # Example
//! ```no_run
//! use rfa_api::CancelToken;
//! use rfa_docs::{DocumentLimits, DocumentReader};
//!
//! # fn demo() -> Result<(), rfa_docs::DocsError> {
//! let cancel = CancelToken::new();
//! let mut reader = DocumentReader::open("report.docx", DocumentLimits::default(), &cancel)?;
//! let meta = reader.meta().clone();
//! while let Some(block) = reader.next_block()? {
//!     println!("{:?}", block.kind);
//! }
//! # let _ = meta;
//! # Ok(())
//! # }
//! ```
//!
//! ZIP security: entry names escaping the package root (zip-slip) and
//! encrypted entries are rejected with [`DocsError::UnsafeEntry`] /
//! [`DocsError::Encrypted`]; entry count, declared and actual decompressed
//! sizes, XML depth/token sizes and block/row/cell counts are all bounded.

mod ctx;
mod error;
mod limits;
mod types;
mod xml;
mod zipdoc;

pub mod csv;
pub mod docx;
pub mod epub;
pub mod fb2;
pub mod odp;
pub mod ods;
pub mod odt;
pub mod pptx;
pub mod rtf;
pub mod text;
pub mod xlsx;

pub use csv::CsvReader;
pub use docx::DocxReader;
pub use epub::EpubReader;
pub use error::DocsError;
pub use fb2::Fb2Reader;
pub use limits::{
    DocumentLimits, HARD_MAX_BLOCKS, HARD_MAX_BUFFER_BYTES, HARD_MAX_CELLS, HARD_MAX_COLUMNS,
    HARD_MAX_DEPTH, HARD_MAX_ENTRIES, HARD_MAX_ENTRY_BYTES, HARD_MAX_ROWS, HARD_MAX_SHARED_BYTES,
    HARD_MAX_TOTAL_BYTES,
};
pub use odp::OdpReader;
pub use ods::OdsReader;
pub use odt::OdtReader;
pub use pptx::PptxReader;
pub use rtf::RtfReader;
pub use text::PlainTextReader;
pub use types::{Block, BlockKind, DocumentKind, DocumentMeta};
pub use xlsx::XlsxReader;

use std::fs::File;
use std::io::Read;
use std::path::Path;

use rfa_api::CancelToken;

use crate::ctx::{Ctx, LimitedRead};

/// Streaming document reader across all supported formats (enum dispatch).
pub enum DocumentReader {
    /// DOCX package.
    Docx(DocxReader),
    /// ODT package.
    Odt(OdtReader),
    /// RTF file.
    Rtf(RtfReader),
    /// XLSX package.
    Xlsx(XlsxReader),
    /// ODS package.
    Ods(OdsReader),
    /// CSV or TSV file (also used for `Tsv`).
    Csv(CsvReader),
    /// PPTX package.
    Pptx(PptxReader),
    /// ODP package.
    Odp(OdpReader),
    /// EPUB package.
    Epub(EpubReader),
    /// FB2 XML file.
    Fb2(Fb2Reader),
    /// Plain text or Markdown.
    PlainText(PlainTextReader),
}

macro_rules! dispatch_reader {
    ($this:expr, $reader:ident => $body:expr) => {
        match $this {
            Self::Docx($reader) => $body,
            Self::Odt($reader) => $body,
            Self::Rtf($reader) => $body,
            Self::Xlsx($reader) => $body,
            Self::Ods($reader) => $body,
            Self::Csv($reader) => $body,
            Self::Pptx($reader) => $body,
            Self::Odp($reader) => $body,
            Self::Epub($reader) => $body,
            Self::Fb2($reader) => $body,
            Self::PlainText($reader) => $body,
        }
    };
}

impl DocumentReader {
    /// Open a document, choosing the reader from the file extension and
    /// sniffing content for unknown extensions.
    ///
    /// Limits are clamped to the hard bounds before use. The call only reads
    /// package metadata (ZIP central directory, OPF/workbook metadata); the
    /// body is streamed by [`Self::next_block`].
    pub fn open(
        path: impl AsRef<Path>,
        limits: DocumentLimits,
        cancel: &CancelToken,
    ) -> Result<Self, DocsError> {
        let path = path.as_ref();
        let limits = limits.clamped();
        if cancel.is_cancelled() {
            return Err(DocsError::Cancelled);
        }
        let kind = match DocumentKind::from_path(path) {
            Some(kind) => kind,
            None => sniff_kind(path, &limits, cancel)?,
        };
        Self::open_with_kind(path, kind, limits, cancel)
    }

    /// Open a document with an explicit format (manual override / tests).
    pub fn open_with_kind(
        path: impl AsRef<Path>,
        kind: DocumentKind,
        limits: DocumentLimits,
        cancel: &CancelToken,
    ) -> Result<Self, DocsError> {
        let path = path.as_ref();
        let limits = limits.clamped();
        if cancel.is_cancelled() {
            return Err(DocsError::Cancelled);
        }
        let ctx = Ctx::new(limits, cancel);
        let reader = match kind {
            DocumentKind::Docx => Self::Docx(DocxReader::new(path, ctx)?),
            DocumentKind::Odt => Self::Odt(OdtReader::new(path, ctx)?),
            DocumentKind::Rtf => Self::Rtf(RtfReader::new(path, ctx)?),
            DocumentKind::Xlsx => Self::Xlsx(XlsxReader::new(path, ctx)?),
            DocumentKind::Ods => Self::Ods(OdsReader::new(path, ctx)?),
            DocumentKind::Pptx => Self::Pptx(PptxReader::new(path, ctx)?),
            DocumentKind::Odp => Self::Odp(OdpReader::new(path, ctx)?),
            DocumentKind::Epub => Self::Epub(EpubReader::new(path, ctx)?),
            DocumentKind::Fb2 => Self::Fb2(Fb2Reader::new(path, ctx)?),
            DocumentKind::PlainText | DocumentKind::Markdown => {
                let limited = open_limited_file(path, &ctx)?;
                Self::PlainText(PlainTextReader::new(Box::new(limited), kind, ctx))
            }
            DocumentKind::Csv | DocumentKind::Tsv => {
                let limited = open_limited_file(path, &ctx)?;
                let delimiter = if kind == DocumentKind::Tsv { '\t' } else { ',' };
                Self::Csv(CsvReader::new(Box::new(limited), kind, delimiter, ctx))
            }
        };
        Ok(reader)
    }

    /// Detected / overridden format.
    pub fn kind(&self) -> DocumentKind {
        dispatch_reader!(self, r => r.meta().kind)
    }

    /// Metadata collected while opening.
    pub fn meta(&self) -> &DocumentMeta {
        dispatch_reader!(self, r => r.meta())
    }

    /// Next block, or `None` at the end of the document.
    ///
    /// Returns [`DocsError::Cancelled`] as soon as the reader's token is
    /// cancelled, and [`DocsError::LimitExceeded`] when a configured budget
    /// would be exceeded.
    pub fn next_block(&mut self) -> Result<Option<Block>, DocsError> {
        dispatch_reader!(self, r => r.next_block())
    }

    /// Cancel this reader through its shared token.
    pub fn cancel(&self) {
        dispatch_reader!(self, r => r.cancel_token()).cancel();
    }

    /// True when the shared cancel token is set.
    pub fn is_cancelled(&self) -> bool {
        dispatch_reader!(self, r => r.cancel_token()).is_cancelled()
    }

    /// Number of blocks emitted so far.
    pub fn blocks_emitted(&self) -> usize {
        dispatch_reader!(self, r => r.blocks_emitted())
    }

    /// Drop buffered state early (also called from `Drop`).
    pub fn release(&mut self) {
        dispatch_reader!(self, r => r.release());
    }
}

impl Drop for DocumentReader {
    fn drop(&mut self) {
        self.release();
    }
}

fn open_limited_file(path: &Path, ctx: &Ctx) -> Result<LimitedRead<File>, DocsError> {
    let file = File::open(path)?;
    Ok(ctx.limited(file, ctx.limits.max_entry_bytes, "entry_bytes"))
}

/// Content sniffing used when the extension is missing or unknown.
fn sniff_kind(
    path: &Path,
    limits: &DocumentLimits,
    cancel: &CancelToken,
) -> Result<DocumentKind, DocsError> {
    let mut file = File::open(path)?;
    let mut head = [0u8; 1024];
    let read = loop {
        if cancel.is_cancelled() {
            return Err(DocsError::Cancelled);
        }
        match file.read(&mut head) {
            Ok(n) => break n,
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(DocsError::from(err)),
        }
    };
    let head = &head[..read];
    if head.starts_with(b"%PDF-") {
        return Err(DocsError::Unsupported(
            "PDF is rendered with the platform PdfRenderer, not rfa-docs".into(),
        ));
    }
    if head.starts_with(b"{\\rtf") {
        return Ok(DocumentKind::Rtf);
    }
    if head.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]) {
        return Err(DocsError::Unsupported(
            "legacy binary Office document; open it in another app".into(),
        ));
    }
    if head.starts_with(b"PK\x03\x04") || head.starts_with(b"PK\x05\x06") {
        return sniff_zip_kind(path, limits, cancel);
    }
    // UTF-8 / UTF-16 BOM: text (XML/HTML/JSON are shown as plain text here).
    if head.starts_with(&[0xEF, 0xBB, 0xBF])
        || head.starts_with(&[0xFF, 0xFE])
        || head.starts_with(&[0xFE, 0xFF])
    {
        return Ok(DocumentKind::PlainText);
    }
    if head.contains(&0) {
        return Err(DocsError::Unsupported("unrecognised binary file".into()));
    }
    let control = head
        .iter()
        .filter(|&&b| (b < 0x09) || (b > 0x0D && b < 0x20))
        .count();
    if !head.is_empty() && control * 10 > head.len() * 2 {
        return Err(DocsError::Unsupported("unrecognised binary file".into()));
    }
    if cancel.is_cancelled() {
        return Err(DocsError::Cancelled);
    }
    Ok(DocumentKind::PlainText)
}

fn sniff_zip_kind(
    path: &Path,
    limits: &DocumentLimits,
    cancel: &CancelToken,
) -> Result<DocumentKind, DocsError> {
    if cancel.is_cancelled() {
        return Err(DocsError::Cancelled);
    }
    let file = File::open(path)?;
    let archive =
        zip::ZipArchive::new(std::io::BufReader::new(file)).map_err(zipdoc::map_zip_error)?;
    if archive.len() as u64 > limits.max_entries {
        return Err(DocsError::limit("entries", limits.max_entries));
    }
    let has = |name: &str| archive.index_for_name(name).is_some();
    if has("word/document.xml") {
        return Ok(DocumentKind::Docx);
    }
    if has("xl/workbook.xml") {
        return Ok(DocumentKind::Xlsx);
    }
    if has("ppt/presentation.xml") {
        return Ok(DocumentKind::Pptx);
    }
    if has("META-INF/container.xml") {
        return Ok(DocumentKind::Epub);
    }
    if has("content.xml") {
        let mimetype = zipdoc::read_entry_prefix(path, "mimetype", 128)?.unwrap_or_default();
        let mimetype = String::from_utf8_lossy(&mimetype);
        if mimetype.contains("spreadsheet") {
            return Ok(DocumentKind::Ods);
        }
        if mimetype.contains("presentation") {
            return Ok(DocumentKind::Odp);
        }
        return Ok(DocumentKind::Odt);
    }
    Err(DocsError::Unsupported(
        "unrecognised ZIP package (not a supported document)".into(),
    ))
}

#[cfg(test)]
mod tests;
