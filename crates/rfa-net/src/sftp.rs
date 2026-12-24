//! SFTP backend implementation using `russh` + `russh-sftp` (pure Rust).

use std::collections::HashMap;
use std::fmt;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::Mutex as TokioMutex;
use tokio::time::timeout;

use rfa_api::{CancelToken, FsError, Kind, ListingSink, Location, Meta, ReadAt, WriteAt};
use crate::credentials::NetCredentials;
use crate::error::{NetError, NetResult};
use crate::NetLocation;

/// Maximum time to wait for connection establishment.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
/// Maximum time for individual SFTP operations.
const OPERATION_TIMEOUT: Duration = Duration::from_secs(60);

/// SFTP file type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SftpFileType {
    Regular,
    Directory,
    Symlink,
    Other,
}

/// SFTP metadata.
#[derive(Clone, Debug)]
struct SftpMetadata {
    file_type: SftpFileType,
    size: u64,
    modified_ms: i64,
    created_ms: i64,
}

/// SFTP backend implementing `FsBackend`.
pub struct SftpBackend {
    /// Cached connections keyed by host:port:username.
    connections: TokioMutex<HashMap<String, SftpConnection>>,
}

struct SftpConnection {
    session: Option<SftpSessionHandle>,
    last_used: std::time::Instant,
}

/// Opaque handle to an SFTP session.
/// In a real implementation, this would wrap `russh_sftp::client::SftpSession`.
struct SftpSessionHandle {
    // Placeholder for actual session
    _private: (),
}

impl SftpBackend {
    /// Create a new SFTP backend.
    pub fn new() -> Self {
        Self {
            connections: TokioMutex::new(HashMap::new()),
        }
    }

    /// Get or create an SFTP connection for the given location.
    async fn get_connection(&self, loc: &NetLocation) -> NetResult<SftpSessionHandle> {
        let key = format!("{}@{}:{}", loc.username(), loc.host(), loc.port());

        // Try to get existing connection
        {
            let mut conns = self.connections.lock().await;
            if let Some(conn) = conns.get_mut(&key) {
                if conn.last_used.elapsed() < Duration::from_secs(300) {
                    conn.last_used = std::time::Instant::now();
                    if let Some(_session) = &conn.session {
                        return Ok(SftpSessionHandle { _private: () });
                    }
                }
                conns.remove(&key);
            }
        }

        // Create new connection (stub - would actually connect via russh)
        let _session = Self::connect(loc).await?;

        let mut conns = self.connections.lock().await;
        let handle = SftpSessionHandle { _private: () };
        conns.insert(
            key,
            SftpConnection {
                session: Some(SftpSessionHandle { _private: () }),
                last_used: std::time::Instant::now(),
            },
        );
        Ok(handle)
    }

    /// Establish a new SFTP connection (stub).
    async fn connect(loc: &NetLocation) -> NetResult<SftpSessionHandle> {
        let credentials = loc.credentials();
        let _ = Self::resolve_credentials(credentials)?;

        // In a real implementation, this would:
        // 1. Create SSH config
        // 2. Connect via TCP
        // 3. Perform SSH handshake with russh
        // 4. Authenticate (password or public key)
        // 5. Open SFTP subsystem
        // 6. Return SftpSession

        Err(NetError::Unsupported(
            "SFTP connection not yet implemented".into(),
        ))
    }

    /// Resolve credentials from handle or inline secret.
    fn resolve_credentials(
        credentials: &NetCredentials,
    ) -> NetResult<(String, Option<String>, Option<Vec<u8>>)> {
        let username = credentials
            .handle
            .as_ref()
            .map(|h| h.username.as_str())
            .unwrap_or("");

        if let Some(secret) = &credentials.inline_secret {
            if secret.is_password() {
                return Ok((username.into(), secret.get_password().map(Into::into), None));
            } else if secret.is_public_key() {
                return Ok((username.into(), None, secret.get_private_key_pem().map(|s| s.as_bytes().to_vec())));
            }
        }

        Err(NetError::Keystore(
            "no inline credentials; keystore retrieval not yet implemented".into(),
        ))
    }

    /// Run an SFTP operation with timeout and cancellation.
    async fn with_timeout<T, F, Fut>(&self, cancel: &CancelToken, op: F) -> NetResult<T>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = NetResult<T>>,
    {
        if cancel.is_cancelled() {
            return Err(NetError::Cancelled);
        }

        let fut = op();
        let result = timeout(OPERATION_TIMEOUT, fut).await;

        match result {
            Ok(res) => res,
            Err(_) => Err(NetError::Timeout("operation timeout".into())),
        }
    }

    /// Convert SFTP file type to rfa-api Kind.
    fn file_type_to_kind(file_type: SftpFileType) -> Kind {
        match file_type {
            SftpFileType::Regular => Kind::File,
            SftpFileType::Directory => Kind::Dir,
            SftpFileType::Symlink => Kind::Symlink,
            _ => Kind::Other,
        }
    }

    /// Convert SFTP metadata to rfa-api Meta.
    fn metadata_to_meta(metadata: &SftpMetadata) -> Meta {
        Meta {
            kind: Self::file_type_to_kind(metadata.file_type),
            size: metadata.size,
            modified_ms: metadata.modified_ms,
            created_ms: metadata.created_ms,
            attributes: 0,
            mime: None,
        }
    }

    /// List directory entries (stub).
    pub async fn list(
        &self,
        loc: &NetLocation,
        sink: &mut dyn ListingSink,
        cancel: &CancelToken,
    ) -> NetResult<()> {
        let _session = self.get_connection(loc).await?;
        let _ = sink;
        let _ = cancel;

        // In a real implementation, this would:
        // 1. Call session.read_dir(path)
        // 2. Iterate entries and send to sink

        Err(NetError::Unsupported("SFTP list not yet implemented".into()))
    }

    /// Get file metadata (stub).
    pub async fn stat(&self, loc: &NetLocation) -> NetResult<Meta> {
        let _session = self.get_connection(loc).await?;

        Err(NetError::Unsupported("SFTP stat not yet implemented".into()))
    }

    /// Open file for reading (stub).
    pub async fn open_read(&self, loc: &NetLocation) -> NetResult<Box<dyn ReadAt>> {
        let _session = self.get_connection(loc).await?;

        Err(NetError::Unsupported("SFTP open_read not yet implemented".into()))
    }

    /// Create file or directory (stub).
    pub async fn create(&self, loc: &NetLocation, kind: Kind) -> NetResult<Box<dyn WriteAt>> {
        let _session = self.get_connection(loc).await?;

        match kind {
            Kind::Dir => Err(NetError::Unsupported("SFTP mkdir not yet implemented".into())),
            Kind::File => Err(NetError::Unsupported("SFTP create not yet implemented".into())),
            _ => Err(NetError::Unsupported(format!("create kind {kind:?} not supported"))),
        }
    }

    /// Rename/move file (stub).
    pub async fn rename(&self, from: &NetLocation, to: &NetLocation) -> NetResult<()> {
        if from.host() != to.host() || from.port() != to.port() || from.username() != to.username() {
            return Err(NetError::Unsupported("cross-server rename not supported".into()));
        }
        let _session = self.get_connection(from).await?;

        Err(NetError::Unsupported("SFTP rename not yet implemented".into()))
    }

    /// Remove file or directory (stub).
    pub async fn remove(&self, loc: &NetLocation) -> NetResult<()> {
        let _session = self.get_connection(loc).await?;

        Err(NetError::Unsupported("SFTP remove not yet implemented".into()))
    }
}

impl Default for SftpBackend {
    fn default() -> Self {
        Self::new()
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
        f.debug_struct("SftpBackend")
            .field("connections", &"<cached>")
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::credentials::AuthMethod;

    #[test]
    fn net_scheme_parse_and_display() {
        assert_eq!(crate::NetScheme::parse("sftp"), Some(crate::NetScheme::Sftp));
        assert_eq!(crate::NetScheme::parse("SFTP"), Some(crate::NetScheme::Sftp));
        assert_eq!(crate::NetScheme::parse("ftp"), Some(crate::NetScheme::Ftp));
        assert_eq!(crate::NetScheme::parse("ftps"), Some(crate::NetScheme::Ftps));
        assert_eq!(crate::NetScheme::parse("http"), None);

        assert_eq!(crate::NetScheme::Sftp.to_string(), "sftp");
        assert_eq!(crate::NetScheme::Ftp.to_string(), "ftp");
        assert_eq!(crate::NetScheme::Ftps.to_string(), "ftps");
    }

    #[test]
    fn net_scheme_default_ports() {
        assert_eq!(crate::NetScheme::Sftp.default_port(), 22);
        assert_eq!(crate::NetScheme::Ftp.default_port(), 21);
        assert_eq!(crate::NetScheme::Ftps.default_port(), 990);
    }

    #[test]
    fn net_location_creation() {
        let creds = NetCredentials::from_password("user".into(), "pass".into());
        let loc = crate::NetLocation::new(
            crate::NetScheme::Sftp,
            "example.com".into(),
            22,
            "user".into(),
            "/home/user".into(),
            creds,
        );

        assert_eq!(loc.scheme(), crate::NetScheme::Sftp);
        assert_eq!(loc.host(), "example.com");
        assert_eq!(loc.port(), 22);
        assert_eq!(loc.username(), "user");
        assert_eq!(loc.remote_path(), "/home/user");
    }

    #[test]
    fn net_location_child() {
        let creds = NetCredentials::from_password("user".into(), "pass".into());
        let loc = crate::NetLocation::new(
            crate::NetScheme::Sftp,
            "example.com".into(),
            22,
            "user".into(),
            "/home/user".into(),
            creds,
        );

        let child = loc.child("documents").unwrap();
        assert_eq!(child.remote_path(), "/home/user/documents");
    }

    #[test]
    fn net_location_debug_no_secrets() {
        let creds = NetCredentials::from_password("user".into(), "hunter2".into());
        let loc = crate::NetLocation::new(
            crate::NetScheme::Sftp,
            "example.com".into(),
            22,
            "user".into(),
            "/home/user".into(),
            creds,
        );
        let debug = format!("{loc:?}");
        assert!(!debug.contains("hunter2"));
        assert!(debug.contains("example.com"));
        assert!(debug.contains("user"));
    }
}