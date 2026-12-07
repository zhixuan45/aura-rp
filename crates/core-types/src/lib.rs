use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub mod stickers;
pub use stickers::{Sticker, StickerClassification, StickerDraft, StickerSettings};

pub type CoreResult<T> = Result<T, CoreError>;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("storage error: {0}")]
    Storage(String),

    #[error("gateway error: {0}")]
    Gateway(String),

    #[error("rate limited: {0}")]
    RateLimited(String),

    #[error("provider refused response: {0}")]
    Refusal(String),

    #[error("http error {status}: {message}")]
    HttpStatus { status: u16, message: String },

    #[error("request timeout: {0}")]
    Timeout(String),

    #[error("not found: {0}")]
    NotFound(String),

    #[error("invalid input: {0}")]
    InvalidInput(String),

    #[error("secret store error: {0}")]
    SecretStore(String),

    #[error("media pipeline error: {0}")]
    Media(String),

    #[error("sync error: {0}")]
    Sync(String),

    #[error("serialization error: {0}")]
    Serialization(String),

    #[error("internal error: {0}")]
    Internal(String),
}

impl From<serde_json::Error> for CoreError {
    fn from(err: serde_json::Error) -> Self {
        Self::Serialization(err.to_string())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CharacterCard {
    pub id: String,
    pub name: String,
    pub avatar: String,
    pub tagline: String,
    pub system_prompt: String,
    #[serde(default)]
    pub low_tier_prompt: String,
    pub first_message: String,
    pub appearance_tags: Vec<String>,
    #[serde(default)]
    pub reference_images: Vec<String>,
    pub world_info_ids: Vec<String>,
    #[serde(default)]
    pub user_persona_name: String,
    #[serde(default)]
    pub user_persona: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorldBookEntry {
    pub id: String,
    pub title: String,
    pub keys: Vec<String>,
    pub content: String,
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secondary_keys: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub use_regex: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub case_sensitive: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorldBook {
    pub id: String,
    pub title: String,
    pub entries: Vec<WorldBookEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: String,
    pub character_id: String,
    pub title: String,
    pub pinned: bool,
    pub unread_count: u32,
    pub last_message_preview: String,
    #[serde(default)]
    pub user_persona_name: String,
    #[serde(default)]
    pub user_persona: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MessageRole {
    User,
    Assistant,
    System,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: String,
    pub session_id: String,
    pub role: MessageRole,
    pub branches: Vec<MessageBranch>,
    pub active_branch: usize,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MessageBranch {
    /// Confirmed descriptions at send time, so history stays meaningful on another device.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sticker_descriptions: BTreeMap<String, String>,
    pub id: String,
    pub content: String,
    pub media_attachments: Vec<MediaAttachment>,
    pub model_used: Option<String>,
    pub token_usage: Option<TokenUsage>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MediaKind {
    Illustration,
    PvVideo,
    Voice,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MediaStatus {
    Pending,
    Generating,
    Ready,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MediaAttachment {
    pub id: String,
    pub kind: MediaKind,
    pub url_or_hash: String,
    pub prompt: String,
    pub status: MediaStatus,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct TokenUsage {
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cached_tokens: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_write_tokens: Option<u32>,
}

impl TokenUsage {
    pub fn new(prompt_tokens: u32, completion_tokens: u32) -> Self {
        Self {
            prompt_tokens,
            completion_tokens,
            cached_tokens: None,
            cache_write_tokens: None,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ProviderKind {
    Gemini,
    OpenAiCompat,
}

fn collect_effective_models(primary: &str, models: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let p = primary.trim();
    if !p.is_empty() {
        out.push(p.to_string());
    }
    for m in models {
        let trimmed = m.trim();
        if !trimmed.is_empty() && !out.iter().any(|existing| existing == trimmed) {
            out.push(trimmed.to_string());
        }
    }
    out
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ModelRateLimitConfig {
    #[serde(default)]
    pub rpm_limit: u32,
    #[serde(default)]
    pub tpm_limit: u32,
    #[serde(default)]
    pub rpd_limit: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderConfig {
    pub id: String,
    pub name: String,
    pub kind: ProviderKind,
    pub base_url: String,
    pub model: String,
    #[serde(default)]
    pub models: Vec<String>,
    pub rpm_limit: u32,
    pub tpm_limit: u32,
    #[serde(default)]
    pub rpd_limit: u32,
    #[serde(default)]
    pub model_rate_limits: BTreeMap<String, ModelRateLimitConfig>,
    pub safety_block_none: bool,
    pub priority: u32,
    pub enabled: bool,
}

impl ProviderConfig {
    pub fn effective_models(&self) -> Vec<String> {
        collect_effective_models(&self.model, &self.models)
    }

    pub fn effective_rate_limit(&self, model_id: &str) -> ModelRateLimitConfig {
        if let Some(limit) = self.model_rate_limits.get(model_id) {
            *limit
        } else {
            ModelRateLimitConfig {
                rpm_limit: self.rpm_limit,
                tpm_limit: self.tpm_limit,
                rpd_limit: self.rpd_limit,
            }
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum CacheActivityMode {
    /// First turn or inactive session: omit optional provider cache-write hints.
    #[default]
    Cold,
    /// Active conversation: allow provider-specific prompt caching hints.
    Warm,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MemoryTier {
    ShortTerm,
    LongTerm,
}

pub const SHORT_TERM_MEMORY_MAX_BYTES: usize = 64 * 1024 * 1024;
pub const LONG_TERM_MEMORY_MAX_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MemoryEntry {
    pub id: String,
    pub session_id: String,
    pub character_id: String,
    pub tier: MemoryTier,
    pub title: String,
    #[serde(default)]
    pub keywords: Vec<String>,
    pub content: String,
    /// Importance score 0..=100 used for self-filtering promotion to long-term memory and pruning.
    pub importance: u8,
    /// Core long-term facts always kept in the stable prompt prefix; non-core entries are retrieved on demand.
    #[serde(default)]
    pub pinned_core: bool,
    pub source_start_ts: i64,
    pub source_end_ts: i64,
    pub token_estimate: u32,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct MemoryBudgetStats {
    pub short_term_count: usize,
    pub short_term_bytes: usize,
    pub short_term_max_bytes: usize,
    pub long_term_count: usize,
    pub long_term_bytes: usize,
    pub long_term_max_bytes: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub role: MessageRole,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChatRequest {
    pub session_id: String,
    pub system_prompt: String,
    /// Dynamic on-demand retrieved context (WorldInfo, recalled memories) injected near the tail to protect prefix caching.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dynamic_context: Option<String>,
    pub messages: Vec<ChatMessage>,
    pub temperature: Option<f32>,
    pub max_tokens: Option<u32>,
    #[serde(default)]
    pub cache_mode: CacheActivityMode,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ChatChunk {
    pub delta: String,
    pub done: bool,
    pub model_used: Option<String>,
    pub token_usage: Option<TokenUsage>,
    pub finish_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PlatformInfo {
    pub os: String,
    pub arch: String,
    pub is_mobile: bool,
    pub app_version: String,
}

impl PlatformInfo {
    pub fn current(app_version: impl Into<String>) -> Self {
        let os = std::env::consts::OS.to_string();
        let arch = std::env::consts::ARCH.to_string();
        let is_mobile = matches!(os.as_str(), "android" | "ios");
        Self {
            os,
            arch,
            is_mobile,
            app_version: app_version.into(),
        }
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CharacterDraftSnapshot {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub tagline: String,
    #[serde(default)]
    pub system_prompt: String,
    #[serde(default)]
    pub low_tier_prompt: String,
    #[serde(default)]
    pub first_message: String,
    #[serde(default)]
    pub appearance_tags: Vec<String>,
    #[serde(default)]
    pub world_info: Vec<WorldInfoDraft>,
    #[serde(default)]
    pub user_persona_name: String,
    #[serde(default)]
    pub user_persona: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CharacterDraftRequest {
    pub source_text: String,
    pub file_name: Option<String>,
    pub style_hint: Option<String>,
    pub generate_world_info: bool,
    pub generate_appearance_tags: bool,
    #[serde(default = "default_true")]
    pub generate_user_persona: bool,
    #[serde(default = "default_true")]
    pub generate_low_tier_prompt: bool,
    pub refine_instruction: Option<String>,
    #[serde(default)]
    pub current_draft: Option<CharacterDraftSnapshot>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorldInfoDraft {
    pub title: String,
    pub keywords: Vec<String>,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CharacterDraftResult {
    pub card: CharacterCard,
    pub world_info: Vec<WorldInfoDraft>,
    pub agent_steps: Vec<String>,
    pub used_llm: bool,
    #[serde(default)]
    pub model_used: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderTestResult {
    pub ok: bool,
    pub latency_ms: u64,
    pub message: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum VaultKdfMode {
    DeviceKey,
    Argon2id,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VaultStatus {
    pub initialized: bool,
    pub unlocked: bool,
    pub has_master_password: bool,
    pub secret_count: usize,
    pub cipher: String,
    pub kdf: VaultKdfMode,
    pub vault_path: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum ModelFamily {
    Gemini,
    DeepSeek,
    Claude,
    OpenAi,
    LocalOllama,
    Generic,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum TargetLength {
    Short,
    Medium,
    Detailed,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum DialogueQuoteStyle {
    CornerBrackets,
    DoubleQuotes,
    Preserve,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelProfileCalibration {
    pub family: ModelFamily,
    pub temperature_offset: f32,
    pub inject_post_history_anchor: bool,
    pub strip_think_tags: bool,
    pub prefer_xml_sections: bool,
    pub max_tokens_scale: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelTuningProfile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history_token_budget: Option<u32>,
    pub model_key: String,
    pub template_id: String,
    pub custom_prompt: String,
    pub temperature_offset: f32,
    pub inject_post_history_anchor: bool,
    pub strip_think_tags: bool,
    pub prefer_xml_sections: bool,
    pub max_tokens_scale: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ConsistencyWorkflowConfig {
    pub enabled: bool,
    pub enforce_language: String,
    pub target_length: TargetLength,
    pub quote_style: DialogueQuoteStyle,
    pub forbid_ooc: bool,
    pub forbid_speaking_for_user: bool,
    pub strip_think_blocks: bool,
    pub strip_speaker_prefix: bool,
    pub auto_failover_on_drift: bool,
    pub profiles: Vec<ModelProfileCalibration>,
    #[serde(default)]
    pub model_overrides: Vec<ModelTuningProfile>,
}

impl Default for ConsistencyWorkflowConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            enforce_language: "zh-CN".to_string(),
            target_length: TargetLength::Medium,
            quote_style: DialogueQuoteStyle::CornerBrackets,
            forbid_ooc: true,
            forbid_speaking_for_user: true,
            strip_think_blocks: true,
            strip_speaker_prefix: true,
            auto_failover_on_drift: true,
            profiles: vec![
                ModelProfileCalibration {
                    family: ModelFamily::Gemini,
                    temperature_offset: 0.0,
                    inject_post_history_anchor: false,
                    strip_think_tags: true,
                    prefer_xml_sections: true,
                    max_tokens_scale: 1.0,
                },
                ModelProfileCalibration {
                    family: ModelFamily::DeepSeek,
                    temperature_offset: -0.05,
                    inject_post_history_anchor: true,
                    strip_think_tags: true,
                    prefer_xml_sections: false,
                    max_tokens_scale: 1.0,
                },
                ModelProfileCalibration {
                    family: ModelFamily::Claude,
                    temperature_offset: 0.0,
                    inject_post_history_anchor: false,
                    strip_think_tags: true,
                    prefer_xml_sections: true,
                    max_tokens_scale: 1.0,
                },
                ModelProfileCalibration {
                    family: ModelFamily::OpenAi,
                    temperature_offset: 0.0,
                    inject_post_history_anchor: false,
                    strip_think_tags: false,
                    prefer_xml_sections: false,
                    max_tokens_scale: 1.0,
                },
                ModelProfileCalibration {
                    family: ModelFamily::LocalOllama,
                    temperature_offset: -0.15,
                    inject_post_history_anchor: true,
                    strip_think_tags: true,
                    prefer_xml_sections: false,
                    max_tokens_scale: 0.9,
                },
                ModelProfileCalibration {
                    family: ModelFamily::Generic,
                    temperature_offset: 0.0,
                    inject_post_history_anchor: false,
                    strip_think_tags: true,
                    prefer_xml_sections: false,
                    max_tokens_scale: 1.0,
                },
            ],
            model_overrides: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ConsistencyReport {
    pub family: ModelFamily,
    pub score: u8,
    pub applied_rules: Vec<String>,
    pub warnings: Vec<String>,
    pub stripped_think: bool,
    pub repaired: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ConsistencyPreviewResult {
    pub family: ModelFamily,
    pub provider_name: String,
    pub calibrated_temperature: f32,
    pub injected_anchor: bool,
    pub compiled_system_excerpt: String,
    pub sample_normalized_output: String,
    pub report: ConsistencyReport,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum ModelTier {
    High,
    Low,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub struct TierModelRef {
    pub provider_id: String,
    pub model_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TaskTierPolicy {
    pub daily_chat: ModelTier,
    pub character_design: ModelTier,
    pub prompt_tuning: ModelTier,
    pub short_term_memory: ModelTier,
    pub long_term_memory: ModelTier,
}

impl Default for TaskTierPolicy {
    fn default() -> Self {
        Self {
            daily_chat: ModelTier::Low,
            character_design: ModelTier::High,
            prompt_tuning: ModelTier::High,
            short_term_memory: ModelTier::Low,
            long_term_memory: ModelTier::High,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ModelTierRoutingConfig {
    pub enabled: bool,
    #[serde(default)]
    pub high_tier: Vec<TierModelRef>,
    #[serde(default)]
    pub low_tier: Vec<TierModelRef>,
    pub fallback_low_to_high: bool,
    pub fallback_high_to_low: bool,
    #[serde(default)]
    pub task_policy: TaskTierPolicy,
}

impl Default for ModelTierRoutingConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            high_tier: Vec::new(),
            low_tier: Vec::new(),
            fallback_low_to_high: true,
            fallback_high_to_low: true,
            task_policy: TaskTierPolicy::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AutoTuneModelRequest {
    pub provider_id: String,
    pub model_id: String,
    #[serde(default)]
    pub feedback: String,
    #[serde(default)]
    pub sample_exchanges: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AutoTuneModelResult {
    pub profile: ModelTuningProfile,
    pub rationale: String,
    pub high_tier_model_used: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MediaProviderKind {
    CloudImage,
    ComfyUi,
    OpenAiImage,
    CloudVideo,
    Tts,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MediaCapability {
    ImageOnly,
    VideoOnly,
    ImageAndVideo,
    Tts,
}

impl MediaCapability {
    pub fn supports_image(&self) -> bool {
        matches!(self, Self::ImageOnly | Self::ImageAndVideo)
    }

    pub fn supports_video(&self) -> bool {
        matches!(self, Self::VideoOnly | Self::ImageAndVideo)
    }

    pub fn supports_tts(&self) -> bool {
        matches!(self, Self::Tts)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MediaProviderConfig {
    pub id: String,
    pub name: String,
    pub kind: MediaProviderKind,
    pub capability: MediaCapability,
    pub base_url: String,
    pub model: String,
    #[serde(default)]
    pub models: Vec<String>,
    pub use_reference_image: bool,
    pub priority: u32,
    pub enabled: bool,
}

impl MediaProviderConfig {
    pub fn effective_models(&self) -> Vec<String> {
        collect_effective_models(&self.model, &self.models)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dto_serializes_camel_case() {
        let card = CharacterCard {
            id: "c1".into(),
            name: "Luna".into(),
            avatar: "".into(),
            tagline: "Night Watcher".into(),
            system_prompt: "You are Luna.".into(),
            low_tier_prompt: "Stay concise and in-character.".into(),
            first_message: "Hello.".into(),
            appearance_tags: vec!["silver hair".into()],
            reference_images: vec!["data:image/png;base64,abc".into()],
            world_info_ids: vec!["w1".into()],
            user_persona_name: "Traveler".into(),
            user_persona: "A wandering starlight archivist.".into(),
            created_at: 100,
            updated_at: 200,
        };
        let json = serde_json::to_string(&card).unwrap();
        assert!(json.contains("\"systemPrompt\""));
        assert!(json.contains("\"lowTierPrompt\""));
        assert!(json.contains("\"firstMessage\""));
        assert!(json.contains("\"appearanceTags\""));
        assert!(json.contains("\"referenceImages\""));
        assert!(json.contains("\"worldInfoIds\""));
        assert!(json.contains("\"createdAt\""));

        let roundtrip: CharacterCard = serde_json::from_str(&json).unwrap();
        assert_eq!(roundtrip, card);

        let book = WorldBook {
            id: "book-1".into(),
            title: "Moon Archive".into(),
            entries: vec![WorldBookEntry {
                id: "entry-1".into(),
                title: "Clocktower".into(),
                keys: vec!["clocktower".into()],
                content: "It rings at midnight.".into(),
                enabled: true,
                secondary_keys: Some(vec!["midnight".into()]),
                use_regex: Some(false),
                priority: Some(5),
                case_sensitive: Some(false),
            }],
        };
        let book_json = serde_json::to_string(&book).unwrap();
        assert!(book_json.contains("\"secondaryKeys\""));
        assert!(book_json.contains("\"useRegex\""));
        assert_eq!(
            serde_json::from_str::<WorldBook>(&book_json).unwrap(),
            book
        );

        let mp = MediaProviderConfig {
            id: "mp-1".into(),
            name: "Flux".into(),
            kind: MediaProviderKind::CloudImage,
            capability: MediaCapability::ImageAndVideo,
            base_url: "https://api.flux-cloud.example/v1".into(),
            model: "flux-1.1-pro".into(),
            models: vec!["flux-1.1-pro".into(), "flux-dev".into()],
            use_reference_image: true,
            priority: 1,
            enabled: true,
        };
        assert_eq!(mp.effective_models(), vec!["flux-1.1-pro", "flux-dev"]);
        assert!(mp.capability.supports_image());
        assert!(mp.capability.supports_video());
        assert!(!mp.capability.supports_tts());
        let mp_json = serde_json::to_string(&mp).unwrap();
        assert!(mp_json.contains("\"useReferenceImage\":true"));
        assert!(mp_json.contains("\"imageAndVideo\""));
        assert!(mp_json.contains("\"cloudImage\""));
        assert!(mp_json.contains("\"models\""));
    }

    #[test]
    fn character_agent_and_provider_test_dtos_serialize_camel_case() {
        let req = CharacterDraftRequest {
            source_text: "# 白露".into(),
            file_name: Some("bailu.md".into()),
            style_hint: Some("日系治愈".into()),
            generate_world_info: true,
            generate_appearance_tags: true,
            generate_user_persona: true,
            generate_low_tier_prompt: true,
            refine_instruction: Some("更慵懒".into()),
            current_draft: None,
        };
        let req_json = serde_json::to_string(&req).unwrap();
        assert!(req_json.contains("\"sourceText\""));
        assert!(req_json.contains("\"fileName\""));
        assert!(req_json.contains("\"styleHint\""));
        assert!(req_json.contains("\"generateWorldInfo\""));
        assert!(req_json.contains("\"generateAppearanceTags\""));
        assert!(req_json.contains("\"generateLowTierPrompt\""));
        assert!(req_json.contains("\"refineInstruction\""));

        let test_res = ProviderTestResult {
            ok: true,
            latency_ms: 142,
            message: "连接正常".into(),
        };
        let res_json = serde_json::to_string(&test_res).unwrap();
        assert!(res_json.contains("\"latencyMs\":142"));
    }

    #[test]
    fn token_usage_is_backwards_compatible_and_memory_entry_roundtrips() {
        let legacy_json = r#"{"promptTokens":120,"completionTokens":45}"#;
        let parsed: TokenUsage = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(parsed.prompt_tokens, 120);
        assert_eq!(parsed.completion_tokens, 45);
        assert_eq!(parsed.cached_tokens, None);
        assert_eq!(parsed.cache_write_tokens, None);

        let entry = MemoryEntry {
            id: "mem-1".into(),
            session_id: "sess-1".into(),
            character_id: "char-1".into(),
            tier: MemoryTier::ShortTerm,
            title: "雨夜约定".into(),
            keywords: vec!["咖啡馆".into(), "伞".into()],
            content: "双方约定明晚九点在微光咖啡馆再会。".into(),
            importance: 82,
            pinned_core: true,
            source_start_ts: 1000,
            source_end_ts: 2000,
            token_estimate: 28,
            created_at: 2000,
            updated_at: 2000,
        };
        let mem_json = serde_json::to_string(&entry).unwrap();
        assert!(mem_json.contains("\"shortTerm\""));
        assert!(mem_json.contains("\"pinnedCore\":true"));
        let roundtrip: MemoryEntry = serde_json::from_str(&mem_json).unwrap();
        assert_eq!(roundtrip, entry);
    }

    #[test]
    fn chat_request_and_memory_budget_defaults_and_serde() {
        assert_eq!(SHORT_TERM_MEMORY_MAX_BYTES, 64 * 1024 * 1024);
        assert_eq!(LONG_TERM_MEMORY_MAX_BYTES, 16 * 1024 * 1024);
        assert_eq!(CacheActivityMode::default(), CacheActivityMode::Cold);

        let legacy_req_json = r#"{
            "sessionId": "s1",
            "systemPrompt": "You are Luna.",
            "messages": [{"role": "user", "content": "Hello"}],
            "temperature": 0.7,
            "maxTokens": 1024
        }"#;
        let parsed: ChatRequest = serde_json::from_str(legacy_req_json).unwrap();
        assert_eq!(parsed.dynamic_context, None);
        assert_eq!(parsed.cache_mode, CacheActivityMode::Cold);

        let serialized = serde_json::to_string(&parsed).unwrap();
        assert!(!serialized.contains("dynamicContext"));
        assert!(serialized.contains("\"cacheMode\":\"cold\""));

        let warm_req = ChatRequest {
            session_id: "s1".into(),
            system_prompt: "Static".into(),
            dynamic_context: Some("Recalled memory".into()),
            messages: vec![],
            temperature: None,
            max_tokens: None,
            cache_mode: CacheActivityMode::Warm,
        };
        let warm_json = serde_json::to_string(&warm_req).unwrap();
        assert!(warm_json.contains("\"dynamicContext\":\"Recalled memory\""));
        assert!(warm_json.contains("\"cacheMode\":\"warm\""));

        let stats = MemoryBudgetStats {
            short_term_count: 3,
            short_term_bytes: 1024,
            short_term_max_bytes: SHORT_TERM_MEMORY_MAX_BYTES,
            long_term_count: 1,
            long_term_bytes: 512,
            long_term_max_bytes: LONG_TERM_MEMORY_MAX_BYTES,
        };
        let stats_json = serde_json::to_string(&stats).unwrap();
        assert!(stats_json.contains("\"shortTermMaxBytes\""));
        assert!(stats_json.contains("\"longTermMaxBytes\""));
        let stats_rt: MemoryBudgetStats = serde_json::from_str(&stats_json).unwrap();
        assert_eq!(stats_rt, stats);

        let lt_json = serde_json::to_string(&MemoryTier::LongTerm).unwrap();
        assert_eq!(lt_json, "\"longTerm\"");
    }

    #[test]
    fn model_tier_routing_and_backwards_compat() {
        let cfg = ModelTierRoutingConfig {
            enabled: true,
            high_tier: vec![TierModelRef {
                provider_id: "prov-1".into(),
                model_id: "claude-sonnet".into(),
            }],
            low_tier: vec![TierModelRef {
                provider_id: "prov-2".into(),
                model_id: "gemini-flash".into(),
            }],
            fallback_low_to_high: true,
            fallback_high_to_low: false,
            task_policy: TaskTierPolicy::default(),
        };
        let json = serde_json::to_string(&cfg).unwrap();
        assert!(json.contains("\"highTier\""));
        assert!(json.contains("\"lowTier\""));
        assert!(json.contains("\"fallbackLowToHigh\":true"));
        assert!(json.contains("\"fallbackHighToLow\":false"));
        assert!(json.contains("\"dailyChat\":\"low\""));
        assert!(json.contains("\"characterDesign\":\"high\""));
        assert!(json.contains("\"promptTuning\":\"high\""));
        let roundtrip: ModelTierRoutingConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(roundtrip, cfg);

        // Legacy CharacterCard without lowTierPrompt & CharacterDraftRequest without generateLowTierPrompt
        let legacy_card_json = r#"{
            "id":"c1","name":"N","avatar":"","tagline":"T","systemPrompt":"S",
            "firstMessage":"F","appearanceTags":[],"worldInfoIds":[],
            "createdAt":1,"updatedAt":2
        }"#;
        let legacy_card: CharacterCard = serde_json::from_str(legacy_card_json).unwrap();
        assert_eq!(legacy_card.low_tier_prompt, "");

        let legacy_req_json = r#"{
            "sourceText":"hello","fileName":null,"styleHint":null,
            "generateWorldInfo":true,"generateAppearanceTags":true,"refineInstruction":null
        }"#;
        let legacy_req: CharacterDraftRequest = serde_json::from_str(legacy_req_json).unwrap();
        assert!(legacy_req.generate_low_tier_prompt);

        let tune_req = AutoTuneModelRequest {
            provider_id: "p1".into(),
            model_id: "m1".into(),
            feedback: "too verbose".into(),
            sample_exchanges: vec!["user: hi".into()],
        };
        let tune_json = serde_json::to_string(&tune_req).unwrap();
        assert!(tune_json.contains("\"providerId\":\"p1\""));
        assert!(tune_json.contains("\"sampleExchanges\""));
    }

    #[test]
    fn provider_rate_limits_and_backwards_compat() {
        let legacy_json = r#"{
            "id":"p1","name":"Gemini","kind":"gemini",
            "baseUrl":"https://generativelanguage.googleapis.com/v1beta",
            "model":"gemini-2.5-flash","models":["gemini-2.5-flash","gemini-2.5-pro"],
            "rpmLimit":15,"tpmLimit":250000,"safetyBlockNone":true,"priority":1,"enabled":true
        }"#;
        let mut cfg: ProviderConfig = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(cfg.rpd_limit, 0);
        assert!(cfg.model_rate_limits.is_empty());
        assert_eq!(
            cfg.effective_rate_limit("gemini-2.5-flash"),
            ModelRateLimitConfig {
                rpm_limit: 15,
                tpm_limit: 250_000,
                rpd_limit: 0,
            }
        );

        cfg.model_rate_limits.insert(
            "gemini-2.5-pro".into(),
            ModelRateLimitConfig {
                rpm_limit: 5,
                tpm_limit: 250_000,
                rpd_limit: 20,
            },
        );
        assert_eq!(
            cfg.effective_rate_limit("gemini-2.5-pro"),
            ModelRateLimitConfig {
                rpm_limit: 5,
                tpm_limit: 250_000,
                rpd_limit: 20,
            }
        );
        let json = serde_json::to_string(&cfg).unwrap();
        assert!(json.contains("\"rpdLimit\":0"));
        assert!(json.contains("\"modelRateLimits\""));
        let roundtrip: ProviderConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(roundtrip, cfg);
    }
}
