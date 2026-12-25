//! FTP/FTPS backend implementation using `suppaftp` (pure Rust).

use std::collections::HashMap;
use std::fmt;
use std::future::Future;
use std::time::Duration;

use tokio::sync::Mutex as TokioMutex;
use tokio::time::timeout;

use crate::NetLocation;
use crate::credentials::NetCredentials;
use crate::error::{NetError, NetResult};
use rfa_api::{CancelToken, FsError, Kind, ListingSink, Location, Meta, ReadAt, WriteAt};

/// Maximum time to wait for connection establishment.
#[allow(dead_code)]
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
/// Maximum time for individual FTP operations.
#[allow(dead_code)]
const OPERATION_TIMEOUT: Duration = Duration::from_secs(60);

/// FTP file type. Stub retained for the real suppaftp implementation.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FtpFileType {
    File,
    Directory,
    Symlink,
    Other,
}

/// FTP file entry. Stub retained for the real suppaftp implementation.
#[allow(dead_code)]
#[derive(Clone, Debug)]
struct FtpFileEntry {
    file_type: FtpFileType,
    size: u64,
    modified_ms: i64,
}

/// FTP backend implementing `FsBackend`.
pub struct FtpBackend {
    /// Cached connections keyed by host:port:username:scheme.
    connections: TokioMutex<HashMap<String, FtpConnection>>,
}

struct FtpConnection {
    session: Option<FtpSessionHandle>,
    last_used: std::time::Instant,
}

/// Opaque handle to an FTP session.
/// In a real implementation, this would wrap `suppaftp::AsyncFtpStream`.
struct FtpSessionHandle {
    // Placeholder for actual session
    _private: (),
}

impl FtpBackend {
    /// Create a new FTP backend.
    pub fn new() -> Self {
        Self {
            connections: TokioMutex::new(HashMap::new()),
        }
    }

    /// Get or create an FTP connection for the given location.
    async fn get_connection(&self, loc: &NetLocation) -> NetResult<FtpSessionHandle> {
        let key = format!(
            "{}://{}@{}:{}",
            loc.scheme(),
            loc.username(),
            loc.host(),
            loc.port()
        );

        // Try to get existing connection
        {
            let mut conns = self.connections.lock().await;
            if let Some(conn) = conns.get_mut(&key) {
                if conn.last_used.elapsed() < Duration::from_secs(300) {
                    conn.last_used = std::time::Instant::now();
                    if let Some(_session) = &conn.session {
                        return Ok(FtpSessionHandle { _private: () });
                    }
                }
                conns.remove(&key);
            }
        }

        // Create new connection (stub - would actually connect via suppaftp)
        let _session = Self::connect(loc).await?;

        let mut conns = self.connections.lock().await;
        let handle = FtpSessionHandle { _private: () };
        conns.insert(
            key,
            FtpConnection {
                session: Some(FtpSessionHandle { _private: () }),
                last_used: std::time::Instant::now(),
            },
        );
        Ok(handle)
    }

    /// Establish a new FTP/FTPS connection (stub).
    async fn connect(loc: &NetLocation) -> NetResult<FtpSessionHandle> {
        let credentials = loc.credentials();
        let _ = Self::resolve_credentials(credentials)?;

        // In a real implementation, this would:
        // 1. Connect via TCP
        // 2. For FTPS, wrap with TLS using tokio-rustls
        // 3. Create AsyncFtpStream
        // 4. Login
        // 5. Set binary mode
        // 6. Return session handle

        Err(NetError::Unsupported(
            "FTP/FTPS connection not yet implemented".into(),
        ))
    }

    /// Resolve credentials from handle or inline secret.
    fn resolve_credentials(credentials: &NetCredentials) -> NetResult<(String, String)> {
        let username = credentials
            .handle
            .as_ref()
            .map(|h| h.username.as_str())
            .unwrap_or("");

        if let Some(secret) = &credentials.inline_secret {
            if secret.is_password() {
                return Ok((username.into(), secret.get_password().unwrap_or("").into()));
            }
        }

        Err(NetError::Keystore(
            "no inline password credentials; keystore retrieval not yet implemented".into(),
        ))
    }

    /// Run an FTP operation with timeout and cancellation. Stub retained for the real implementation.
    #[allow(dead_code)]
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

    /// Convert FTP file type to rfa-api Kind. Stub retained for the real implementation.
    #[allow(dead_code)]
    fn file_type_to_kind(file_type: FtpFileType) -> Kind {
        match file_type {
            FtpFileType::File => Kind::File,
            FtpFileType::Directory => Kind::Dir,
            FtpFileType::Symlink => Kind::Symlink,
            _ => Kind::Other,
        }
    }

    /// Convert FTP file entry to rfa-api Meta. Stub retained for the real implementation.
    #[allow(dead_code)]
    fn entry_to_meta(entry: &FtpFileEntry) -> Meta {
        Meta {
            kind: Self::file_type_to_kind(entry.file_type),
            size: entry.size,
            modified_ms: entry.modified_ms,
            created_ms: 0,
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
        // 1. CWD to target directory
        // 2. Call MLSD or LIST
        // 3. Parse entries and send to sink

        Err(NetError::Unsupported("FTP list not yet implemented".into()))
    }

    /// Get file metadata (stub).
    pub async fn stat(&self, loc: &NetLocation) -> NetResult<Meta> {
        let _session = self.get_connection(loc).await?;

        Err(NetError::Unsupported("FTP stat not yet implemented".into()))
    }

    /// Open file for reading (stub).
    pub async fn open_read(&self, loc: &NetLocation) -> NetResult<Box<dyn ReadAt>> {
        let _session = self.get_connection(loc).await?;

        Err(NetError::Unsupported(
            "FTP open_read not yet implemented".into(),
        ))
    }

    /// Create file or directory (stub).
    pub async fn create(&self, loc: &NetLocation, kind: Kind) -> NetResult<Box<dyn WriteAt>> {
        let _session = self.get_connection(loc).await?;

        match kind {
            Kind::Dir => Err(NetError::Unsupported(
                "FTP mkdir not yet implemented".into(),
            )),
            Kind::File => Err(NetError::Unsupported(
                "FTP create not yet implemented".into(),
            )),
            _ => Err(NetError::Unsupported(format!(
                "create kind {kind:?} not supported"
            ))),
        }
    }

    /// Rename/move file (stub).
    pub async fn rename(&self, from: &NetLocation, to: &NetLocation) -> NetResult<()> {
        if from.host() != to.host()
            || from.port() != to.port()
            || from.username() != to.username()
            || from.scheme() != to.scheme()
        {
            return Err(NetError::Unsupported(
                "cross-server rename not supported".into(),
            ));
        }
        let _session = self.get_connection(from).await?;

        Err(NetError::Unsupported(
            "FTP rename not yet implemented".into(),
        ))
    }

    /// Remove file or directory (stub).
    pub async fn remove(&self, loc: &NetLocation) -> NetResult<()> {
        let _session = self.get_connection(loc).await?;

        Err(NetError::Unsupported(
            "FTP remove not yet implemented".into(),
        ))
    }
}

impl Default for FtpBackend {
    fn default() -> Self {
        Self::new()
    }
}

/// Dummy write handle for directories. Stub retained for the real implementation.
#[allow(dead_code)]
struct FtpDirWriteHandle;

impl WriteAt for FtpDirWriteHandle {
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

impl fmt::Debug for FtpBackend {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FtpBackend")
            .field("connections", &"<cached>")
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::credentials::AuthMethod;

    #[test]
    fn ftp_backend_creation() {
        let backend = FtpBackend::new();
        let debug = format!("{backend:?}");
        assert!(debug.contains("FtpBackend"));
    }

    #[test]
    fn ftp_connect_returns_not_implemented() {
        let creds = NetCredentials::from_password("user".into(), "pass".into());
        let loc = crate::NetLocation::new(
            crate::NetScheme::Ftp,
            "example.com".into(),
            21,
            "user".into(),
            "/home/user".into(),
            creds,
        );
        let backend = FtpBackend::new();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let result = rt.block_on(backend.connect(&loc));
        assert!(result.is_err());
        match result.unwrap_err() {
            crate::error::NetError::Unsupported(msg) => {
                assert!(msg.contains("not yet implemented"));
            }
            e => panic!("Expected Unsupported error, got {:?}", e),
        }
    }

    #[test]
    fn ftp_resolve_credentials_inline_password() {
        let creds = NetCredentials::from_password("alice".into(), "s3cret".into());
        let result = FtpBackend::resolve_credentials(&creds);
        assert!(result.is_ok());
        let (username, password) = result.unwrap();
        assert_eq!(username, "alice");
        assert_eq!(password, "s3cret");
    }

    #[test]
    fn ftp_resolve_credentials_no_inline_secret() {
        let creds = NetCredentials::from_handle(crate::credentials::CredentialHandle {
            id: "keystore-handle".into(),
            label: "Keystore Entry".into(),
            username: "charlie".into(),
            auth_method: crate::credentials::AuthMethod::Password,
            host: "example.com".into(),
            port: 21,
        });
        let result = FtpBackend::resolve_credentials(&creds);
        assert!(result.is_err());
        match result.unwrap_err() {
            crate::error::NetError::Keystore(msg) => {
                assert!(msg.contains("no inline password credentials"));
            }
            e => panic!("Expected Keystore error, got {:?}", e),
        }
    }

    #[test]
    fn ftp_list_returns_not_implemented() {
        let creds = NetCredentials::from_password("user".into(), "pass".into());
        let loc = crate::NetLocation::new(
            crate::NetScheme::Ftp,
            "example.com".into(),
            21,
            "user".into(),
            "/home/user".into(),
            creds,
        );
        let backend = FtpBackend::new();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        struct NullSink;
        impl rfa_api::ListingSink for NullSink {
            fn batch(&mut self, _raw: &[rfa_api::RawEntry<'_>]) {}
            fn metadata(&mut self, _index: u32, _meta: &rfa_api::Meta) {}
        }
        let result = rt.block_on(backend.list(&loc, &mut NullSink, &rfa_api::CancelToken::new()));
        assert!(result.is_err());
        match result.unwrap_err() {
            crate::error::NetError::Unsupported(msg) => {
                assert!(msg.contains("not yet implemented"));
            }
            e => panic!("Expected Unsupported error, got {:?}", e),
        }
    }
}
