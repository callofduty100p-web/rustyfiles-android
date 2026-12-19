//! Shared path/name helpers, MIME guessing and extension time conversion.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rfa_api::{Kind, Location, Meta, SmallText, attrs};

use crate::error::invalid_name;

/// Validates a single path component / SAF document display name.
///
/// Rejects empty names, `.`, `..`, embedded NULs and path separators. On
/// Windows both `/` and `\` are separators; component names created by
/// `DirectFs` use the host separator only, so `\` is rejected on Windows too.
pub fn validate_name(name: &OsStr) -> Result<(), rfa_api::FsError> {
    if name.is_empty() {
        return Err(invalid_name());
    }
    if name == "." || name == ".." {
        return Err(invalid_name());
    }
    let bytes = os_str_bytes(name);
    for &b in &bytes {
        if b == 0 || b == b'/' {
            return Err(invalid_name());
        }
        #[cfg(windows)]
        if b == b'\\' || b == b':' {
            return Err(invalid_name());
        }
    }
    Ok(())
}

/// Copies an `OsStr` to bytes without requiring UTF-8.
///
/// On Unix this is the exact byte sequence. On Windows we use the lossy UTF-8
/// form for validation only; the original `OsStr` is kept for OS calls.
#[cfg(unix)]
fn os_str_bytes(name: &OsStr) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    name.as_bytes().to_vec()
}

#[cfg(not(unix))]
fn os_str_bytes(name: &OsStr) -> Vec<u8> {
    name.to_string_lossy().into_owned().into_bytes()
}

/// Validates a SAF display name (must be UTF-8 text).
pub fn validate_saf_name(name: &OsStr) -> Result<String, rfa_api::FsError> {
    validate_name(name)?;
    match name.to_str() {
        Some(text) => Ok(text.to_owned()),
        None => Err(invalid_name()),
    }
}

/// Joins a directory `Location` and a single validated child name.
pub fn child_location(parent: &Location, name: &OsStr) -> Result<Location, rfa_api::FsError> {
    validate_name(name)?;
    let mut path: PathBuf = PathBuf::from(&parent.path);
    path.push(name);
    Ok(Location::new(parent.backend, path.into_os_string()))
}

/// Joins a parent directory path and a name without validating (listing path).
pub fn join_path(dir: &Path, name: &OsStr) -> PathBuf {
    let mut path = dir.to_path_buf();
    path.push(name);
    path
}

/// Converts a `SystemTime` to milliseconds since the Unix epoch (may be negative).
pub fn system_time_ms(time: SystemTime) -> i64 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(duration) => {
            let ms = duration.as_millis();
            if ms > i64::MAX as u128 {
                i64::MAX
            } else {
                ms as i64
            }
        }
        Err(error) => {
            let ms = error.duration().as_millis();
            if ms > i64::MAX as u128 {
                i64::MIN
            } else {
                -(ms as i64)
            }
        }
    }
}

/// Converts a `SystemTime` to nanoseconds since the Unix epoch (signed).
pub fn system_time_ns(time: SystemTime) -> i128 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(duration) => duration.as_nanos() as i128,
        Err(error) => -(error.duration().as_nanos() as i128),
    }
}

/// Builds backend-neutral attributes for a direct filesystem entry.
pub fn direct_attributes(name: &OsStr, kind: Kind, readonly: bool, exec: bool) -> u32 {
    let mut bits = 0u32;
    if kind == Kind::Symlink {
        bits |= attrs::SYMLINK;
    }
    if readonly {
        bits |= attrs::READ_ONLY;
    }
    if exec {
        bits |= attrs::EXECUTABLE;
    }
    // Dot-files are hidden by convention on Unix/Android; Windows hidden bit
    // is not exposed through std without platform calls.
    let hidden = name.to_string_lossy().starts_with('.');
    if hidden && name != "." && name != ".." {
        bits |= attrs::HIDDEN;
    }
    if cfg!(windows) {
        bits |= attrs::ARCHIVE;
    }
    bits
}

/// Small extension-to-MIME table for metadata (bounded inline text only).
pub fn guess_mime(name: &OsStr) -> Option<SmallText> {
    let text = name.to_string_lossy();
    let (_, ext) = text.rsplit_once('.')?;
    let mime = match ext.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        "heic" | "heif" => "image/heic",
        "avif" => "image/avif",
        "mp4" | "m4v" => "video/mp4",
        "mkv" => "video/x-matroska",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "flac" => "audio/flac",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "opus" => "audio/opus",
        "txt" => "text/plain",
        "md" => "text/markdown",
        "html" | "htm" => "text/html",
        "css" => "text/css",
        "js" => "text/javascript",
        "json" => "application/json",
        "xml" => "application/xml",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "gz" | "tgz" => "application/gzip",
        "xz" => "application/x-xz",
        "zst" => "application/zstd",
        "7z" => "application/x-7z-compressed",
        "tar" => "application/x-tar",
        "rar" => "application/vnd.rar",
        "apk" => "application/vnd.android.package-archive",
        "rs" => "text/x-rust",
        "toml" => "application/toml",
        _ => return None,
    };
    SmallText::new(mime)
}

/// Default metadata skeleton used when a per-entry lstat raced with deletion.
pub fn fallback_meta(kind: Kind) -> Meta {
    Meta {
        kind,
        size: 0,
        modified_ms: 0,
        created_ms: 0,
        attributes: 0,
        mime: None,
    }
}
