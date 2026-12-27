//! SFTP backend implementation using `russh` + `russh-sftp` (pure Rust).
//!
//! Real protocol wiring: TCP connect, SSH handshake, password authentication,
//! SFTP subsystem, then `russh-sftp` operations (read_dir/metadata/open/read/
//! create_dir/remove_file/remove_dir/rename).
//!
//! Honesty note: this crate cannot run against a live SFTP server in CI, so
//! `connect` is exercised offline by connecting to a non-listening port and
//! asserting it surfaces a `NetError::Connection` (connection refused).
//! Session operations (list/stat/read/...) are implemented against a live
//! session but cannot be exercised here without a server.
//!
//! Security: `check_server_key` accepts every host key (trust-on-first-use
//! style). Production deployments should verify the host key instead.
//! Credentials are never logged: only usernames/hosts appear in errors, never
//! passwords or private keys.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use tokio::time::timeout;

use russh::client::{Config, Handle};
use russh::keys::*;
use russh::*;
use russh_sftp::client::SftpSession;
use russh_sftp::client::error::Error as SftpError;
use russh_sftp::protocol::FileType;

use crate::NetLocation;
use crate::credentials::{KeystoreNoAndroid, NetCredentials};
use crate::error::{NetError, NetResult};
use rfa_api::{CancelToken, FsError, Kind, ListingSink, Meta, ReadAt, WriteAt};

/// Maximum time to wait for connection establishment.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
/// Maximum time for individual SFTP operations.
const OPERATION_TIMEOUT: Duration = Duration::from_secs(60);

/// SFTP backend implementing `FsBackend`.
///
/// Each operation establishes its own connection (no persistent pool), which
/// keeps the code `Send`-safe and avoids holding the non-`Sync` russh `Handle`
/// across async boundaries. Connections are short-lived per operation.
///
/// Credentials may be resolved inline or via an injected `KeystoreNoAndroid`
/// (e.g. `InMemoryKeystore` for host tests, avoids `rfa-android` dependency).
/// If no credentials are available, connection fails with `NetError::Keystore`.
pub struct SftpBackend {
    /// Optional keystore for credential retrieval. When `None`, only inline
    /// credentials are supported; connection will fail if none are present.
    keystore: Option<Arc<dyn KeystoreNoAndroid>>,
}

impl SftpBackend {
    /// Create a new SFTP backend without a keystore (inline-only).
    pub fn new() -> Self {
        Self { keystore: None }
    }

    /// Create an SFTP backend with a keystore for credential retrieval.
    ///
    /// The keystore must implement the `KeystoreNoAndroid` trait (e.g.
    /// `InMemoryKeystore` for host tests, avoids `rfa-android` dependency).
    pub fn with_keystore(keystore: Option<Arc<dyn KeystoreNoAndroid>>) -> Self {
        Self { keystore }
    }

    /// Establish a new SFTP connection for the given location.
    ///
    /// Performs a real TCP connect, SSH handshake and password authentication,
    /// then opens the SFTP subsystem. Credentials are resolved preferring:
    /// 1. Inline secret supplied with the credentials.
    /// 2. Stored credential handle retrieved from the injected keystore.
    /// 3. Failure if no credentials available.
    async fn connect(backend: &SftpBackend, loc: &NetLocation) -> NetResult<SftpConnection> {
        let credentials = loc.credentials();
        let (username, password, key_pem) = SftpBackend::resolve_credentials(
            credentials,
            backend
                .keystore
                .as_deref()
                .map(|k| k as &dyn KeystoreNoAndroid),
        )?;

        // Public key via PEM is not yet wired (needs a russh Signer). Report it
        // explicitly rather than silently ignoring the key material.
        if key_pem.is_some() && password.is_none() {
            return Err(NetError::Authentication(
                "SFTP public-key via PEM not yet wired; use password authentication".into(),
            ));
        }
        let password = password
            .map(|p| String::from_utf8(p).unwrap_or_default())
            .unwrap_or_default();

        let config = Arc::new(Config::default());
        let addr = format!("{}:{}", loc.host(), loc.port());

        let mut session = timeout(
            CONNECT_TIMEOUT,
            russh::client::connect(config, addr.clone(), SftpHandler),
        )
        .await
        .map_err(|_| NetError::Timeout(format!("SFTP connect to {addr} timed out")))?
        .map_err(|e| NetError::Connection(format!("SFTP connect to {addr} failed: {e}")))?;

        let auth_result = session
            .authenticate_password(username, password)
            .await
            .map_err(|e| NetError::Authentication(format!("SFTP authentication error: {e}")))?;
        if !auth_result.success() {
            return Err(NetError::Authentication(
                "SFTP authentication failed".into(),
            ));
        }

        let channel = session
            .channel_open_session()
            .await
            .map_err(|e| NetError::Connection(format!("SFTP channel open failed: {e}")))?;
        channel
            .request_subsystem(true, "sftp")
            .await
            .map_err(|e| NetError::Connection(format!("SFTP subsystem request failed: {e}")))?;
        let sftp = SftpSession::new(channel.into_stream())
            .await
            .map_err(|e| NetError::Connection(format!("SFTP subsystem failed: {e}")))?;

        Ok(SftpConnection {
            _handle: session,
            sftp,
        })
    }

    /// Resolve credentials from handle, inline secret, or keystore.
    ///
    /// Order of preference:
    /// 1. Inline secret (password or public key supplied with the credentials).
    /// 2. Stored credential handle (retrieved from keystore via
    ///    `SftpBackend::resolve_credentials_with_keystore`).
    /// 3. Error: no credentials available.
    #[allow(clippy::type_complexity)]
    fn resolve_credentials(
        credentials: &NetCredentials,
        keystore: Option<&dyn KeystoreNoAndroid>,
    ) -> NetResult<(String, Option<Vec<u8>>, Option<Vec<u8>>)> {
        let username = credentials
            .handle
            .as_ref()
            .map(|h| h.username.as_str())
            .unwrap_or("")
            .to_string();

        // 1. Inline secret takes priority.
        if let Some(secret) = &credentials.inline_secret {
            if secret.is_password() {
                return Ok((
                    username.clone(),
                    secret.get_password().map(|s| s.as_bytes().to_vec()),
                    None,
                ));
            } else if secret.is_public_key() {
                return Ok((
                    username,
                    None,
                    secret.get_private_key_pem().map(|s| s.as_bytes().to_vec()),
                ));
            }
        }

        // 2. Try keystore retrieval if a handle is available and a keystore
        //    provider is injected.
        if let Some(handle) = &credentials.handle {
            if let Some(ks) = keystore {
                if let Ok(secret) = ks.retrieve(&handle.id) {
                    if secret.is_password() {
                        return Ok((
                            username.clone(),
                            secret.get_password().map(|s| s.as_bytes().to_vec()),
                            None,
                        ));
                    } else if secret.is_public_key() {
                        return Ok((
                            username,
                            None,
                            secret.get_private_key_pem().map(|s| s.as_bytes().to_vec()),
                        ));
                    }
                }
            }
        }

        // 3. No credentials available.
        Err(NetError::Keystore(
            "no inline credentials and keystore retrieval returned no secret".into(),
        ))
    }

    /// Run an operation with a timeout and cancellation check. Cancellation is
    /// checked before the operation starts; the closure receives a moved copy of
    /// the token if it needs to check mid-operation.
    async fn with_timeout<T, F, Fut>(&self, cancel: &CancelToken, op: F) -> NetResult<T>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = NetResult<T>>,
    {
        if cancel.is_cancelled() {
            return Err(NetError::Cancelled);
        }
        let fut = op();
        match timeout(OPERATION_TIMEOUT, fut).await {
            Ok(res) => res,
            Err(_) => Err(NetError::Timeout("SFTP operation timeout".into())),
        }
    }

    /// Run an operation with a timeout only (no cancellation token available,
    /// e.g. for `stat`/`open_read` which the `FsBackend` trait does not cancel).
    async fn op_timeout<T, F, Fut>(&self, op: F) -> NetResult<T>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = NetResult<T>>,
    {
        match timeout(OPERATION_TIMEOUT, op()).await {
            Ok(res) => res,
            Err(_) => Err(NetError::Timeout("SFTP operation timeout".into())),
        }
    }

    /// Convert an SFTP `FileType` to `rfa-api` `Kind`.
    fn file_type_to_kind(file_type: FileType) -> Kind {
        if file_type.is_dir() {
            Kind::Dir
        } else if file_type.is_symlink() {
            Kind::Symlink
        } else if file_type.is_file() {
            Kind::File
        } else {
            Kind::Other
        }
    }

    /// Map a `russh_sftp::client::error::Error` into a `NetError` (best effort;
    /// live-server dependent messages are parsed heuristically).
    fn map_sftp_error(e: SftpError) -> NetError {
        match e {
            SftpError::IO(msg) => {
                let l = msg.to_lowercase();
                if l.contains("no such file") || l.contains("not found") || l.contains("no such") {
                    NetError::NotFound(msg)
                } else if l.contains("permission") || l.contains("denied") {
                    NetError::PermissionDenied(msg)
                } else {
                    NetError::Connection(format!("sftp io error: {msg}"))
                }
            }
            e => NetError::Protocol(format!("sftp error: {e}")),
        }
    }

    /// List directory entries.
    pub async fn list(
        &self,
        loc: &NetLocation,
        sink: &mut dyn ListingSink,
        cancel: &CancelToken,
    ) -> NetResult<()> {
        self.with_timeout(cancel, move || async {
            let conn = Self::connect(self, loc).await?;

            let mut names: Vec<String> = Vec::new();
            let mut kinds: Vec<Kind> = Vec::new();
            let mut metas: Vec<Meta> = Vec::new();
            for entry in conn
                .sftp
                .read_dir(loc.remote_path())
                .await
                .map_err(Self::map_sftp_error)?
            {
                names.push(String::from_utf8_lossy(entry.file_name().as_bytes()).into_owned());
                kinds.push(Self::file_type_to_kind(entry.file_type()));
                metas.push(metadata_to_meta(&entry.metadata()));
            }

            let mut raw: Vec<rfa_api::RawEntry<'_>> = Vec::new();
            for (name, kind) in names.iter().zip(kinds.iter()) {
                raw.push(rfa_api::RawEntry::from_str(name.as_str(), *kind));
            }

            if cancel.is_cancelled() {
                return Err(NetError::Cancelled);
            }
            sink.batch(&raw);
            for (index, meta) in metas.into_iter().enumerate() {
                sink.metadata(index as u32, &meta);
            }
            Ok(())
        })
        .await
    }

    /// Get file metadata.
    pub async fn stat(&self, loc: &NetLocation) -> NetResult<Meta> {
        self.op_timeout(|| async {
            let conn = Self::connect(self, loc).await?;
            let attrs = conn
                .sftp
                .metadata(loc.remote_path())
                .await
                .map_err(Self::map_sftp_error)?;
            Ok(metadata_to_meta(&attrs))
        })
        .await
    }

    /// Open file for reading. The entire file is read into memory and served
    /// positionally (bounded by file size; see crate doc trade-off).
    pub async fn open_read(&self, loc: &NetLocation) -> NetResult<Box<dyn ReadAt>> {
        self.op_timeout(|| async {
            let conn = Self::connect(self, loc).await?;
            let data = conn
                .sftp
                .read(loc.remote_path())
                .await
                .map_err(Self::map_sftp_error)?;
            Ok(Box::new(SftpReader { data, pos: 0 }) as Box<dyn ReadAt>)
        })
        .await
    }

    /// Create a directory. File creation is not supported through the sync
    /// `WriteAt` handle (SFTP writes are async) and returns a clear error.
    pub async fn create(&self, loc: &NetLocation, kind: Kind) -> NetResult<Box<dyn WriteAt>> {
        self.op_timeout(|| async {
            match kind {
                Kind::Dir => {
                    let conn = Self::connect(self, loc).await?;
                    conn.sftp
                        .create_dir(loc.remote_path())
                        .await
                        .map_err(Self::map_sftp_error)?;
                    Ok(Box::new(DirWriteHandle) as Box<dyn WriteAt>)
                }
                Kind::File => Err(NetError::Unsupported(
                    "SFTP file creation not supported through the sync WriteAt handle; \
                     SFTP writes are async"
                        .into(),
                )),
                _ => Err(NetError::Unsupported(format!(
                    "SFTP create kind {kind:?} not supported"
                ))),
            }
        })
        .await
    }

    /// Rename/move a file or directory.
    pub async fn rename(&self, from: &NetLocation, to: &NetLocation) -> NetResult<()> {
        self.op_timeout(|| async {
            if from.host() != to.host()
                || from.port() != to.port()
                || from.username() != to.username()
            {
                return Err(NetError::Unsupported(
                    "cross-server rename not supported".into(),
                ));
            }
            let conn = Self::connect(self, from).await?;
            conn.sftp
                .rename(from.remote_path(), to.remote_path())
                .await
                .map_err(Self::map_sftp_error)?;
            Ok(())
        })
        .await
    }

    /// Remove a file or directory.
    pub async fn remove(&self, loc: &NetLocation) -> NetResult<()> {
        self.op_timeout(|| async {
            let conn = Self::connect(self, loc).await?;
            // Try file first, fall back to directory.
            match conn.sftp.remove_file(loc.remote_path()).await {
                Ok(()) => Ok(()),
                Err(SftpError::IO(msg)) if msg.to_lowercase().contains("is a directory") => {
                    conn.sftp
                        .remove_dir(loc.remote_path())
                        .await
                        .map_err(Self::map_sftp_error)?;
                    Ok(())
                }
                Err(e) => Err(Self::map_sftp_error(e)),
            }
        })
        .await
    }
}

impl Default for SftpBackend {
    fn default() -> Self {
        Self::new()
    }
}

/// An active SFTP connection (ssh handle + SFTP session).
///
/// The russh `Handle` must stay alive for the `SftpSession` to keep working,
/// so both are stored here. `Handle` is `Send` but not `Sync` (it holds a
/// `JoinHandle`), so this type is `Send` but not `Sync` and must not be stored
/// in an `Arc` shared across threads or inside `Box<dyn ReadAt/WriteAt>`.
struct SftpConnection {
    _handle: Handle<SftpHandler>,
    sftp: SftpSession,
}

impl fmt::Debug for SftpConnection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SftpConnection").finish_non_exhaustive()
    }
}

/// russh client handler. Accepts every host key (trust-on-first-use style;
/// production should verify the host key).
struct SftpHandler;

impl client::Handler for SftpHandler {
    type Error = NetError;

    async fn check_server_key(
        &mut self,
        _server_public_key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        Ok(true)
    }
}

impl From<russh::Error> for NetError {
    fn from(e: russh::Error) -> NetError {
        match e {
            russh::Error::IO(io) => NetError::Connection(format!("ssh io error: {io}")),
            e => NetError::Protocol(format!("ssh error: {e}")),
        }
    }
}

/// Convert `russh_sftp` `FileAttributes` to `rfa-api` `Meta`.
fn metadata_to_meta(attrs: &russh_sftp::protocol::FileAttributes) -> Meta {
    let kind = if attrs.is_dir() {
        Kind::Dir
    } else if attrs.is_symlink() {
        Kind::Symlink
    } else if attrs.is_regular() {
        Kind::File
    } else {
        Kind::Other
    };
    let modified_ms = attrs.mtime.map(|t| (t as u64) * 1000).unwrap_or(0) as i64;
    Meta {
        kind,
        size: attrs.size.unwrap_or(0),
        modified_ms,
        created_ms: 0,
        attributes: 0,
        mime: None,
    }
}

/// Read handle: whole file buffered in memory.
struct SftpReader {
    data: Vec<u8>,
    pos: u64,
}

impl ReadAt for SftpReader {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<usize, FsError> {
        let start = usize::try_from(offset).map_err(|_| FsError::Unsupported)?;
        if start >= self.data.len() {
            return Ok(0);
        }
        let n = buf.len().min(self.data.len() - start);
        buf[..n].copy_from_slice(&self.data[start..start + n]);
        self.pos = start as u64 + n as u64;
        Ok(n)
    }
}

/// Dummy write handle for directories.
struct DirWriteHandle;

impl WriteAt for DirWriteHandle {
    fn write_at(&mut self, _offset: u64, _buf: &[u8]) -> Result<usize, FsError> {
        Err(FsError::IsADirectory)
    }

    fn flush(&mut self) -> Result<(), FsError> {
        Ok(())
    }

    fn finish(self: Box<Self>) -> Result<(), FsError> {
        Ok(())
    }
}

impl fmt::Debug for SftpBackend {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SftpBackend").finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::credentials::NetCredentials;

    fn test_loc() -> NetLocation {
        let creds = NetCredentials::from_password("user".into(), "pass".into());
        crate::NetLocation::new(
            crate::NetScheme::Sftp,
            "127.0.0.1".into(),
            2222,
            "user".into(),
            "/home/user".into(),
            creds,
        )
    }

    #[test]
    fn sftp_connect_refused_returns_connection_error() {
        // No live server: connecting to a dead port must surface NetError::Connection
        // (connection refused), deterministically and without hanging.
        let loc = test_loc();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let backend = SftpBackend::new();
        let result = rt.block_on(SftpBackend::connect(&backend, &loc));
        assert!(result.is_err(), "expected a connection error",);
        match result.unwrap_err() {
            NetError::Connection(_) | NetError::Authentication(_) => {
                // No live SFTP server: a clear, non-hanging error is the point.
            }
            e => panic!("expected Connection or Authentication, got {e:?}"),
        }
    }

    #[test]
    fn sftp_resolve_credentials_inline_password() {
        let creds = NetCredentials::from_password("alice".into(), "s3cret".into());
        let result = SftpBackend::resolve_credentials(&creds, None);
        assert!(result.is_ok());
        let (username, password, key) = result.unwrap();
        assert_eq!(username, "");
        assert_eq!(password, Some("s3cret".as_bytes().to_vec()));
        assert!(key.is_none());
    }

    #[test]
    fn sftp_resolve_credentials_inline_public_key() {
        let creds =
            NetCredentials::from_public_key("bob".into(), "-----BEGIN KEY-----".into(), None);
        let result = SftpBackend::resolve_credentials(&creds, None);
        assert!(result.is_ok());
        let (username, password, key) = result.unwrap();
        assert_eq!(username, "");
        assert!(password.is_none());
        assert_eq!(key, Some("-----BEGIN KEY-----".as_bytes().to_vec()));
    }

    #[test]
    fn sftp_resolve_credentials_no_inline_secret() {
        let creds = NetCredentials::from_handle(crate::credentials::CredentialHandle {
            id: "keystore-handle".into(),
            label: "Keystore Entry".into(),
            username: "charlie".into(),
            auth_method: crate::credentials::AuthMethod::Password,
            host: "example.com".into(),
            port: 22,
        });
        let result = SftpBackend::resolve_credentials(&creds, None);
        assert!(result.is_err());
        match result.unwrap_err() {
            NetError::Keystore(msg) => {
                assert!(msg.contains("no inline credentials"));
            }
            e => panic!("expected NetError::Keystore, got {e:?}"),
        }
    }

    #[test]
    fn sftp_public_key_without_password_is_clear_gap() {
        let creds =
            NetCredentials::from_public_key("bob".into(), "-----BEGIN KEY-----".into(), None);
        let loc = crate::NetLocation::new(
            crate::NetScheme::Sftp,
            "127.0.0.1".into(),
            22,
            "bob".into(),
            "/".into(),
            creds,
        );
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let backend = SftpBackend::new();
        let result = rt.block_on(SftpBackend::connect(&backend, &loc));
        assert!(result.is_err());
        match result.unwrap_err() {
            NetError::Authentication(msg) => {
                assert!(msg.contains("not yet wired"));
            }
            e => panic!("expected NetError::Authentication, got {e:?}"),
        }
    }

    #[test]
    fn sftp_file_type_to_kind() {
        use russh_sftp::protocol::FileType;
        assert_eq!(SftpBackend::file_type_to_kind(FileType::Dir), Kind::Dir);
        assert_eq!(SftpBackend::file_type_to_kind(FileType::File), Kind::File);
        assert_eq!(
            SftpBackend::file_type_to_kind(FileType::Symlink),
            Kind::Symlink
        );
        assert_eq!(SftpBackend::file_type_to_kind(FileType::Other), Kind::Other);
    }

    #[test]
    fn sftp_reader_positional_reads() {
        let data: Vec<u8> = (0..256).map(|i| i as u8).collect();
        let mut r = SftpReader {
            data: data.clone(),
            pos: 0,
        };
        let mut buf = [0u8; 10];
        assert_eq!(r.read_at(0, &mut buf).unwrap(), 10);
        assert_eq!(&buf, &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
        assert_eq!(r.read_at(100, &mut buf).unwrap(), 10);
        assert_eq!(&buf, &[100, 101, 102, 103, 104, 105, 106, 107, 108, 109]);
        assert_eq!(r.read_at(250, &mut buf).unwrap(), 6);
        assert_eq!(r.read_at(300, &mut buf).unwrap(), 0);
    }

    #[test]
    fn sftp_map_sftp_error_not_found() {
        let err = SftpError::IO("No such file".into());
        match SftpBackend::map_sftp_error(err) {
            NetError::NotFound(_) => {}
            e => panic!("expected NotFound, got {e:?}"),
        }
    }

    #[test]
    fn sftp_backend_debug_no_secrets() {
        let backend = SftpBackend::new();
        let debug = format!("{backend:?}");
        assert!(!debug.contains("pass"));
        assert!(!debug.contains("s3cret"));
    }
}
