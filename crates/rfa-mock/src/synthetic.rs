use std::ffi::OsStr;
use std::fmt::Write as _;
use std::time::Duration;

use rfa_api::{CancelToken, FsError, Kind, ListingSink, Meta, RawEntry, SmallText, attrs};

/// Base timestamp: 2024-01-01T00:00:00Z in milliseconds since the Unix epoch.
const BASE_MS: i64 = 1_704_067_200_000;
const THREE_YEARS_MS: u64 = 91_000_000_000;
const ONE_YEAR_MS: u64 = 31_536_000_000;

const LONG_NAME_A: &str = "Quarterly budget planning and international projections for the regional finance team - final approved version with appendix and supporting spreadsheets";
const LONG_NAME_B: &str = "Customer_account_statement_for_the_fiscal_year_2026_consolidated_summary_including_tax_notes_and_adjustments_final_signed_copy_do_not_edit_or_redistribute_without_approval";

const DIR_TEMPLATES: [&str; 10] = [
    "Documents",
    "DCIM",
    "Vacation Photos 2024",
    "日本語 フォルダ",
    "Projets — été",
    "Архив",
    "مجلد",
    "Projects 2024",
    "Trash",
    ".config",
];

const FILE_TEMPLATES: [(&str, &str); 28] = [
    ("IMG_2024", "jpg"),
    ("Screenshot", "png"),
    ("VID_2024", "mp4"),
    ("Report", "pdf"),
    ("invoice", "docx"),
    ("budget_2025", "xlsx"),
    ("notes", "txt"),
    ("README", "md"),
    ("main", "rs"),
    ("data", "json"),
    ("track", "mp3"),
    ("archive", "zip"),
    ("backup", "tar.gz"),
    ("app-release", "apk"),
    ("disk-image", "iso"),
    ("server", "log"),
    ("config", "yaml"),
    ("photo", "webp"),
    ("slides", "pptx"),
    ("book", "epub"),
    ("document", "odt"),
    ("clip", "mkv"),
    ("audio", "flac"),
    ("deploy", "sh"),
    ("styles", "css"),
    ("index", "html"),
    ("logo", "svg"),
    ("draft", "txt"),
];

const UNICODE_TEMPLATES: [(&str, &str); 7] = [
    ("Résumé – 日本語の資料 – Ελληνικά – Отчёт", "pdf"),
    ("照片 假期 2024 — Ελλάδα", "jpg"),
    ("ملف مهم", "txt"),
    ("한국어 문서", "docx"),
    ("café-naïve-e\u{0301}", "txt"),
    ("繁體中文 檔案", "xlsx"),
    ("Zürich Reise", "png"),
];

const HIDDEN_TEMPLATES: [(&str, &str); 2] = [(".cache", "tmp"), (".hidden", "dat")];

#[inline]
fn mix64(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash = 0xCBF2_9CE4_8422_2325u64;
    for &byte in bytes {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
    }
    hash
}

/// Files always contain a `.` after the first byte (the extension); directories
/// never do (an optional leading dot is allowed for hidden directories).
pub(crate) fn kind_from_name(name: &str) -> Kind {
    let bytes = name.as_bytes();
    if bytes.len() > 1 && bytes[1..].contains(&b'.') {
        Kind::File
    } else {
        Kind::Dir
    }
}

/// Appends a deterministic realistic entry name for zero-based `index`.
pub(crate) fn push_name(buf: &mut String, index: usize) -> Kind {
    let h = mix64(index as u64 ^ 0x5246_414D_4F43_4B00);
    let bucket = h % 100;
    match bucket {
        0..=7 => {
            let template = DIR_TEMPLATES[((h >> 8) % DIR_TEMPLATES.len() as u64) as usize];
            let _ = write!(buf, "{template} {index:06}");
            Kind::Dir
        }
        8..=83 => {
            let (prefix, ext) = FILE_TEMPLATES[((h >> 8) % FILE_TEMPLATES.len() as u64) as usize];
            let sep = match (h >> 16) % 3 {
                0 => "_",
                1 => "-",
                _ => " ",
            };
            let _ = write!(buf, "{prefix}{sep}{index:06}.{ext}");
            Kind::File
        }
        84..=85 => {
            let template = if (h >> 8) & 1 == 0 {
                LONG_NAME_A
            } else {
                LONG_NAME_B
            };
            let ext = if (h >> 9) & 1 == 0 { "pdf" } else { "txt" };
            let _ = write!(buf, "{template} {index:06}.{ext}");
            Kind::File
        }
        86..=92 => {
            let (prefix, ext) =
                UNICODE_TEMPLATES[((h >> 8) % UNICODE_TEMPLATES.len() as u64) as usize];
            let _ = write!(buf, "{prefix} {index:06}.{ext}");
            Kind::File
        }
        93..=94 => {
            let (prefix, ext) =
                HIDDEN_TEMPLATES[((h >> 8) % HIDDEN_TEMPLATES.len() as u64) as usize];
            let _ = write!(buf, "{prefix}_{index:06}.{ext}");
            Kind::File
        }
        _ => {
            // Extra mix of common small documents and zero-byte marker files.
            const EXTRA: [(&str, &str); 8] = [
                ("notes", "txt"),
                ("data", "json"),
                ("report", "pdf"),
                ("image", "jpg"),
                ("clip", "mp4"),
                ("source", "rs"),
                ("config", "toml"),
                ("marker", "lock"),
            ];
            let (prefix, ext) = EXTRA[((h >> 8) % EXTRA.len() as u64) as usize];
            let _ = write!(buf, "{prefix}={index:06}.{ext}");
            Kind::File
        }
    }
}

fn size_range(ext: &str) -> (u64, u64) {
    let eq = |candidate: &str| ext.eq_ignore_ascii_case(candidate);
    if eq("jpg") || eq("jpeg") {
        (150_000, 8_000_000)
    } else if eq("png") {
        (50_000, 5_000_000)
    } else if eq("webp") {
        (30_000, 2_000_000)
    } else if eq("svg") {
        (300, 80_000)
    } else if eq("mp4") || eq("mkv") {
        (5_000_000, 1_500_000_000)
    } else if eq("mp3") {
        (1_000_000, 60_000_000)
    } else if eq("flac") {
        (5_000_000, 120_000_000)
    } else if eq("pdf") {
        (40_000, 25_000_000)
    } else if eq("docx") || eq("xlsx") || eq("pptx") || eq("odt") || eq("epub") {
        (10_000, 5_000_000)
    } else if eq("zip") || eq("apk") {
        (500_000, 300_000_000)
    } else if eq("gz") {
        (1_000_000, 500_000_000)
    } else if eq("iso") {
        (700_000_000, 4_000_000_000)
    } else if eq("lock") || eq("tmp") {
        (0, 4_096)
    } else if eq("txt") || eq("md") || eq("log") {
        (0, 2_000_000)
    } else if eq("rs")
        || eq("toml")
        || eq("json")
        || eq("yaml")
        || eq("sh")
        || eq("css")
        || eq("html")
    {
        (200, 200_000)
    } else {
        (0, 10_000_000)
    }
}

fn mime_for_ext(ext: &str) -> Option<SmallText> {
    let eq = |candidate: &str| ext.eq_ignore_ascii_case(candidate);
    let mime = if eq("jpg") || eq("jpeg") {
        "image/jpeg"
    } else if eq("png") {
        "image/png"
    } else if eq("webp") {
        "image/webp"
    } else if eq("svg") {
        "image/svg+xml"
    } else if eq("mp4") {
        "video/mp4"
    } else if eq("mkv") {
        "video/x-matroska"
    } else if eq("mp3") {
        "audio/mpeg"
    } else if eq("flac") {
        "audio/flac"
    } else if eq("pdf") {
        "application/pdf"
    } else if eq("txt") || eq("log") {
        "text/plain"
    } else if eq("md") {
        "text/markdown"
    } else if eq("rs") {
        "text/x-rust"
    } else if eq("toml") {
        "application/toml"
    } else if eq("json") {
        "application/json"
    } else if eq("yaml") {
        "text/yaml"
    } else if eq("sh") {
        "text/x-shellscript"
    } else if eq("css") {
        "text/css"
    } else if eq("html") {
        "text/html"
    } else if eq("zip") || eq("apk") {
        "application/zip"
    } else if eq("gz") {
        "application/gzip"
    } else if eq("iso") {
        "application/x-iso9660-image"
    } else if eq("lock") || eq("tmp") || eq("dat") {
        "application/octet-stream"
    } else {
        return None;
    };
    SmallText::new(mime)
}

/// Computes metadata solely from the final name, so `stat` on a path built from a
/// listed name always agrees with the listed `Meta`.
pub(crate) fn meta_from_name(name: &str) -> Meta {
    let kind = kind_from_name(name);
    let hash = fnv1a64(name.as_bytes());
    let modified_ms = BASE_MS + (hash % THREE_YEARS_MS) as i64;
    let created_offset = ((hash >> 17) % ONE_YEAR_MS) as i64;
    let created_ms = modified_ms - created_offset;
    let mut attributes = 0u32;
    if name.starts_with('.') {
        attributes |= attrs::HIDDEN;
    }
    if hash.is_multiple_of(13) {
        attributes |= attrs::READ_ONLY;
    }

    match kind {
        Kind::Dir => Meta {
            kind,
            size: 0,
            modified_ms,
            created_ms,
            attributes,
            mime: None,
        },
        Kind::File => {
            let ext = name.rsplit_once('.').map(|(_, ext)| ext).unwrap_or("");
            let (min, max) = size_range(ext);
            let span = max - min + 1;
            let size = min + (hash % span);
            if ext.eq_ignore_ascii_case("sh") {
                attributes |= attrs::EXECUTABLE;
            }
            if ext.eq_ignore_ascii_case("zip")
                || ext.eq_ignore_ascii_case("gz")
                || ext.eq_ignore_ascii_case("iso")
            {
                attributes |= attrs::ARCHIVE;
            }
            Meta {
                kind,
                size,
                modified_ms,
                created_ms,
                attributes,
                mime: mime_for_ext(ext),
            }
        }
        _ => Meta {
            kind,
            size: 0,
            modified_ms,
            created_ms,
            attributes,
            mime: None,
        },
    }
}

/// Emits `count` synthetic entries in batches through `sink`.
///
/// Cancellation is checked before every batch (before and after the optional
/// deterministic batch delay). A cancelled call returns [`FsError::Cancelled`]
/// after at most the batches already emitted.
pub(crate) fn emit_synthetic_entries(
    count: usize,
    batch_size: usize,
    batch_delay: Duration,
    sink: &mut dyn ListingSink,
    cancel: &CancelToken,
) -> Result<(), FsError> {
    if count > u32::MAX as usize {
        return Err(FsError::Unsupported);
    }
    let batch_size = batch_size.max(1);
    let mut name_buf = String::with_capacity(batch_size * 48);
    let mut spans: Vec<(u32, u32, Kind)> = Vec::with_capacity(batch_size);
    let mut metas: Vec<Meta> = Vec::with_capacity(batch_size);

    let mut start = 0usize;
    while start < count {
        if cancel.is_cancelled() {
            return Err(FsError::Cancelled);
        }
        if !batch_delay.is_zero() {
            std::thread::sleep(batch_delay);
            if cancel.is_cancelled() {
                return Err(FsError::Cancelled);
            }
        }

        let end = (start + batch_size).min(count);
        name_buf.clear();
        spans.clear();
        metas.clear();

        let mut byte_len = 0usize;
        for index in start..end {
            let span_start = byte_len;
            push_name(&mut name_buf, index);
            byte_len = name_buf.len();
            let name = &name_buf[span_start..byte_len];
            let meta = meta_from_name(name);
            spans.push((span_start as u32, byte_len as u32, meta.kind));
            metas.push(meta);
        }

        let mut entries: Vec<RawEntry<'_>> = Vec::with_capacity(spans.len());
        for &(span_start, span_end, kind) in &spans {
            let name = &name_buf[span_start as usize..span_end as usize];
            entries.push(RawEntry::new(OsStr::new(name), kind));
        }

        sink.batch(&entries);
        for (offset, meta) in metas.iter().enumerate() {
            sink.metadata((start + offset) as u32, meta);
        }
        start = end;
    }
    Ok(())
}

/// Deterministic byte source for synthetic file reads.
pub(crate) fn pattern_for_name(name: &str) -> [u8; 64] {
    let hash = mix64(fnv1a64(name.as_bytes()));
    let mut pattern = [0u8; 64];
    let mut state = hash;
    for chunk in pattern.as_chunks_mut::<8>().0 {
        state = mix64(state.wrapping_add(0x9E37_79B9_7F4A_7C15));
        chunk.copy_from_slice(&state.to_le_bytes());
    }
    pattern
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_names_have_expected_kinds_and_formats() {
        let mut buf = String::new();
        let mut max_len = 0usize;
        let mut saw_dir = false;
        let mut saw_file = false;
        let mut saw_long = false;
        let mut saw_unicode = false;
        let mut saw_hidden = false;
        for index in 0..2000 {
            buf.clear();
            let kind = push_name(&mut buf, index);
            assert!(!buf.is_empty());
            assert!(!buf.contains('/'));
            assert!(!buf.contains('\0'));
            assert!(buf.len() <= 255, "name too long: {} bytes", buf.len());
            max_len = max_len.max(buf.len());
            assert_eq!(kind, kind_from_name(&buf));
            let meta = meta_from_name(&buf);
            assert_eq!(meta.kind, kind);
            assert!(meta.modified_ms > 0 && meta.created_ms > 0);
            assert!(meta.created_ms <= meta.modified_ms);
            saw_dir |= kind == Kind::Dir;
            saw_file |= kind == Kind::File;
            saw_long |= buf.len() > 120;
            saw_unicode |= !buf.is_ascii();
            saw_hidden |= buf.starts_with('.');
        }
        assert!(saw_dir && saw_file && saw_long && saw_unicode && saw_hidden);
        assert!(max_len > 120 && max_len <= 255);
    }

    #[test]
    fn size_and_mime_come_from_extension() {
        let photo = meta_from_name("IMG_2024_000001.jpg");
        assert_eq!(photo.kind, Kind::File);
        assert!(photo.size >= 150_000 && photo.size <= 8_000_000);
        assert_eq!(photo.mime.unwrap().as_str(), "image/jpeg");
        let docx = meta_from_name("invoice-000002.docx");
        assert!(docx.size >= 10_000 && docx.size <= 5_000_000);
        assert!(docx.mime.is_none());
        let dir = meta_from_name("Documents 000003");
        assert_eq!(dir.kind, Kind::Dir);
        assert_eq!(dir.size, 0);
        assert!(dir.mime.is_none());
        let hidden_dir = meta_from_name(".config 000004");
        assert_eq!(hidden_dir.kind, Kind::Dir);
        assert_ne!(hidden_dir.attributes & attrs::HIDDEN, 0);
        let hidden_file = meta_from_name(".cache_000005.tmp");
        assert_eq!(hidden_file.kind, Kind::File);
        assert_ne!(hidden_file.attributes & attrs::HIDDEN, 0);
    }

    #[test]
    fn pattern_is_deterministic_and_64_bytes() {
        let a = pattern_for_name("file.txt");
        let b = pattern_for_name("file.txt");
        let c = pattern_for_name("other.txt");
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(a.len(), 64);
    }
}
