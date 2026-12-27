//! Single viewer-registry entry point for format detection.
//!
//! The explorer and preview overlays must not grow format-specific branches:
//! callers ask [`detect`] once with the file name, a bounded prefix of the
//! file bytes and an optional MIME hint, and then hand the file to the viewer
//! chosen for the returned [`ViewerKind`].

use crate::encoding::looks_binary;

/// Viewer selected for a file (P7/P8 viewer registry).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ViewerKind {
    /// Raster image viewer (JPEG, PNG, WebP, GIF, BMP, TIFF, ICO, HEIF/AVIF).
    Image,
    /// Plain text reader (configuration, logs, unknown text).
    Text,
    /// Source-code viewer/editor with syntax highlighting.
    Code,
    /// Markdown reader with source/preview modes.
    Markdown,
    /// HTML source/rendered view (scripts and network disabled).
    Html,
    /// PDF viewer (Android `PdfRenderer`, visible pages only).
    Pdf,
    /// Word-processing document viewer (DOCX, ODT, RTF).
    Document,
    /// Spreadsheet viewer (XLSX, ODS, CSV, TSV).
    Spreadsheet,
    /// Presentation viewer (PPTX, ODP).
    Presentation,
    /// E-book reader (EPUB, FB2).
    Ebook,
    /// Archive browser (ZIP, 7z, TAR, gzip, xz, zstd, rar where supported).
    Archive,
    /// Audio player (system/Android player; no bundled codecs).
    Audio,
    /// Video player (system/Android player; no bundled codecs).
    Video,
    /// Hex viewer for binary files without a richer viewer.
    Hex,
    /// Legacy/unsupported format handed to an external app (e.g. DOC/XLS/PPT).
    ExternalHandoff,
    /// No viewer available.
    Unsupported,
}

impl ViewerKind {
    /// Stable machine-readable identifier (also used by tests and logs).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Text => "text",
            Self::Code => "code",
            Self::Markdown => "markdown",
            Self::Html => "html",
            Self::Pdf => "pdf",
            Self::Document => "document",
            Self::Spreadsheet => "spreadsheet",
            Self::Presentation => "presentation",
            Self::Ebook => "ebook",
            Self::Archive => "archive",
            Self::Audio => "audio",
            Self::Video => "video",
            Self::Hex => "hex",
            Self::ExternalHandoff => "external",
            Self::Unsupported => "unsupported",
        }
    }
}

fn extension(name: &str) -> &str {
    let trimmed = name.rsplit(['/', '\\']).next().unwrap_or(name);
    match trimmed.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() => ext,
        _ => "",
    }
}

fn classify_extension(ext: &str) -> Option<ViewerKind> {
    let kind = match ext {
        // Images (magic bytes are also checked before extensions below).
        "jpg" | "jpeg" | "png" | "webp" | "bmp" | "gif" | "heic" | "heif" | "avif" | "svg"
        | "tif" | "tiff" | "ico" | "apng" | "dng" | "cr2" | "cr3" | "nef" | "arw" | "orf"
        | "rw2" | "raf" => ViewerKind::Image,
        // Markdown / HTML get dedicated readers.
        "md" | "markdown" | "mdx" => ViewerKind::Markdown,
        "html" | "htm" | "xhtml" => ViewerKind::Html,
        // Source code and structured data.
        "rs" | "py" | "js" | "jsx" | "mjs" | "cjs" | "tsx" | "c" | "h" | "cc" | "cpp" | "cxx"
        | "hpp" | "java" | "kt" | "kts" | "go" | "dart" | "swift" | "php" | "rb" | "lua" | "cs"
        | "r" | "scala" | "css" | "scss" | "sass" | "less" | "sh" | "bash" | "zsh" | "bat"
        | "cmd" | "ps1" | "sql" | "json" | "jsonl" | "xml" | "yaml" | "yml" | "toml" | "ini"
        | "cfg" | "conf" | "properties" | "env" | "diff" | "patch" | "tex" | "latex" | "bib" => {
            ViewerKind::Code
        }
        // Configuration/text formats shown by the text reader.
        "txt" | "text" | "log" | "nfo" | "diz" | "srt" | "vtt" | "ass" | "ssa" | "csv" | "tsv"
        | "gitignore" | "dockerfile" | "makefile" => match ext {
            "csv" | "tsv" => ViewerKind::Spreadsheet,
            _ => ViewerKind::Text,
        },
        // Office/document readers (rendered by `rfa-docs` when present).
        "pdf" => ViewerKind::Pdf,
        "docx" | "odt" | "rtf" => ViewerKind::Document,
        "xlsx" | "ods" | "xls" | "xlsm" => ViewerKind::Spreadsheet,
        "pptx" | "odp" => ViewerKind::Presentation,
        // Legacy OLE formats: XLS is handled by the spreadsheet reader (Q6 yes);
        // DOC/PPT have no in-app viewer and go to an external app.
        "doc" | "ppt" => ViewerKind::ExternalHandoff,
        "epub" | "fb2" => ViewerKind::Ebook,
        // Archives.
        "zip" | "zip64" | "7z" | "tar" | "gz" | "gzip" | "bz2" | "bzip2" | "xz" | "zst"
        | "zstd" | "tgz" | "tbz2" | "txz" | "tzst" | "rar" | "cab" | "iso" | "udf" => {
            ViewerKind::Archive
        }
        // Audio (device codecs).
        "mp3" | "aac" | "flac" | "wav" | "ogg" | "oga" | "opus" | "m4a" | "amr" | "wma"
        | "aiff" | "aif" | "mid" | "midi" => ViewerKind::Audio,
        // Video (device codecs).
        "mp4" | "m4v" | "mkv" | "webm" | "mov" | "avi" | "3gp" | "3g2" | "ts" | "m2ts" | "flv"
        | "wmv" | "mpg" | "mpeg" | "ogv" => ViewerKind::Video,
        _ => return None,
    };
    Some(kind)
}

fn classify_mime(mime: &str) -> Option<ViewerKind> {
    let mime = mime
        .split(';')
        .next()
        .unwrap_or(mime)
        .trim()
        .to_ascii_lowercase();
    let kind = match mime.as_str() {
        "application/pdf" => ViewerKind::Pdf,
        "application/zip"
        | "application/x-7z-compressed"
        | "application/x-tar"
        | "application/gzip"
        | "application/x-xz"
        | "application/zstd"
        | "application/x-rar-compressed"
        | "application/vnd.rar" => ViewerKind::Archive,
        "application/epub+zip" => ViewerKind::Ebook,
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
        | "application/vnd.oasis.opendocument.text"
        | "application/rtf"
        | "text/rtf" => ViewerKind::Document,
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
        | "application/vnd.oasis.opendocument.spreadsheet" => ViewerKind::Spreadsheet,
        "application/vnd.openxmlformats-officedocument.presentationml.presentation"
        | "application/vnd.oasis.opendocument.presentation" => ViewerKind::Presentation,
        "application/msword" | "application/vnd.ms-powerpoint" => ViewerKind::ExternalHandoff,
        "application/vnd.ms-excel" => ViewerKind::Spreadsheet,
        "text/markdown" => ViewerKind::Markdown,
        "text/html" => ViewerKind::Html,
        "text/csv" | "text/tab-separated-values" => ViewerKind::Spreadsheet,
        other if other.starts_with("image/") => ViewerKind::Image,
        other if other.starts_with("audio/") => ViewerKind::Audio,
        other if other.starts_with("video/") => ViewerKind::Video,
        other if other.starts_with("text/") => ViewerKind::Text,
        _ => return None,
    };
    Some(kind)
}

fn has_prefix(bytes: &[u8], prefix: &[u8]) -> bool {
    bytes.len() >= prefix.len() && &bytes[..prefix.len()] == prefix
}

fn magic_kind(bytes: &[u8]) -> Option<ViewerKind> {
    if has_prefix(bytes, b"%PDF-") {
        return Some(ViewerKind::Pdf);
    }
    if has_prefix(bytes, b"\x89PNG\r\n\x1a\n")
        || has_prefix(bytes, &[0xFF, 0xD8, 0xFF])
        || has_prefix(bytes, b"GIF87a")
        || has_prefix(bytes, b"GIF89a")
        || has_prefix(bytes, b"BM")
        || has_prefix(bytes, b"II*\0")
        || has_prefix(bytes, b"MM\0*")
        || has_prefix(bytes, &[0x00, 0x00, 0x01, 0x00])
        || (bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP")
    {
        return Some(ViewerKind::Image);
    }
    if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        let brand = &bytes[8..12];
        let is_image = matches!(
            brand,
            b"heic" | b"heix" | b"hevc" | b"hevx" | b"mif1" | b"msf1" | b"avif" | b"avis"
        );
        return Some(if is_image {
            ViewerKind::Image
        } else {
            ViewerKind::Video
        });
    }
    // ZIP container: exact document kind depends on extension/MIME, handled by caller.
    if has_prefix(bytes, b"PK\x03\x04") || has_prefix(bytes, b"PK\x05\x06") {
        return Some(ViewerKind::Archive);
    }
    // OLE compound file: legacy Office formats (classification by extension/MIME).
    if has_prefix(bytes, &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]) {
        return Some(ViewerKind::ExternalHandoff);
    }
    if has_prefix(bytes, b"fLaC")
        || has_prefix(bytes, b"OggS")
        || has_prefix(bytes, b"ID3")
        || (bytes.len() >= 2 && bytes[0] == 0xFF && (bytes[1] & 0xE0) == 0xE0)
        || (bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE")
    {
        return Some(ViewerKind::Audio);
    }
    if has_prefix(bytes, &[0x1A, 0x45, 0xDF, 0xA3]) {
        return Some(ViewerKind::Video);
    }
    if has_prefix(bytes, b"FLV\x01") || has_prefix(bytes, &[0x00, 0x00, 0x01, 0xBA]) {
        return Some(ViewerKind::Video);
    }
    None
}

/// Detect the viewer for a file from its name, a bounded prefix of its bytes
/// and an optional MIME hint.
///
/// Rules are deliberately ordered:
/// 1. unambiguous magic bytes (PDF, images, audio, video, OLE) win over names;
/// 2. ZIP containers use extension/MIME to pick Office/e-book/archive readers;
/// 3. known extensions then MIME hints decide;
/// 4. unknown/non-text bytes fall back to the hex viewer and text-like bytes to
///    the text reader.
pub fn detect(name: &str, first_bytes: &[u8], mime: Option<&str>) -> ViewerKind {
    let ext = extension(name).to_ascii_lowercase();

    if let Some(magic) = magic_kind(first_bytes) {
        if magic == ViewerKind::Archive {
            // ZIP-based formats: only treat as specific document types when the
            // extension or MIME says so; otherwise a generic archive browser.
            if let Some(kind) = classify_extension(&ext)
                && matches!(
                    kind,
                    ViewerKind::Document
                        | ViewerKind::Spreadsheet
                        | ViewerKind::Presentation
                        | ViewerKind::Ebook
                )
            {
                return kind;
            }
            if let Some(mime) = mime
                && let Some(kind) = classify_mime(mime)
                && kind != ViewerKind::Archive
            {
                return kind;
            }
            return ViewerKind::Archive;
        }
        return magic;
    }

    if let Some(kind) = classify_extension(&ext) {
        return kind;
    }
    if let Some(mime) = mime
        && let Some(kind) = classify_mime(mime)
    {
        return kind;
    }

    if first_bytes.is_empty() || !looks_binary(first_bytes) {
        // Unknown text (including empty files) is readable in the text viewer.
        return ViewerKind::Text;
    }
    ViewerKind::Hex
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_by_magic_bytes() {
        assert_eq!(detect("blob", b"%PDF-1.7", None), ViewerKind::Pdf);
        assert_eq!(
            detect("blob", b"\x89PNG\r\n\x1a\nrest", None),
            ViewerKind::Image
        );
        assert_eq!(
            detect("blob.jpg", &[0xFF, 0xD8, 0xFF, 0xE0], None),
            ViewerKind::Image
        );
        assert_eq!(detect("blob", b"ID3\x04\0\0", None), ViewerKind::Audio);
        assert_eq!(detect("blob", b"OggS\0\x02", None), ViewerKind::Audio);
        assert_eq!(
            detect("blob", &[0x1A, 0x45, 0xDF, 0xA3], None),
            ViewerKind::Video
        );
    }

    #[test]
    fn zip_container_uses_extension_and_mime() {
        let zip = b"PK\x03\x04rest";
        assert_eq!(detect("report.docx", zip, None), ViewerKind::Document);
        assert_eq!(detect("budget.xlsx", zip, None), ViewerKind::Spreadsheet);
        assert_eq!(detect("deck.pptx", zip, None), ViewerKind::Presentation);
        assert_eq!(detect("book.epub", zip, None), ViewerKind::Ebook);
        assert_eq!(detect("bundle.zip", zip, None), ViewerKind::Archive);
        assert_eq!(
            detect("blob", zip, Some("application/zip")),
            ViewerKind::Archive
        );
        assert_eq!(
            detect(
                "blob",
                zip,
                Some("application/vnd.openxmlformats-officedocument.wordprocessingml.document")
            ),
            ViewerKind::Document
        );
    }

    #[test]
    fn detects_documents_and_media_by_extension_or_mime() {
        assert_eq!(detect("notes.pdf", b"", None), ViewerKind::Pdf);
        assert_eq!(detect("doc.rtf", b"{\\rtf1", None), ViewerKind::Document);
        assert_eq!(detect("sheet.ods", b"", None), ViewerKind::Spreadsheet);
        assert_eq!(detect("data.csv", b"", None), ViewerKind::Spreadsheet);
        assert_eq!(detect("slides.odp", b"", None), ViewerKind::Presentation);
        assert_eq!(detect("legacy.doc", b"", None), ViewerKind::ExternalHandoff);
        assert_eq!(detect("song.flac", b"", None), ViewerKind::Audio);
        assert_eq!(detect("clip.mkv", b"", None), ViewerKind::Video);
        assert_eq!(detect("pack.tar.zst", b"", None), ViewerKind::Archive);
        assert_eq!(
            detect("README", b"", Some("text/markdown")),
            ViewerKind::Markdown
        );
        assert_eq!(
            detect("photo.bin", b"", Some("image/jpeg")),
            ViewerKind::Image
        );
    }

    #[test]
    fn detects_code_markdown_html_and_text_fallbacks() {
        assert_eq!(detect("main.rs", b"fn main() {}", None), ViewerKind::Code);
        assert_eq!(detect("config.toml", b"", None), ViewerKind::Code);
        assert_eq!(detect("README.md", b"# Hi", None), ViewerKind::Markdown);
        assert_eq!(
            detect("index.html", b"<html></html>", None),
            ViewerKind::Html
        );
        assert_eq!(detect("notes.txt", b"hello", None), ViewerKind::Text);
        assert_eq!(detect("README", b"plain text\n", None), ViewerKind::Text);
        assert_eq!(detect("empty", b"", None), ViewerKind::Text);
        // Binary content with no known type falls back to the hex viewer.
        assert_eq!(
            detect("blob.bin", &[0, 1, 2, 3, 0xFF, 0xFE], None),
            ViewerKind::Hex
        );
        // Uppercase extensions are case-insensitive.
        assert_eq!(detect("PHOTO.JPG", b"", None), ViewerKind::Image);
    }

    #[test]
    fn magic_bytes_win_over_misleading_names() {
        // PDF renamed to .txt still opens in the PDF viewer.
        assert_eq!(detect("not-really.txt", b"%PDF-1.4", None), ViewerKind::Pdf);
        // OLE compound file with unknown name goes to external handoff.
        let ole = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
        assert_eq!(detect("unknown", &ole, None), ViewerKind::ExternalHandoff);
    }

    #[test]
    fn viewer_kind_str_is_stable() {
        assert_eq!(ViewerKind::Pdf.as_str(), "pdf");
        assert_eq!(ViewerKind::ExternalHandoff.as_str(), "external");
    }
}
