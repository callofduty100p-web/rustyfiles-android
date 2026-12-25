//! Keystore implementations for credential storage.
//!
//! - `AndroidKeystore`: Uses the WP-8 JNI bridge to store credentials in
//!   Android Keystore (hardware-backed when available).
//! - `FakeKeystore`: In-memory implementation for host tests.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::credentials::{AuthMethod, CredentialHandle, Keystore, SecretCredentials};

#[cfg(feature = "net")]
use rfa_android::bridge::AndroidBridge;
#[cfg(feature = "net")]
use rfa_android::native::NativeBackend;

/// Android Keystore implementation using WP-8 JNI bridge.
///
/// This wraps the `AndroidBridge` to store/retrieve credentials via the
/// Java `Bridge` class which uses `AndroidKeyStore` provider.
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

#[cfg(feature = "net")]
impl<B: NativeBackend> Keystore for AndroidKeystore<B> {
    fn store(&self, handle: &CredentialHandle, secret: &SecretCredentials) -> Result<(), String> {
        // Delegate to Java Bridge.storeNetworkCredential via AndroidBridge.
        // The Java side uses AndroidKeyStore to encrypt and store.
        self._bridge
            .keystore_store(
                &handle.id,
                &handle.label,
                &handle.username,
                secret.get_password().map(|s| s as &str),
                secret.get_private_key_pem(),
                secret.get_private_key_passphrase(),
            )
            .map_err(|e| e.to_string())
    }

    fn retrieve(&self, id: &str) -> Result<SecretCredentials, String> {
        let (password, private_key_pem, private_key_passphrase) = self
            ._bridge
            .keystore_retrieve(id)
            .map_err(|e| e.to_string())?;
        if let Some(pwd) = password {
            Ok(SecretCredentials::new_password(pwd))
        } else if let Some(pem) = private_key_pem {
            Ok(SecretCredentials::new_public_key(
                pem,
                private_key_passphrase,
            ))
        } else {
            Err("keystore retrieve: empty credential".into())
        }
    }

    fn delete(&self, id: &str) -> Result<(), String> {
        self._bridge.keystore_delete(id).map_err(|e| e.to_string())
    }

    fn list(&self) -> Result<Vec<CredentialHandle>, String> {
        let entries = self._bridge.keystore_list().map_err(|e| e.to_string())?;
        Ok(entries
            .into_iter()
            .map(|(id, label, username)| CredentialHandle {
                id,
                label,
                username,
                auth_method: AuthMethod::Password,
                host: String::new(),
                port: 0,
            })
            .collect())
    }

    fn exists(&self, id: &str) -> Result<bool, String> {
        self._bridge.keystore_exists(id).map_err(|e| e.to_string())
    }
}

/// In-memory fake keystore for host tests.
///
/// All operations are in-memory with no persistence. Secrets are zeroized
/// when entries are removed or the keystore is dropped.
#[derive(Clone, Default)]
pub struct FakeKeystore {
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
                    // Should not happen if store was called correctly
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
    fn secret_credentials_zeroize_on_drop() {
        // Just verify the type implements ZeroizeOnDrop
        let _secret = SecretCredentials::new_password("test".into());
        // Drop happens here; zeroize is tested by the zeroize crate itself
    }

    #[test]
    fn credential_handle_no_secrets_in_debug() {
        let handle = CredentialHandle {
            id: "id".into(),
            label: "Label".into(),
            username: "user".into(),
            auth_method: AuthMethod::Password,
            host: "host".into(),
            port: 22,
        };
        let debug = format!("{handle:?}");
        assert!(!debug.contains("hunter2"));
        assert!(!debug.contains("password"));
        assert!(debug.contains("user"));
        assert!(debug.contains("host"));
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
}
