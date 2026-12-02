use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use mellowlight_core_types::{
    ConsistencyWorkflowConfig, CoreResult, MediaStatus, ModelTierRoutingConfig,
};
use mellowlight_gateway::RateLimiterRegistry;
use mellowlight_media_pipeline::{
    ImageGenProvider, MediaJobEvent, MediaPipeline, MediaPipelineHandle, MockPvComposer,
    SimplePromptRefiner,
};
use mellowlight_storage::{open_default_vault, Database, EncryptedVaultStore, SecretStore};
use tokio::sync::{oneshot, Mutex};

use crate::lan_sync::LanSyncService;

pub fn provider_secret_key(provider_id: &str) -> String {
    format!("provider_api_key_{provider_id}")
}

pub fn media_provider_secret_key(provider_id: &str) -> String {
    format!("media_provider_api_key_{provider_id}")
}

fn escape_xml_attr(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Offline-safe local scene illustration generator producing clean SVG data URIs
/// for immediate display inside Tauri WebView on Windows and Android.
#[derive(Debug, Default, Clone)]
pub struct LocalSceneImageGenProvider;

#[async_trait]
impl ImageGenProvider for LocalSceneImageGenProvider {
    async fn generate_image(
        &self,
        prompt: &str,
        reference_images: &[String],
        _job_id: &str,
    ) -> CoreResult<String> {
        let short_label: String = prompt
            .replace('&', " ")
            .replace('<', " ")
            .replace('>', " ")
            .chars()
            .take(34)
            .collect();

        let (badge_text, ref_card) = if let Some(first_ref) = reference_images.first() {
            let escaped_href = escape_xml_attr(first_ref);
            let badge = format!("已接入参考图 ({}张)", reference_images.len());
            let card = format!(
                r##"  <g>
    <rect x="64" y="54" width="136" height="136" rx="14" fill="#0f172a" fill-opacity="0.82" stroke="#5eead4" stroke-opacity="0.6" stroke-width="2"/>
    <image href="{escaped_href}" x="72" y="62" width="120" height="120" preserveAspectRatio="xMidYMid slice"/>
  </g>"##
            );
            (badge, card)
        } else {
            ("文生图 · 未使用参考图".to_string(), String::new())
        };

        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 800 480">
  <defs>
    <linearGradient id="bg" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#0f172a"/>
      <stop offset="55%" stop-color="#134e4a"/>
      <stop offset="100%" stop-color="#0d9488"/>
    </linearGradient>
    <radialGradient id="glow" cx="50%" cy="42%" r="45%">
      <stop offset="0%" stop-color="#99f6e4" stop-opacity="0.45"/>
      <stop offset="100%" stop-color="#0d9488" stop-opacity="0"/>
    </radialGradient>
  </defs>
  <rect width="800" height="480" fill="url(#bg)"/>
  <circle cx="400" cy="200" r="190" fill="url(#glow)"/>
  <path d="M0 365 Q210 315 415 360 T800 345 L800 480 L0 480 Z" fill="#042f2e" opacity="0.65"/>
  <circle cx="585" cy="120" r="46" fill="#ccfbf1" opacity="0.82"/>
{ref_card}
  <rect x="524" y="48" width="212" height="36" rx="18" fill="#042f2e" fill-opacity="0.86" stroke="#5eead4" stroke-opacity="0.5"/>
  <text x="630" y="71" text-anchor="middle" fill="#ccfbf1" font-family="sans-serif" font-size="13" font-weight="600">{badge_text}</text>
  <rect x="64" y="330" width="672" height="100" rx="16" fill="#0f172a" fill-opacity="0.72" stroke="#5eead4" stroke-opacity="0.35"/>
  <text x="92" y="372" fill="#ccfbf1" font-family="sans-serif" font-size="20" font-weight="600">柔光 · 剧情场景插画</text>
  <text x="92" y="404" fill="#99f6e4" font-family="sans-serif" font-size="14">{short_label}</text>
</svg>"##
        );

        Ok(format!("data:image/svg+xml;utf8,{}", url_encode_svg(&svg)))
    }
}

fn url_encode_svg(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for byte in input.as_bytes() {
        match *byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char);
            }
            b' ' => out.push_str("%20"),
            other => {
                out.push('%');
                out.push_str(&format!("{other:02X}"));
            }
        }
    }
    out
}

#[derive(Clone)]
pub struct AppState {
    pub db: Database,
    pub vault: Arc<EncryptedVaultStore>,
    pub secrets: Arc<dyn SecretStore>,
    pub consistency: Arc<RwLock<ConsistencyWorkflowConfig>>,
    pub consistency_path: Option<PathBuf>,
    pub model_tiers: Arc<RwLock<ModelTierRoutingConfig>>,
    pub model_tiers_path: Option<PathBuf>,
    pub rate_limiters: RateLimiterRegistry,
    pub media_pipeline: MediaPipelineHandle,
    pub pending_media: Arc<Mutex<HashMap<String, oneshot::Sender<MediaJobEvent>>>>,
    pub lan_sync: Arc<LanSyncService>,
}

impl AppState {
    pub async fn init(db_url: &str, app_data_dir: Option<PathBuf>) -> CoreResult<Self> {
        let db = Database::connect(db_url).await?;
        let vault = match &app_data_dir {
            Some(dir) => open_default_vault(dir.join("secrets.mlvault"))?,
            None => Arc::new(EncryptedVaultStore::in_memory()),
        };
        let secrets: Arc<dyn SecretStore> = Arc::clone(&vault) as Arc<dyn SecretStore>;

        let consistency_path = app_data_dir.as_ref().map(|dir| dir.join("consistency.json"));
        let initial_consistency = consistency_path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|raw| serde_json::from_str::<ConsistencyWorkflowConfig>(&raw).ok())
            .unwrap_or_default();
        let consistency = Arc::new(RwLock::new(initial_consistency));

        let model_tiers_path = app_data_dir.as_ref().map(|dir| dir.join("model_tiers.json"));
        let initial_model_tiers = model_tiers_path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|raw| serde_json::from_str::<ModelTierRoutingConfig>(&raw).ok())
            .unwrap_or_default();
        let model_tiers = Arc::new(RwLock::new(initial_model_tiers));

        let (media_pipeline, mut rx) = MediaPipeline::spawn(
            16,
            Arc::new(SimplePromptRefiner),
            Arc::new(LocalSceneImageGenProvider),
            Arc::new(MockPvComposer),
        );

        let pending_media: Arc<Mutex<HashMap<String, oneshot::Sender<MediaJobEvent>>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let pending_clone = Arc::clone(&pending_media);

        tokio::spawn(async move {
            while let Some(event) = rx.recv().await {
                if matches!(event.status, MediaStatus::Ready | MediaStatus::Failed) {
                    let tx = {
                        let mut guard = pending_clone.lock().await;
                        guard.remove(&event.job_id)
                    };
                    if let Some(tx) = tx {
                        let _ = tx.send(event);
                    }
                }
            }
        });

        let lan_sync = LanSyncService::start(db.clone(), app_data_dir).await;

        let state = Self {
            db,
            vault,
            secrets,
            consistency,
            consistency_path,
            model_tiers,
            model_tiers_path,
            rate_limiters: RateLimiterRegistry::new(),
            media_pipeline,
            pending_media,
            lan_sync,
        };
        Ok(state)
    }
}
