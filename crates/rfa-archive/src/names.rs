// Adapted from gelenmedya/rustyfiles crates/rf-archive/src/names.rs @ 2fab328136c265ca2cedc6781af96cbe281e33af (MIT, (c) 2026 Özer Güzel; see LICENSE.upstream).
// Modified for RustyFiles for Android (WP-5): the Windows Win32 branch was removed (no `windows`
// crate / zero `unsafe`); the portable language -> OEM code page + `oem_cp` path is used on every
// platform, including Android and the Windows host tests, and Android locale env (`LANG`) is honoured.
//! ZIP entry names. Entries without the UTF-8 flag are in the creating PC's OEM code page:
//! Explorer's "Compressed (zipped) folder" on Turkish Windows writes CP857, so the `zip` crate's
//! CP437 fallback turns "Şirket" into "×irket". Decode like Explorer does instead.

use std::borrow::Cow;
use std::sync::OnceLock;

/// The user locale's traditional OEM code page (857 for tr-TR, 437 for en-US). Deliberately
/// not the ANSI/UTF-8 locale: old archives were written in the legacy OEM page.
pub fn legacy_oem_codepage() -> u32 {
    static CP: OnceLock<u32> = OnceLock::new();
    *CP.get_or_init(|| {
        let lang = ["LC_ALL", "LC_CTYPE", "LANG", "LANGUAGE"]
            .iter()
            .filter_map(|v| std::env::var(v).ok())
            .find(|v| !v.is_empty() && v != "C" && v != "POSIX")
            .or_else(apple_language)
            .unwrap_or_default()
            .to_ascii_lowercase();
        oem_codepage_for_language(lang.get(..2).unwrap_or(""))
    })
}

#[cfg(target_os = "macos")]
fn apple_language() -> Option<String> {
    // `defaults read -g AppleLanguages` prints `( "tr-TR", "en-US" )`
    let out = std::process::Command::new("/usr/bin/defaults")
        .args(["read", "-g", "AppleLanguages"])
        .output()
        .ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    text.split('"').nth(1).map(str::to_string)
}

#[cfg(not(target_os = "macos"))]
fn apple_language() -> Option<String> {
    None
}

/// Windows' default OEM code page per language (LOCALE_IDEFAULTCODEPAGE).
fn oem_codepage_for_language(lang: &str) -> u32 {
    match lang {
        "tr" => 857,
        "ru" | "uk" | "be" | "bg" | "sr" | "mk" | "kk" | "ky" | "tt" => 866,
        "el" => 737,
        "pl" | "cs" | "sk" | "hu" | "hr" | "sl" | "ro" | "bs" | "sq" => 852,
        "lt" | "lv" | "et" => 775,
        "he" => 862,
        "ar" | "fa" | "ur" => 720,
        "pt" => 850,
        "de" | "fr" | "es" | "it" | "nl" | "da" | "nb" | "nn" | "no" | "sv" | "fi" | "is"
        | "ca" | "eu" | "gl" => 850,
        "th" => 874,
        "ja" => 932,
        "zh" => 936,
        "ko" => 949,
        "vi" => 1258,
        _ => 437,
    }
}

fn decode_codepage(raw: &[u8], cp: u32) -> Option<String> {
    let table = oem_cp::code_table::DECODING_TABLE_CP_MAP.get(&(cp as u16))?;
    Some(table.decode_string_lossy(raw))
}

/// Best name for an entry: valid UTF-8 bytes are UTF-8 (flagged or not); anything else is the
/// legacy OEM code page; `fallback` (the zip crate's own decoding) if that fails too.
pub fn entry_name<'a>(raw: &[u8], fallback: Cow<'a, str>) -> Cow<'a, str> {
    if raw.is_ascii() {
        return fallback;
    }
    if let Ok(s) = std::str::from_utf8(raw) {
        return Cow::Owned(s.to_string());
    }
    match decode_codepage(raw, legacy_oem_codepage()) {
        Some(s) => Cow::Owned(s),
        None => fallback,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cp857_names() {
        // "Şirket ığüşöç" in CP857
        let raw = [
            0x9E, b'i', b'r', b'k', b'e', b't', b' ', 0x8D, 0xA7, 0x81, 0x9F, 0x94, 0x87,
        ];
        assert_eq!(decode_codepage(&raw, 857).as_deref(), Some("Şirket ığüşöç"));
        if legacy_oem_codepage() == 857 {
            assert_eq!(entry_name(&raw, Cow::Borrowed("?")), "Şirket ığüşöç");
        }
        assert_eq!(
            entry_name("Şirket".as_bytes(), Cow::Borrowed("?")),
            "Şirket"
        );
        assert_eq!(
            entry_name(b"plain.txt", Cow::Borrowed("plain.txt")),
            "plain.txt"
        );
    }

    #[test]
    fn codepage_table_is_locale_independent() {
        // CP437 bytes 0x80.. are accented Latin letters; never panic / never invalid UTF-8.
        let raw = [0x82, 0x84, 0x94, 0x81];
        let s = entry_name(&raw, Cow::Borrowed("?"));
        assert!(s.is_char_boundary(s.len()));
        assert!(!s.is_empty());
    }
}
