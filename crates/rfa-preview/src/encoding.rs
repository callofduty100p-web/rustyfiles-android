//! Encoding detection and decoding helpers for text preview.
//!
//! Uses BOM detection (UTF-8, UTF-16 LE/BE) with UTF-8 validation and a
//! Windows-1252 fallback via `encoding_rs`. Never panics on arbitrary bytes.

use encoding_rs::{UTF_16BE, UTF_16LE, WINDOWS_1252};

/// Detected character encoding label for preview metadata.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetectedEncoding {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    Windows1252,
}

impl DetectedEncoding {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Utf8Bom => "UTF-8 (BOM)",
            Self::Utf16Le => "UTF-16 LE",
            Self::Utf16Be => "UTF-16 BE",
            Self::Windows1252 => "Windows-1252",
        }
    }
}

/// Detect encoding from raw bytes (only inspects the leading bytes and validates UTF-8).
pub fn detect_encoding(bytes: &[u8]) -> DetectedEncoding {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return DetectedEncoding::Utf8Bom;
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return DetectedEncoding::Utf16Le;
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        return DetectedEncoding::Utf16Be;
    }
    if std::str::from_utf8(bytes).is_ok() {
        return DetectedEncoding::Utf8;
    }
    // Check if trimming up to 3 trailing bytes (split multi-byte char at window boundary) fixes UTF-8.
    for trim in 1..=3.min(bytes.len()) {
        if std::str::from_utf8(&bytes[..bytes.len() - trim]).is_ok() {
            return DetectedEncoding::Utf8;
        }
    }
    DetectedEncoding::Windows1252
}

/// Decode `bytes` according to detected encoding. Lossy only for invalid sequences.
pub fn decode_bytes(bytes: &[u8]) -> (DetectedEncoding, String) {
    let enc = detect_encoding(bytes);
    let text = match enc {
        DetectedEncoding::Utf8 => String::from_utf8_lossy(bytes).into_owned(),
        DetectedEncoding::Utf8Bom => String::from_utf8_lossy(&bytes[3..]).into_owned(),
        DetectedEncoding::Utf16Le => {
            let (cow, _, _) = UTF_16LE.decode(&bytes[2..]);
            cow.into_owned()
        }
        DetectedEncoding::Utf16Be => {
            let (cow, _, _) = UTF_16BE.decode(&bytes[2..]);
            cow.into_owned()
        }
        DetectedEncoding::Windows1252 => {
            let (cow, _, _) = WINDOWS_1252.decode(bytes);
            cow.into_owned()
        }
    };
    (enc, text)
}

/// Heuristic check for binary content (NUL byte outside UTF-16 BOM).
pub fn looks_binary(bytes: &[u8]) -> bool {
    if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        return false;
    }
    bytes.iter().take(4096).any(|&b| b == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_boms_and_utf8() {
        let (enc, s) = decode_bytes(b"\xEF\xBB\xBFhello");
        assert_eq!(enc, DetectedEncoding::Utf8Bom);
        assert_eq!(s, "hello");

        let (enc, s) = decode_bytes(&[0xFF, 0xFE, b'h', 0, b'i', 0]);
        assert_eq!(enc, DetectedEncoding::Utf16Le);
        assert_eq!(s, "hi");

        let (enc, s) = decode_bytes(&[0xFE, 0xFF, 0, b'h', 0, b'i']);
        assert_eq!(enc, DetectedEncoding::Utf16Be);
        assert_eq!(s, "hi");

        let (enc, s) = decode_bytes("merhaba 🌍".as_bytes());
        assert_eq!(enc, DetectedEncoding::Utf8);
        assert_eq!(s, "merhaba 🌍");
    }

    #[test]
    fn falls_back_to_windows_1252() {
        let (enc, s) = decode_bytes(&[0xE9, b'c', b'o', b'l', b'e']);
        assert_eq!(enc, DetectedEncoding::Windows1252);
        assert_eq!(s, "école");
    }

    #[test]
    fn detects_binary_without_flagging_utf16() {
        assert!(looks_binary(&[0x89, b'P', b'N', b'G', 0, 1]));
        assert!(!looks_binary(&[0xFF, 0xFE, b'A', 0]));
        assert!(!looks_binary(b"plain text\n"));
    }
}
