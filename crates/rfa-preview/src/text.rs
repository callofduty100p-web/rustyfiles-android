//! Windowed text & code preview that never allocates more than the configured cap.

use rfa_api::{CancelToken, ReadAt};

use crate::PreviewError;
use crate::encoding::{DetectedEncoding, decode_bytes, looks_binary};
use crate::highlight::{Language, Token, tokenize_line};

/// Default maximum bytes read into a text preview window (512 KiB).
pub const DEFAULT_TEXT_CAP_BYTES: usize = 512 * 1024;
/// Hard ceiling for a single preview window (2 MiB).
pub const MAX_TEXT_CAP_BYTES: usize = 2 * 1024 * 1024;

/// A single line prepared for display in the preview pane.
#[derive(Clone, Debug)]
pub struct PreviewLine {
    pub number: usize,
    pub text: String,
    pub tokens: Vec<Token>,
}

/// Windowed text preview result.
#[derive(Clone, Debug)]
pub struct TextPreview {
    pub encoding: DetectedEncoding,
    pub language: Language,
    pub total_size: u64,
    pub window_offset: u64,
    pub window_bytes: usize,
    pub truncated: bool,
    pub lines: Vec<PreviewLine>,
}

/// Read a bounded window of text starting at `offset` from a `ReadAt` source.
///
/// Guarantees that at most `cap_bytes.min(MAX_TEXT_CAP_BYTES)` bytes are read
/// from the underlying reader.
pub fn load_text_window(
    reader: &mut dyn ReadAt,
    total_size: u64,
    offset: u64,
    cap_bytes: usize,
    language: Language,
    cancel: &CancelToken,
) -> Result<TextPreview, PreviewError> {
    if cancel.is_cancelled() {
        return Err(PreviewError::Cancelled);
    }

    let limit = cap_bytes.clamp(1, MAX_TEXT_CAP_BYTES);
    let mut buf = Vec::with_capacity(limit.min(64 * 1024));
    let mut chunk = [0u8; 32 * 1024];
    let mut pos = offset;

    while buf.len() < limit {
        if cancel.is_cancelled() {
            return Err(PreviewError::Cancelled);
        }
        let want = chunk.len().min(limit - buf.len());
        let n = reader.read_at(pos, &mut chunk[..want])?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        pos += n as u64;
    }

    if looks_binary(&buf) {
        return Err(PreviewError::BinaryContent);
    }

    let window_bytes = buf.len();
    let truncated = offset.saturating_add(window_bytes as u64) < total_size;
    let (encoding, decoded) = decode_bytes(&buf);
    drop(buf);

    let mut lines = Vec::new();
    for (idx, raw) in decoded.lines().enumerate() {
        if cancel.is_cancelled() {
            return Err(PreviewError::Cancelled);
        }
        let tokens = tokenize_line(raw, language);
        lines.push(PreviewLine {
            number: idx + 1,
            text: raw.to_string(),
            tokens,
        });
    }

    Ok(TextPreview {
        encoding,
        language,
        total_size,
        window_offset: offset,
        window_bytes,
        truncated,
        lines,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rfa_api::FsError;

    struct SyntheticReader {
        size: u64,
        pattern: &'static [u8],
    }

    impl ReadAt for SyntheticReader {
        fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<usize, FsError> {
            if offset >= self.size {
                return Ok(0);
            }
            let avail = (self.size - offset).min(buf.len() as u64) as usize;
            for (i, slot) in buf[..avail].iter_mut().enumerate() {
                let idx = (offset as usize + i) % self.pattern.len();
                *slot = self.pattern[idx];
            }
            Ok(avail)
        }
    }

    #[test]
    fn fifty_megabyte_file_stays_within_window_cap() {
        let fifty_mb = 50 * 1024 * 1024;
        let mut reader = SyntheticReader {
            size: fifty_mb,
            pattern: b"let value = 123; // preview line\n",
        };
        let preview = load_text_window(
            &mut reader,
            fifty_mb,
            0,
            DEFAULT_TEXT_CAP_BYTES,
            Language::Rust,
            &CancelToken::new(),
        )
        .unwrap();

        assert_eq!(preview.window_bytes, DEFAULT_TEXT_CAP_BYTES);
        assert!(preview.truncated);
        assert_eq!(preview.total_size, fifty_mb);
        assert!(!preview.lines.is_empty());
        assert_eq!(preview.encoding, DetectedEncoding::Utf8);
    }

    #[test]
    fn respects_cancel_token() {
        let mut reader = SyntheticReader {
            size: 1024,
            pattern: b"hello\n",
        };
        let cancel = CancelToken::new();
        cancel.cancel();
        let err = load_text_window(
            &mut reader,
            1024,
            0,
            DEFAULT_TEXT_CAP_BYTES,
            Language::Plain,
            &cancel,
        )
        .unwrap_err();
        assert!(matches!(err, PreviewError::Cancelled));
    }

    #[test]
    fn binary_content_is_rejected() {
        let mut reader = SyntheticReader {
            size: 64,
            pattern: &[0x89, b'P', b'N', b'G', 0, 1],
        };
        let err = load_text_window(
            &mut reader,
            64,
            0,
            DEFAULT_TEXT_CAP_BYTES,
            Language::Plain,
            &CancelToken::new(),
        )
        .unwrap_err();
        assert!(matches!(err, PreviewError::BinaryContent));
    }
}
