#![forbid(unsafe_code)]
//! Network location backends (SFTP/FTP) for RustyFiles for Android (WP-13).
//!
//! This crate provides [`FsBackend`] implementations for SFTP and FTP behind the
//! `net` cargo feature flag. When the feature is disabled, the crate exports
//! no network-related symbols, keeping the base app binary small.
//!
//! # Architecture
//!
//! - **SFTP**: Built on `russh` (pure-Rust SSH2) + `russh-sftp` (SFTP subsystem).
//!   No dependency on C `libssh2`.
//! - **FTP**: Built on `suppaftp` (pure-Rust FTP client with async support).
//! - **Runtime**: `tokio` current-thread runtime only, confined to this crate.
//! - **Credentials**: Stored via Android Keystore bridge from WP-8 (`rfa-android`).
//!   Host tests use an in-memory fake Keystore.
//! - **Security**: Secrets never appear in `Debug`/`Display`/logs. All credential
//!   types implement `ZeroizeOnDrop` and redact in formatting.
//!
//! # Feature flag
//!
//! The `net` feature gates all network code and dependencies. When disabled:
//! - No `russh`, `russh-sftp`, `suppaftp`, `tokio`, `rustls` dependencies are compiled.
//! - No network backend symbols are exported.
//! - Binary size impact is zero.
//!
//! # Error mapping
//!
//! All remote errors are mapped to [`rfa_api::FsError`] variants:
//! - Connection refused / timeout → `FsError::Io` / `FsError::Other`
//! - Authentication failed → `FsError::PermissionDenied`
//! - Not found → `FsError::NotFound`
//! - Permission denied → `FsError::PermissionDenied`
//! - Cancelled → `FsError::Cancelled`
//! - Unsupported operations → `FsError::Unsupported`

#[cfg(feature = "net")]
mod backend;

#[cfg(feature = "net")]
mod credentials;

#[cfg(feature = "net")]
mod error;

#[cfg(feature = "net")]
mod keystore;

#[cfg(feature = "net")]
mod sftp;

#[cfg(feature = "net")]
mod ftp;

#[cfg(feature = "net")]
pub use backend::{NetBackend, NetLocation, NetScheme};

#[cfg(feature = "net")]
pub use credentials::{AuthMethod, CredentialHandle, Keystore, NetCredentials, SecretCredentials};

#[cfg(feature = "net")]
pub use error::{NetError, NetResult};

#[cfg(feature = "net")]
pub use keystore::{InMemoryKeystore, AndroidKeystore, FakeKeystore};

/// Keystore backend that does not require the `rfa-android` dependency.
///
/// Use `InMemoryKeystore` for a pure-Rust, no-external-deps implementation.
/// Implements `KeystoreNoAndroid` for use in environments where the Android
/// JNI bridge is unavailable (host tests, headless CI, etc.).
pub use credentials::KeystoreNoAndroid;

/// Re-export the net feature status for compile-time checks.
#[cfg(feature = "net")]
pub const NET_FEATURE_ENABLED: bool = true;

/// Re-export the net feature status for compile-time checks.
#[cfg(not(feature = "net"))]
pub const NET_FEATURE_ENABLED: bool = false;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn net_feature_flag_compile_time_check() {
        // This test verifies the feature flag constant is accessible
        let _ = NET_FEATURE_ENABLED;
    }
}
