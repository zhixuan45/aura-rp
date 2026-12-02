use std::collections::HashMap;

use mellowlight_core_types::{CoreError, CoreResult};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const LAN_DISCOVERY_TIMEOUT_MS: i64 = 25_000;
pub const LAN_UNPAIRED_PRUNE_MS: i64 = 60_000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LanDeviceIdentity {
    pub device_id: String,
    pub device_name: String,
    pub platform: String,
    pub sync_port: u16,
    pub local_ip: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum LanPeerStatus {
    Discovered,
    PairingOutgoing,
    PairingIncoming,
    Paired,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LanPeerInfo {
    pub device_id: String,
    pub device_name: String,
    pub platform: String,
    pub address: String,
    pub status: LanPeerStatus,
    pub online: bool,
    pub pairing_code: Option<String>,
    pub last_seen_at: i64,
    pub paired_at: Option<i64>,
    pub last_synced_at: Option<i64>,
    pub last_sync_summary: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LanSyncSnapshot {
    pub discovery_enabled: bool,
    pub auto_sync_paired: bool,
    pub local_device: LanDeviceIdentity,
    pub peers: Vec<LanPeerInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LanSyncResult {
    pub peer_id: String,
    pub peer_name: String,
    pub characters_merged: usize,
    pub sessions_merged: usize,
    pub messages_merged: usize,
    pub memories_merged: usize,
    pub synced_at: i64,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PairedPeerRecord {
    pub device_id: String,
    pub device_name: String,
    pub platform: String,
    pub address: String,
    pub pair_token: String,
    pub paired_at: i64,
    pub last_synced_at: Option<i64>,
    pub last_sync_summary: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LanSyncPersistedState {
    pub device_id: String,
    pub device_name: String,
    pub discovery_enabled: bool,
    pub auto_sync_paired: bool,
    pub paired_peers: Vec<PairedPeerRecord>,
}

#[derive(Debug, Clone)]
struct DiscoveredEntry {
    device_id: String,
    device_name: String,
    platform: String,
    address: String,
    last_seen_at: i64,
}

#[derive(Debug, Clone)]
struct PendingPairing {
    device_id: String,
    device_name: String,
    platform: String,
    address: String,
    pairing_code: String,
    challenge_token: String,
    created_at: i64,
}

#[derive(Debug, Clone)]
pub struct LanPairingManager {
    pub local_device: LanDeviceIdentity,
    pub discovery_enabled: bool,
    pub auto_sync_paired: bool,
    paired: HashMap<String, PairedPeerRecord>,
    discovered: HashMap<String, DiscoveredEntry>,
    outgoing: HashMap<String, PendingPairing>,
    incoming: HashMap<String, PendingPairing>,
}

impl LanPairingManager {
    pub fn new(
        local_device: LanDeviceIdentity,
        discovery_enabled: bool,
        auto_sync_paired: bool,
        paired_peers: Vec<PairedPeerRecord>,
    ) -> Self {
        let mut paired = HashMap::new();
        for p in paired_peers {
            paired.insert(p.device_id.clone(), p);
        }
        Self {
            local_device,
            discovery_enabled,
            auto_sync_paired,
            paired,
            discovered: HashMap::new(),
            outgoing: HashMap::new(),
            incoming: HashMap::new(),
        }
    }

    pub fn to_persisted_state(&self) -> LanSyncPersistedState {
        let mut paired_peers: Vec<PairedPeerRecord> = self.paired.values().cloned().collect();
        paired_peers.sort_by(|a, b| a.device_id.cmp(&b.device_id));
        LanSyncPersistedState {
            device_id: self.local_device.device_id.clone(),
            device_name: self.local_device.device_name.clone(),
            discovery_enabled: self.discovery_enabled,
            auto_sync_paired: self.auto_sync_paired,
            paired_peers,
        }
    }

    pub fn derive_pair_token(
        id_a: &str,
        id_b: &str,
        challenge_token: &str,
        pairing_code: &str,
    ) -> String {
        let (first, second) = if id_a <= id_b {
            (id_a, id_b)
        } else {
            (id_b, id_a)
        };
        let mut hasher = Sha256::new();
        hasher.update(b"mellowlight-pair-v1|");
        hasher.update(first.as_bytes());
        hasher.update(b"|");
        hasher.update(second.as_bytes());
        hasher.update(b"|");
        hasher.update(challenge_token.as_bytes());
        hasher.update(b"|");
        hasher.update(pairing_code.as_bytes());
        hex::encode(hasher.finalize())
    }

    fn generate_pairing_material(
        &self,
        peer_id: &str,
        now: i64,
    ) -> (String, String) {
        let mut hasher = Sha256::new();
        hasher.update(self.local_device.device_id.as_bytes());
        hasher.update(b":");
        hasher.update(peer_id.as_bytes());
        hasher.update(b":");
        hasher.update(now.to_le_bytes());
        hasher.update(b":");
        hasher.update(self.outgoing.len().to_le_bytes());
        let digest = hasher.finalize();

        let num = u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]) % 1_000_000;
        let pairing_code = format!("{num:06}");
        let challenge_token = hex::encode(&digest[4..20]);
        (pairing_code, challenge_token)
    }

    /// Record a LAN peer seen via discovery beacon or probe. Never auto-pairs or auto-syncs.
    pub fn record_discovered(
        &mut self,
        device_id: String,
        device_name: String,
        platform: String,
        address: String,
        now: i64,
    ) {
        if device_id.trim().is_empty() || device_id == self.local_device.device_id {
            return;
        }

        if let Some(paired) = self.paired.get_mut(&device_id) {
            paired.device_name = device_name.clone();
            paired.platform = platform.clone();
            if !address.trim().is_empty() {
                paired.address = address.clone();
            }
        }

        self.discovered.insert(
            device_id.clone(),
            DiscoveredEntry {
                device_id,
                device_name,
                platform,
                address,
                last_seen_at: now,
            },
        );
    }

    /// Add a manually entered peer as Discovered (still requires explicit pairing).
    pub fn add_manual_peer(
        &mut self,
        device_id: String,
        device_name: String,
        platform: String,
        address: String,
        now: i64,
    ) {
        self.record_discovered(device_id, device_name, platform, address, now);
    }

    pub fn start_outgoing_pairing(
        &mut self,
        peer_id: &str,
        now: i64,
    ) -> CoreResult<(String, String, String)> {
        if peer_id == self.local_device.device_id {
            return Err(CoreError::InvalidInput("不能与本机设备配对".into()));
        }
        if self.paired.contains_key(peer_id) {
            return Err(CoreError::InvalidInput("该设备已完成配对".into()));
        }
        let entry = self
            .discovered
            .get(peer_id)
            .cloned()
            .ok_or_else(|| CoreError::NotFound(format!("未找到设备: {peer_id}")))?;

        let (pairing_code, challenge_token) = self.generate_pairing_material(peer_id, now);
        self.incoming.remove(peer_id);
        self.outgoing.insert(
            peer_id.to_string(),
            PendingPairing {
                device_id: entry.device_id,
                device_name: entry.device_name,
                platform: entry.platform,
                address: entry.address.clone(),
                pairing_code: pairing_code.clone(),
                challenge_token: challenge_token.clone(),
                created_at: now,
            },
        );

        Ok((entry.address, pairing_code, challenge_token))
    }

    pub fn receive_pair_request(
        &mut self,
        device_id: String,
        device_name: String,
        platform: String,
        address: String,
        pairing_code: String,
        challenge_token: String,
        now: i64,
    ) {
        if device_id.trim().is_empty() || device_id == self.local_device.device_id {
            return;
        }
        self.record_discovered(
            device_id.clone(),
            device_name.clone(),
            platform.clone(),
            address.clone(),
            now,
        );
        self.outgoing.remove(&device_id);
        self.incoming.insert(
            device_id.clone(),
            PendingPairing {
                device_id,
                device_name,
                platform,
                address,
                pairing_code,
                challenge_token,
                created_at: now,
            },
        );
    }

    pub fn approve_incoming_pairing(
        &mut self,
        peer_id: &str,
        now: i64,
    ) -> CoreResult<(String, String)> {
        let pending = self
            .incoming
            .remove(peer_id)
            .ok_or_else(|| CoreError::NotFound(format!("未找到待确认的配对请求: {peer_id}")))?;

        let pair_token = Self::derive_pair_token(
            &self.local_device.device_id,
            &pending.device_id,
            &pending.challenge_token,
            &pending.pairing_code,
        );

        let address = self
            .discovered
            .get(peer_id)
            .map(|d| d.address.clone())
            .filter(|a| !a.trim().is_empty())
            .unwrap_or(pending.address);

        self.paired.insert(
            pending.device_id.clone(),
            PairedPeerRecord {
                device_id: pending.device_id,
                device_name: pending.device_name,
                platform: pending.platform,
                address: address.clone(),
                pair_token: pair_token.clone(),
                paired_at: now,
                last_synced_at: None,
                last_sync_summary: None,
            },
        );

        Ok((address, pair_token))
    }

    pub fn reject_or_cancel_pairing(&mut self, peer_id: &str) -> Option<String> {
        if let Some(p) = self.incoming.remove(peer_id) {
            return Some(p.address);
        }
        if let Some(p) = self.outgoing.remove(peer_id) {
            return Some(p.address);
        }
        None
    }

    pub fn complete_outgoing_pairing(
        &mut self,
        peer_id: &str,
        pair_token: &str,
        now: i64,
    ) -> CoreResult<()> {
        let pending = self
            .outgoing
            .remove(peer_id)
            .ok_or_else(|| CoreError::NotFound(format!("未找到正在进行的配对请求: {peer_id}")))?;

        let expected = Self::derive_pair_token(
            &self.local_device.device_id,
            &pending.device_id,
            &pending.challenge_token,
            &pending.pairing_code,
        );

        if expected != pair_token {
            return Err(CoreError::InvalidInput("配对校验凭证不匹配".into()));
        }

        let address = self
            .discovered
            .get(peer_id)
            .map(|d| d.address.clone())
            .filter(|a| !a.trim().is_empty())
            .unwrap_or(pending.address);

        self.paired.insert(
            pending.device_id.clone(),
            PairedPeerRecord {
                device_id: pending.device_id,
                device_name: pending.device_name,
                platform: pending.platform,
                address,
                pair_token: pair_token.to_string(),
                paired_at: now,
                last_synced_at: None,
                last_sync_summary: None,
            },
        );

        Ok(())
    }

    pub fn unpair(&mut self, peer_id: &str) -> Option<PairedPeerRecord> {
        self.incoming.remove(peer_id);
        self.outgoing.remove(peer_id);
        self.paired.remove(peer_id)
    }

    pub fn get_paired(&self, peer_id: &str) -> Option<&PairedPeerRecord> {
        self.paired.get(peer_id)
    }

    pub fn verify_sync_auth(&self, peer_id: &str, token: &str) -> bool {
        match self.paired.get(peer_id) {
            Some(record) => !token.is_empty() && record.pair_token == token,
            None => false,
        }
    }

    pub fn mark_synced(&mut self, peer_id: &str, synced_at: i64, summary: String) {
        if let Some(record) = self.paired.get_mut(peer_id) {
            record.last_synced_at = Some(synced_at);
            record.last_sync_summary = Some(summary);
        }
    }

    pub fn prune_stale_unpaired(&mut self, now: i64) {
        let paired = &self.paired;
        self.discovered.retain(|id, entry| {
            paired.contains_key(id) || (now - entry.last_seen_at) <= LAN_UNPAIRED_PRUNE_MS
        });
        self.outgoing
            .retain(|_, p| (now - p.created_at) <= LAN_UNPAIRED_PRUNE_MS * 2);
        self.incoming
            .retain(|_, p| (now - p.created_at) <= LAN_UNPAIRED_PRUNE_MS * 2);
    }

    pub fn online_paired_peers(&self, now: i64) -> Vec<PairedPeerRecord> {
        self.paired
            .values()
            .filter(|record| {
                self.discovered
                    .get(&record.device_id)
                    .map(|d| (now - d.last_seen_at) <= LAN_DISCOVERY_TIMEOUT_MS)
                    .unwrap_or(false)
            })
            .cloned()
            .collect()
    }

    pub fn snapshot(&mut self, now: i64) -> LanSyncSnapshot {
        self.prune_stale_unpaired(now);

        let mut peers: Vec<LanPeerInfo> = Vec::new();
        let mut seen_ids = std::collections::HashSet::new();

        for record in self.paired.values() {
            seen_ids.insert(record.device_id.clone());
            let disc = self.discovered.get(&record.device_id);
            let last_seen_at = disc.map(|d| d.last_seen_at).unwrap_or(record.paired_at);
            let online = disc
                .map(|d| (now - d.last_seen_at) <= LAN_DISCOVERY_TIMEOUT_MS)
                .unwrap_or(false);
            let address = disc
                .map(|d| d.address.clone())
                .filter(|a| !a.trim().is_empty())
                .unwrap_or_else(|| record.address.clone());
            peers.push(LanPeerInfo {
                device_id: record.device_id.clone(),
                device_name: record.device_name.clone(),
                platform: record.platform.clone(),
                address,
                status: LanPeerStatus::Paired,
                online,
                pairing_code: None,
                last_seen_at,
                paired_at: Some(record.paired_at),
                last_synced_at: record.last_synced_at,
                last_sync_summary: record.last_sync_summary.clone(),
            });
        }

        for pending in self.incoming.values() {
            if seen_ids.contains(&pending.device_id) {
                continue;
            }
            seen_ids.insert(pending.device_id.clone());
            let last_seen_at = self
                .discovered
                .get(&pending.device_id)
                .map(|d| d.last_seen_at)
                .unwrap_or(pending.created_at);
            peers.push(LanPeerInfo {
                device_id: pending.device_id.clone(),
                device_name: pending.device_name.clone(),
                platform: pending.platform.clone(),
                address: pending.address.clone(),
                status: LanPeerStatus::PairingIncoming,
                online: (now - last_seen_at) <= LAN_DISCOVERY_TIMEOUT_MS,
                pairing_code: Some(pending.pairing_code.clone()),
                last_seen_at,
                paired_at: None,
                last_synced_at: None,
                last_sync_summary: None,
            });
        }

        for pending in self.outgoing.values() {
            if seen_ids.contains(&pending.device_id) {
                continue;
            }
            seen_ids.insert(pending.device_id.clone());
            let last_seen_at = self
                .discovered
                .get(&pending.device_id)
                .map(|d| d.last_seen_at)
                .unwrap_or(pending.created_at);
            peers.push(LanPeerInfo {
                device_id: pending.device_id.clone(),
                device_name: pending.device_name.clone(),
                platform: pending.platform.clone(),
                address: pending.address.clone(),
                status: LanPeerStatus::PairingOutgoing,
                online: (now - last_seen_at) <= LAN_DISCOVERY_TIMEOUT_MS,
                pairing_code: Some(pending.pairing_code.clone()),
                last_seen_at,
                paired_at: None,
                last_synced_at: None,
                last_sync_summary: None,
            });
        }

        for entry in self.discovered.values() {
            if seen_ids.contains(&entry.device_id) {
                continue;
            }
            peers.push(LanPeerInfo {
                device_id: entry.device_id.clone(),
                device_name: entry.device_name.clone(),
                platform: entry.platform.clone(),
                address: entry.address.clone(),
                status: LanPeerStatus::Discovered,
                online: (now - entry.last_seen_at) <= LAN_DISCOVERY_TIMEOUT_MS,
                pairing_code: None,
                last_seen_at: entry.last_seen_at,
                paired_at: None,
                last_synced_at: None,
                last_sync_summary: None,
            });
        }

        peers.sort_by(|a, b| {
            fn rank(s: LanPeerStatus) -> u8 {
                match s {
                    LanPeerStatus::PairingIncoming => 0,
                    LanPeerStatus::Paired => 1,
                    LanPeerStatus::PairingOutgoing => 2,
                    LanPeerStatus::Discovered => 3,
                }
            }
            rank(a.status)
                .cmp(&rank(b.status))
                .then_with(|| b.online.cmp(&a.online))
                .then_with(|| b.last_seen_at.cmp(&a.last_seen_at))
        });

        LanSyncSnapshot {
            discovery_enabled: self.discovery_enabled,
            auto_sync_paired: self.auto_sync_paired,
            local_device: self.local_device.clone(),
            peers,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_identity(id: &str, name: &str, port: u16) -> LanDeviceIdentity {
        LanDeviceIdentity {
            device_id: id.into(),
            device_name: name.into(),
            platform: "windows".into(),
            sync_port: port,
            local_ip: "192.168.1.10".into(),
        }
    }

    #[test]
    fn discovered_peer_cannot_sync_before_pairing() {
        let now = 1_000_000;
        let mut mgr = LanPairingManager::new(
            make_identity("dev-win", "Desktop", 47921),
            true,
            true,
            vec![],
        );

        mgr.record_discovered(
            "dev-android".into(),
            "Pixel".into(),
            "android".into(),
            "192.168.1.22:47921".into(),
            now,
        );

        assert!(!mgr.verify_sync_auth("dev-android", ""));
        assert!(!mgr.verify_sync_auth("dev-android", "any-token"));
        assert!(mgr.online_paired_peers(now).is_empty());

        let snap = mgr.snapshot(now);
        assert_eq!(snap.peers.len(), 1);
        assert_eq!(snap.peers[0].status, LanPeerStatus::Discovered);
    }

    #[test]
    fn explicit_pairing_handshake_authorizes_sync_and_unpair_revokes() {
        let now = 2_000_000;
        let mut win = LanPairingManager::new(
            make_identity("dev-win", "Desktop", 47921),
            true,
            false,
            vec![],
        );
        let mut phone = LanPairingManager::new(
            make_identity("dev-android", "Phone", 47921),
            true,
            false,
            vec![],
        );

        win.record_discovered(
            "dev-android".into(),
            "Phone".into(),
            "android".into(),
            "192.168.1.22:47921".into(),
            now,
        );
        let (_addr, code, challenge) = win.start_outgoing_pairing("dev-android", now).unwrap();

        phone.receive_pair_request(
            "dev-win".into(),
            "Desktop".into(),
            "windows".into(),
            "192.168.1.10:47921".into(),
            code,
            challenge,
            now + 100,
        );
        let (_win_addr, token) = phone.approve_incoming_pairing("dev-win", now + 200).unwrap();

        win.complete_outgoing_pairing("dev-android", &token, now + 300)
            .unwrap();

        assert!(win.verify_sync_auth("dev-android", &token));
        assert!(phone.verify_sync_auth("dev-win", &token));
        assert!(!win.verify_sync_auth("dev-android", "wrong-token"));
        assert_eq!(win.online_paired_peers(now + 400).len(), 1);

        win.unpair("dev-android");
        assert!(!win.verify_sync_auth("dev-android", &token));
        assert!(win.online_paired_peers(now + 500).is_empty());
    }

    #[test]
    fn rejecting_pair_request_leaves_peer_unpaired() {
        let now = 3_000_000;
        let mut phone = LanPairingManager::new(
            make_identity("dev-android", "Phone", 47921),
            true,
            false,
            vec![],
        );

        phone.receive_pair_request(
            "dev-win".into(),
            "Desktop".into(),
            "windows".into(),
            "192.168.1.10:47921".into(),
            "123456".into(),
            "challenge".into(),
            now,
        );
        assert_eq!(phone.snapshot(now).peers[0].status, LanPeerStatus::PairingIncoming);

        let rejected = phone.reject_or_cancel_pairing("dev-win");
        assert_eq!(rejected.as_deref(), Some("192.168.1.10:47921"));
        assert!(!phone.verify_sync_auth("dev-win", "anything"));
        assert_eq!(
            phone.snapshot(now + 10).peers[0].status,
            LanPeerStatus::Discovered
        );
    }
}
