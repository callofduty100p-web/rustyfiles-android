//! Maps Java exceptions thrown by the shim to typed [`FsError`] values.
//!
//! The JNI layer always clears the pending Java exception before returning to
//! Rust or Java (see `jni_backend::take_java_exception`), so a Java failure
//! never escapes as an unchecked exception across the JNI boundary.

use rfa_api::FsError;

/// Runs the body of a native export. A panic may not cross into the JVM (it
/// would abort the app), so it is caught and `fallback` is returned.
pub fn guarded<R>(fallback: R, body: impl FnOnce() -> R) -> R {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(body)).unwrap_or(fallback)
}

/// Pure mapping used by the JNI layer and unit tests.
///
/// `class_name` is the fully qualified Java class name (for example
/// `java.io.FileNotFoundException`) and `message` the result of `getMessage()`.
pub fn map_java_exception(class_name: &str, message: &str) -> FsError {
    let simple = class_name
        .rsplit(['.', '$'])
        .next()
        .unwrap_or(class_name)
        .trim();
    match simple {
        "FileNotFoundException" | "NoSuchFileException" => FsError::NotFound,
        "SecurityException" | "AccessDeniedException" => FsError::PermissionDenied,
        "FileAlreadyExistsException" => FsError::AlreadyExists,
        "UnsupportedOperationException" => FsError::Unsupported,
        "IllegalArgumentException"
        | "IllegalStateException"
        | "IOException"
        | "FileSystemException"
        | "Exception"
        | "RuntimeException" => {
            let upper = message.to_ascii_uppercase();
            if upper.contains("ENOSPC")
                || upper.contains("NO SPACE")
                || upper.contains("NO SPACE LEFT")
            {
                FsError::OutOfSpace
            } else if upper.contains("EROFS") || upper.contains("READ-ONLY") {
                FsError::ReadOnly
            } else if upper.contains("EACCES")
                || upper.contains("EPERM")
                || upper.contains("PERMISSION DENIED")
                || upper.contains("PERMISSION DENIAL")
            {
                FsError::PermissionDenied
            } else if upper.contains("ENOENT") || upper.contains("NO SUCH FILE") {
                FsError::NotFound
            } else if upper.contains("EEXIST") || upper.contains("ALREADY EXISTS") {
                FsError::AlreadyExists
            } else if upper.contains("EISDIR") || upper.contains("IS A DIRECTORY") {
                FsError::IsADirectory
            } else if upper.contains("ENOTDIR") || upper.contains("NOT A DIRECTORY") {
                FsError::NotADirectory
            } else if upper.contains("EINVAL")
                || upper.contains("UNSUPPORTED")
                || upper.contains("NOT SUPPORTED")
            {
                FsError::Unsupported
            } else if message.is_empty() {
                FsError::Other(simple.into())
            } else {
                FsError::Other(format!("{simple}: {message}").into())
            }
        }
        _ => {
            if message.is_empty() {
                FsError::Other(class_name.into())
            } else {
                FsError::Other(format!("{class_name}: {message}").into())
            }
        }
    }
}
