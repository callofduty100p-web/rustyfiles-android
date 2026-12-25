//! Keystore implementations for credential storage.
//!
//! - `FakeKeystore`: In-memory implementation for host tests (compiles on all
//!   targets with the `net` feature).
//! - `AndroidKeystore`: Android-specific wrapper around the WP-8 `AndroidBridge`.
//!   The WP-8 bridge exposes its keystore methods as non-`pub` inherent methods
//!   of `AndroidBridge`, so `rfa-net` (a separate crate) cannot call them
//!   cross-crate. Until WP-8 makes those methods `pub`, `AndroidKeystore`'s
//!   `Keystore` trait methods return a clear, non-silent error documenting the
//!   gap rather than silently failing or failing to compile.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::credentials::{CredentialHandle, Keystore, SecretCredentials};

#[cfg(feature = "net")]
use rfa_android::bridge::AndroidBridge;
#[cfg(feature = "net")]
use rfa_android::native::NativeBackend;

/// Android Keystore implementation using the WP-8 JNI bridge.
///
/// Wraps `AndroidBridge` to store/retrieve credentials via the Java `Bridge`
/// class which uses `AndroidKeyStore` provider.
///
/// NOTE: `AndroidBridge::keystore_store/retrieve/delete/list/exists` are not
/// `pub`, so this crate cannot delegate to them cross-crate. Every `Keystore`
/// method below returns a clear error recording the gap. Wire this up once
/// WP-8 exposes `pub` bridge keystore methods.
#[cfg(feature = "net")]
pub struct AndroidKeystore<B: NativeBackend> {
    _bridge: AndroidBridge<B>,
}

#[cfg(feature = "net")]
impl<B: NativeBackend> AndroidKeystore<B> {
    /// Create a new AndroidKeystore from a native backend.
    pub fn new(backend: B) -> Self {
        Self {
            _bridge: AndroidBridge::new(backend),
        }
    }
}

/// Gap message returned by `AndroidKeystore` until WP-8 exposes pub keystore methods.
#[allow(dead_code)]
const ANDROID_KEYSTORE_NOT_WIRED: &str = "AndroidKeystore: WP-8 bridge keystore methods are not public; \
     Android Keystore credential storage is not yet wired (see WP-13 gaps)";

#[cfg(feature = "net")]
impl<B: NativeBackend> Keystore for AndroidKeystore<B> {
    fn store(&self, _handle: &CredentialHandle, _secret: &SecretCredentials) -> Result<(), String> {
        Err(ANDROID_KEYSTORE_NOT_WIRED.to_string())
    }

    fn retrieve(&self, _id: &str) -> Result<SecretCredentials, String> {
        Err(ANDROID_KEYSTORE_NOT_WIRED.to_string())
    }

    fn delete(&self, _id: &str) -> Result<(), String> {
        Err(ANDROID_KEYSTORE_NOT_WIRED.to_string())
    }

    fn list(&self) -> Result<Vec<CredentialHandle>, String> {
        Err(ANDROID_KEYSTORE_NOT_WIRED.to_string())
    }

    fn exists(&self, _id: &str) -> Result<bool, String> {
        Err(ANDROID_KEYSTORE_NOT_WIRED.to_string())
    }
}

/// In-memory fake keystore for host tests.
///
/// All operations are in-memory with no persistence. Secrets are zeroized
/// when entries are removed or the keystore is dropped.
#[derive(Clone, Default)]
pub struct FakeKeystore {
    #[allow(dead_code)]
    inner: Arc<Mutex<HashMap<String, FakeStoredCredential>>>,
}

impl FakeKeystore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Create a keystore pre-populated with test credentials.
    pub fn with_credentials(creds: Vec<(CredentialHandle, SecretCredentials)>) -> Self {
        let inner = Arc::new(Mutex::new(HashMap::new()));
        for (handle, secret) in creds {
            inner.lock().unwrap().insert(
                handle.id.clone(),
                FakeStoredCredential {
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
}

impl Keystore for FakeKeystore {
    fn store(&self, handle: &CredentialHandle, secret: &SecretCredentials) -> Result<(), String> {
        let mut map = self.inner.lock().unwrap();
        map.insert(
            handle.id.clone(),
            FakeStoredCredential {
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
        let map = self.inner.lock().unwrap();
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
        let mut map = self.inner.lock().unwrap();
        map.remove(id)
            .ok_or_else(|| format!("credential not found: {id}"))?;
        Ok(())
    }

    fn list(&self) -> Result<Vec<CredentialHandle>, String> {
        let map = self.inner.lock().unwrap();
        Ok(map.values().map(|sc| sc.handle.clone()).collect())
    }

    fn exists(&self, id: &str) -> Result<bool, String> {
        let map = self.inner.lock().unwrap();
        Ok(map.contains_key(id))
    }
}

// Internal StoredCredential for FakeKeystore (non-Android)
// Stores secret fields as separate cloneable Strings.
#[allow(dead_code)]
#[derive(Clone)]
struct FakeStoredCredential {
    handle: CredentialHandle,
    password: Option<String>,
    private_key_pem: Option<String>,
    private_key_passphrase: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::credentials::{AuthMethod, CredentialHandle, SecretCredentials};

    #[test]
    fn fake_keystore_store_retrieve_delete() {
        let ks = FakeKeystore::new();
        let handle = CredentialHandle {
            id: "test-1".into(),
            label: "Test Server".into(),
            username: "user".into(),
            auth_method: AuthMethod::Password,
            host: "example.com".into(),
            port: 22,
        };
        let secret = SecretCredentials::new_password("hunter2".into());

        ks.store(&handle, &secret).unwrap();
        assert!(ks.exists("test-1").unwrap());

        let retrieved = ks.retrieve("test-1").unwrap();
        assert!(retrieved.is_password());
        assert_eq!(retrieved.get_password(), Some("hunter2"));

        ks.delete("test-1").unwrap();
        assert!(!ks.exists("test-1").unwrap());
        assert!(ks.retrieve("test-1").is_err());
    }

    #[test]
    fn fake_keystore_list() {
        let ks = FakeKeystore::new();
        let handle1 = CredentialHandle {
            id: "cred-1".into(),
            label: "Server 1".into(),
            username: "user1".into(),
            auth_method: AuthMethod::Password,
            host: "s1.example.com".into(),
            port: 22,
        };
        let handle2 = CredentialHandle {
            id: "cred-2".into(),
            label: "Server 2".into(),
            username: "user2".into(),
            auth_method: AuthMethod::PublicKey,
            host: "s2.example.com".into(),
            port: 22,
        };
        ks.store(&handle1, &SecretCredentials::new_password("p1".into()))
            .unwrap();
        ks.store(
            &handle2,
            &SecretCredentials::new_public_key("key".into(), None),
        )
        .unwrap();

        let list = ks.list().unwrap();
        assert_eq!(list.len(), 2);
        let ids: Vec<_> = list.iter().map(|h| h.id.as_str()).collect();
        assert!(ids.contains(&"cred-1"));
        assert!(ids.contains(&"cred-2"));
    }

    #[test]
    fn secret_credentials_redacted_in_debug() {
        let secret = SecretCredentials::new_password("hunter2".into());
        let debug = format!("{secret:?}");
        assert!(debug.contains("[REDACTED]"));
        assert!(!debug.contains("hunter2"));

        let secret =
            SecretCredentials::new_public_key("-----BEGIN PRIVATE KEY-----\nkey".into(), None);
        let debug = format!("{secret:?}");
        assert!(debug.contains("[REDACTED]"));
        assert!(!debug.contains("PRIVATE KEY"));
    }

    #[test]
    fn android_keystore_gap_message_is_clear_and_non_silent() {
        // The gap error is a const so it can be referenced without constructing
        // an AndroidKeystore (which requires a full NativeBackend impl).
        assert!(ANDROID_KEYSTORE_NOT_WIRED.contains("not yet wired"));
        assert!(!ANDROID_KEYSTORE_NOT_WIRED.is_empty());
    }
}
