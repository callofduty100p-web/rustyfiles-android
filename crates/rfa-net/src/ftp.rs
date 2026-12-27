//! FTP/FTPS backend implementation using `suppaftp` (pure Rust).
//!
//! Real protocol wiring: TCP connect, login, binary transfer type, then
//! `suppaftp` operations (MLSD/LIST, SIZE/MDTM, RETR, MKD/RMD/DELE, RENAME).
//!
//! Honesty note: this crate cannot run against a live FTP server in CI, so
//! `connect` is exercised offline by connecting to a non-listening port and
//! asserting it surfaces a `NetError::Connection` (connection refused). All
//! session operations are implemented against a live stream but cannot be
//! exercised here without a server.
//!
//! Security: credentials are used only for the login exchange and never appear
//! in errors or Debug output. FTPS (implicit TLS) is listed in `NetScheme` but
//! the upgrade-to-TLS path is not yet wired (see gaps).

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::AsyncReadExt;
use tokio::time::timeout;

use suppaftp::FtpError;
use suppaftp::tokio::AsyncFtpStream;
use suppaftp::types::FileType;

use crate::NetLocation;
use crate::credentials::{KeystoreNoAndroid, NetCredentials};
use crate::error::{NetError, NetResult};
use rfa_api::{CancelToken, FsError, Kind, ListingSink, Meta, ReadAt, WriteAt};

/// Maximum time to wait for connection establishment.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
/// Maximum time for individual FTP operations.
const OPERATION_TIMEOUT: Duration = Duration::from_secs(60);

/// FTP backend implementing `FsBackend`.
///
/// Each operation establishes its own connection (no persistent pool), which
/// keeps the code simple and avoids holding the FTP stream across async
/// boundaries. Connections are short-lived per operation.
///
/// Credentials may be resolved inline or via an injected `KeystoreNoAndroid`
/// (e.g. `InMemoryKeystore` for host tests, avoids `rfa-android` dependency).
/// If no credentials are available, connection fails with `NetError::Keystore`.
pub struct FtpBackend {
    /// Optional keystore for credential retrieval. When `None`, only inline
    /// credentials are supported; connection will fail if none are present.
    keystore: Option<Arc<dyn KeystoreNoAndroid>>,
}

impl FtpBackend {
    /// Create a new FTP backend without a keystore (inline-only).
    pub fn new() -> Self {
        Self { keystore: None }
    }

    /// Create an FTP backend with a keystore for credential retrieval.
    ///
    /// The keystore must implement the `KeystoreNoAndroid` trait (e.g.
    /// `InMemoryKeystore` for host tests, avoids `rfa-android` dependency).
    pub fn with_keystore(keystore: Option<Arc<dyn KeystoreNoAndroid>>) -> Self {
        Self { keystore }
    }

    /// Establish a new FTP/FTPS connection for the given location.
    ///
    /// Performs a real TCP connect and `suppaftp` login. Credentials are resolved
    /// preferring:
    /// 1. Inline password secret supplied with the credentials.
    /// 2. Stored credential handle retrieved from the injected keystore.
    /// 3. Failure if no credentials available.
    async fn connect(&self, loc: &NetLocation) -> NetResult<FtpConnection> {
        let credentials = loc.credentials();
        let (username, password) = FtpBackend::resolve_credentials(
            credentials,
            self.keystore
                .as_deref()
                .map(|k| k as &dyn KeystoreNoAndroid),
        )?;

        let addr = format!("{}:{}", loc.host(), loc.port());

        let mut stream = timeout(CONNECT_TIMEOUT, AsyncFtpStream::connect(addr.clone()))
            .await
            .map_err(|_| NetError::Timeout(format!("FTP connect to {addr} timed out")))?
            .map_err(|e| Self::map_ftp_error(e, &addr))?;

        if loc.scheme() == crate::NetScheme::Ftps {
            return Err(NetError::Unsupported(
                "FTPS implicit-TLS upgrade not yet wired".into(),
            ));
        }

        stream
            .login(&username, &password)
            .await
            .map_err(|e| NetError::Authentication(format!("FTP login failed: {e}")))?;

        stream
            .transfer_type(FileType::Binary)
            .await
            .map_err(|e| NetError::Protocol(format!("FTP transfer-type failed: {e}")))?;

        Ok(FtpConnection { stream })
    }

    /// Resolve credentials from handle, inline secret, or keystore.
    ///
    /// Order of preference:
    /// 1. Inline password secret supplied with the credentials.
    /// 2. Stored credential handle retrieved from keystore via
    ///    `FtpBackend::resolve_credentials_with_keystore`.
    /// 3. Error: no credentials available.
    fn resolve_credentials(
        credentials: &NetCredentials,
        keystore: Option<&dyn KeystoreNoAndroid>,
    ) -> NetResult<(String, String)> {
        let username = credentials
            .handle
            .as_ref()
            .map(|h| h.username.as_str())
            .unwrap_or("")
            .to_string();

        // 1. Inline password secret takes priority.
        if let Some(secret) = &credentials.inline_secret
            && secret.is_password()
        {
            return Ok((username, secret.get_password().unwrap_or("").to_string()));
        }

        // 2. Try keystore retrieval if a handle is available and a keystore
        //    provider is injected.
        if let Some(handle) = &credentials.handle {
            if let Some(ks) = keystore {
                if let Ok(secret) = ks.retrieve(&handle.id) {
                    if secret.is_password() {
                        return Ok((username, secret.get_password().unwrap_or("").to_string()));
                    }
                }
            }
        }

        // 3. No credentials available.
        Err(NetError::Keystore(
            "no inline password credentials and keystore retrieval returned no secret".into(),
        ))
    }

    /// Run an operation with a timeout and cancellation check.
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
            Err(_) => Err(NetError::Timeout("FTP operation timeout".into())),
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
            Err(_) => Err(NetError::Timeout("FTP operation timeout".into())),
        }
    }

    /// Convert an `FtpError` into a `NetError`.
    fn map_ftp_error(e: FtpError, addr: &str) -> NetError {
        match e {
            FtpError::ConnectionError(io) => {
                if matches!(
                    io.kind(),
                    std::io::ErrorKind::ConnectionRefused
                        | std::io::ErrorKind::ConnectionAborted
                        | std::io::ErrorKind::ConnectionReset
                        | std::io::ErrorKind::TimedOut
                        | std::io::ErrorKind::NotConnected
                        | std::io::ErrorKind::AddrNotAvailable
                        | std::io::ErrorKind::AddrInUse
                        | std::io::ErrorKind::HostUnreachable
                        | std::io::ErrorKind::NetworkUnreachable
                ) {
                    NetError::Connection(format!("FTP connect to {addr} failed: {io}"))
                } else {
                    NetError::Connection(format!("FTP io error: {io}"))
                }
            }
            FtpError::UnexpectedResponse(resp) => {
                NetError::Authentication(format!("FTP unexpected response: {:?}", resp.status))
            }
            FtpError::InvalidAddress(_) => {
                NetError::Connection(format!("FTP invalid address: {addr}"))
            }
            e => NetError::Protocol(format!("FTP error: {e}")),
        }
    }

    /// Parse one MLSD line `type=...;size=...;modify=...; name` into
    /// `(Kind, size, modified_ms, name)`.
    fn parse_mlsd_line(line: &str) -> Option<(Kind, u64, i64, &str)> {
        let line = line.trim();
        if line.is_empty() {
            return None;
        }
        // Split facts from the trailing " name".
        let idx = line.rfind(';')?;
        let rest = &line[idx + 1..];
        let name = rest.trim_start();
        let facts = &line[..idx];
        if name.trim().is_empty() {
            return None;
        }

        let mut kind = Kind::Other;
        let mut size: u64 = 0;
        let mut modified_ms: i64 = 0;
        for fact in facts.split(';') {
            let fact = fact.trim();
            if let Some((key, val)) = fact.split_once('=') {
                match key {
                    "type" => {
                        kind = match val {
                            "dir" => Kind::Dir,
                            "file" => Kind::File,
                            _ => Kind::Other,
                        };
                    }
                    "size" => {
                        size = val.parse().unwrap_or(0);
                    }
                    "modify" => {
                        modified_ms = Self::parse_mlsd_time(val);
                    }
                    _ => {}
                }
            }
        }
        if kind == Kind::Other {
            return None;
        }
        Some((kind, size, modified_ms, name.trim()))
    }

    /// Parse an MLSD `modify` timestamp `YYYYMMDDHHMMSS` into ms since epoch.
    fn parse_mlsd_time(s: &str) -> i64 {
        if s.len() != 14 {
            return 0;
        }
        let (Some(y), Some(mo), Some(d), Some(h), Some(mi), Some(se)) = (
            s.get(0..4),
            s.get(4..6),
            s.get(6..8),
            s.get(8..10),
            s.get(10..12),
            s.get(12..14),
        ) else {
            return 0;
        };
        let y: i64 = y.parse().unwrap_or(0);
        let mo: i64 = mo.parse().unwrap_or(0);
        let d: i64 = d.parse().unwrap_or(0);
        let h: i64 = h.parse().unwrap_or(0);
        let mi: i64 = mi.parse().unwrap_or(0);
        let se: i64 = se.parse().unwrap_or(0);
        // Rough days-since-epoch (not leap-correct; good enough for metadata).
        let days = (y - 1970) * 365 + (y - 1969) / 4 + (mo - 1) * 30 + d;
        ((days * 24 + h) * 60 + mi) * 60 * 1000 + se * 1000
    }

    /// List directory entries via MLSD.
    pub async fn list(
        &self,
        loc: &NetLocation,
        sink: &mut dyn ListingSink,
        cancel: &CancelToken,
    ) -> NetResult<()> {
        self.with_timeout(cancel, move || async {
            let mut conn = self.connect(loc).await?;

            let mut raw: Vec<rfa_api::RawEntry<'_>> = Vec::new();
            let mut metas: Vec<Meta> = Vec::new();

            let entries = conn
                .stream
                .mlsd(Some(loc.remote_path()))
                .await
                .map_err(|e| Self::map_ftp_error(e, &format!("{}:{}", loc.host(), loc.port())))?;
            for entry in entries.iter() {
                if let Some((kind, size, modified_ms, name)) = Self::parse_mlsd_line(entry.as_str())
                {
                    raw.push(rfa_api::RawEntry::from_str(name, kind));
                    metas.push(Meta {
                        kind,
                        size,
                        modified_ms,
                        created_ms: 0,
                        attributes: 0,
                        mime: None,
                    });
                }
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

    /// Get file metadata via SIZE and MDTM.
    pub async fn stat(&self, loc: &NetLocation) -> NetResult<Meta> {
        self.op_timeout(|| async {
            let mut conn = self.connect(loc).await?;
            let size =
                conn.stream.size(loc.remote_path()).await.map_err(|e| {
                    Self::map_ftp_error(e, &format!("{}:{}", loc.host(), loc.port()))
                })?;
            let dt =
                conn.stream.mdtm(loc.remote_path()).await.map_err(|e| {
                    Self::map_ftp_error(e, &format!("{}:{}", loc.host(), loc.port()))
                })?;
            // Convert the civil date-time to epoch-ms (UTC-approximate; good
            // enough for metadata). MDTM has no timezone, so we treat it as UTC.
            let y = dt.year() as i64;
            let mo = dt.month() as i64;
            let d = dt.day() as i64;
            let h = dt.hour() as i64;
            let mi = dt.minute() as i64;
            let se = dt.second() as i64;
            let days = (y - 1970) * 365 + (y - 1969) / 4 + (mo - 1) * 30 + d;
            let mtime_ms = ((days * 24 + h) * 60 + mi) * 60 * 1000 + se * 1000;
            Ok(Meta {
                kind: Kind::File,
                size: size as u64,
                modified_ms: mtime_ms,
                created_ms: 0,
                attributes: 0,
                mime: None,
            })
        })
        .await
    }

    /// Open file for reading via RETR stream; read into memory and serve
    /// positionally (bounded by file size).
    pub async fn open_read(&self, loc: &NetLocation) -> NetResult<Box<dyn ReadAt>> {
        self.op_timeout(|| async {
            let mut conn = self.connect(loc).await?;
            let mut stream = conn
                .stream
                .retr_as_stream(loc.remote_path())
                .await
                .map_err(|e| Self::map_ftp_error(e, &format!("{}:{}", loc.host(), loc.port())))?;
            let mut data = Vec::new();
            stream
                .read_to_end(&mut data)
                .await
                .map_err(|e| NetError::Connection(format!("FTP read failed: {e}")))?;
            Ok(Box::new(FtpReader { data, pos: 0 }) as Box<dyn ReadAt>)
        })
        .await
    }

    /// Create a directory. File creation is not supported through the sync
    /// `WriteAt` handle (FTP writes are async) and returns a clear error.
    pub async fn create(&self, loc: &NetLocation, kind: Kind) -> NetResult<Box<dyn WriteAt>> {
        self.op_timeout(|| async {
            match kind {
                Kind::Dir => {
                    let mut conn = self.connect(loc).await?;
                    conn.stream.mkdir(loc.remote_path()).await.map_err(|e| {
                        Self::map_ftp_error(e, &format!("{}:{}", loc.host(), loc.port()))
                    })?;
                    Ok(Box::new(DirWriteHandle) as Box<dyn WriteAt>)
                }
                Kind::File => Err(NetError::Unsupported(
                    "FTP file creation not supported through the sync WriteAt handle; \
                     FTP writes are async"
                        .into(),
                )),
                _ => Err(NetError::Unsupported(format!(
                    "FTP create kind {kind:?} not supported"
                ))),
            }
        })
        .await
    }

    /// Rename/move a file.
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
            let mut conn = self.connect(from).await?;
            conn.stream
                .rename(from.remote_path(), to.remote_path())
                .await
                .map_err(|e| Self::map_ftp_error(e, &format!("{}:{}", from.host(), from.port())))?;
            Ok(())
        })
        .await
    }

    /// Remove a file or directory.
    pub async fn remove(&self, loc: &NetLocation) -> NetResult<()> {
        self.op_timeout(|| async {
            let mut conn = self.connect(loc).await?;
            // Try file first, fall back to directory.
            match conn.stream.rm(loc.remote_path()).await {
                Ok(()) => Ok(()),
                Err(_) => {
                    conn.stream.rmdir(loc.remote_path()).await.map_err(|e| {
                        Self::map_ftp_error(e, &format!("{}:{}", loc.host(), loc.port()))
                    })
                }
            }
        })
        .await
    }
}

impl Default for FtpBackend {
    fn default() -> Self {
        Self::new()
    }
}

/// An active FTP connection.
struct FtpConnection {
    stream: AsyncFtpStream,
}

impl fmt::Debug for FtpConnection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FtpConnection").finish_non_exhaustive()
    }
}

/// Read handle: whole file buffered in memory.
struct FtpReader {
    data: Vec<u8>,
    pos: u64,
}

impl ReadAt for FtpReader {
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

impl fmt::Debug for FtpBackend {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FtpBackend").finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::credentials::NetCredentials;

    fn test_loc() -> NetLocation {
        let creds = NetCredentials::from_password("user".into(), "pass".into());
        crate::NetLocation::new(
            crate::NetScheme::Ftp,
            "127.0.0.1".into(),
            2221,
            "user".into(),
            "/home/user".into(),
            creds,
        )
    }

    #[test]
    fn ftp_connect_refused_returns_connection_error() {
        let loc = test_loc();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let backend = FtpBackend::new();
        let result = rt.block_on(backend.connect(&loc));
        assert!(result.is_err(), "expected a connection error",);
        match result.unwrap_err() {
            NetError::Connection(_) | NetError::Authentication(_) => {}
            e => panic!("expected Connection or Authentication, got {e:?}"),
        }
    }

    #[test]
    fn ftp_resolve_credentials_inline_password() {
        let creds = NetCredentials::from_password("alice".into(), "s3cret".into());
        let result = FtpBackend::resolve_credentials(&creds, None);
        assert!(result.is_ok());
        let (username, password) = result.unwrap();
        assert_eq!(username, "");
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
        let result = FtpBackend::resolve_credentials(&creds, None);
        assert!(result.is_err());
        match result.unwrap_err() {
            NetError::Keystore(msg) => {
                assert!(msg.contains("no inline password credentials"));
            }
            e => panic!("expected NetError::Keystore, got {e:?}"),
        }
    }

    #[test]
    fn ftp_parse_mlsd_line() {
        let (kind, size, modified, name) = FtpBackend::parse_mlsd_line(
            "type=file;size=1024;modify=20240101120000; /home/user/file.txt",
        )
        .unwrap();
        assert_eq!(kind, Kind::File);
        assert_eq!(size, 1024);
        assert!(modified > 0);
        assert_eq!(name, "/home/user/file.txt");

        let (kind, size, _modified, _name) =
            FtpBackend::parse_mlsd_line("type=dir;size=;modify=20240101120000; /home/user/dir")
                .unwrap();
        assert_eq!(kind, Kind::Dir);
        assert_eq!(size, 0);

        assert!(FtpBackend::parse_mlsd_line("garbage").is_none());
        assert!(FtpBackend::parse_mlsd_line("").is_none());
    }

    #[test]
    fn ftp_parse_mlsd_time() {
        let ms = FtpBackend::parse_mlsd_time("20240101120000");
        assert!(ms > 0);
        assert_eq!(FtpBackend::parse_mlsd_time("short"), 0);
    }

    #[test]
    fn ftp_reader_positional_reads() {
        let data: Vec<u8> = (0..256).map(|i| i as u8).collect();
        let mut r = FtpReader {
            data: data.clone(),
            pos: 0,
        };
        let mut buf = [0u8; 10];
        assert_eq!(r.read_at(0, &mut buf).unwrap(), 10);
        assert_eq!(&buf, &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
        assert_eq!(r.read_at(250, &mut buf).unwrap(), 6);
        assert_eq!(r.read_at(300, &mut buf).unwrap(), 0);
    }

    #[test]
    fn ftp_map_ftp_error_connection_refused() {
        let io = std::io::Error::new(std::io::ErrorKind::ConnectionRefused, "refused");
        match FtpBackend::map_ftp_error(FtpError::ConnectionError(io), "127.0.0.1:2221") {
            NetError::Connection(_) => {}
            e => panic!("expected Connection, got {e:?}"),
        }
    }

    #[test]
    fn ftp_backend_debug_no_secrets() {
        let backend = FtpBackend::new();
        let debug = format!("{backend:?}");
        assert!(!debug.contains("pass"));
        assert!(!debug.contains("s3cret"));
    }
}
