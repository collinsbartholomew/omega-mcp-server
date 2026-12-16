//! The API-key store: `APIKey`, the `Store` trait, an in-memory
//! implementation, and the SHA-256-digest key index.
//!
//! Mirrors `omega/internal/auth/auth.go`: keys are stored keyed by their
//! SHA-256 hex digest so the raw secret never sits in the map, and lookup
//! digests the provided key before comparing.

use crate::digest::sha256_hex;

/// An API key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct APIKey {
    pub key: String,
    pub name: String,
    pub created_at: i64,
    pub active: bool,
    pub scopes: Vec<String>,
}

/// How an API key is looked up.
pub trait Store {
    fn get_api_key(&self, key: &str) -> Result<APIKey, AuthError>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AuthError {
    InvalidKey,
    InactiveKey,
    MissingKey,
}

impl std::fmt::Display for AuthError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AuthError::InvalidKey => write!(f, "invalid API key"),
            AuthError::InactiveKey => write!(f, "inactive API key"),
            AuthError::MissingKey => write!(f, "missing API key"),
        }
    }
}

impl std::error::Error for AuthError {}

fn hash_key(key: &str) -> String {
    sha256_hex(key)
}

/// In-memory key store, keyed by SHA-256 hex digest.
#[derive(Default)]
pub struct MemoryStore {
    keys_by_hash: std::sync::RwLock<std::collections::HashMap<String, APIKey>>,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&self, key: APIKey) {
        let mut map = self
            .keys_by_hash
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        map.insert(hash_key(&key.key), key);
    }
}

impl Store for MemoryStore {
    fn get_api_key(&self, key: &str) -> Result<APIKey, AuthError> {
        let map = self
            .keys_by_hash
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let k = match map.get(&hash_key(key)) {
            Some(k) => k.clone(),
            None => return Err(AuthError::InvalidKey),
        };
        if !k.active {
            return Err(AuthError::InactiveKey);
        }
        Ok(k)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn active_key(key: &str, name: &str) -> APIKey {
        APIKey {
            key: key.to_string(),
            name: name.to_string(),
            created_at: 0,
            active: true,
            scopes: vec!["read".to_string(), "write".to_string()],
        }
    }

    #[test]
    fn get_api_key_round_trip() {
        let store = MemoryStore::new();
        store.add(active_key("test-key-1", "test"));

        let got = store.get_api_key("test-key-1").unwrap();
        assert_eq!(got.key, "test-key-1");
        assert!(got.active);

        assert!(matches!(
            store.get_api_key("nonexistent"),
            Err(AuthError::InvalidKey)
        ));
    }

    #[test]
    fn inactive_key_error() {
        let store = MemoryStore::new();
        store.add(APIKey {
            key: "inactive-key".to_string(),
            name: "inactive".to_string(),
            created_at: 0,
            active: false,
            scopes: Vec::new(),
        });
        assert!(matches!(
            store.get_api_key("inactive-key"),
            Err(AuthError::InactiveKey)
        ));
    }
}
