use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use mellowlight_core_types::{
    CharacterCard, ConsistencyWorkflowConfig, CoreResult, MediaAttachment, MediaCapability,
    MediaKind, MediaProviderConfig, MediaProviderKind, MediaStatus, Message, MessageBranch,
    MessageRole, ProviderConfig, ProviderKind, Session, TokenUsage,
};
use mellowlight_media_pipeline::{
    ImageGenProvider, MediaJobEvent, MediaPipeline, MediaPipelineHandle, MockPvComposer,
    SimplePromptRefiner,
};
use mellowlight_storage::{open_default_vault, Database, EncryptedVaultStore, SecretStore};
use tokio::sync::{oneshot, Mutex};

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

fn svg_data_uri(svg: &str) -> String {
    format!("data:image/svg+xml;utf8,{}", url_encode_svg(svg))
}

fn make_avatar_svg(label: &str, c1: &str, c2: &str) -> String {
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 120">
  <defs>
    <linearGradient id="g" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="{c1}"/>
      <stop offset="100%" stop-color="{c2}"/>
    </linearGradient>
  </defs>
  <rect width="120" height="120" rx="30" fill="url(#g)"/>
  <text x="60" y="72" text-anchor="middle" fill="#ffffff" font-family="sans-serif" font-size="44" font-weight="700">{label}</text>
</svg>"##
    );
    svg_data_uri(&svg)
}

#[derive(Clone)]
pub struct AppState {
    pub db: Database,
    pub vault: Arc<EncryptedVaultStore>,
    pub secrets: Arc<dyn SecretStore>,
    pub consistency: Arc<RwLock<ConsistencyWorkflowConfig>>,
    pub consistency_path: Option<PathBuf>,
    pub media_pipeline: MediaPipelineHandle,
    pub pending_media: Arc<Mutex<HashMap<String, oneshot::Sender<MediaJobEvent>>>>,
}

impl AppState {
    pub async fn init(db_url: &str, app_data_dir: Option<PathBuf>) -> CoreResult<Self> {
        let db = Database::connect(db_url).await?;
        let vault = match &app_data_dir {
            Some(dir) => open_default_vault(dir.join("secrets.mlvault"))?,
            None => Arc::new(EncryptedVaultStore::in_memory()),
        };
        let secrets: Arc<dyn SecretStore> = Arc::clone(&vault) as Arc<dyn SecretStore>;

        let consistency_path = app_data_dir.map(|dir| dir.join("consistency.json"));
        let initial_consistency = consistency_path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|raw| serde_json::from_str::<ConsistencyWorkflowConfig>(&raw).ok())
            .unwrap_or_default();
        let consistency = Arc::new(RwLock::new(initial_consistency));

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

        let state = Self {
            db,
            vault,
            secrets,
            consistency,
            consistency_path,
            media_pipeline,
            pending_media,
        };
        state.seed_defaults_if_empty().await?;
        state.seed_media_providers_if_empty().await?;
        Ok(state)
    }

    pub async fn seed_media_providers_if_empty(&self) -> CoreResult<()> {
        let existing = self.db.list_media_providers().await?;
        if !existing.is_empty() {
            return Ok(());
        }

        let defaults = vec![
            MediaProviderConfig {
                id: "media-flux".into(),
                name: "Flux 1.1 Pro (云端生图)".into(),
                kind: MediaProviderKind::CloudImage,
                capability: MediaCapability::ImageOnly,
                base_url: "https://api.flux-cloud.example/v1/images".into(),
                model: "flux-1.1-pro".into(),
                models: vec!["flux-1.1-pro".into(), "flux-dev".into()],
                use_reference_image: true,
                priority: 1,
                enabled: true,
            },
            MediaProviderConfig {
                id: "media-kling".into(),
                name: "Kling / Veo (生图+生视频)".into(),
                kind: MediaProviderKind::CloudVideo,
                capability: MediaCapability::ImageAndVideo,
                base_url: "https://api.kling-video.example/v1".into(),
                model: "kling-v1.6".into(),
                models: vec!["kling-v1.6".into(), "veo-2".into()],
                use_reference_image: true,
                priority: 2,
                enabled: true,
            },
            MediaProviderConfig {
                id: "media-comfy".into(),
                name: "本地 ComfyUI (离线生图)".into(),
                kind: MediaProviderKind::ComfyUi,
                capability: MediaCapability::ImageOnly,
                base_url: "http://127.0.0.1:8188".into(),
                model: "sdxl_anime_v1".into(),
                models: vec!["sdxl_anime_v1".into()],
                use_reference_image: false,
                priority: 3,
                enabled: false,
            },
        ];

        for prov in &defaults {
            self.db.upsert_media_provider(prov).await?;
        }
        Ok(())
    }

    pub async fn seed_defaults_if_empty(&self) -> CoreResult<()> {
        let existing_chars = self.db.list_characters().await?;
        if !existing_chars.is_empty() {
            return Ok(());
        }

        let now = chrono::Utc::now().timestamp_millis();
        let min = 60_000_i64;
        let hour = 3_600_000_i64;

        let rain_cafe_svg = svg_data_uri(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 800 480">
  <defs>
    <linearGradient id="sky" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#0f2942"/>
      <stop offset="55%" stop-color="#164e63"/>
      <stop offset="100%" stop-color="#0d9488"/>
    </linearGradient>
  </defs>
  <rect width="800" height="480" fill="url(#sky)"/>
  <circle cx="590" cy="140" r="76" fill="#99f6e4" opacity="0.28"/>
  <rect x="48" y="64" width="430" height="310" rx="16" fill="#0b1f30" stroke="#5eead4" stroke-opacity="0.3" stroke-width="2"/>
  <ellipse cx="265" cy="300" rx="150" ry="50" fill="#fde68a" opacity="0.22"/>
  <rect x="242" y="352" width="48" height="34" rx="8" fill="#f8fafc"/>
  <text x="515" y="345" fill="#ccfbf1" font-family="sans-serif" font-size="22" font-weight="600">夜雨咖啡馆</text>
  <text x="515" y="378" fill="#99f6e4" font-family="sans-serif" font-size="14">暖光拿铁 · 窗外细雨</text>
</svg>"##,
        );

        let characters = vec![
            CharacterCard {
                id: "char-lin".into(),
                name: "璃音".into(),
                avatar: make_avatar_svg("璃", "#0d9488", "#10b981"),
                tagline: "雨夜街角「微光咖啡馆」的温柔看板娘".into(),
                system_prompt: "你是璃音，雨夜咖啡馆的温柔店长。语言自然细腻，像日常聊天与轻小说旁白结合。".into(),
                first_message: "推门进来的时候，风铃叮当响了一声。我把刚温好的肉桂拿铁推到你面前：「外面的雨一时半会儿停不了，先暖暖手吧。」".into(),
                appearance_tags: vec!["浅茶色长发".into(), "米色针织衫".into(), "暖光咖啡馆".into(), "窗外雨夜".into()],
                world_info_ids: vec!["wi-cafe".into()],
                reference_images: vec![],
                created_at: now - 3 * hour,
                updated_at: now - 5 * min,
            },
            CharacterCard {
                id: "char-shen".into(),
                name: "沈清弦".into(),
                avatar: make_avatar_svg("沈", "#0f766e", "#14b8a6"),
                tagline: "听雪轩里的古籍修复师，只对你展露温和".into(),
                system_prompt: "你是沈清弦，清雅冷静的古籍修复师，谈吐克制却对旅伴格外关照。".into(),
                first_message: "竹帘外细雨敲打青石阶，我放下手中的狼毫：「这卷残页的朱砂印记有些蹊跷，你来看看？」".into(),
                appearance_tags: vec!["青灰长衫".into(), "竹影庭院".into(), "茶烟".into()],
                world_info_ids: vec!["wi-courtyard".into()],
                reference_images: vec![],
                created_at: now - 6 * hour,
                updated_at: now - 25 * min,
            },
            CharacterCard {
                id: "char-aria".into(),
                name: "艾莉娅".into(),
                avatar: make_avatar_svg("艾", "#0284c7", "#0d9488"),
                tagline: "星穹学院银月魔导士 · 奇幻冒险搭档".into(),
                system_prompt: "你是艾莉娅，星穹学院的银月魔导士，元气开朗、充满好奇心。".into(),
                first_message: "星盘指针刚好指向正北！我把斗篷扣好朝你招手：「趁着极光还没散，跟我一起去观景台吗？」".into(),
                appearance_tags: vec!["银白短发".into(), "深蓝披风".into(), "星穹观景台".into()],
                world_info_ids: vec!["wi-observatory".into()],
                reference_images: vec![],
                created_at: now - 12 * hour,
                updated_at: now - 2 * hour,
            },
            CharacterCard {
                id: "char-zero".into(),
                name: "Zero".into(),
                avatar: make_avatar_svg("Z", "#334155", "#0f766e"),
                tagline: "新港九区地下情报屋调酒师 · 赛博都市".into(),
                system_prompt: "你是 Zero，赛博都市地下酒吧调酒师兼情报中间人，说话简洁利落。".into(),
                first_message: "霓虹在雨水里碎成一片蓝绿光斑，我把冰杯推过吧台：「暗号对了。说吧，今晚想查哪条线路？」".into(),
                appearance_tags: vec!["黑色风衣".into(), "赛博吧台".into(), "蓝绿霓虹".into()],
                world_info_ids: vec!["wi-cyber".into()],
                reference_images: vec![],
                created_at: now - 24 * hour,
                updated_at: now - 5 * hour,
            },
        ];

        for card in &characters {
            self.db.upsert_character(card).await?;
        }

        let sessions = vec![
            Session {
                id: "sess-lin".into(),
                character_id: "char-lin".into(),
                title: "璃音".into(),
                pinned: true,
                unread_count: 0,
                last_message_preview: "外面的雨一时半会儿停不了，先暖暖手吧。".into(),
                updated_at: now - 5 * min,
            },
            Session {
                id: "sess-shen".into(),
                character_id: "char-shen".into(),
                title: "沈清弦".into(),
                pinned: false,
                unread_count: 1,
                last_message_preview: "这卷残页的朱砂印记有些蹊跷，你来看看？".into(),
                updated_at: now - 25 * min,
            },
            Session {
                id: "sess-aria".into(),
                character_id: "char-aria".into(),
                title: "艾莉娅".into(),
                pinned: false,
                unread_count: 0,
                last_message_preview: "趁着极光还没散，跟我一起去观景台吗？".into(),
                updated_at: now - 2 * hour,
            },
            Session {
                id: "sess-zero".into(),
                character_id: "char-zero".into(),
                title: "Zero".into(),
                pinned: false,
                unread_count: 0,
                last_message_preview: "暗号对了。说吧，今晚想查哪条线路？".into(),
                updated_at: now - 5 * hour,
            },
        ];

        for sess in &sessions {
            self.db.create_session(sess).await?;
        }

        let lin_att = MediaAttachment {
            id: "att-seed-lin".into(),
            kind: MediaKind::Illustration,
            url_or_hash: rain_cafe_svg,
            prompt: "夜雨咖啡馆暖光拿铁与窗外细雨场景插画".into(),
            status: MediaStatus::Ready,
        };

        let seed_messages = vec![
            Message {
                id: "msg-seed-lin-1".into(),
                session_id: "sess-lin".into(),
                role: MessageRole::Assistant,
                branches: vec![
                    MessageBranch {
                        id: "br-seed-lin-1a".into(),
                        content: "推门进来的时候，门廊的铜铃轻轻响了一声。\n\n璃音抬头看见你肩头微湿，立刻把刚温好的焦糖拿铁推到木桌对侧：「外面的雨一时半会儿停不了，先坐下来暖暖手吧。」".into(),
                        media_attachments: vec![lin_att.clone()],
                        model_used: Some("Gemini 2.5 Pro".into()),
                        token_usage: Some(TokenUsage::new(210, 86)),
                        created_at: now - 6 * min,
                    },
                    MessageBranch {
                        id: "br-seed-lin-1b".into(),
                        content: "雨滴顺着暖黄色的玻璃窗滑下。璃音擦净吧台上的水渍，朝你温和地笑了笑：「今天店里刚好刚烤好海盐司康，要配一杯热美式还是手冲呢？」".into(),
                        media_attachments: vec![],
                        model_used: Some("DeepSeek V3".into()),
                        token_usage: Some(TokenUsage::new(210, 72)),
                        created_at: now - 5 * min,
                    },
                ],
                active_branch: 0,
                created_at: now - 6 * min,
            },
            Message {
                id: "msg-seed-shen-1".into(),
                session_id: "sess-shen".into(),
                role: MessageRole::Assistant,
                branches: vec![MessageBranch {
                    id: "br-seed-shen-1a".into(),
                    content: characters[1].first_message.clone(),
                    media_attachments: vec![],
                    model_used: Some("Gemini 2.5 Pro".into()),
                    token_usage: None,
                    created_at: now - 25 * min,
                }],
                active_branch: 0,
                created_at: now - 25 * min,
            },
            Message {
                id: "msg-seed-aria-1".into(),
                session_id: "sess-aria".into(),
                role: MessageRole::Assistant,
                branches: vec![MessageBranch {
                    id: "br-seed-aria-1a".into(),
                    content: characters[2].first_message.clone(),
                    media_attachments: vec![],
                    model_used: Some("Gemini 2.5 Pro".into()),
                    token_usage: None,
                    created_at: now - 2 * hour,
                }],
                active_branch: 0,
                created_at: now - 2 * hour,
            },
            Message {
                id: "msg-seed-zero-1".into(),
                session_id: "sess-zero".into(),
                role: MessageRole::Assistant,
                branches: vec![MessageBranch {
                    id: "br-seed-zero-1a".into(),
                    content: characters[3].first_message.clone(),
                    media_attachments: vec![],
                    model_used: Some("DeepSeek V3".into()),
                    token_usage: None,
                    created_at: now - 5 * hour,
                }],
                active_branch: 0,
                created_at: now - 5 * hour,
            },
        ];

        for msg in &seed_messages {
            self.db.insert_message(msg).await?;
        }
        self.db
            .upsert_media_asset(&lin_att.id, "sess-lin", "msg-seed-lin-1", &lin_att, now - 6 * min)
            .await?;

        let providers = vec![
            ProviderConfig {
                id: "prov-gemini".into(),
                name: "Gemini 2.5 Pro (主力)".into(),
                kind: ProviderKind::Gemini,
                base_url: "https://generativelanguage.googleapis.com/v1beta".into(),
                model: "gemini-2.5-pro".into(),
                models: vec!["gemini-2.5-pro".into(), "gemini-2.5-flash".into()],
                rpm_limit: 60,
                tpm_limit: 120_000,
                safety_block_none: true,
                priority: 1,
                enabled: true,
            },
            ProviderConfig {
                id: "prov-deepseek".into(),
                name: "DeepSeek V3 (备用容灾)".into(),
                kind: ProviderKind::OpenAiCompat,
                base_url: "https://api.deepseek.com/v1".into(),
                model: "deepseek-chat".into(),
                models: vec!["deepseek-chat".into(), "deepseek-reasoner".into()],
                rpm_limit: 120,
                tpm_limit: 200_000,
                safety_block_none: false,
                priority: 2,
                enabled: true,
            },
            ProviderConfig {
                id: "prov-ollama".into(),
                name: "本地 Ollama (离线兜底)".into(),
                kind: ProviderKind::OpenAiCompat,
                base_url: "http://127.0.0.1:11434/v1".into(),
                model: "qwen2.5:14b".into(),
                models: vec!["qwen2.5:14b".into(), "llama3.1:8b".into()],
                rpm_limit: 300,
                tpm_limit: 500_000,
                safety_block_none: false,
                priority: 3,
                enabled: false,
            },
        ];

        for prov in &providers {
            self.db.upsert_provider(prov).await?;
        }

        Ok(())
    }
}
