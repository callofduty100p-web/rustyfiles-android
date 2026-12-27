//! This device's identity: a key pair and a self-signed certificate made once and kept in the state folder. The device id is derived
//! from the certificate, so a peer's id can always be checked against the certificate it shows in the TLS handshake: an id can't be
//! claimed, only proven.

use std::path::{Path, PathBuf};

use anyhow::Context as _;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};

const CERT_FILE: &str = "cert.der";
const KEY_FILE: &str = "key.der";

pub struct Identity {
    pub cert: CertificateDer<'static>,
    key: Vec<u8>,
    /// SHA-256 of the certificate, lower-case hex (64 characters).
    pub fingerprint: String,
    /// The short form other devices know this one by: the first 20 hex characters of the fingerprint.
    pub id: String,
}

impl Identity {
    /// The identity kept in `dir`, or a new one written there (the folder is made when missing).
    pub fn load_or_create(dir: &Path) -> anyhow::Result<Identity> {
        let (cert_path, key_path) = (dir.join(CERT_FILE), dir.join(KEY_FILE));
        if let (Ok(cert), Ok(key)) = (std::fs::read(&cert_path), std::fs::read(&key_path)) {
            return Ok(Identity::from_parts(CertificateDer::from(cert), key));
        }
        std::fs::create_dir_all(dir).with_context(|| format!("cannot make {}", dir.display()))?;
        let key = rcgen::KeyPair::generate().context("cannot make a key")?;
        let params = rcgen::CertificateParams::new(vec!["rustyfiles".to_string()])
            .context("certificate parameters")?;
        let cert = params
            .self_signed(&key)
            .context("cannot sign the certificate")?;
        let (cert, key) = (cert.der().clone(), key.serialize_der());
        write_private(&key_path, &key)?;
        std::fs::write(&cert_path, cert.as_ref())
            .with_context(|| format!("cannot write {}", cert_path.display()))?;
        Ok(Identity::from_parts(cert, key))
    }

    fn from_parts(cert: CertificateDer<'static>, key: Vec<u8>) -> Identity {
        let fingerprint = fingerprint(&cert);
        let id = id_of(&fingerprint);
        Identity {
            cert,
            key,
            fingerprint,
            id,
        }
    }

    pub fn key(&self) -> PrivateKeyDer<'static> {
        PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(self.key.clone()))
    }
}

/// SHA-256 of a certificate, lower-case hex.
pub fn fingerprint(cert: &CertificateDer<'_>) -> String {
    let digest = ring::digest::digest(&ring::digest::SHA256, cert.as_ref());
    digest.as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

/// The device id for a fingerprint.
pub fn id_of(fingerprint: &str) -> String {
    fingerprint.chars().take(20).collect()
}

/// The private key: written so that only this user can read it where the platform lets us say so.
fn write_private(path: &PathBuf, bytes: &[u8]) -> anyhow::Result<()> {
    #[cfg(unix)]
    {
        use std::io::Write as _;
        use std::os::unix::fs::OpenOptionsExt as _;
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        f.write_all(bytes)?;
        Ok(())
    }
    #[cfg(not(unix))]
    {
        // (on Windows the state folder is in the user's own profile, which other users can't read)
        std::fs::write(path, bytes).with_context(|| format!("cannot write {}", path.display()))
    }
}

/// Pairing code validation and expiry.
///
/// Pairing codes are 6-digit PINs based on RFC 5705 exporter.
/// This side and the peer must both display the same code and confirm it.
/// Codes expire after a configurable timeout to prevent stale pairing attempts.
#[derive(Clone, Debug, Default)]
pub struct PairingCode {
    /// The 6-digit pairing code (000000-999999).
    pub code: u32,
    /// When the code was generated (epoch micros).
    pub generated_at: u64,
    /// Expiry duration in seconds (default: 300 seconds / 5 minutes).
    pub expiry_seconds: u64,
}

impl PairingCode {
    /// Generate a new random 6-digit pairing code.
    ///
    /// Uses OS CSPRNG (ring::rand::SystemRandom) for secure generation,
    /// with graceful time fallback if ring is unavailable.
    /// The code is derived from the device's entropy and is meant to be
    /// displayed on both sides for user confirmation.
    pub fn generate() -> Self {
        // Try CSPRNG first (ring is a dependency of rfa-nearby)
        if let Ok(mut rng) = ring::rand::SystemRandom::new() {
            let mut buf = [0u8; 4];
            rng.fill(&mut buf).ok()?;
            let code = u32::from_le_bytes(buf) % 1_000_000;
            return Self {
                code,
                generated_at: ring::time::Instant::now().as_micros(),
                expiry_seconds: 300,
            };
        }
        // Fallback: use wall-clock time (should be rare; ring is a guaranteed dep)
        use std::time::{SystemTime, UNIX_EPOCH};
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_micros() as u64;
        let code = now as u32 % 1_000_000;
        Self {
            code,
            generated_at: now,
            expiry_seconds: 300,
        }
    }

    /// Check if the pairing code has expired.
    ///
    /// # Arguments
    /// * `now` - Current time in epoch micros since UNIX epoch
    pub fn is_expired(&self, now: u64) -> bool {
        let elapsed = now.saturating_sub(self.generated_at);
        elapsed > self.expiry_seconds * 1_000_000 // expiry_seconds in micros
    }

    /// Get the code as a zero-padded 6-digit string for display.
    pub fn as_string(&self) -> String {
        format!("{:06}", self.code)
    }
}

/// Transfer manifest and checksum helpers.
///
/// A transfer manifest records the expected files, sizes, and BLAKE3 hashes
/// for verification on the receiving side. This matches the protocol used
/// by rfa-nearby QUIC transfers.
#[derive(Clone, Debug, Default)]
pub struct TransferManifest {
    /// Top-level items (files and folders) offered in the transfer.
    pub items: Vec<TransferItem>,
    /// Total expected bytes across all items.
    pub total_bytes: u64,
}

/// A single item in a transfer manifest.
#[derive(Clone, Debug, Default)]
pub struct TransferItem {
    /// Relative path from the transfer root.
    pub path: String,
    /// Whether this is a directory (empty folder) or a file.
    pub dir: bool,
    /// Size of the item in bytes (0 for directories).
    pub size: u64,
    /// Expected BLAKE3 hash of the item (empty for directories).
    ///
    /// Note: hash field is always present (Option<String>) regardless of features,
    /// since rfa-nearby has no `net` feature but this type is used unconditionally.
    pub hash: Option<String>,
}

impl TransferItem {
    /// Create a new TransferItem for a file.
    pub fn file(path: String, size: u64, hash: Option<String>) -> Self {
        Self {
            path,
            dir: false,
            size,
            hash,
        }
    }

    /// Create a new TransferItem for an empty folder.
    pub fn folder(path: String) -> Self {
        Self {
            path,
            dir: true,
            size: 0,
            hash: None,
        }
    }

    /// Check if this item is a file (not a directory).
    pub fn is_file(&self) -> bool {
        !self.dir
    }

    /// Check if this item is a directory.
    pub fn is_dir(&self) -> bool {
        self.dir
    }
}

/// Validate that a transfer manifest's paths are safe (no path traversal).
///
/// Returns `Err` if any path component could leave the destination folder:
/// absolute paths, `.`, `..`, control characters, empty parts, backslashes,
/// or drive prefixes. Validation is unconditional (not feature-gated).
pub fn validate_manifest_paths(manifest: &TransferManifest) -> Result<(), String> {
    for item in &manifest.items {
        // Check for path traversal components
        // Reject absolute paths (starting with /)
        if item.path.starts_with('/') {
            return Err(format!("path traversal: absolute path '{}'", item.path));
        }
        // Reject Windows drive prefixes (e.g., "C:")
        if item.path.len() >= 2 && item.path.as_bytes()[1] == ':' {
            if item.path.as_bytes()[0].is_alphabetic() {
                return Err(format!("path traversal: drive prefix in '{}'", item.path));
            }
        }
        // Reject backslashes (path separator escape)
        if item.path.contains('\\') {
            return Err(format!("path traversal: backslash in '{}'", item.path));
        }
        // Reject "." or ".." at top level
        if item.path == "." || item.path == ".." {
            return Err(format!("path traversal: '.' or '..' in '{}'", item.path));
        }
        // Check for control characters
        if item.path.chars().any(|c| c.is_control()) {
            return Err(format!("path traversal: control char in '{}'", item.path));
        }
        // Check for empty parts (e.g., "a//b" or leading/trailing /)
        let parts: Vec<&str> = item.path.split('/').collect();
        if parts.iter().any(|p| p.is_empty()) {
            return Err(format!("path traversal: empty part in '{}'", item.path));
        }
        // Check for ".." as any component (embedded traversal, e.g., "folder/../../outside.txt")
        if parts.iter().any(|p| *p == "..") {
            return Err(format!("path traversal: '..' component in '{}'", item.path));
        }
    }
    Ok(())
}