//! Typed error mapping from OS / SAF errors to [`FsError`].
//!
//! The frozen `FsError` enum has no `InvalidName` variant. Invalid names
//! (empty, `.`, `..`, separators, NUL, non-UTF-8 SAF text) therefore use
//! [`invalid_name`], which returns `FsError::Other("invalid name")` — a typed
//! value with a stable message. Symlink loops map to
//! `FsError::Other("symlink loop")`.

use std::io;

use rfa_api::FsError;

/// Stable error for a name rejected before touching the OS.
pub fn invalid_name() -> FsError {
    FsError::Other("invalid name".into())
}

/// Stable error for a symlink loop (`ELOOP`).
pub fn symlink_loop() -> FsError {
    FsError::Other("symlink loop".into())
}

/// Maps an `io::Error` to the closest typed [`FsError`].
///
/// Order: raw OS error (errno / Windows error code) first, then
/// `ErrorKind`, then `Io`/`Other`. `OutOfSpace` and `ReadOnly` are detected
/// here from their OS codes.
pub fn map_io_error(error: &io::Error) -> FsError {
    if let Some(code) = error.raw_os_error()
        && let Some(mapped) = map_raw_code(code)
    {
        return mapped;
    }
    match error.kind() {
        io::ErrorKind::NotFound => FsError::NotFound,
        io::ErrorKind::PermissionDenied => FsError::PermissionDenied,
        io::ErrorKind::AlreadyExists => FsError::AlreadyExists,
        io::ErrorKind::NotADirectory => FsError::NotADirectory,
        io::ErrorKind::IsADirectory => FsError::IsADirectory,
        _ => match error.raw_os_error() {
            Some(code) => FsError::Io(code),
            None => FsError::Other(error.to_string().into()),
        },
    }
}

#[cfg(unix)]
fn map_raw_code(code: i32) -> Option<FsError> {
    use libc::{
        EACCES, EEXIST, EISDIR, ELOOP, ENAMETOOLONG, ENOENT, ENOSPC, ENOTDIR, EPERM, EROFS,
    };
    match code {
        EACCES | EPERM => Some(FsError::PermissionDenied),
        ENOENT => Some(FsError::NotFound),
        EEXIST => Some(FsError::AlreadyExists),
        ENOTDIR => Some(FsError::NotADirectory),
        EISDIR => Some(FsError::IsADirectory),
        ENOSPC => Some(FsError::OutOfSpace),
        EROFS => Some(FsError::ReadOnly),
        ELOOP => Some(symlink_loop()),
        ENAMETOOLONG => Some(FsError::Other("name too long".into())),
        #[cfg(any(target_os = "linux", target_os = "android"))]
        libc::EDQUOT => Some(FsError::OutOfSpace),
        _ => None,
    }
}

#[cfg(windows)]
fn map_raw_code(code: i32) -> Option<FsError> {
    // Win32 error codes without pulling in the `windows` crate.
    match code {
        2 | 3 => Some(FsError::NotFound),
        5 | 1314 => Some(FsError::PermissionDenied),
        80 | 183 => Some(FsError::AlreadyExists),
        267 => Some(FsError::NotADirectory),
        112 => Some(FsError::OutOfSpace),
        19 | 30 => Some(FsError::ReadOnly),
        1920 | 1921 => Some(symlink_loop()),
        206 => Some(FsError::Other("name too long".into())),
        _ => None,
    }
}

#[cfg(not(any(unix, windows)))]
fn map_raw_code(_code: i32) -> Option<FsError> {
    None
}

/// Converts an `io::Result` into `Result<_, FsError>`.
pub fn map_io<T>(result: io::Result<T>) -> Result<T, FsError> {
    result.map_err(|error| map_io_error(&error))
}

/// Normalises errors coming back from `SafBridge`.
///
/// A revoked grant on Android surfaces as a `SecurityException` or an
/// `EACCES`/`EPERM` errno when the shim cannot use a structured variant.
/// Those map to [`FsError::PermissionDenied`] and are never turned into an
/// empty listing. Other errors pass through unchanged.
pub fn map_saf_error(error: FsError) -> FsError {
    match error {
        FsError::PermissionDenied => FsError::PermissionDenied,
        FsError::Io(code) if is_permission_code(code) => FsError::PermissionDenied,
        FsError::Other(message) => {
            let lower = message.to_ascii_lowercase();
            if lower.contains("securityexception")
                || lower.contains("revoked")
                || lower.contains("permission denied")
                || lower.contains("eacces")
                || lower.contains("eperm")
            {
                FsError::PermissionDenied
            } else {
                FsError::Other(message)
            }
        }
        other => other,
    }
}

fn is_permission_code(code: i32) -> bool {
    // 13 = EACCES (Unix/Android errno), 1 = EPERM, 5 = Win32 access denied.
    matches!(code, 1 | 5 | 13)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_name_and_symlink_loop_are_stable_typed_errors() {
        assert_eq!(invalid_name(), FsError::Other("invalid name".into()));
        assert_eq!(symlink_loop(), FsError::Other("symlink loop".into()));
    }

    #[test]
    fn saf_security_and_revoked_messages_map_to_permission_denied() {
        assert_eq!(
            map_saf_error(FsError::Other("SecurityException: revoked".into())),
            FsError::PermissionDenied
        );
        assert_eq!(
            map_saf_error(FsError::Other("grant revoked".into())),
            FsError::PermissionDenied
        );
        assert_eq!(map_saf_error(FsError::Io(13)), FsError::PermissionDenied);
        assert_eq!(
            map_saf_error(FsError::Other("disk blew up".into())),
            FsError::Other("disk blew up".into())
        );
        assert_eq!(map_saf_error(FsError::NotFound), FsError::NotFound);
    }

    #[cfg(unix)]
    #[test]
    fn raw_errno_maps_to_typed_errors() {
        for (code, expected) in [
            (libc::EACCES, FsError::PermissionDenied),
            (libc::EPERM, FsError::PermissionDenied),
            (libc::ENOENT, FsError::NotFound),
            (libc::EEXIST, FsError::AlreadyExists),
            (libc::ENOTDIR, FsError::NotADirectory),
            (libc::EISDIR, FsError::IsADirectory),
            (libc::ENOSPC, FsError::OutOfSpace),
            (libc::EROFS, FsError::ReadOnly),
            (libc::ELOOP, FsError::Other("symlink loop".into())),
        ] {
            let error = io::Error::from_raw_os_error(code);
            assert_eq!(map_io_error(&error), expected, "errno {code}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_raw_codes_map_to_typed_errors() {
        for (code, expected) in [
            (2, FsError::NotFound),
            (5, FsError::PermissionDenied),
            (80, FsError::AlreadyExists),
            (112, FsError::OutOfSpace),
            (19, FsError::ReadOnly),
            (1920, FsError::Other("symlink loop".into())),
        ] {
            let error = io::Error::from_raw_os_error(code);
            assert_eq!(map_io_error(&error), expected, "win32 {code}");
        }
    }
}
