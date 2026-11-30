use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use argon2::Argon2;
use async_trait::async_trait;
use mellowlight_core_types::{CoreError, CoreResult, VaultKdfMode, VaultStatus};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use chrono::Utc;
use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::secrets::SecretStore;

const VAULT_CIPHER_NAME: &str = "XChaCha20-Poly1305";
const VAULT_VERSION: u32 = 1;

#[derive(Clone, Zeroize, ZeroizeOnDrop)]
struct KeyMaterial([u8; 32]);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VaultEnvelope {
    pub version: u32,
    pub cipher: String,
    pub kdf: VaultKdfMode,
    pub salt_b64: String,
    pub nonce_b64: String,
    pub ciphertext_b64: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct VaultPlaintext {
    secrets: HashMap<String, String>,
}

struct VaultInner {
    vault_path: Option<PathBuf>,
    initialized: bool,
    unlocked: bool,
    kdf: VaultKdfMode,
    key: Option<KeyMaterial>,
    salt: [u8; 16],
    secrets: HashMap<String, String>,
    secret_count: usize,
    last_envelope: Option<VaultEnvelope>,
}

#[derive(Clone)]
pub struct EncryptedVaultStore {
    inner: Arc<RwLock<VaultInner>>,
}

impl EncryptedVaultStore {
    pub fn open(vault_path: PathBuf) -> CoreResult<Self> {
        if let Some(parent) = vault_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| CoreError::SecretStore(format!("创建密钥库目录失败: {e}")))?;
            }
        }

        if vault_path.exists() {
            let raw = std::fs::read_to_string(&vault_path)
                .map_err(|e| CoreError::SecretStore(format!("读取密钥库文件失败: {e}")))?;
            let envelope: VaultEnvelope = serde_json::from_str(&raw)?;
            validate_envelope_header(&envelope)?;
            let salt = decode_salt(&envelope.salt_b64)?;

            match envelope.kdf {
                VaultKdfMode::DeviceKey => {
                    let key_path = device_key_path(&vault_path);
                    if !key_path.exists() {
                        return Err(CoreError::SecretStore(
                            "缺少设备密钥文件 (.vault.key)，无法解密密钥库".into(),
                        ));
                    }
                    let key = read_device_key(&key_path)?;
                    let plaintext = decrypt_envelope(&envelope, &key)?;
                    let secret_count = plaintext.secrets.len();
                    Ok(Self {
                        inner: Arc::new(RwLock::new(VaultInner {
                            vault_path: Some(vault_path),
                            initialized: true,
                            unlocked: true,
                            kdf: VaultKdfMode::DeviceKey,
                            key: Some(key),
                            salt,
                            secrets: plaintext.secrets,
                            secret_count,
                            last_envelope: Some(envelope),
                        })),
                    })
                }
                VaultKdfMode::Argon2id => Ok(Self {
                    inner: Arc::new(RwLock::new(VaultInner {
                        vault_path: Some(vault_path),
                        initialized: true,
                        unlocked: false,
                        kdf: VaultKdfMode::Argon2id,
                        key: None,
                        salt,
                        secrets: HashMap::new(),
                        secret_count: 0,
                        last_envelope: Some(envelope),
                    })),
                }),
            }
        } else {
            let key = random_key();
            let salt = random_salt();
            let secrets = HashMap::new();
            let envelope = seal_secrets(&secrets, &key, VaultKdfMode::DeviceKey, &salt)?;
            write_device_key(&device_key_path(&vault_path), &key)?;
            write_envelope_atomic(&vault_path, &envelope)?;

            Ok(Self {
                inner: Arc::new(RwLock::new(VaultInner {
                    vault_path: Some(vault_path),
                    initialized: true,
                    unlocked: true,
                    kdf: VaultKdfMode::DeviceKey,
                    key: Some(key),
                    salt,
                    secrets,
                    secret_count: 0,
                    last_envelope: Some(envelope),
                })),
            })
        }
    }

    pub fn in_memory() -> Self {
        let key = random_key();
        let salt = random_salt();
        let secrets = HashMap::new();
        let envelope = seal_secrets(&secrets, &key, VaultKdfMode::DeviceKey, &salt).ok();
        Self {
            inner: Arc::new(RwLock::new(VaultInner {
                vault_path: None,
                initialized: true,
                unlocked: true,
                kdf: VaultKdfMode::DeviceKey,
                key: Some(key),
                salt,
                secrets,
                secret_count: 0,
                last_envelope: envelope,
            })),
        }
    }

    pub fn status(&self) -> VaultStatus {
        match self.inner.read() {
            Ok(guard) => status_from_inner(&guard),
            Err(_) => VaultStatus {
                initialized: false,
                unlocked: false,
                has_master_password: false,
                secret_count: 0,
                cipher: VAULT_CIPHER_NAME.to_string(),
                kdf: VaultKdfMode::DeviceKey,
                vault_path: String::new(),
            },
        }
    }

    pub fn unlock(&self, passphrase: &str) -> CoreResult<VaultStatus> {
        let mut guard = self
            .inner
            .write()
            .map_err(|_| CoreError::SecretStore("vault lock poisoned".into()))?;

        if guard.unlocked {
            return Ok(status_from_inner(&guard));
        }

        match guard.kdf {
            VaultKdfMode::DeviceKey => {
                if let Some(ref vault_path) = guard.vault_path {
                    let key_path = device_key_path(vault_path);
                    let key = read_device_key(&key_path)?;
                    let envelope = read_or_cached_envelope(Some(vault_path), &guard.last_envelope)?;
                    let plaintext = decrypt_envelope(&envelope, &key)?;
                    guard.secret_count = plaintext.secrets.len();
                    guard.secrets = plaintext.secrets;
                    guard.key = Some(key);
                    guard.last_envelope = Some(envelope);
                    guard.unlocked = true;
                } else {
                    return Err(CoreError::SecretStore(
                        "内存设备密钥库已锁定且未持久化密钥".into(),
                    ));
                }
            }
            VaultKdfMode::Argon2id => {
                if passphrase.is_empty() {
                    return Err(CoreError::SecretStore("请输入主密码以解锁密钥库".into()));
                }
                let envelope =
                    read_or_cached_envelope(guard.vault_path.as_deref(), &guard.last_envelope)?;
                let salt = decode_salt(&envelope.salt_b64)?;
                let derived = derive_argon2id_key(passphrase, &salt)?;
                let plaintext = decrypt_envelope(&envelope, &derived)?;

                guard.secret_count = plaintext.secrets.len();
                guard.secrets = plaintext.secrets;
                guard.salt = salt;
                guard.key = Some(derived);
                guard.last_envelope = Some(envelope);
                guard.unlocked = true;
            }
        }

        Ok(status_from_inner(&guard))
    }

    pub fn lock(&self) -> CoreResult<VaultStatus> {
        let mut guard = self
            .inner
            .write()
            .map_err(|_| CoreError::SecretStore("vault lock poisoned".into()))?;

        guard.key = None;
        for (_, mut val) in guard.secrets.drain() {
            val.zeroize();
        }
        guard.unlocked = false;

        Ok(status_from_inner(&guard))
    }

    pub fn set_master_password(
        &self,
        current_passphrase: Option<&str>,
        new_passphrase: Option<&str>,
    ) -> CoreResult<VaultStatus> {
        let mut guard = self
            .inner
            .write()
            .map_err(|_| CoreError::SecretStore("vault lock poisoned".into()))?;

        if guard.kdf == VaultKdfMode::Argon2id {
            let current = current_passphrase
                .filter(|s| !s.is_empty())
                .ok_or_else(|| CoreError::SecretStore("需要提供当前主密码".into()))?;
            let envelope =
                read_or_cached_envelope(guard.vault_path.as_deref(), &guard.last_envelope)?;
            let salt = decode_salt(&envelope.salt_b64)?;
            let verified_key = derive_argon2id_key(current, &salt)?;
            let plaintext = decrypt_envelope(&envelope, &verified_key)?;
            if !guard.unlocked {
                guard.secrets = plaintext.secrets;
                guard.secret_count = guard.secrets.len();
                guard.unlocked = true;
            }
        } else if !guard.unlocked {
            return Err(CoreError::SecretStore("密钥库已锁定，无法更改主密码".into()));
        }

        let target_pw = new_passphrase.map(str::trim).filter(|s| !s.is_empty());
        match target_pw {
            Some(pw) => {
                let new_salt = random_salt();
                let new_key = derive_argon2id_key(pw, &new_salt)?;
                let envelope =
                    seal_secrets(&guard.secrets, &new_key, VaultKdfMode::Argon2id, &new_salt)?;

                if let Some(ref vault_path) = guard.vault_path {
                    write_envelope_atomic(vault_path, &envelope)?;
                    let key_path = device_key_path(vault_path);
                    if key_path.exists() {
                        let _ = std::fs::remove_file(&key_path);
                    }
                }

                guard.kdf = VaultKdfMode::Argon2id;
                guard.salt = new_salt;
                guard.key = Some(new_key);
                guard.secret_count = guard.secrets.len();
                guard.last_envelope = Some(envelope);
                guard.unlocked = true;
            }
            None => {
                let new_salt = random_salt();
                let new_key = random_key();
                let envelope =
                    seal_secrets(&guard.secrets, &new_key, VaultKdfMode::DeviceKey, &new_salt)?;

                if let Some(ref vault_path) = guard.vault_path {
                    write_device_key(&device_key_path(vault_path), &new_key)?;
                    write_envelope_atomic(vault_path, &envelope)?;
                }

                guard.kdf = VaultKdfMode::DeviceKey;
                guard.salt = new_salt;
                guard.key = Some(new_key);
                guard.secret_count = guard.secrets.len();
                guard.last_envelope = Some(envelope);
                guard.unlocked = true;
            }
        }

        Ok(status_from_inner(&guard))
    }

    pub fn export_encrypted_envelope(&self) -> CoreResult<String> {
        let guard = self
            .inner
            .read()
            .map_err(|_| CoreError::SecretStore("vault lock poisoned".into()))?;

        let envelope = if guard.unlocked {
            if let Some(ref key) = guard.key {
                seal_secrets(&guard.secrets, key, guard.kdf, &guard.salt)?
            } else {
                read_or_cached_envelope(guard.vault_path.as_deref(), &guard.last_envelope)?
            }
        } else {
            read_or_cached_envelope(guard.vault_path.as_deref(), &guard.last_envelope)?
        };

        Ok(serde_json::to_string_pretty(&envelope)?)
    }

    pub fn import_encrypted_envelope(
        &self,
        envelope_json: &str,
        passphrase: Option<&str>,
    ) -> CoreResult<VaultStatus> {
        let envelope: VaultEnvelope = serde_json::from_str(envelope_json)?;
        validate_envelope_header(&envelope)?;
        let salt = decode_salt(&envelope.salt_b64)?;

        let mut guard = self
            .inner
            .write()
            .map_err(|_| CoreError::SecretStore("vault lock poisoned".into()))?;

        match envelope.kdf {
            VaultKdfMode::Argon2id => {
                let pw = passphrase
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        CoreError::SecretStore("导入的加密包受主密码保护，请输入密码".into())
                    })?;
                let key = derive_argon2id_key(pw, &salt)?;
                let plaintext = decrypt_envelope(&envelope, &key)?;

                if let Some(ref vault_path) = guard.vault_path {
                    write_envelope_atomic(vault_path, &envelope)?;
                    let key_path = device_key_path(vault_path);
                    if key_path.exists() {
                        let _ = std::fs::remove_file(&key_path);
                    }
                }

                guard.kdf = VaultKdfMode::Argon2id;
                guard.salt = salt;
                guard.key = Some(key);
                guard.secret_count = plaintext.secrets.len();
                guard.secrets = plaintext.secrets;
                guard.last_envelope = Some(envelope);
                guard.unlocked = true;
            }
            VaultKdfMode::DeviceKey => {
                let current_key = guard.key.clone().ok_or_else(|| {
                    CoreError::SecretStore(
                        "该导入包使用设备密钥加密，请先设置主密码后再导出迁移".into(),
                    )
                })?;
                let plaintext = decrypt_envelope(&envelope, &current_key).map_err(|_| {
                    CoreError::SecretStore(
                        "设备密钥不匹配，跨设备迁移请先在原设备设置主密码后导出".into(),
                    )
                })?;

                if let Some(ref vault_path) = guard.vault_path {
                    write_envelope_atomic(vault_path, &envelope)?;
                }

                guard.kdf = VaultKdfMode::DeviceKey;
                guard.salt = salt;
                guard.secret_count = plaintext.secrets.len();
                guard.secrets = plaintext.secrets;
                guard.last_envelope = Some(envelope);
                guard.unlocked = true;
            }
        }

        Ok(status_from_inner(&guard))
    }

    fn persist_locked(guard: &mut VaultInner) -> CoreResult<()> {
        let key = guard
            .key
            .as_ref()
            .ok_or_else(|| CoreError::SecretStore("密钥库已锁定，请先解锁".into()))?;
        let envelope = seal_secrets(&guard.secrets, key, guard.kdf, &guard.salt)?;
        if let Some(ref vault_path) = guard.vault_path {
            write_envelope_atomic(vault_path, &envelope)?;
        }
        guard.secret_count = guard.secrets.len();
        guard.last_envelope = Some(envelope);
        Ok(())
    }
}

#[async_trait]
impl SecretStore for EncryptedVaultStore {
    async fn set_secret(&self, key: &str, value: &str) -> CoreResult<()> {
        let mut guard = self
            .inner
            .write()
            .map_err(|_| CoreError::SecretStore("vault lock poisoned".into()))?;
        if !guard.unlocked {
            return Err(CoreError::SecretStore("密钥库已锁定，请先解锁".into()));
        }
        guard.secrets.insert(key.to_string(), value.to_string());
        Self::persist_locked(&mut guard)
    }

    async fn get_secret(&self, key: &str) -> CoreResult<Option<String>> {
        let guard = self
            .inner
            .read()
            .map_err(|_| CoreError::SecretStore("vault lock poisoned".into()))?;
        if !guard.unlocked {
            return Err(CoreError::SecretStore("密钥库已锁定，请先解锁".into()));
        }
        Ok(guard.secrets.get(key).cloned())
    }

    async fn delete_secret(&self, key: &str) -> CoreResult<()> {
        let mut guard = self
            .inner
            .write()
            .map_err(|_| CoreError::SecretStore("vault lock poisoned".into()))?;
        if !guard.unlocked {
            return Err(CoreError::SecretStore("密钥库已锁定，请先解锁".into()));
        }
        if let Some(mut old) = guard.secrets.remove(key) {
            old.zeroize();
        }
        Self::persist_locked(&mut guard)
    }
}

fn status_from_inner(inner: &VaultInner) -> VaultStatus {
    VaultStatus {
        initialized: inner.initialized,
        unlocked: inner.unlocked,
        has_master_password: inner.kdf == VaultKdfMode::Argon2id,
        secret_count: if inner.unlocked {
            inner.secrets.len()
        } else {
            inner.secret_count
        },
        cipher: VAULT_CIPHER_NAME.to_string(),
        kdf: inner.kdf,
        vault_path: inner
            .vault_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "memory://secrets.mlvault".to_string()),
    }
}

fn device_key_path(vault_path: &Path) -> PathBuf {
    vault_path.with_file_name(".vault.key")
}

fn random_key() -> KeyMaterial {
    let mut bytes = [0_u8; 32];
    OsRng.fill_bytes(&mut bytes);
    KeyMaterial(bytes)
}

fn random_salt() -> [u8; 16] {
    let mut bytes = [0_u8; 16];
    OsRng.fill_bytes(&mut bytes);
    bytes
}

fn write_device_key(path: &Path, key: &KeyMaterial) -> CoreResult<()> {
    let encoded = STANDARD.encode(key.0);
    let tmp = path.with_extension("key.tmp");
    std::fs::write(&tmp, encoded.as_bytes())
        .map_err(|e| CoreError::SecretStore(format!("写入设备密钥失败: {e}")))?;
    std::fs::rename(&tmp, path)
        .map_err(|e| CoreError::SecretStore(format!("原子替换设备密钥失败: {e}")))?;
    Ok(())
}

fn read_device_key(path: &Path) -> CoreResult<KeyMaterial> {
    let raw = std::fs::read_to_string(path)
        .map_err(|e| CoreError::SecretStore(format!("读取设备密钥失败: {e}")))?;
    let bytes = STANDARD
        .decode(raw.trim())
        .map_err(|e| CoreError::SecretStore(format!("设备密钥格式错误: {e}")))?;
    if bytes.len() != 32 {
        return Err(CoreError::SecretStore("设备密钥长度无效".into()));
    }
    let mut arr = [0_u8; 32];
    arr.copy_from_slice(&bytes);
    Ok(KeyMaterial(arr))
}

fn derive_argon2id_key(passphrase: &str, salt: &[u8; 16]) -> CoreResult<KeyMaterial> {
    let mut out = [0_u8; 32];
    Argon2::default()
        .hash_password_into(passphrase.as_bytes(), salt, &mut out)
        .map_err(|e| CoreError::SecretStore(format!("Argon2id 密钥派生失败: {e}")))?;
    Ok(KeyMaterial(out))
}

fn validate_envelope_header(envelope: &VaultEnvelope) -> CoreResult<()> {
    if envelope.version != VAULT_VERSION {
        return Err(CoreError::SecretStore(format!(
            "不支持的密钥库版本: {}",
            envelope.version
        )));
    }
    if envelope.cipher != VAULT_CIPHER_NAME {
        return Err(CoreError::SecretStore(format!(
            "不支持的加密算法: {}",
            envelope.cipher
        )));
    }
    Ok(())
}

fn decode_salt(salt_b64: &str) -> CoreResult<[u8; 16]> {
    let bytes = STANDARD
        .decode(salt_b64.trim())
        .map_err(|e| CoreError::SecretStore(format!("salt 解码失败: {e}")))?;
    if bytes.len() != 16 {
        return Err(CoreError::SecretStore("salt 长度无效".into()));
    }
    let mut arr = [0_u8; 16];
    arr.copy_from_slice(&bytes);
    Ok(arr)
}

fn seal_secrets(
    secrets: &HashMap<String, String>,
    key: &KeyMaterial,
    kdf: VaultKdfMode,
    salt: &[u8; 16],
) -> CoreResult<VaultEnvelope> {
    let plaintext = VaultPlaintext {
        secrets: secrets.clone(),
    };
    let mut pt_bytes = serde_json::to_vec(&plaintext)?;

    let mut nonce_bytes = [0_u8; 24];
    OsRng.fill_bytes(&mut nonce_bytes);
    let cipher = XChaCha20Poly1305::new_from_slice(&key.0)
        .map_err(|e| CoreError::SecretStore(format!("初始化加密器失败: {e}")))?;
    let ciphertext = cipher
        .encrypt(XNonce::from_slice(&nonce_bytes), pt_bytes.as_slice())
        .map_err(|e| CoreError::SecretStore(format!("加密密钥库失败: {e}")))?;
    pt_bytes.zeroize();

    Ok(VaultEnvelope {
        version: VAULT_VERSION,
        cipher: VAULT_CIPHER_NAME.to_string(),
        kdf,
        salt_b64: STANDARD.encode(salt),
        nonce_b64: STANDARD.encode(nonce_bytes),
        ciphertext_b64: STANDARD.encode(ciphertext),
        updated_at: Utc::now().timestamp(),
    })
}

fn decrypt_envelope(envelope: &VaultEnvelope, key: &KeyMaterial) -> CoreResult<VaultPlaintext> {
    let nonce_bytes = STANDARD
        .decode(envelope.nonce_b64.trim())
        .map_err(|e| CoreError::SecretStore(format!("nonce 解码失败: {e}")))?;
    if nonce_bytes.len() != 24 {
        return Err(CoreError::SecretStore("nonce 长度无效".into()));
    }
    let ciphertext = STANDARD
        .decode(envelope.ciphertext_b64.trim())
        .map_err(|e| CoreError::SecretStore(format!("密文解码失败: {e}")))?;

    let cipher = XChaCha20Poly1305::new_from_slice(&key.0)
        .map_err(|e| CoreError::SecretStore(format!("初始化解密器失败: {e}")))?;
    let mut pt_bytes = cipher
        .decrypt(XNonce::from_slice(&nonce_bytes), ciphertext.as_slice())
        .map_err(|_| CoreError::SecretStore("主密码错误或密钥库密文校验失败".into()))?;

    let parsed: VaultPlaintext = serde_json::from_slice(&pt_bytes)?;
    pt_bytes.zeroize();
    Ok(parsed)
}

fn write_envelope_atomic(path: &Path, envelope: &VaultEnvelope) -> CoreResult<()> {
    let json = serde_json::to_string_pretty(envelope)?;
    let tmp_path = path.with_extension("mlvault.tmp");
    std::fs::write(&tmp_path, json.as_bytes())
        .map_err(|e| CoreError::SecretStore(format!("写入临时密钥库失败: {e}")))?;
    std::fs::rename(&tmp_path, path)
        .map_err(|e| CoreError::SecretStore(format!("原子更新密钥库失败: {e}")))?;
    Ok(())
}

fn read_or_cached_envelope(
    vault_path: Option<&Path>,
    cached: &Option<VaultEnvelope>,
) -> CoreResult<VaultEnvelope> {
    if let Some(path) = vault_path {
        if path.exists() {
            let raw = std::fs::read_to_string(path)
                .map_err(|e| CoreError::SecretStore(format!("读取密钥库文件失败: {e}")))?;
            let env: VaultEnvelope = serde_json::from_str(&raw)?;
            validate_envelope_header(&env)?;
            return Ok(env);
        }
    }
    cached
        .clone()
        .ok_or_else(|| CoreError::SecretStore("密钥库尚未初始化".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_vault_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mellowlight_vault_test_{tag}_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[tokio::test]
    async fn encrypt_decrypt_persistence_roundtrip() {
        let dir = temp_vault_dir("roundtrip");
        let vault_path = dir.join("secrets.mlvault");

        {
            let vault = EncryptedVaultStore::open(vault_path.clone()).unwrap();
            let status = vault.status();
            assert!(status.initialized);
            assert!(status.unlocked);
            assert_eq!(status.kdf, VaultKdfMode::DeviceKey);

            vault.set_secret("provider:gemini", "AIzaSy-TEST-KEY").await.unwrap();
            assert_eq!(
                vault.get_secret("provider:gemini").await.unwrap().as_deref(),
                Some("AIzaSy-TEST-KEY")
            );
            assert_eq!(vault.status().secret_count, 1);
        }

        // Verify disk file is encrypted and does not contain plaintext key.
        let raw_file = std::fs::read_to_string(&vault_path).unwrap();
        assert!(!raw_file.contains("AIzaSy-TEST-KEY"));
        assert!(raw_file.contains("XChaCha20-Poly1305"));

        // Re-open from disk and confirm secret persists.
        let reopened = EncryptedVaultStore::open(vault_path).unwrap();
        assert_eq!(
            reopened.get_secret("provider:gemini").await.unwrap().as_deref(),
            Some("AIzaSy-TEST-KEY")
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn master_password_rekey_lock_unlock_and_wrong_passphrase() {
        let dir = temp_vault_dir("rekey");
        let vault_path = dir.join("secrets.mlvault");
        let key_path = dir.join(".vault.key");

        let vault = EncryptedVaultStore::open(vault_path.clone()).unwrap();
        assert!(key_path.exists());
        vault.set_secret("provider:deepseek", "sk-deep-123").await.unwrap();

        // DeviceKey -> Argon2id deletes .vault.key
        let status = vault
            .set_master_password(None, Some("correct-horse-battery"))
            .unwrap();
        assert!(status.has_master_password);
        assert_eq!(status.kdf, VaultKdfMode::Argon2id);
        assert!(!key_path.exists());

        // Lock blocks secret read/write
        let locked = vault.lock().unwrap();
        assert!(!locked.unlocked);
        assert!(vault.get_secret("provider:deepseek").await.is_err());
        assert!(vault.set_secret("k", "v").await.is_err());

        // Re-opening an Argon2id vault starts locked
        let reopened = EncryptedVaultStore::open(vault_path.clone()).unwrap();
        assert!(!reopened.status().unlocked);
        assert!(reopened.unlock("wrong-passphrase").is_err());

        let unlocked = reopened.unlock("correct-horse-battery").unwrap();
        assert!(unlocked.unlocked);
        assert_eq!(
            reopened.get_secret("provider:deepseek").await.unwrap().as_deref(),
            Some("sk-deep-123")
        );

        // Argon2id -> DeviceKey restores .vault.key
        let reverted = reopened
            .set_master_password(Some("correct-horse-battery"), None)
            .unwrap();
        assert!(!reverted.has_master_password);
        assert_eq!(reverted.kdf, VaultKdfMode::DeviceKey);
        assert!(key_path.exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn export_and_import_encrypted_envelope_cross_device() {
        let dir_a = temp_vault_dir("export_a");
        let dir_b = temp_vault_dir("import_b");

        let vault_a = EncryptedVaultStore::open(dir_a.join("secrets.mlvault")).unwrap();
        vault_a.set_secret("provider:openai", "sk-proj-abc").await.unwrap();
        vault_a.set_master_password(None, Some("sync-pass-99")).unwrap();
        let envelope_json = vault_a.export_encrypted_envelope().unwrap();

        let vault_b = EncryptedVaultStore::open(dir_b.join("secrets.mlvault")).unwrap();
        assert!(vault_b
            .import_encrypted_envelope(&envelope_json, Some("bad-pass"))
            .is_err());

        let imported = vault_b
            .import_encrypted_envelope(&envelope_json, Some("sync-pass-99"))
            .unwrap();
        assert!(imported.unlocked);
        assert_eq!(imported.secret_count, 1);
        assert_eq!(
            vault_b.get_secret("provider:openai").await.unwrap().as_deref(),
            Some("sk-proj-abc")
        );

        let _ = std::fs::remove_dir_all(&dir_a);
        let _ = std::fs::remove_dir_all(&dir_b);
    }
}
