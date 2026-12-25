//! Network location types and backend registry.

use std::ffi::OsString;
use std::fmt;

use rfa_api::{BackendId, FsBackend, FsError, Location};

use crate::credentials::{AuthMethod, NetCredentials};
use crate::error::{NetError, NetResult};

/// Supported network schemes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NetScheme {
    /// SSH File Transfer Protocol (SFTP).
    Sftp,
    /// File Transfer Protocol (FTP).
    Ftp,
    /// FTP over explicit TLS/SSL (FTPS).
    Ftps,
}

impl NetScheme {
    /// Default port for the scheme.
    pub const fn default_port(self) -> u16 {
        match self {
            NetScheme::Sftp => 22,
            NetScheme::Ftp => 21,
            NetScheme::Ftps => 990,
        }
    }

    /// Parse from a scheme string (e.g., "sftp", "ftp", "ftps").
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "sftp" => Some(NetScheme::Sftp),
            "ftp" => Some(NetScheme::Ftp),
            "ftps" => Some(NetScheme::Ftps),
            _ => None,
        }
    }
}

impl fmt::Display for NetScheme {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NetScheme::Sftp => f.write_str("sftp"),
            NetScheme::Ftp => f.write_str("ftp"),
            NetScheme::Ftps => f.write_str("ftps"),
        }
    }
}

/// A network location (SFTP/FTP server + path).
///
/// This wraps `rfa_api::Location` with scheme-specific parsing.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct NetLocation {
    /// The underlying rfa-api location.
    location: Location,
    /// Parsed scheme.
    scheme: NetScheme,
    /// Hostname or IP address.
    host: String,
    /// Port number.
    port: u16,
    /// Username for authentication.
    username: String,
    /// Path on the remote server (percent-decoded).
    remote_path: String,
    /// Credentials for authentication.
    credentials: NetCredentials,
}

impl NetLocation {
    /// Create a new network location from components.
    pub fn new(
        scheme: NetScheme,
        host: String,
        port: u16,
        username: String,
        remote_path: String,
        credentials: NetCredentials,
    ) -> Self {
        let path = format!("{scheme}://{username}@{host}:{port}{remote_path}");
        let backend_id = Self::backend_id_for_scheme(scheme);
        let location = Location::new(backend_id, OsString::from(path));
        Self {
            location,
            scheme,
            host,
            port,
            username,
            remote_path,
            credentials,
        }
    }

    /// Create from an rfa-api Location (parses the URL).
    pub fn from_location(location: &Location) -> NetResult<Self> {
        let path_str = location.path.to_string_lossy();
        let url = url::Url::parse(&path_str)
            .map_err(|e| NetError::Protocol(format!("invalid network location URL: {e}")))?;

        let scheme = NetScheme::parse(url.scheme())
            .ok_or_else(|| NetError::Protocol(format!("unsupported scheme: {}", url.scheme())))?;

        let host = url
            .host_str()
            .ok_or_else(|| NetError::Protocol("missing host".into()))?
            .to_string();

        let port = url.port().unwrap_or(scheme.default_port());
        let username = url.username().to_string();
        let remote_path = url.path().to_string();

        // Credentials would need to be resolved from keystore
        let credentials = NetCredentials::from_handle(crate::credentials::CredentialHandle {
            id: format!("{scheme}://{username}@{host}:{port}"),
            label: format!("{scheme}://{host}:{port}"),
            username: username.clone(),
            auth_method: AuthMethod::Password, // default, would be stored in keystore
            host: host.clone(),
            port,
        });

        Ok(Self {
            location: location.clone(),
            scheme,
            host,
            port,
            username,
            remote_path,
            credentials,
        })
    }

    /// Get the backend ID for a scheme.
    fn backend_id_for_scheme(scheme: NetScheme) -> BackendId {
        // Stable backend IDs: SFTP=10, FTP=11, FTPS=12
        match scheme {
            NetScheme::Sftp => BackendId(10),
            NetScheme::Ftp => BackendId(11),
            NetScheme::Ftps => BackendId(12),
        }
    }

    /// Get the underlying rfa-api Location.
    pub fn as_location(&self) -> &Location {
        &self.location
    }

    /// Get the scheme.
    pub fn scheme(&self) -> NetScheme {
        self.scheme
    }

    /// Get the host.
    pub fn host(&self) -> &str {
        &self.host
    }

    /// Get the port.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Get the username.
    pub fn username(&self) -> &str {
        &self.username
    }

    /// Get the remote path.
    pub fn remote_path(&self) -> &str {
        &self.remote_path
    }

    /// Get the credentials.
    pub fn credentials(&self) -> &NetCredentials {
        &self.credentials
    }

    /// Create a new NetLocation for a child path.
    pub fn child(&self, name: &str) -> NetResult<Self> {
        let new_path = if self.remote_path.ends_with('/') {
            format!("{}{}", self.remote_path, name)
        } else {
            format!("{}/{}", self.remote_path, name)
        };
        Ok(Self::new(
            self.scheme,
            self.host.clone(),
            self.port,
            self.username.clone(),
            new_path,
            self.credentials.clone(),
        ))
    }
}

impl fmt::Debug for NetLocation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NetLocation")
            .field("scheme", &self.scheme)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("username", &self.username)
            .field("remote_path", &self.remote_path)
            .field("credentials", &self.credentials)
            .finish()
    }
}

impl fmt::Display for NetLocation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}://{}@{}:{}{}",
            self.scheme, self.username, self.host, self.port, self.remote_path
        )
    }
}

/// Helper to convert NetError to FsError.
fn net_error_to_fs_error(err: NetError) -> FsError {
    FsError::from(err)
}

/// Network backend that dispatches to SFTP or FTP implementations.
///
/// This is the main entry point for the engine to use network locations.
/// It implements `FsBackend` by delegating to the appropriate protocol backend.
#[cfg(feature = "net")]
pub struct NetBackend {
    sftp_backend: Option<crate::sftp::SftpBackend>,
    ftp_backend: Option<crate::ftp::FtpBackend>,
}

#[cfg(feature = "net")]
impl NetBackend {
    /// Create a new NetBackend with default configuration.
    pub fn new() -> Self {
        Self {
            sftp_backend: Some(crate::sftp::SftpBackend::new()),
            ftp_backend: Some(crate::ftp::FtpBackend::new()),
        }
    }

    /// Create without SFTP support (smaller binary).
    pub fn without_sftp() -> Self {
        Self {
            sftp_backend: None,
            ftp_backend: Some(crate::ftp::FtpBackend::new()),
        }
    }

    /// Create without FTP support (smaller binary).
    pub fn without_ftp() -> Self {
        Self {
            sftp_backend: Some(crate::sftp::SftpBackend::new()),
            ftp_backend: None,
        }
    }

    /// Get the SFTP backend if available.
    pub fn sftp(&self) -> Option<&crate::sftp::SftpBackend> {
        self.sftp_backend.as_ref()
    }

    /// Get the FTP backend if available.
    pub fn ftp(&self) -> Option<&crate::ftp::FtpBackend> {
        self.ftp_backend.as_ref()
    }
}

#[cfg(feature = "net")]
impl Default for NetBackend {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(feature = "net")]
impl FsBackend for NetBackend {
    fn list(
        &self,
        at: &Location,
        sink: &mut dyn rfa_api::ListingSink,
        cancel: &rfa_api::CancelToken,
    ) -> Result<(), FsError> {
        let net_loc = NetLocation::from_location(at).map_err(net_error_to_fs_error)?;
        match net_loc.scheme() {
            NetScheme::Sftp => {
                let backend = self.sftp_backend.as_ref().ok_or(FsError::Unsupported)?;
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|e| FsError::Other(format!("runtime build failed: {e}").into()))?;
                rt.block_on(backend.list(&net_loc, sink, cancel))
                    .map_err(net_error_to_fs_error)
            }
            NetScheme::Ftp | NetScheme::Ftps => {
                let backend = self.ftp_backend.as_ref().ok_or(FsError::Unsupported)?;
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|e| FsError::Other(format!("runtime build failed: {e}").into()))?;
                rt.block_on(backend.list(&net_loc, sink, cancel))
                    .map_err(net_error_to_fs_error)
            }
        }
    }

    fn stat(&self, at: &Location) -> Result<rfa_api::Meta, FsError> {
        let net_loc = NetLocation::from_location(at).map_err(net_error_to_fs_error)?;
        match net_loc.scheme() {
            NetScheme::Sftp => {
                let backend = self.sftp_backend.as_ref().ok_or(FsError::Unsupported)?;
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|e| FsError::Other(format!("runtime build failed: {e}").into()))?;
                rt.block_on(backend.stat(&net_loc))
                    .map_err(net_error_to_fs_error)
            }
            NetScheme::Ftp | NetScheme::Ftps => {
                let backend = self.ftp_backend.as_ref().ok_or(FsError::Unsupported)?;
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|e| FsError::Other(format!("runtime build failed: {e}").into()))?;
                rt.block_on(backend.stat(&net_loc))
                    .map_err(net_error_to_fs_error)
            }
        }
    }

    fn open_read(&self, at: &Location) -> Result<Box<dyn rfa_api::ReadAt>, FsError> {
        let net_loc = NetLocation::from_location(at).map_err(net_error_to_fs_error)?;
        match net_loc.scheme() {
            NetScheme::Sftp => {
                let backend = self.sftp_backend.as_ref().ok_or(FsError::Unsupported)?;
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|e| FsError::Other(format!("runtime build failed: {e}").into()))?;
                rt.block_on(backend.open_read(&net_loc))
                    .map_err(net_error_to_fs_error)
            }
            NetScheme::Ftp | NetScheme::Ftps => {
                let backend = self.ftp_backend.as_ref().ok_or(FsError::Unsupported)?;
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|e| FsError::Other(format!("runtime build failed: {e}").into()))?;
                rt.block_on(backend.open_read(&net_loc))
                    .map_err(net_error_to_fs_error)
            }
        }
    }

    fn create(
        &self,
        at: &Location,
        kind: rfa_api::Kind,
    ) -> Result<Box<dyn rfa_api::WriteAt>, FsError> {
        let net_loc = NetLocation::from_location(at).map_err(net_error_to_fs_error)?;
        match net_loc.scheme() {
            NetScheme::Sftp => {
                let backend = self.sftp_backend.as_ref().ok_or(FsError::Unsupported)?;
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|e| FsError::Other(format!("runtime build failed: {e}").into()))?;
                rt.block_on(backend.create(&net_loc, kind))
                    .map_err(net_error_to_fs_error)
            }
            NetScheme::Ftp | NetScheme::Ftps => {
                let backend = self.ftp_backend.as_ref().ok_or(FsError::Unsupported)?;
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|e| FsError::Other(format!("runtime build failed: {e}").into()))?;
                rt.block_on(backend.create(&net_loc, kind))
                    .map_err(net_error_to_fs_error)
            }
        }
    }

    fn rename(&self, from: &Location, to: &Location) -> Result<(), FsError> {
        let from_loc = NetLocation::from_location(from).map_err(net_error_to_fs_error)?;
        let to_loc = NetLocation::from_location(to).map_err(net_error_to_fs_error)?;

        // Cross-scheme rename not supported
        if from_loc.scheme() != to_loc.scheme() {
            return Err(FsError::Unsupported);
        }

        match from_loc.scheme() {
            NetScheme::Sftp => {
                let backend = self.sftp_backend.as_ref().ok_or(FsError::Unsupported)?;
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|e| FsError::Other(format!("runtime build failed: {e}").into()))?;
                rt.block_on(backend.rename(&from_loc, &to_loc))
                    .map_err(net_error_to_fs_error)
            }
            NetScheme::Ftp | NetScheme::Ftps => {
                let backend = self.ftp_backend.as_ref().ok_or(FsError::Unsupported)?;
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|e| FsError::Other(format!("runtime build failed: {e}").into()))?;
                rt.block_on(backend.rename(&from_loc, &to_loc))
                    .map_err(net_error_to_fs_error)
            }
        }
    }

    fn remove(&self, at: &Location) -> Result<(), FsError> {
        let net_loc = NetLocation::from_location(at).map_err(net_error_to_fs_error)?;
        match net_loc.scheme() {
            NetScheme::Sftp => {
                let backend = self.sftp_backend.as_ref().ok_or(FsError::Unsupported)?;
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|e| FsError::Other(format!("runtime build failed: {e}").into()))?;
                rt.block_on(backend.remove(&net_loc))
                    .map_err(net_error_to_fs_error)
            }
            NetScheme::Ftp | NetScheme::Ftps => {
                let backend = self.ftp_backend.as_ref().ok_or(FsError::Unsupported)?;
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|e| FsError::Other(format!("runtime build failed: {e}").into()))?;
                rt.block_on(backend.remove(&net_loc))
                    .map_err(net_error_to_fs_error)
            }
        }
    }

    fn copy(
        &self,
        from: &Location,
        to: &Location,
        cancel: &rfa_api::CancelToken,
    ) -> Result<u64, FsError> {
        // Default copy implementation (streaming read/write)
        if cancel.is_cancelled() {
            return Err(FsError::Cancelled);
        }

        let mut reader = self.open_read(from)?;
        let mut writer = self.create(to, rfa_api::Kind::File)?;
        let mut buffer = [0u8; 32 * 1024];
        let mut offset = 0u64;
        loop {
            if cancel.is_cancelled() {
                return Err(FsError::Cancelled);
            }
            let read = reader.read_at(offset, &mut buffer)?;
            if read == 0 {
                break;
            }
            let mut written = 0usize;
            while written < read {
                if cancel.is_cancelled() {
                    return Err(FsError::Cancelled);
                }
                let n = writer.write_at(offset + written as u64, &buffer[written..read])?;
                if n == 0 {
                    return Err(FsError::Other("write_at made no progress".into()));
                }
                written += n;
            }
            offset += read as u64;
        }
        writer.flush()?;
        writer.finish()?;
        Ok(offset)
    }
}
