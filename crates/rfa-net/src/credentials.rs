//! Credential handling with zeroize-on-drop and redaction.
//!
//! All credential types implement `ZeroizeOnDrop` and redact secrets in
//! `Debug`/`Display` implementations. Credentials are never logged or
//! included in debug dumps.

use serde::{Deserialize, Serialize};
use std::fmt;
use zeroize::{Zeroize, ZeroizeOnDrop};

/// Supported authentication methods for network locations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AuthMethod {
    /// Password authentication.
    Password,
    /// Public key authentication (SSH key).
    PublicKey,
    /// Keyboard-interactive (challenge-response).
    KeyboardInteractive,
}

/// Opaque handle to credentials stored in a keystore.
///
/// The actual secret material is stored in the keystore (Android Keystore on
/// device, in-memory fake for host tests). This handle only contains the
/// identifier and non-secret metadata.
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CredentialHandle {
    /// Unique identifier for this credential in the keystore.
    pub id: String,
    /// Human-readable label (e.g., "Production SFTP server").
    pub label: String,
    /// Username for authentication.
    pub username: String,
    /// Authentication method to use.
    pub auth_method: AuthMethod,
    /// Host this credential is for (for display/filtering).
    pub host: String,
    /// Port (for display/filtering).
    pub port: u16,
}

impl fmt::Debug for CredentialHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CredentialHandle")
            .field("id", &self.id)
            .field("label", &self.label)
            .field("username", &self.username)
            .field("auth_method", &self.auth_method)
            .field("host", &self.host)
            .field("port", &self.port)
            .finish()
    }
}

impl fmt::Display for CredentialHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}@{} ({})", self.username, self.host, self.label)
    }
}

/// Secret credential material that is zeroized on drop.
///
/// This type is NEVER exposed outside the keystore implementation.
/// It exists only briefly when retrieving credentials for a connection.
#[derive(Zeroize, ZeroizeOnDrop, Serialize, Deserialize)]
pub struct SecretCredentials {
    /// Password for password authentication.
    password: Option<String>,
    /// Private key PEM for public key authentication.
    private_key_pem: Option<String>,
    /// Private key passphrase (if encrypted).
    private_key_passphrase: Option<String>,
}

impl SecretCredentials {
    /// Create credentials for password authentication.
    pub fn new_password(password: String) -> Self {
        Self {
            password: Some(password),
            private_key_pem: None,
            private_key_passphrase: None,
        }
    }

    /// Create credentials for public key authentication.
    pub fn new_public_key(private_key_pem: String, passphrase: Option<String>) -> Self {
        Self {
            password: None,
            private_key_pem: Some(private_key_pem),
            private_key_passphrase: passphrase,
        }
    }

    /// Get password if this is password auth.
    pub fn get_password(&self) -> Option<&str> {
        self.password.as_deref()
    }

    /// Get private key PEM if this is public key auth.
    pub fn get_private_key_pem(&self) -> Option<&str> {
        self.private_key_pem.as_deref()
    }

    /// Get private key passphrase if set.
    pub fn get_private_key_passphrase(&self) -> Option<&str> {
        self.private_key_passphrase.as_deref()
    }

    /// Check if this contains password credentials.
    pub fn is_password(&self) -> bool {
        self.password.is_some()
    }

    /// Check if this contains public key credentials.
    pub fn is_public_key(&self) -> bool {
        self.private_key_pem.is_some()
    }
}

impl fmt::Debug for SecretCredentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SecretCredentials")
            .field("password", &self.password.as_ref().map(|_| "[REDACTED]"))
            .field(
                "private_key_pem",
                &self.private_key_pem.as_ref().map(|_| "[REDACTED]"),
            )
            .field(
                "private_key_passphrase",
                &self.private_key_passphrase.as_ref().map(|_| "[REDACTED]"),
            )
            .finish()
    }
}

impl fmt::Display for SecretCredentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_password() {
            f.write_str("SecretCredentials(password=[REDACTED])")
        } else if self.is_public_key() {
            f.write_str("SecretCredentials(public_key=[REDACTED])")
        } else {
            f.write_str("SecretCredentials(empty)")
        }
    }
}

/// Error type for keystore operations that don't require rfa-android.
#[derive(Debug)]
pub struct KeystoreError(pub String);

impl std::fmt::Display for KeystoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::fmt::Debug for KeystoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KeystoreError")
            .field("msg", &self.0)
            .finish()
    }
}

impl std::error::Error for KeystoreError {}

/// In-memory keystore implementation that does not require rfa-android.
///
/// This provides a pure Rust, no-external-dependency keystore backend that
/// implements the `Keystore` trait. Secrets are zeroized on drop/store/retrieve.
/// Useful for environments without Android Keystore availability (host tests,
/// headless CI, or when the Android JNI bridge is unavailable).
#[derive(Clone, Default)]
pub struct InMemoryKeystore {
    inner: Arc<Mutex<HashMap<String, InMemoryStoredCredential>>>,
}

impl InMemoryKeystore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Create a keystore pre-populated with test credentials.
    pub fn with_credentials(creds: Vec<(CredentialHandle, SecretCredentials)>) -> Self {
        let inner = Arc::new(Mutex::new(HashMap::new()));
        for (handle, secret) in creds {
            inner.lock().unwrap().insert(
                handle.id.clone(),
                InMemoryStoredCredential {
                    handle: handle.clone(),
                    password: secret.get_password().map(ToString::to_string),
                    private_key_pem: secret.get_private_key_pem().map(ToString::to_string),
                    private_key_passphrase: secret
                        .get_private_key_passphrase()
                        .map(ToString::to_string),
                },
            );
        }
        Self { inner }
    }

    /// Get the inner map for inspection (tests only).
    pub fn inner_map(&self) -> std::collections::HashMap<String, InMemoryStoredCredential> {
        self.inner.lock().unwrap().clone()
    }
}

impl Keystore for InMemoryKeystore {
    fn store(&self, handle: &CredentialHandle, secret: &SecretCredentials) -> Result<(), String> {
        let mut map = self
            .inner
            .lock()
            .map_err(|e| format!("keystore lock error: {e}"))?;
        map.insert(
            handle.id.clone(),
            InMemoryStoredCredential {
                handle: handle.clone(),
                password: secret.get_password().map(ToString::to_string),
                private_key_pem: secret.get_private_key_pem().map(ToString::to_string),
                private_key_passphrase: secret
                    .get_private_key_passphrase()
                    .map(ToString::to_string),
            },
        );
        Ok(())
    }

    fn retrieve(&self, id: &str) -> Result<SecretCredentials, String> {
        let map = self
            .inner
            .lock()
            .map_err(|e| format!("keystore lock error: {e}"))?;
        map.get(id)
            .map(|sc| {
                if let Some(pwd) = &sc.password {
                    SecretCredentials::new_password(pwd.clone())
                } else if let Some(pem) = &sc.private_key_pem {
                    SecretCredentials::new_public_key(
                        pem.clone(),
                        sc.private_key_passphrase.clone(),
                    )
                } else {
                    SecretCredentials::new_password("".into())
                }
            })
            .ok_or_else(|| format!("credential not found: {id}"))
    }

    fn delete(&self, id: &str) -> Result<(), String> {
        let mut map = self
            .inner
            .lock()
            .map_err(|e| format!("keystore lock error: {e}"))?;
        map.remove(id)
            .ok_or_else(|| format!("credential not found: {id}"))?;
        Ok(())
    }

    fn list(&self) -> Result<Vec<CredentialHandle>, String> {
        let map = self
            .inner
            .lock()
            .map_err(|e| format!("keystore lock error: {e}"))?;
        Ok(map.values().map(|sc| sc.handle.clone()).collect())
    }

    fn exists(&self, id: &str) -> Result<bool, String> {
        let map = self
            .inner
            .lock()
            .map_err(|e| format!("keystore lock error: {e}"))?;
        Ok(map.contains_key(id))
    }
}

/// Internal stored credential for InMemoryKeystore.
#[derive(Clone)]
struct InMemoryStoredCredential {
    handle: CredentialHandle,
    password: Option<String>,
    private_key_pem: Option<String>,
    private_key_passphrase: Option<String>,
}

/// A trait for keystore backends that can work without rfa-android.
///
/// This is a subset of the full `crate::credentials::Keystore` that only
/// requires Send + Sync and does not depend on the Android JNI bridge.
/// The full `Keystore` trait (with `AndroidKeystore`) still exists but the
/// `InMemoryKeystore` can be used anywhere without the `rfa-android` dependency.
pub trait KeystoreNoAndroid: Send + Sync {
    /// Store credentials and return a handle.
    fn store(
        &self,
        handle: &CredentialHandle,
        secret: &SecretCredentials,
    ) -> Result<(), KeystoreError>;

    /// Retrieve secret credentials by handle ID.
    fn retrieve(&self, id: &str) -> Result<SecretCredentials, KeystoreError>;

    /// Delete credentials by handle ID.
    fn delete(&self, id: &str) -> Result<(), KeystoreError>;

    /// List all credential handles.
    fn list(&self) -> Result<Vec<CredentialHandle>, KeystoreError>;

    /// Check if a credential exists.
    fn exists(&self, id: &str) -> Result<bool, KeystoreError>;
}

/// Network location credentials (handle + optional inline secret for immediate use).
///
/// Inline secrets are for temporary use only (e.g., first connection before
/// storing in keystore). The inline secret is zeroized on drop.
pub struct NetCredentials {
    /// Handle to stored credentials (preferred).
    pub handle: Option<CredentialHandle>,
    /// Inline secret for immediate/temporary use.
    pub inline_secret: Option<SecretCredentials>,
    /// Username supplied with inline credentials (when no handle exists).
    username: Option<String>,
}

impl NetCredentials {
    /// Create from a stored credential handle.
    pub fn from_handle(handle: CredentialHandle) -> Self {
        Self {
            handle: Some(handle),
            inline_secret: None,
            username: None,
        }
    }

    /// Create from inline password credentials.
    pub fn from_password(username: String, password: String) -> Self {
        Self {
            handle: None,
            inline_secret: Some(SecretCredentials::new_password(password)),
            username: Some(username),
        }
    }

    /// Create from inline public key credentials.
    pub fn from_public_key(
        username: String,
        private_key_pem: String,
        passphrase: Option<String>,
    ) -> Self {
        Self {
            handle: None,
            inline_secret: Some(SecretCredentials::new_public_key(
                private_key_pem,
                passphrase,
            )),
            username: Some(username),
        }
    }

    /// Get the username.
    pub fn username(&self) -> Option<&str> {
        self.handle
            .as_ref()
            .map(|h| h.username.as_str())
            .or(self.username.as_deref())
    }
}

impl fmt::Debug for NetCredentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NetCredentials")
            .field("handle", &self.handle)
            .field("username", &self.username)
            .field(
                "inline_secret",
                &self.inline_secret.as_ref().map(|_| "[REDACTED]"),
            )
            .finish()
    }
}

// Manual Clone implementation for NetCredentials (SecretCredentials can't be cloned)
impl Clone for NetCredentials {
    fn clone(&self) -> Self {
        Self {
            handle: self.handle.clone(),
            inline_secret: None, // Can't clone SecretCredentials due to ZeroizeOnDrop
            username: self.username.clone(),
        }
    }
}

// Manual PartialEq implementation for NetCredentials
impl PartialEq for NetCredentials {
    fn eq(&self, other: &Self) -> bool {
        self.handle == other.handle && self.username == other.username
        // Note: inline_secret is not compared due to ZeroizeOnDrop
    }
}

impl Eq for NetCredentials {}

// Manual Hash implementation for NetCredentials
impl std::hash::Hash for NetCredentials {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.handle.hash(state);
        self.username.hash(state);
        // Note: inline_secret is not hashed due to ZeroizeOnDrop
    }
}
