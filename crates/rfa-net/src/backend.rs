//! Network location types and backend registry.

use std::ffi::OsString;
use std::fmt;
use std::time::Duration;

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
    config: NetConfig,
    reconnect: ReconnectPolicy,
    bandwidth: BandwidthLimiter,
}

/// Configuration for network connection timeouts and policies.
#[derive(Clone, Debug)]
pub struct NetConfig {
    /// Maximum time to wait for connection establishment.
    pub connect_timeout: Duration,
    /// Maximum time for individual network operations.
    pub operation_timeout: Duration,
    /// Maximum time allowed for reconnection attempts.
    pub reconnect_timeout: Duration,
    /// Maximum number of reconnection attempts.
    pub max_reconnect_attempts: u32,
    /// Maximum bandwidth in bytes per second (0 = unlimited).
    pub bandwidth_limit: u64,
    /// Whether to enable automatic reconnection.
    pub enable_reconnect: bool,
}

impl Default for NetConfig {
    fn default() -> Self {
        Self {
            connect_timeout: Duration::from_secs(30),
            operation_timeout: Duration::from_secs(60),
            reconnect_timeout: Duration::from_secs(10),
            max_reconnect_attempts: 3,
            bandwidth_limit: 0, // unlimited
            enable_reconnect: true,
        }
    }
}

/// Policy helper for reconnection decisions.
///
/// Determines whether a connection should be reattempted based on the
/// current state and configuration.
pub struct ReconnectPolicy {
    /// Current reconnect attempt count.
    attempts: u32,
    /// Configuration for reconnection behavior.
    config: NetConfig,
}

impl ReconnectPolicy {
    /// Create a new reconnect policy with the given configuration.
    pub fn new(config: NetConfig) -> Self {
        Self {
            attempts: 0,
            config,
        }
    }

    /// Check if a reconnection should be attempted.
    pub fn should_reconnect(&mut self, error: &NetError) -> bool {
        if !self.config.enable_reconnect {
            return false;
        }
        if self.attempts >= self.config.max_reconnect_attempts {
            return false;
        }
        // Check if the error is transient (connection-related, not auth/protocol)
        match error {
            NetError::Connection(_) | NetError::Timeout(_) => {
                self.attempts += 1;
                true
            }
            _ => false,
        }
    }

    /// Reset the attempt counter (call on successful connection).
    pub fn reset(&mut self) {
        self.attempts = 0;
    }
}

/// Bandwidth limiter that caps data transfer rate.
///
/// Fixed token-bucket model:
/// - Capacity = max(rate_bps, 1_000_000) ensures the bucket never starves
///   at very low rates (minimum ~1 Mibit burst).
/// - Tokens refill at `rate_bps` bytes per second.
/// - `try_consume` returns allowed bytes; does not block (caller should throttle).
/// - `new(rate_bps)` with `rate_bps = 0` means unlimited (no throttling).
/// - `is_limited()` / `suggested_chunk_bytes()` helpers for stream integration.
pub struct BandwidthLimiter {
    /// Configured rate limit in bytes per second. 0 = unlimited.
    rate_bps: u64,
    /// Current token count (bytes) in the bucket. Always >= 0.
    tokens: u64,
    /// Maximum bucket capacity = max(rate_bps, 1_000_000).
    capacity: u64,
    /// Last time tokens were refreshed.
    last_refresh: std::time::Instant,
}

impl BandwidthLimiter {
    /// Create a new bandwidth limiter with the given rate limit (bytes per second).
    /// Set `rate_bps` to 0 for unlimited bandwidth (no throttling).
    pub fn new(rate_bps: u64) -> Self {
        let capacity = rate_bps.max(1_000_000); // minimum capacity floor
        let tokens = rate_bps; // start with full bucket at the configured rate
        Self {
            rate_bps,
            tokens,
            capacity,
            last_refresh: std::time::Instant::now(),
        }
    }

    /// Consume up to `n` bytes worth of tokens. Returns how many bytes were
    /// actually allowed. Does not block; caller should throttle if 0 returned.
    pub fn try_consume(&mut self, n: u64) -> u64 {
        if self.rate_bps == 0 {
            // Unlimited bandwidth.
            return n;
        }
        let now = std::time::Instant::now();
        let elapsed = now.duration_since(self.last_refresh);
        self.last_refresh = now;

        // Refill tokens based on elapsed time at the configured rate.
        let elapsed_secs = elapsed.as_secs_f64();
        let new_tokens = (elapsed_secs * self.rate_bps as f64) as u64;
        self.tokens = self.tokens.saturating_add(new_tokens);
        self.tokens = self.tokens.min(self.capacity);

        // If we have enough tokens, consume n.
        if self.tokens >= n {
            self.tokens -= n;
            n
        } else {
            // Not enough tokens; return what we have.
            let allowed = self.tokens;
            self.tokens = 0;
            allowed
        }
    }

    /// Return the configured rate in bytes per second (0 = unlimited).
    pub fn rate_bps(&self) -> u64 {
        self.rate_bps
    }

    /// Check if the limiter is active (rate > 0).
    pub fn is_limited(&self) -> bool {
        self.rate_bps > 0
    }

    /// Suggested read/write chunk size for throttled streams (bounded).
    ///
    /// When limited, returns a chunk size that approximately respects the
    /// rate over a 100ms interval. When unlimited, returns `default_chunk`.
    pub fn suggested_chunk_bytes(&self, default_chunk: usize) -> usize {
        if !self.is_limited() {
            return default_chunk.max(1);
        }
        // At the configured rate, how many bytes can we send in 100ms?
        let per_hundred_ms = (self.rate_bps as f64 * 0.1) as u64;
        let chosen = per_hundred_ms.max(1).min(u64::from(u32::MAX)) as usize;
        chosen.min(default_chunk.max(1))
    }
}

/// Capability markers for network protocols.
///
/// Each protocol backend can report its supported capabilities. If a protocol
/// is not compiled in (no approved dependency crate in Cargo.lock), the default
/// capability is `Unsupported`. This avoids fake behavior when WebDAV/SMB crates
/// are not present.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProtocolCapability {
    /// SFTP operations (read, write, list, stat, create, remove, rename).
    Sftp,
    /// FTP operations (read, write, list, stat, create, remove, rename).
    Ftp,
    /// FTPS operations (implicit TLS upgrade not yet wired).
    Ftps,
    /// WebDAV operations (PROPFIND, PUT, DELETE, MKCOL).
    WebDav,
    /// SMB operations (read, write, create, delete, rename).
    Smb,
    /// Local file operations.
    Local,
}

/// Reports that a protocol capability is unsupported because the required crate
/// is not available in Cargo.lock. Returns a typed `NetError::Unsupported` instead
/// of panicking; callers should `return Err(...)` rather than panic.
pub fn protocol_unsupported(name: &str) -> NetError {
    NetError::Unsupported(format!(
        "protocol '{name}' is not compiled in (no approved dependency crate in Cargo.lock); \
         use the `net` feature-gated optional protocol features or add an approved crate",
    ))
}

#[cfg(feature = "net")]
impl NetBackend {
    /// Create a new NetBackend with default configuration (no keystore, inline-only credentials).
    pub fn new() -> Self {
        Self {
            sftp_backend: Some(crate::sftp::SftpBackend::new()),
            ftp_backend: Some(crate::ftp::FtpBackend::new()),
            config: NetConfig::default(),
            reconnect: ReconnectPolicy::new(NetConfig::default()),
            bandwidth: BandwidthLimiter::new(0),
        }
    }

    /// Create without SFTP support (smaller binary).
    pub fn without_sftp() -> Self {
        Self {
            sftp_backend: None,
            ftp_backend: Some(crate::ftp::FtpBackend::new()),
            config: NetConfig::default(),
            reconnect: ReconnectPolicy::new(NetConfig::default()),
            bandwidth: BandwidthLimiter::new(0),
        }
    }

    /// Create without FTP support (smaller binary).
    pub fn without_ftp() -> Self {
        Self {
            sftp_backend: Some(crate::sftp::SftpBackend::new()),
            ftp_backend: None,
            config: NetConfig::default(),
            reconnect: ReconnectPolicy::new(NetConfig::default()),
            bandwidth: BandwidthLimiter::new(0),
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

    /// Get the network configuration.
    pub fn config(&self) -> &NetConfig {
        &self.config
    }

    /// Get the reconnect policy.
    pub fn reconnect_policy(&self) -> &ReconnectPolicy {
        &self.reconnect
    }

    /// Get the bandwidth limiter.
    pub fn bandwidth_limiter(&self) -> &BandwidthLimiter {
        &self.bandwidth
    }

    /// Report which protocol capabilities are supported by this backend.
    ///
    /// Returns a bitmask of `ProtocolCapability` flags that are available
    /// given the compiled-in dependencies. WebDAV and SMB are not advertised
    /// because their crates are not in `Cargo.lock`; use the `net` feature
    /// and add an approved crate to enable them.
    pub fn capabilities(&self) -> Vec<ProtocolCapability> {
        let mut caps = Vec::new();
        // SFTP is always available when the `net` feature is enabled.
        caps.push(ProtocolCapability::Sftp);
        // FTP is always available when the `net` feature is enabled.
        caps.push(ProtocolCapability::Ftp);
        // FTPS is available only if the FTPS path is wired (currently not,
        // so we do not advertise it to avoid fake success).
        // WebDAV and SMB are not compiled in (no approved crate in Cargo.lock),
        // so they are omitted to prevent silent unsupported behavior.
        caps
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
        let started = std::time::Instant::now();
        loop {
            if cancel.is_cancelled() {
                return Err(FsError::Cancelled);
            }
            let read = reader.read_at(offset, &mut buffer)?;
            if read == 0 {
                break;
            }
            // Every byte that was read must be written; throttling only delays.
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
            // Sleep until the average rate is back under the limit.
            if self.bandwidth.is_limited() {
                let due = Duration::from_secs_f64(offset as f64 / self.bandwidth.rate_bps() as f64);
                while let Some(wait) = due.checked_sub(started.elapsed()) {
                    if cancel.is_cancelled() {
                        return Err(FsError::Cancelled);
                    }
                    std::thread::sleep(wait.min(Duration::from_millis(100)));
                }
            }
        }
        writer.flush()?;
        writer.finish()?;
        Ok(offset)
    }
}
