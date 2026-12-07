use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use mellowlight_core_types::{
    CharacterCard, CoreError, CoreResult, MemoryEntry, Message, MessageBranch, Session, WorldBook,
};
use mellowlight_storage::Database;
use mellowlight_sync_engine::{
    LanDeviceIdentity, LanPairingManager, LanSyncPersistedState, LanSyncResult, LanSyncSnapshot,
};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use uuid::Uuid;

pub const LAN_DISCOVERY_PORT: u16 = 47920;
pub const LAN_SYNC_DEFAULT_PORT: u16 = 47921;
const LAN_BEACON_MAGIC: &str = "mellowlight-lan-v1";
const MAX_RPC_LINE_BYTES: usize = 32 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LanDiscoveryBeacon {
    magic: String,
    device_id: String,
    device_name: String,
    platform: String,
    sync_port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SyncDataBundle {
    #[serde(default)]
    pub world_books: Vec<SyncedWorldBook>,
    pub characters: Vec<CharacterCard>,
    pub sessions: Vec<Session>,
    pub messages: Vec<Message>,
    pub memories: Vec<MemoryEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SyncedWorldBook {
    pub book: WorldBook,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum LanRpcRequest {
    Probe,
    PairRequest {
        device: LanDeviceIdentity,
        pairing_code: String,
        challenge_token: String,
    },
    PairDecision {
        device_id: String,
        accepted: bool,
        pair_token: Option<String>,
    },
    UnpairNotice {
        device_id: String,
        pair_token: String,
    },
    SyncExchange {
        device_id: String,
        pair_token: String,
        bundle: SyncDataBundle,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum LanRpcResponse {
    ProbeAck { device: LanDeviceIdentity },
    PairPending,
    Ack,
    SyncExchangeAck { bundle: SyncDataBundle },
    Error { message: String },
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn current_platform_name() -> &'static str {
    if cfg!(target_os = "android") {
        "android"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "ios") {
        "ios"
    } else {
        "linux"
    }
}

fn default_device_name() -> String {
    let host = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    match host {
        Some(h) => h,
        None if cfg!(target_os = "android") => "Android 设备".to_string(),
        None => "柔光设备".to_string(),
    }
}

fn detect_local_ip() -> String {
    if let Ok(sock) = std::net::UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("192.168.1.1:80").is_ok() || sock.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = sock.local_addr() {
                if !addr.ip().is_unspecified() && !addr.ip().is_loopback() {
                    return addr.ip().to_string();
                }
            }
        }
    }
    "127.0.0.1".to_string()
}

fn normalize_peer_address(raw: &str) -> CoreResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(CoreError::InvalidInput("请输入设备 IP 地址".into()));
    }
    if let Ok(sock) = trimmed.parse::<SocketAddr>() {
        return Ok(sock.to_string());
    }
    if let Ok(ip) = trimmed.parse::<IpAddr>() {
        return Ok(SocketAddr::new(ip, LAN_SYNC_DEFAULT_PORT).to_string());
    }
    if trimmed.contains(':') {
        return Ok(trimmed.to_string());
    }
    Ok(format!("{trimmed}:{LAN_SYNC_DEFAULT_PORT}"))
}

pub struct LanSyncService {
    db: Database,
    state_path: Option<PathBuf>,
    manager: Arc<RwLock<LanPairingManager>>,
}

impl LanSyncService {
    pub async fn start(db: Database, app_data_dir: Option<PathBuf>) -> Arc<Self> {
        let state_path = app_data_dir.map(|dir| dir.join("lan_sync.json"));
        let persisted = state_path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|raw| serde_json::from_str::<LanSyncPersistedState>(&raw).ok());

        let listener = match TcpListener::bind(("0.0.0.0", LAN_SYNC_DEFAULT_PORT)).await {
            Ok(l) => Some(l),
            Err(_) => TcpListener::bind(("0.0.0.0", 0)).await.ok(),
        };
        let sync_port = listener
            .as_ref()
            .and_then(|l| l.local_addr().ok())
            .map(|a| a.port())
            .unwrap_or(LAN_SYNC_DEFAULT_PORT);

        let local_ip = detect_local_ip();
        let (device_id, device_name, discovery_enabled, auto_sync_paired, paired_peers) =
            match persisted {
                Some(p) => (
                    if p.device_id.trim().is_empty() {
                        format!("dev-{}", Uuid::new_v4())
                    } else {
                        p.device_id
                    },
                    if p.device_name.trim().is_empty() {
                        default_device_name()
                    } else {
                        p.device_name
                    },
                    p.discovery_enabled,
                    p.auto_sync_paired,
                    p.paired_peers,
                ),
                None => (
                    format!("dev-{}", Uuid::new_v4()),
                    default_device_name(),
                    true,
                    false,
                    Vec::new(),
                ),
            };

        let local_device = LanDeviceIdentity {
            device_id,
            device_name,
            platform: current_platform_name().to_string(),
            sync_port,
            local_ip,
        };

        let manager = Arc::new(RwLock::new(LanPairingManager::new(
            local_device,
            discovery_enabled,
            auto_sync_paired,
            paired_peers,
        )));

        let service = Arc::new(Self {
            db,
            state_path,
            manager,
        });
        service.persist();

        if let Some(listener) = listener {
            let svc = Arc::clone(&service);
            tokio::spawn(async move {
                svc.run_tcp_server(listener).await;
            });
        }

        {
            let svc = Arc::clone(&service);
            tokio::spawn(async move {
                svc.run_udp_discovery().await;
            });
        }

        {
            let svc = Arc::clone(&service);
            tokio::spawn(async move {
                svc.run_paired_autosync_loop().await;
            });
        }

        service
    }

    fn persist(&self) {
        let Some(path) = &self.state_path else {
            return;
        };
        let state = match self.manager.read() {
            Ok(guard) => guard.to_persisted_state(),
            Err(_) => return,
        };
        if let Ok(json) = serde_json::to_string_pretty(&state) {
            let _ = std::fs::write(path, json);
        }
    }

    pub fn snapshot(&self) -> CoreResult<LanSyncSnapshot> {
        let mut guard = self
            .manager
            .write()
            .map_err(|_| CoreError::Sync("LAN pairing manager lock poisoned".into()))?;
        guard.local_device.local_ip = detect_local_ip();
        Ok(guard.snapshot(now_ms()))
    }

    pub async fn set_config(
        &self,
        discovery_enabled: bool,
        auto_sync_paired: bool,
        device_name: Option<String>,
    ) -> CoreResult<LanSyncSnapshot> {
        let should_broadcast = {
            let mut guard = self
                .manager
                .write()
                .map_err(|_| CoreError::Sync("LAN pairing manager lock poisoned".into()))?;
            guard.discovery_enabled = discovery_enabled;
            guard.auto_sync_paired = auto_sync_paired;
            if let Some(name) = device_name {
                let trimmed = name.trim();
                if !trimmed.is_empty() {
                    guard.local_device.device_name = trimmed.to_string();
                }
            }
            discovery_enabled
        };
        self.persist();
        if should_broadcast {
            let _ = self.broadcast_beacon_once().await;
        }
        self.snapshot()
    }

    pub async fn scan_now(&self) -> CoreResult<LanSyncSnapshot> {
        let _ = self.broadcast_beacon_once().await;
        self.snapshot()
    }

    pub async fn add_manual_peer(&self, address: String) -> CoreResult<LanSyncSnapshot> {
        let normalized = normalize_peer_address(&address)?;
        let resp = Self::send_rpc(&normalized, &LanRpcRequest::Probe, Duration::from_secs(4)).await?;
        let device = match resp {
            LanRpcResponse::ProbeAck { device } => device,
            LanRpcResponse::Error { message } => return Err(CoreError::Sync(message)),
            _ => return Err(CoreError::Sync("对端返回了意外的握手响应".into())),
        };

        {
            let mut guard = self
                .manager
                .write()
                .map_err(|_| CoreError::Sync("LAN pairing manager lock poisoned".into()))?;
            if device.device_id == guard.local_device.device_id {
                return Err(CoreError::InvalidInput("不能添加本机设备".into()));
            }
            guard.add_manual_peer(
                device.device_id,
                device.device_name,
                device.platform,
                normalized,
                now_ms(),
            );
        }
        self.persist();
        self.snapshot()
    }

    pub async fn request_pair(&self, peer_id: String) -> CoreResult<LanSyncSnapshot> {
        let (address, pairing_code, challenge_token, local_device) = {
            let mut guard = self
                .manager
                .write()
                .map_err(|_| CoreError::Sync("LAN pairing manager lock poisoned".into()))?;
            let (addr, code, challenge) = guard.start_outgoing_pairing(&peer_id, now_ms())?;
            (addr, code, challenge, guard.local_device.clone())
        };

        let resp = Self::send_rpc(
            &address,
            &LanRpcRequest::PairRequest {
                device: local_device,
                pairing_code,
                challenge_token,
            },
            Duration::from_secs(5),
        )
        .await;

        if let Err(err) = resp {
            if let Ok(mut guard) = self.manager.write() {
                guard.reject_or_cancel_pairing(&peer_id);
            }
            return Err(err);
        }
        if let Ok(LanRpcResponse::Error { message }) = resp {
            if let Ok(mut guard) = self.manager.write() {
                guard.reject_or_cancel_pairing(&peer_id);
            }
            return Err(CoreError::Sync(message));
        }

        self.snapshot()
    }

    pub async fn respond_pair(
        &self,
        peer_id: String,
        accept: bool,
    ) -> CoreResult<LanSyncSnapshot> {
        let local_id = {
            let guard = self
                .manager
                .read()
                .map_err(|_| CoreError::Sync("LAN pairing manager lock poisoned".into()))?;
            guard.local_device.device_id.clone()
        };

        if accept {
            let (address, pair_token) = {
                let mut guard = self
                    .manager
                    .write()
                    .map_err(|_| CoreError::Sync("LAN pairing manager lock poisoned".into()))?;
                guard.approve_incoming_pairing(&peer_id, now_ms())?
            };
            self.persist();

            if let Err(err) = Self::send_rpc(
                &address,
                &LanRpcRequest::PairDecision {
                    device_id: local_id,
                    accepted: true,
                    pair_token: Some(pair_token),
                },
                Duration::from_secs(5),
            )
            .await
            {
                if let Ok(mut guard) = self.manager.write() {
                    guard.unpair(&peer_id);
                }
                self.persist();
                return Err(err);
            }
        } else {
            let address = {
                let mut guard = self
                    .manager
                    .write()
                    .map_err(|_| CoreError::Sync("LAN pairing manager lock poisoned".into()))?;
                guard.reject_or_cancel_pairing(&peer_id)
            };
            if let Some(addr) = address {
                let _ = Self::send_rpc(
                    &addr,
                    &LanRpcRequest::PairDecision {
                        device_id: local_id,
                        accepted: false,
                        pair_token: None,
                    },
                    Duration::from_secs(4),
                )
                .await;
            }
        }

        self.snapshot()
    }

    pub async fn unpair(&self, peer_id: String) -> CoreResult<LanSyncSnapshot> {
        let (removed, local_id) = {
            let mut guard = self
                .manager
                .write()
                .map_err(|_| CoreError::Sync("LAN pairing manager lock poisoned".into()))?;
            let removed = guard.unpair(&peer_id);
            (removed, guard.local_device.device_id.clone())
        };
        self.persist();

        if let Some(record) = removed {
            let _ = Self::send_rpc(
                &record.address,
                &LanRpcRequest::UnpairNotice {
                    device_id: local_id,
                    pair_token: record.pair_token,
                },
                Duration::from_secs(3),
            )
            .await;
        }

        self.snapshot()
    }

    pub async fn sync_with_peer(&self, peer_id: String) -> CoreResult<LanSyncResult> {
        let (record, local_id) = {
            let guard = self
                .manager
                .read()
                .map_err(|_| CoreError::Sync("LAN pairing manager lock poisoned".into()))?;
            let record = guard.get_paired(&peer_id).cloned().ok_or_else(|| {
                CoreError::InvalidInput("该设备尚未完成配对，请先配对连接后再同步".into())
            })?;
            (record, guard.local_device.device_id.clone())
        };

        let local_bundle = self.export_bundle().await?;
        let resp = Self::send_rpc(
            &record.address,
            &LanRpcRequest::SyncExchange {
                device_id: local_id,
                pair_token: record.pair_token.clone(),
                bundle: local_bundle,
            },
            Duration::from_secs(20),
        )
        .await?;

        let remote_bundle = match resp {
            LanRpcResponse::SyncExchangeAck { bundle } => bundle,
            LanRpcResponse::Error { message } => return Err(CoreError::Sync(message)),
            _ => return Err(CoreError::Sync("对端返回了意外的同步响应".into())),
        };

        let (books_m, chars_m, sess_m, msgs_m, mems_m) =
            self.merge_bundle(remote_bundle).await?;
        let synced_at = now_ms();
        let summary = format!(
            "已同步：世界书 {} · 角色 {} · 会话 {} · 消息 {} · 记忆 {}",
            books_m, chars_m, sess_m, msgs_m, mems_m
        );

        {
            let mut guard = self
                .manager
                .write()
                .map_err(|_| CoreError::Sync("LAN pairing manager lock poisoned".into()))?;
            guard.mark_synced(&peer_id, synced_at, summary.clone());
        }
        self.persist();

        Ok(LanSyncResult {
            peer_id,
            peer_name: record.device_name,
            characters_merged: chars_m,
            sessions_merged: sess_m,
            messages_merged: msgs_m,
            memories_merged: mems_m,
            synced_at,
            summary,
        })
    }

    async fn export_bundle(&self) -> CoreResult<SyncDataBundle> {
        let characters = self.db.list_characters().await?;
        let sessions = self.db.list_sessions().await?;
        let mut messages = Vec::new();
        let mut memories = Vec::new();

        for sess in &sessions {
            messages.extend(self.db.list_messages(&sess.id).await?);
            memories.extend(self.db.list_memories(&sess.id, None).await?);
        }

        let world_books = self
            .db
            .list_world_book_records()
            .await?
            .into_iter()
            .map(|record| SyncedWorldBook {
                book: record.book,
                updated_at: record.updated_at,
            })
            .collect();

        Ok(SyncDataBundle {
            world_books,
            characters,
            sessions,
            messages,
            memories,
        })
    }

    async fn merge_bundle(
        &self,
        bundle: SyncDataBundle,
    ) -> CoreResult<(usize, usize, usize, usize, usize)> {
        let mut books_merged = 0;
        let mut chars_merged = 0;
        let mut sess_merged = 0;
        let mut msgs_merged = 0;
        let mut mems_merged = 0;

        for record in bundle.world_books {
            if self
                .db
                .upsert_world_book_if_newer(&record.book, record.updated_at)
                .await?
            {
                books_merged += 1;
            }
        }

        for card in bundle.characters {
            let should_write = match self.db.get_character(&card.id).await? {
                None => true,
                Some(existing) => card.updated_at > existing.updated_at,
            };
            if should_write {
                self.db.upsert_character(&card).await?;
                chars_merged += 1;
            }
        }

        for sess in bundle.sessions {
            let should_write = match self.db.get_session(&sess.id).await? {
                None => true,
                Some(existing) => sess.updated_at > existing.updated_at,
            };
            if should_write {
                self.db.create_session(&sess).await?;
                sess_merged += 1;
            }
        }

        for incoming_msg in bundle.messages {
            match self.db.get_message(&incoming_msg.id).await? {
                None => {
                    self.db.insert_message(&incoming_msg).await?;
                    msgs_merged += 1;
                }
                Some(mut existing) => {
                    let mut seen_ids: HashSet<String> =
                        existing.branches.iter().map(|b| b.id.clone()).collect();
                    let mut changed = false;
                    for branch in incoming_msg.branches {
                        if seen_ids.insert(branch.id.clone()) {
                            existing.branches.push(branch);
                            changed = true;
                        }
                    }
                    if changed {
                        existing.branches.sort_by(|a: &MessageBranch, b: &MessageBranch| {
                            a.created_at
                                .cmp(&b.created_at)
                                .then_with(|| a.id.cmp(&b.id))
                        });
                        if existing.active_branch >= existing.branches.len() {
                            existing.active_branch = existing.branches.len().saturating_sub(1);
                        }
                        self.db.insert_message(&existing).await?;
                        msgs_merged += 1;
                    }
                }
            }
        }

        for mem in bundle.memories {
            let existing_list = self.db.list_memories(&mem.session_id, None).await?;
            let should_write = match existing_list.into_iter().find(|e| e.id == mem.id) {
                None => true,
                Some(existing) => mem.updated_at > existing.updated_at,
            };
            if should_write {
                self.db.upsert_memory(&mem).await?;
                mems_merged += 1;
            }
        }

        Ok((
            books_merged,
            chars_merged,
            sess_merged,
            msgs_merged,
            mems_merged,
        ))
    }

    async fn send_rpc(
        address: &str,
        req: &LanRpcRequest,
        timeout: Duration,
    ) -> CoreResult<LanRpcResponse> {
        let stream = tokio::time::timeout(timeout, TcpStream::connect(address))
            .await
            .map_err(|_| CoreError::Sync(format!("连接设备 {address} 超时")))?
            .map_err(|e| CoreError::Sync(format!("无法连接设备 {address}: {e}")))?;

        let (reader, mut writer) = stream.into_split();
        let mut line = serde_json::to_string(req)?;
        line.push('\n');

        tokio::time::timeout(timeout, writer.write_all(line.as_bytes()))
            .await
            .map_err(|_| CoreError::Sync("发送同步请求超时".into()))?
            .map_err(|e| CoreError::Sync(format!("发送请求失败: {e}")))?;

        let mut buf_reader = BufReader::new(reader);
        let mut resp_line = String::new();
        let bytes = tokio::time::timeout(timeout, buf_reader.read_line(&mut resp_line))
            .await
            .map_err(|_| CoreError::Sync("等待对端响应超时".into()))?
            .map_err(|e| CoreError::Sync(format!("读取响应失败: {e}")))?;

        if bytes == 0 || resp_line.len() > MAX_RPC_LINE_BYTES {
            return Err(CoreError::Sync("对端关闭连接或响应过大".into()));
        }

        serde_json::from_str::<LanRpcResponse>(resp_line.trim())
            .map_err(|e| CoreError::Sync(format!("解析对端响应失败: {e}")))
    }

    async fn run_tcp_server(self: Arc<Self>, listener: TcpListener) {
        loop {
            match listener.accept().await {
                Ok((stream, peer_addr)) => {
                    let svc = Arc::clone(&self);
                    tokio::spawn(async move {
                        let _ = svc.handle_tcp_client(stream, peer_addr).await;
                    });
                }
                Err(_) => {
                    tokio::time::sleep(Duration::from_millis(200)).await;
                }
            }
        }
    }

    async fn handle_tcp_client(
        &self,
        stream: TcpStream,
        peer_addr: SocketAddr,
    ) -> CoreResult<()> {
        let (reader, mut writer) = stream.into_split();
        let mut buf_reader = BufReader::new(reader);
        let mut line = String::new();

        let bytes = tokio::time::timeout(Duration::from_secs(20), buf_reader.read_line(&mut line))
            .await
            .map_err(|_| CoreError::Sync("读取局域网请求超时".into()))?
            .map_err(|e| CoreError::Sync(e.to_string()))?;

        if bytes == 0 || line.len() > MAX_RPC_LINE_BYTES {
            return Ok(());
        }

        let resp = match serde_json::from_str::<LanRpcRequest>(line.trim()) {
            Ok(req) => self.dispatch_rpc(req, peer_addr).await,
            Err(err) => LanRpcResponse::Error {
                message: format!("无效的局域网同步报文: {err}"),
            },
        };

        let mut out = serde_json::to_string(&resp)?;
        out.push('\n');
        writer
            .write_all(out.as_bytes())
            .await
            .map_err(|e| CoreError::Sync(e.to_string()))?;
        Ok(())
    }

    async fn dispatch_rpc(&self, req: LanRpcRequest, peer_addr: SocketAddr) -> LanRpcResponse {
        match req {
            LanRpcRequest::Probe => {
                let Ok(guard) = self.manager.read() else {
                    return LanRpcResponse::Error {
                        message: "设备状态锁定失败".into(),
                    };
                };
                let mut device = guard.local_device.clone();
                device.local_ip = detect_local_ip();
                LanRpcResponse::ProbeAck { device }
            }
            LanRpcRequest::PairRequest {
                device,
                pairing_code,
                challenge_token,
            } => {
                let remote_addr = SocketAddr::new(peer_addr.ip(), device.sync_port).to_string();
                {
                    let Ok(mut guard) = self.manager.write() else {
                        return LanRpcResponse::Error {
                            message: "设备状态锁定失败".into(),
                        };
                    };
                    guard.receive_pair_request(
                        device.device_id,
                        device.device_name,
                        device.platform,
                        remote_addr,
                        pairing_code,
                        challenge_token,
                        now_ms(),
                    );
                }
                LanRpcResponse::PairPending
            }
            LanRpcRequest::PairDecision {
                device_id,
                accepted,
                pair_token,
            } => {
                let result = {
                    let Ok(mut guard) = self.manager.write() else {
                        return LanRpcResponse::Error {
                            message: "设备状态锁定失败".into(),
                        };
                    };
                    if accepted {
                        match pair_token {
                            Some(tok) => guard.complete_outgoing_pairing(&device_id, &tok, now_ms()),
                            None => Err(CoreError::InvalidInput("缺少配对凭证".into())),
                        }
                    } else {
                        guard.reject_or_cancel_pairing(&device_id);
                        Ok(())
                    }
                };
                self.persist();
                match result {
                    Ok(()) => LanRpcResponse::Ack,
                    Err(e) => LanRpcResponse::Error {
                        message: e.to_string(),
                    },
                }
            }
            LanRpcRequest::UnpairNotice {
                device_id,
                pair_token,
            } => {
                {
                    let Ok(mut guard) = self.manager.write() else {
                        return LanRpcResponse::Error {
                            message: "设备状态锁定失败".into(),
                        };
                    };
                    if guard.verify_sync_auth(&device_id, &pair_token) {
                        guard.unpair(&device_id);
                    }
                }
                self.persist();
                LanRpcResponse::Ack
            }
            LanRpcRequest::SyncExchange {
                device_id,
                pair_token,
                bundle,
            } => {
                // Strictly refuse sync unless peer is explicitly paired and token matches
                let authorized = self
                    .manager
                    .read()
                    .map(|g| g.verify_sync_auth(&device_id, &pair_token))
                    .unwrap_or(false);

                if !authorized {
                    return LanRpcResponse::Error {
                        message: "设备尚未配对或配对凭证无效，拒绝同步".into(),
                    };
                }

                let local_bundle = match self.export_bundle().await {
                    Ok(b) => b,
                    Err(e) => {
                        return LanRpcResponse::Error {
                            message: format!("导出本地数据失败: {e}"),
                        };
                    }
                };

                match self.merge_bundle(bundle).await {
                    Ok((books_m, chars_m, sess_m, msgs_m, mems_m)) => {
                        let summary = format!(
                            "收到同步：世界书 {} · 角色 {} · 会话 {} · 消息 {} · 记忆 {}",
                            books_m, chars_m, sess_m, msgs_m, mems_m
                        );
                        if let Ok(mut guard) = self.manager.write() {
                            guard.mark_synced(&device_id, now_ms(), summary);
                        }
                        self.persist();
                        LanRpcResponse::SyncExchangeAck {
                            bundle: local_bundle,
                        }
                    }
                    Err(e) => LanRpcResponse::Error {
                        message: format!("合并远端数据失败: {e}"),
                    },
                }
            }
        }
    }

    async fn broadcast_beacon_once(&self) -> CoreResult<()> {
        let beacon = {
            let guard = self
                .manager
                .read()
                .map_err(|_| CoreError::Sync("LAN pairing manager lock poisoned".into()))?;
            if !guard.discovery_enabled {
                return Ok(());
            }
            LanDiscoveryBeacon {
                magic: LAN_BEACON_MAGIC.to_string(),
                device_id: guard.local_device.device_id.clone(),
                device_name: guard.local_device.device_name.clone(),
                platform: guard.local_device.platform.clone(),
                sync_port: guard.local_device.sync_port,
            }
        };

        let payload = serde_json::to_vec(&beacon)?;
        let sock = UdpSocket::bind("0.0.0.0:0")
            .await
            .map_err(|e| CoreError::Sync(e.to_string()))?;
        sock.set_broadcast(true)
            .map_err(|e| CoreError::Sync(e.to_string()))?;
        let target = SocketAddr::new(IpAddr::V4(Ipv4Addr::BROADCAST), LAN_DISCOVERY_PORT);
        let _ = sock.send_to(&payload, target).await;
        Ok(())
    }

    async fn run_udp_discovery(self: Arc<Self>) {
        let sock = match UdpSocket::bind(("0.0.0.0", LAN_DISCOVERY_PORT)).await {
            Ok(s) => s,
            Err(_) => match UdpSocket::bind("0.0.0.0:0").await {
                Ok(s) => s,
                Err(_) => return,
            },
        };
        let _ = sock.set_broadcast(true);

        let mut buf = vec![0_u8; 4096];
        let mut interval = tokio::time::interval(Duration::from_secs(5));
        let target = SocketAddr::new(IpAddr::V4(Ipv4Addr::BROADCAST), LAN_DISCOVERY_PORT);

        loop {
            tokio::select! {
                _ = interval.tick() => {
                    let maybe_beacon = self.manager.read().ok().and_then(|guard| {
                        if !guard.discovery_enabled {
                            return None;
                        }
                        Some(LanDiscoveryBeacon {
                            magic: LAN_BEACON_MAGIC.to_string(),
                            device_id: guard.local_device.device_id.clone(),
                            device_name: guard.local_device.device_name.clone(),
                            platform: guard.local_device.platform.clone(),
                            sync_port: guard.local_device.sync_port,
                        })
                    });
                    if let Some(beacon) = maybe_beacon {
                        if let Ok(bytes) = serde_json::to_vec(&beacon) {
                            let _ = sock.send_to(&bytes, target).await;
                        }
                    }
                }
                recv = sock.recv_from(&mut buf) => {
                    if let Ok((len, src_addr)) = recv {
                        if let Ok(beacon) = serde_json::from_slice::<LanDiscoveryBeacon>(&buf[..len]) {
                            if beacon.magic == LAN_BEACON_MAGIC {
                                if let Ok(mut guard) = self.manager.write() {
                                    if guard.discovery_enabled {
                                        let addr = SocketAddr::new(src_addr.ip(), beacon.sync_port).to_string();
                                        // Only record discovered peer; NEVER auto-pair or auto-sync.
                                        guard.record_discovered(
                                            beacon.device_id,
                                            beacon.device_name,
                                            beacon.platform,
                                            addr,
                                            now_ms(),
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    async fn run_paired_autosync_loop(self: Arc<Self>) {
        let mut interval = tokio::time::interval(Duration::from_secs(30));
        loop {
            interval.tick().await;
            let targets = {
                let Ok(guard) = self.manager.read() else {
                    continue;
                };
                if !guard.discovery_enabled || !guard.auto_sync_paired {
                    continue;
                }
                guard.online_paired_peers(now_ms())
            };

            for peer in targets {
                let _ = self.sync_with_peer(peer.device_id).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_sync_bundle_defaults_missing_world_books() {
        let bundle: SyncDataBundle = serde_json::from_str(
            r#"{"characters":[],"sessions":[],"messages":[],"memories":[]}"#,
        )
        .unwrap();
        assert!(bundle.world_books.is_empty());
    }

    #[test]
    fn synced_world_book_serializes_its_own_timestamp() {
        let record = SyncedWorldBook {
            book: WorldBook {
                id: "book-1".into(),
                title: "Lore".into(),
                entries: vec![],
            },
            updated_at: 42,
        };
        let json = serde_json::to_string(&record).unwrap();
        assert!(json.contains("\"updatedAt\":42"));
    }
}
