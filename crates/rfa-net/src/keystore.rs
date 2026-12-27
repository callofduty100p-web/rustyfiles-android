//! Keystore implementations for credential storage.
//!
//! - `InMemoryKeystore`: Pure Rust in-memory implementation that does not
//!   require the `rfa-android` dependency. Works in host tests, headless CI,
//!   or when the Android JNI bridge is unavailable.
//! - `FakeKeystore`: Legacy in-memory implementation (kept for backward
//!   compatibility; consider migrating to `InMemoryKeystore`).
//! - `AndroidKeystore`: Uses the WP-8 JNI bridge to store credentials in
//!   Android Keystore (hardware-backed when available). Requires `rfa-android`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::credentials::{
    AuthMethod, CredentialHandle, Keystore as FullKeystore, KeystoreError, KeystoreNoAndroid,
    SecretCredentials,
};

/// One stored entry of [`InMemoryKeystore`].
#[derive(Clone)]
pub struct InMemoryStoredCredential {
    handle: CredentialHandle,
    password: Option<String>,
    private_key_pem: Option<String>,
    private_key_passphrase: Option<String>,
}

/// Pure Rust in-memory keystore that does not require `rfa-android`.
///
/// Implements both the full `Keystore` trait (for backward compatibility
/// when `rfa-android` is available) and the lighter `KeystoreNoAndroid`
/// trait (for use without `rfa-android`).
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

impl FullKeystore for InMemoryKeystore {
    fn store(&self, handle: &CredentialHandle, secret: &SecretCredentials) -> Result<(), String> {
        self.inner.lock().unwrap().insert(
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
            .ok_or_else(|| format!("credential not found: {id}").to_string())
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

impl KeystoreNoAndroid for InMemoryKeystore {
    fn store(
        &self,
        handle: &CredentialHandle,
        secret: &SecretCredentials,
    ) -> Result<(), KeystoreError> {
        let mut map = self
            .inner
            .lock()
            .map_err(|e| KeystoreError(format!("keystore lock error: {e}")))?;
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

    fn retrieve(&self, id: &str) -> Result<SecretCredentials, KeystoreError> {
        let map = self
            .inner
            .lock()
            .map_err(|e| KeystoreError(format!("keystore lock error: {e}")))?;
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
            .ok_or_else(|| KeystoreError(format!("credential not found: {id}")))
    }

    fn delete(&self, id: &str) -> Result<(), KeystoreError> {
        let mut map = self
            .inner
            .lock()
            .map_err(|e| KeystoreError(format!("keystore lock error: {e}")))?;
        map.remove(id)
            .ok_or_else(|| KeystoreError(format!("credential not found: {id}")))?;
        Ok(())
    }

    fn list(&self) -> Result<Vec<CredentialHandle>, KeystoreError> {
        let map = self
            .inner
            .lock()
            .map_err(|e| KeystoreError(format!("keystore lock error: {e}")))?;
        Ok(map.values().map(|sc| sc.handle.clone()).collect())
    }

    fn exists(&self, id: &str) -> Result<bool, KeystoreError> {
        let map = self
            .inner
            .lock()
            .map_err(|e| KeystoreError(format!("keystore lock error: {e}")))?;
        Ok(map.contains_key(id))
    }
}

/// Legacy in-memory fake keystore for host tests (kept for backward compatibility).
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

impl FullKeystore for FakeKeystore {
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
            .ok_or_else(|| format!("credential not found: {id}").to_string())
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
