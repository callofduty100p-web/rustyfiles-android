#![forbid(unsafe_code)]
//! `rfa-preview`: bounded quick preview for RustyFiles for Android (WP-11).
//!
//! Provides:
//! - Bounded image preview decoding with zoom/pan state and explicit buffer release.
//! - Streaming/windowed text & code preview with encoding detection and lightweight highlighting.
//! - Archive entry summary formatting for preview overlays.
//! - System-app handoff classification for audio, video, and PDF files.

pub mod encoding;
pub mod highlight;
pub mod image_view;
pub mod text;
pub mod viewer;

use rfa_api::FsError;
use std::path::Path;
use thiserror::Error;

pub use encoding::{DetectedEncoding, decode_bytes, detect_encoding, looks_binary};
pub use highlight::{Language, Token, TokenKind, tokenize_line};
pub use image_view::{
    DEFAULT_MAX_EDGE, ImagePreview, ImageViewport, MAX_ENCODED_IMAGE_BYTES, decode_image_preview,
};
pub use text::{
    DEFAULT_TEXT_CAP_BYTES, MAX_TEXT_CAP_BYTES, PreviewLine, TextPreview, load_text_window,
};
pub use viewer::{ViewerKind, detect as detect_viewer};

/// Errors returned by preview loaders.
#[derive(Debug, Error)]
pub enum PreviewError {
    #[error("preview cancelled")]
    Cancelled,
    #[error("filesystem error: {0}")]
    Fs(#[from] FsError),
    #[error("preview limit exceeded ({limit_bytes} bytes)")]
    LimitExceeded { limit_bytes: usize },
    #[error("binary content cannot be shown as text")]
    BinaryContent,
    #[error("image decode error: {0}")]
    ImageDecode(String),
}

/// High-level preview strategy selected for a file extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewKind {
    Image,
    Text,
    Archive,
    ExternalHandoff,
    Unsupported,
}

/// Summary row for archive contents preview (reuses listing entries from `rfa-archive`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchivePreviewEntry {
    pub path: String,
    pub size: u64,
    pub is_dir: bool,
}

/// Choose how to preview a file based on its extension.
pub fn classify_extension(ext: &str) -> PreviewKind {
    match ext.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" | "png" | "webp" | "bmp" | "gif" => PreviewKind::Image,
        "txt" | "md" | "markdown" | "rs" | "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" | "py"
        | "sh" | "bash" | "zsh" | "json" | "toml" | "ini" | "yaml" | "yml" | "xml" | "html"
        | "css" | "csv" | "log" | "kt" | "java" | "c" | "h" | "cpp" => PreviewKind::Text,
        "zip" | "7z" | "tar" | "gz" | "zst" | "rar" | "iso" => PreviewKind::Archive,
        "pdf" | "mp3" | "wav" | "flac" | "ogg" | "m4a" | "mp4" | "mkv" | "webm" | "mov" => {
            PreviewKind::ExternalHandoff
        }
        _ => PreviewKind::Unsupported,
    }
}

/// List archive members as [`ArchivePreviewEntry`] values for preview display.
///
/// Delegates to [`rfa_archive::list`] and converts each entry. Errors are
/// mapped to [`PreviewError::Fs`].
pub fn preview_archive_entries(path: &Path) -> Result<Vec<ArchivePreviewEntry>, PreviewError> {
    let entries = rfa_archive::list(path)
        .map_err(|e| PreviewError::Fs(FsError::Other(e.to_string().into())))?;
    Ok(entries
        .into_iter()
        .map(|e| ArchivePreviewEntry {
            path: e.path,
            size: e.size,
            is_dir: e.is_dir,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_common_extensions() {
        assert_eq!(classify_extension("JPG"), PreviewKind::Image);
        assert_eq!(classify_extension("rs"), PreviewKind::Text);
        assert_eq!(classify_extension("zip"), PreviewKind::Archive);
        assert_eq!(classify_extension("pdf"), PreviewKind::ExternalHandoff);
        assert_eq!(classify_extension("mp4"), PreviewKind::ExternalHandoff);
        assert_eq!(classify_extension("bin"), PreviewKind::Unsupported);
    }

    #[test]
    fn preview_archive_entries_nonexistent_file() {
        let result = preview_archive_entries(Path::new("/nonexistent/archive.zip"));
        assert!(result.is_err());
    }
}
