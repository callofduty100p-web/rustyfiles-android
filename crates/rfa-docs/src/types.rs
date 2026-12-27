//! Public document types: kinds, blocks and metadata.

use std::path::Path;

/// Supported document containers / text formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum DocumentKind {
    /// Plain text (txt, log, code, unknown text fallback).
    #[default]
    PlainText,
    /// Markdown with basic heading/list detection.
    Markdown,
    /// Office Open XML word processing (`word/document.xml`).
    Docx,
    /// OpenDocument text (`content.xml`).
    Odt,
    /// Rich Text Format.
    Rtf,
    /// Office Open XML spreadsheet (`xl/`).
    Xlsx,
    /// OpenDocument spreadsheet (`content.xml` tables).
    Ods,
    /// Comma-separated values.
    Csv,
    /// Tab-separated values.
    Tsv,
    /// Office Open XML presentation (`ppt/slides/`).
    Pptx,
    /// OpenDocument presentation (`content.xml` pages).
    Odp,
    /// EPUB 2/3 package (`META-INF/container.xml` -> OPF -> spine XHTML).
    Epub,
    /// FictionBook XML.
    Fb2,
}

impl DocumentKind {
    /// Map a file extension (without dot, any case) to a kind.
    ///
    /// Unknown extensions return `None`; [`crate::DocumentReader::open`] then
    /// sniffs the content and falls back to [`DocumentKind::PlainText`] for
    /// text or returns [`crate::DocsError::Unsupported`] for binary data.
    pub fn from_extension(ext: &str) -> Option<Self> {
        let lower = ext.trim_start_matches('.').to_ascii_lowercase();
        match lower.as_str() {
            "docx" => Some(Self::Docx),
            "odt" => Some(Self::Odt),
            "rtf" => Some(Self::Rtf),
            "xlsx" => Some(Self::Xlsx),
            "ods" => Some(Self::Ods),
            "csv" => Some(Self::Csv),
            "tsv" | "tab" => Some(Self::Tsv),
            "pptx" => Some(Self::Pptx),
            "odp" => Some(Self::Odp),
            "epub" => Some(Self::Epub),
            "fb2" => Some(Self::Fb2),
            "md" | "markdown" | "mdx" => Some(Self::Markdown),
            "txt" | "text" | "log" | "nfo" | "diz" => Some(Self::PlainText),
            _ => None,
        }
    }

    /// Map a path's extension to a kind (case-insensitive).
    pub fn from_path(path: impl AsRef<Path>) -> Option<Self> {
        let path = path.as_ref();
        let ext = path.extension()?.to_str()?;
        Self::from_extension(ext)
    }

    /// Stable lowercase identifier, useful for logs and UI labels.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::PlainText => "plain",
            Self::Markdown => "markdown",
            Self::Docx => "docx",
            Self::Odt => "odt",
            Self::Rtf => "rtf",
            Self::Xlsx => "xlsx",
            Self::Ods => "ods",
            Self::Csv => "csv",
            Self::Tsv => "tsv",
            Self::Pptx => "pptx",
            Self::Odp => "odp",
            Self::Epub => "epub",
            Self::Fb2 => "fb2",
        }
    }

    /// True for spreadsheet formats.
    pub fn is_spreadsheet(&self) -> bool {
        matches!(self, Self::Xlsx | Self::Ods | Self::Csv | Self::Tsv)
    }

    /// True when the format is a ZIP package.
    pub fn is_zip_package(&self) -> bool {
        matches!(
            self,
            Self::Docx
                | Self::Odt
                | Self::Xlsx
                | Self::Ods
                | Self::Pptx
                | Self::Odp
                | Self::Epub
        )
    }
}

/// One streamed unit of document content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    /// The payload and its structural role.
    pub kind: BlockKind,
}

impl Block {
    /// Wrap a block kind.
    pub fn new(kind: BlockKind) -> Self {
        Self { kind }
    }

    /// Borrow the block kind.
    pub fn kind(&self) -> &BlockKind {
        &self.kind
    }
}

impl From<BlockKind> for Block {
    fn from(kind: BlockKind) -> Self {
        Self::new(kind)
    }
}

/// Structured block emitted by [`crate::DocumentReader::next_block`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockKind {
    /// Body paragraph.
    Paragraph(String),
    /// Heading; `level` is 1..=9 (clamped where the format only has 6 levels).
    Heading {
        /// Heading level (1 = top level).
        level: u8,
        /// Heading text.
        text: String,
    },
    /// List item.
    ListItem {
        /// True for ordered/numbered lists.
        ordered: bool,
        /// Nesting level, 1-based.
        level: u8,
        /// Item text.
        text: String,
    },
    /// One table or spreadsheet row; cells are trimmed strings (numbers kept
    /// as their raw cached textual form for now).
    TableRow {
        /// Cell values, left to right; missing trailing cells dropped.
        cells: Vec<String>,
    },
    /// Reference to an image inside the package (no image decoding here).
    ImageRef {
        /// File name (or href for unresolved/external references).
        name: String,
        /// Uncompressed size in bytes when known, otherwise `0`.
        size: u64,
    },
    /// Start of a presentation slide (0-based index).
    SlideStart {
        /// Slide index, 0-based in reading order.
        index: usize,
    },
    /// Start of a spreadsheet sheet (0-based index).
    SheetStart {
        /// Sheet index, 0-based.
        index: usize,
        /// Sheet name shown in the tab bar.
        name: String,
    },
    /// Explicit page/chapter boundary marker.
    PageBreak,
}

impl BlockKind {
    /// Text payload for text-bearing blocks.
    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Paragraph(t) | Self::Heading { text: t, .. } | Self::ListItem { text: t, .. } => {
                Some(t.as_str())
            }
            _ => None,
        }
    }

    /// True when this is a structural marker without text or cells.
    pub fn is_marker(&self) -> bool {
        matches!(
            self,
            Self::ImageRef { .. } | Self::SlideStart { .. } | Self::SheetStart { .. } | Self::PageBreak
        )
    }
}

/// Document-level metadata collected cheaply while opening (never requires
/// parsing the whole body).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentMeta {
    /// Detected or overridden format.
    pub kind: DocumentKind,
    /// Title from package metadata when available.
    pub title: Option<String>,
    /// Author/creator from package metadata when available.
    pub author: Option<String>,
    /// Spreadsheet sheet names in tab order (grows lazily for ODS).
    pub sheets: Vec<String>,
    /// Presentation slide count when known.
    pub slide_count: Option<usize>,
    /// EPUB spine document count when known.
    pub chapter_count: Option<usize>,
}

impl DocumentMeta {
    /// Empty metadata for a format.
    pub fn new(kind: DocumentKind) -> Self {
        Self {
            kind,
            title: None,
            author: None,
            sheets: Vec::new(),
            slide_count: None,
            chapter_count: None,
        }
    }
}
