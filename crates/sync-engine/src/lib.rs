use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use mellowlight_core_types::{CoreError, CoreResult};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub mod pairing;
pub use pairing::*;

#[derive(Clone)]
pub struct ContentAddressedStore {
    backend: StoreBackend,
}

#[derive(Clone)]
enum StoreBackend {
    Memory(Arc<RwLock<HashMap<String, Vec<u8>>>>),
    Disk(PathBuf),
}

impl ContentAddressedStore {
    pub fn in_memory() -> Self {
        Self {
            backend: StoreBackend::Memory(Arc::new(RwLock::new(HashMap::new()))),
        }
    }

    pub fn open(root_dir: impl AsRef<Path>) -> CoreResult<Self> {
        let path = root_dir.as_ref().to_path_buf();
        std::fs::create_dir_all(&path).map_err(|e| CoreError::Sync(e.to_string()))?;
        Ok(Self {
            backend: StoreBackend::Disk(path),
        })
    }

    pub fn sha256_hex(data: &[u8]) -> String {
        let mut hasher = Sha256::new();
        hasher.update(data);
        hex::encode(hasher.finalize())
    }

    fn validate_hash(hash: &str) -> CoreResult<()> {
        if hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(CoreError::InvalidInput(format!(
                "invalid sha256 hash: {hash}"
            )));
        }
        Ok(())
    }

    pub fn put_bytes(&self, data: &[u8]) -> CoreResult<String> {
        let hash = Self::sha256_hex(data);
        match &self.backend {
            StoreBackend::Memory(map) => {
                let mut guard = map
                    .write()
                    .map_err(|_| CoreError::Sync("memory blob store lock poisoned".into()))?;
                guard.entry(hash.clone()).or_insert_with(|| data.to_vec());
            }
            StoreBackend::Disk(root) => {
                let dir = root.join(&hash[..2]);
                std::fs::create_dir_all(&dir).map_err(|e| CoreError::Sync(e.to_string()))?;
                let file_path = dir.join(&hash);
                if !file_path.exists() {
                    std::fs::write(&file_path, data).map_err(|e| CoreError::Sync(e.to_string()))?;
                }
            }
        }
        Ok(hash)
    }

    pub fn get_bytes(&self, hash: &str) -> CoreResult<Option<Vec<u8>>> {
        Self::validate_hash(hash)?;
        let maybe_bytes = match &self.backend {
            StoreBackend::Memory(map) => {
                let guard = map
                    .read()
                    .map_err(|_| CoreError::Sync("memory blob store lock poisoned".into()))?;
                guard.get(hash).cloned()
            }
            StoreBackend::Disk(root) => {
                let file_path = root.join(&hash[..2]).join(hash);
                if !file_path.exists() {
                    None
                } else {
                    Some(std::fs::read(&file_path).map_err(|e| CoreError::Sync(e.to_string()))?)
                }
            }
        };

        if let Some(ref bytes) = maybe_bytes {
            let actual = Self::sha256_hex(bytes);
            if actual != hash {
                return Err(CoreError::Sync(format!(
                    "blob integrity mismatch: expected {hash}, got {actual}"
                )));
            }
        }

        Ok(maybe_bytes)
    }

    pub fn has_blob(&self, hash: &str) -> CoreResult<bool> {
        Self::validate_hash(hash)?;
        match &self.backend {
            StoreBackend::Memory(map) => {
                let guard = map
                    .read()
                    .map_err(|_| CoreError::Sync("memory blob store lock poisoned".into()))?;
                Ok(guard.contains_key(hash))
            }
            StoreBackend::Disk(root) => Ok(root.join(&hash[..2]).join(hash).exists()),
        }
    }

    pub fn delete_blob(&self, hash: &str) -> CoreResult<bool> {
        Self::validate_hash(hash)?;
        match &self.backend {
            StoreBackend::Memory(map) => {
                let mut guard = map
                    .write()
                    .map_err(|_| CoreError::Sync("memory blob store lock poisoned".into()))?;
                Ok(guard.remove(hash).is_some())
            }
            StoreBackend::Disk(root) => {
                let file_path = root.join(&hash[..2]).join(hash);
                if file_path.exists() {
                    std::fs::remove_file(&file_path).map_err(|e| CoreError::Sync(e.to_string()))?;
                    Ok(true)
                } else {
                    Ok(false)
                }
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CrdtEntry {
    pub key: String,
    pub value_json: String,
    pub lamport_ts: u64,
    pub origin_peer: String,
    pub deleted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SyncDelta {
    pub from_peer: String,
    pub version_vector: BTreeMap<String, u64>,
    pub entries: Vec<CrdtEntry>,
}

/// Local-first CRDT document state designed for Loro-compatible incremental sync.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CrdtDocState {
    pub peer_id: String,
    pub version_vector: BTreeMap<String, u64>,
    pub entries: BTreeMap<String, CrdtEntry>,
}

impl CrdtDocState {
    pub fn new(peer_id: impl Into<String>) -> Self {
        let peer_id = peer_id.into();
        let mut version_vector = BTreeMap::new();
        version_vector.insert(peer_id.clone(), 0);
        Self {
            peer_id,
            version_vector,
            entries: BTreeMap::new(),
        }
    }

    fn next_lamport(&mut self) -> u64 {
        let max_seen = self.version_vector.values().copied().max().unwrap_or(0);
        let next = max_seen + 1;
        self.version_vector.insert(self.peer_id.clone(), next);
        next
    }

    pub fn put(&mut self, key: impl Into<String>, value_json: impl Into<String>) -> CrdtEntry {
        let ts = self.next_lamport();
        let key = key.into();
        let entry = CrdtEntry {
            key: key.clone(),
            value_json: value_json.into(),
            lamport_ts: ts,
            origin_peer: self.peer_id.clone(),
            deleted: false,
        };
        self.entries.insert(key, entry.clone());
        entry
    }

    pub fn delete(&mut self, key: impl Into<String>) -> CrdtEntry {
        let ts = self.next_lamport();
        let key = key.into();
        let entry = CrdtEntry {
            key: key.clone(),
            value_json: String::new(),
            lamport_ts: ts,
            origin_peer: self.peer_id.clone(),
            deleted: true,
        };
        self.entries.insert(key, entry.clone());
        entry
    }

    pub fn get(&self, key: &str) -> Option<&CrdtEntry> {
        self.entries.get(key).filter(|e| !e.deleted)
    }

    pub fn export_delta_since(&self, remote_vv: &BTreeMap<String, u64>) -> SyncDelta {
        let entries = self
            .entries
            .values()
            .filter(|entry| {
                let known = remote_vv.get(&entry.origin_peer).copied().unwrap_or(0);
                entry.lamport_ts > known
            })
            .cloned()
            .collect();

        SyncDelta {
            from_peer: self.peer_id.clone(),
            version_vector: self.version_vector.clone(),
            entries,
        }
    }

    pub fn apply_delta(&mut self, delta: &SyncDelta) -> usize {
        let mut applied = 0;
        for incoming in &delta.entries {
            let should_apply = match self.entries.get(&incoming.key) {
                None => true,
                Some(current) => {
                    (incoming.lamport_ts, &incoming.origin_peer)
                        > (current.lamport_ts, &current.origin_peer)
                }
            };
            if should_apply {
                self.entries.insert(incoming.key.clone(), incoming.clone());
                applied += 1;
            }
        }

        for (peer, &clock) in &delta.version_vector {
            let entry = self.version_vector.entry(peer.clone()).or_insert(0);
            if clock > *entry {
                *entry = clock;
            }
        }
        applied
    }

    pub fn to_snapshot_bytes(&self) -> CoreResult<Vec<u8>> {
        Ok(serde_json::to_vec(self)?)
    }

    pub fn from_snapshot_bytes(bytes: &[u8]) -> CoreResult<Self> {
        Ok(serde_json::from_slice(bytes)?)
    }
}

#[async_trait]
pub trait SyncTransport: Send + Sync {
    fn kind(&self) -> &str;
    async fn discover_peers(&self) -> CoreResult<Vec<String>>;
    async fn push_delta(&self, endpoint: &str, delta: &SyncDelta) -> CoreResult<()>;
    async fn pull_delta(
        &self,
        endpoint: &str,
        since: &BTreeMap<String, u64>,
    ) -> CoreResult<Vec<SyncDelta>>;
}

#[derive(Debug, Clone, Default)]
pub struct LanMdnsTransport {
    pub service_type: String,
    pub known_peers: Vec<String>,
}

impl LanMdnsTransport {
    pub fn new(service_type: impl Into<String>) -> Self {
        Self {
            service_type: service_type.into(),
            known_peers: Vec::new(),
        }
    }
}

#[async_trait]
impl SyncTransport for LanMdnsTransport {
    fn kind(&self) -> &str {
        "lan-mdns"
    }

    async fn discover_peers(&self) -> CoreResult<Vec<String>> {
        Ok(self.known_peers.clone())
    }

    async fn push_delta(&self, endpoint: &str, _delta: &SyncDelta) -> CoreResult<()> {
        if endpoint.trim().is_empty() {
            return Err(CoreError::InvalidInput("empty LAN endpoint".into()));
        }
        Ok(())
    }

    async fn pull_delta(
        &self,
        endpoint: &str,
        _since: &BTreeMap<String, u64>,
    ) -> CoreResult<Vec<SyncDelta>> {
        if endpoint.trim().is_empty() {
            return Err(CoreError::InvalidInput("empty LAN endpoint".into()));
        }
        Ok(Vec::new())
    }
}

#[derive(Debug, Clone)]
pub struct WebDavTransport {
    pub base_url: String,
    pub username: String,
}

impl WebDavTransport {
    pub fn new(base_url: impl Into<String>, username: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into(),
            username: username.into(),
        }
    }
}

#[async_trait]
impl SyncTransport for WebDavTransport {
    fn kind(&self) -> &str {
        "webdav"
    }

    async fn discover_peers(&self) -> CoreResult<Vec<String>> {
        Ok(vec![self.base_url.clone()])
    }

    async fn push_delta(&self, endpoint: &str, _delta: &SyncDelta) -> CoreResult<()> {
        if endpoint.trim().is_empty() {
            return Err(CoreError::InvalidInput("empty WebDAV endpoint".into()));
        }
        Ok(())
    }

    async fn pull_delta(
        &self,
        endpoint: &str,
        _since: &BTreeMap<String, u64>,
    ) -> CoreResult<Vec<SyncDelta>> {
        if endpoint.trim().is_empty() {
            return Err(CoreError::InvalidInput("empty WebDAV endpoint".into()));
        }
        Ok(Vec::new())
    }
}

#[derive(Debug, Clone)]
pub struct S3Transport {
    pub bucket: String,
    pub region: String,
    pub endpoint: Option<String>,
}

impl S3Transport {
    pub fn new(
        bucket: impl Into<String>,
        region: impl Into<String>,
        endpoint: Option<String>,
    ) -> Self {
        Self {
            bucket: bucket.into(),
            region: region.into(),
            endpoint,
        }
    }
}

#[async_trait]
impl SyncTransport for S3Transport {
    fn kind(&self) -> &str {
        "s3"
    }

    async fn discover_peers(&self) -> CoreResult<Vec<String>> {
        Ok(vec![format!("s3://{}/{}", self.region, self.bucket)])
    }

    async fn push_delta(&self, endpoint: &str, _delta: &SyncDelta) -> CoreResult<()> {
        if endpoint.trim().is_empty() {
            return Err(CoreError::InvalidInput("empty S3 endpoint".into()));
        }
        Ok(())
    }

    async fn pull_delta(
        &self,
        endpoint: &str,
        _since: &BTreeMap<String, u64>,
    ) -> CoreResult<Vec<SyncDelta>> {
        if endpoint.trim().is_empty() {
            return Err(CoreError::InvalidInput("empty S3 endpoint".into()));
        }
        Ok(Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_addressed_store_sha256_roundtrip() {
        let store = ContentAddressedStore::in_memory();
        let payload = b"mellowlight binary media illustration payload";
        let hash = store.put_bytes(payload).unwrap();
        assert_eq!(hash.len(), 64);
        assert!(store.has_blob(&hash).unwrap());
        assert_eq!(store.get_bytes(&hash).unwrap().as_deref(), Some(payload.as_slice()));

        assert!(store.delete_blob(&hash).unwrap());
        assert!(!store.has_blob(&hash).unwrap());
        assert_eq!(store.get_bytes(&hash).unwrap(), None);
    }

    #[test]
    fn content_addressed_store_disk_roundtrip() {
        let temp_dir = std::env::temp_dir().join(format!(
            "mellowlight_sync_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let store = ContentAddressedStore::open(&temp_dir).unwrap();
        let data = b"scene cg bytes";
        let hash = store.put_bytes(data).unwrap();
        assert_eq!(store.get_bytes(&hash).unwrap().as_deref(), Some(data.as_slice()));
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn crdt_doc_state_converges_without_conflicts() {
        let mut desktop = CrdtDocState::new("win-desktop");
        let mut phone = CrdtDocState::new("android-phone");

        desktop.put("session:s1", r#"{"title":"Luna"}"#);
        phone.put("session:s2", r#"{"title":"Aria"}"#);

        let delta_d = desktop.export_delta_since(&phone.version_vector);
        let delta_p = phone.export_delta_since(&desktop.version_vector);

        assert_eq!(phone.apply_delta(&delta_d), 1);
        assert_eq!(desktop.apply_delta(&delta_p), 1);

        assert_eq!(desktop.get("session:s1"), phone.get("session:s1"));
        assert_eq!(desktop.get("session:s2"), phone.get("session:s2"));

        let snap = desktop.to_snapshot_bytes().unwrap();
        let restored = CrdtDocState::from_snapshot_bytes(&snap).unwrap();
        assert_eq!(restored.get("session:s1"), desktop.get("session:s1"));
    }
}
