use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use mellowlight_core_types::{CoreError, CoreResult};

use crate::vault::EncryptedVaultStore;

#[async_trait]
pub trait SecretStore: Send + Sync {
    async fn set_secret(&self, key: &str, value: &str) -> CoreResult<()>;
    async fn get_secret(&self, key: &str) -> CoreResult<Option<String>>;
    async fn delete_secret(&self, key: &str) -> CoreResult<()>;
}

#[derive(Default, Clone)]
pub struct MemorySecretStore {
    inner: Arc<RwLock<HashMap<String, String>>>,
}

impl MemorySecretStore {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl SecretStore for MemorySecretStore {
    async fn set_secret(&self, key: &str, value: &str) -> CoreResult<()> {
        let mut guard = self
            .inner
            .write()
            .map_err(|_| CoreError::SecretStore("memory secret store lock poisoned".into()))?;
        guard.insert(key.to_string(), value.to_string());
        Ok(())
    }

    async fn get_secret(&self, key: &str) -> CoreResult<Option<String>> {
        let guard = self
            .inner
            .read()
            .map_err(|_| CoreError::SecretStore("memory secret store lock poisoned".into()))?;
        Ok(guard.get(key).cloned())
    }

    async fn delete_secret(&self, key: &str) -> CoreResult<()> {
        let mut guard = self
            .inner
            .write()
            .map_err(|_| CoreError::SecretStore("memory secret store lock poisoned".into()))?;
        guard.remove(key);
        Ok(())
    }
}

pub fn open_default_vault(path: PathBuf) -> CoreResult<Arc<EncryptedVaultStore>> {
    Ok(Arc::new(EncryptedVaultStore::open(path)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn memory_secret_store_crud() {
        let store = MemorySecretStore::new();
        assert_eq!(store.get_secret("gemini").await.unwrap(), None);
        store.set_secret("gemini", "secret-key-123").await.unwrap();
        assert_eq!(
            store.get_secret("gemini").await.unwrap().as_deref(),
            Some("secret-key-123")
        );
        store.delete_secret("gemini").await.unwrap();
        assert_eq!(store.get_secret("gemini").await.unwrap(), None);
    }
}
