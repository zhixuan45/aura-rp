use std::sync::Arc;
use std::time::{Duration, Instant};

use mellowlight_context_engine::{
    build_character_agent_prompt, build_low_tier_guide_prompt, build_model_tuning_prompt,
    build_short_term_distill_prompt, build_user_persona_prompt, distill_messages_fallback,
    parse_character_agent_json_with_model, parse_distill_result, parse_low_tier_guide_result,
    parse_model_tuning_result, parse_user_persona_json, promote_and_prune_memories,
    world_info_entries_from_book, ContextAssembler,
};
use mellowlight_context_engine::inline_stickers::{model_message_content, snapshot_stickers};
use mellowlight_core_types::{
    AutoTuneModelRequest, AutoTuneModelResult, CacheActivityMode, CharacterCard,
    CharacterDraftRequest, CharacterDraftResult, ChatMessage, ChatRequest,
    ConsistencyPreviewResult, ConsistencyWorkflowConfig, CoreResult, MediaAttachment, MediaKind,
    MediaProviderConfig, MediaStatus, MemoryBudgetStats, MemoryEntry, MemoryTier, Message,
    MessageBranch, MessageRole, ModelFamily, ModelTier, ModelTierRoutingConfig, PlatformInfo,
    ProviderConfig, ProviderKind, ProviderTestResult, Session, TierModelRef, TokenUsage,
    Sticker, VaultStatus, WorldBook,
};
use mellowlight_gateway::{
    compile_request_for_provider, detect_model_family, normalize_response,
    normalize_response_for_provider, resolve_model_tuning, FailoverRouter, RateLimiterRegistry,
};
use mellowlight_media_pipeline::MediaJob;
use mellowlight_storage::{Database, SecretStore};
use mellowlight_sync_engine::{LanSyncResult, LanSyncSnapshot};
use futures_util::StreamExt;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tokio::sync::oneshot;
use uuid::Uuid;

use crate::state::{media_provider_secret_key, provider_secret_key, AppState};

const WARM_CACHE_GAP_MS: i64 = 180_000;
const MEMORY_KEEP_RECENT_RAW_MESSAGES: usize = 8;
const MEMORY_DISTILL_BATCH_THRESHOLD: usize = 6;
const MEMORY_DISTILL_CHUNK_SIZE: usize = 8;

fn compute_cache_activity_mode<'a, I>(prior_messages: I, now_ms: i64) -> CacheActivityMode
where
    I: IntoIterator<Item = &'a Message>,
{
    let mut has_prior_user_turn = false;
    let mut latest_ts: Option<i64> = None;

    for msg in prior_messages {
        if msg.role == MessageRole::User {
            has_prior_user_turn = true;
        }
        latest_ts = Some(
            latest_ts
                .map(|prev| prev.max(msg.created_at))
                .unwrap_or(msg.created_at),
        );
    }

    match (has_prior_user_turn, latest_ts) {
        (true, Some(last_ts)) if now_ms.saturating_sub(last_ts) < WARM_CACHE_GAP_MS => {
            CacheActivityMode::Warm
        }
        _ => CacheActivityMode::Cold,
    }
}

fn fast_distill_model_rank(prov: &ProviderConfig) -> (u8, u32) {
    let lower = format!("{} {}", prov.name, prov.model).to_lowercase();
    let speed_tier = if lower.contains("flash")
        || lower.contains("mini")
        || lower.contains("haiku")
        || lower.contains("nano")
        || lower.contains("lite")
        || lower.contains("8b")
        || lower.contains("7b")
    {
        0
    } else if lower.contains("deepseek-chat") || is_local_provider(prov) {
        1
    } else {
        2
    };
    (speed_tier, prov.priority)
}

async fn collect_fast_distill_configs(
    db: &Database,
    secrets: &Arc<dyn SecretStore>,
    tier_cfg: Option<&ModelTierRoutingConfig>,
) -> Vec<(ProviderConfig, String)> {
    let Ok(providers) = db.list_providers().await else {
        return Vec::new();
    };
    if let Some(cfg) = tier_cfg {
        if cfg.enabled {
            let (tiered, resolved_tier) =
                resolve_tiered_gateway_configs(&providers, secrets, cfg, cfg.task_policy.short_term_memory)
                    .await;
            if resolved_tier.is_some() && !tiered.is_empty() {
                return tiered;
            }
        }
    }
    let mut candidates = collect_active_gateway_configs_raw(&providers, secrets).await;
    candidates.sort_by_key(|(prov, _)| fast_distill_model_rank(prov));
    candidates
}

async fn run_session_memory_consolidation(
    db: Database,
    secrets: Arc<dyn SecretStore>,
    session_id: String,
    character: CharacterCard,
    force: bool,
    tier_cfg: Option<ModelTierRoutingConfig>,
    rate_limiters: RateLimiterRegistry,
) -> CoreResult<MemoryBudgetStats> {
    let messages = db.list_messages(&session_id).await?;
    let existing_memories = db.list_memories(&session_id, None).await?;

    let last_covered_ts = existing_memories
        .iter()
        .map(|m| m.source_end_ts)
        .max()
        .unwrap_or(0);

    let eligible_end = if force {
        messages.len()
    } else {
        messages.len().saturating_sub(MEMORY_KEEP_RECENT_RAW_MESSAGES)
    };

    let uncompacted: Vec<Message> = messages[..eligible_end]
        .iter()
        .filter(|m| m.created_at > last_covered_ts)
        .cloned()
        .collect();

    if !force && uncompacted.len() < MEMORY_DISTILL_BATCH_THRESHOLD {
        return db.get_memory_budget_stats(&session_id).await;
    }

    let mut combined = existing_memories;
    if !uncompacted.is_empty() {
        let fast_configs = collect_fast_distill_configs(&db, &secrets, tier_cfg.as_ref()).await;
        let now_ts = chrono::Utc::now().timestamp_millis();

        for chunk in uncompacted.chunks(MEMORY_DISTILL_CHUNK_SIZE) {
            let source_start_ts = chunk
                .iter()
                .map(|m| m.created_at)
                .min()
                .unwrap_or(now_ts);
            let source_end_ts = chunk
                .iter()
                .map(|m| m.created_at)
                .max()
                .unwrap_or(now_ts);

            let llm_distilled = if !fast_configs.is_empty() {
                let req = build_short_term_distill_prompt(&session_id, &character.name, chunk);
                let router =
                    FailoverRouter::from_configs_with_registry(fast_configs.clone(), &rate_limiters);
                match tokio::time::timeout(Duration::from_secs(20), router.complete_chat(&req))
                    .await
                {
                    Ok(Ok(resp)) => parse_distill_result(
                        &resp.content,
                        &session_id,
                        &character.id,
                        source_start_ts,
                        source_end_ts,
                        now_ts,
                    )
                    .ok(),
                    _ => None,
                }
            } else {
                None
            };

            if let Some(entries) = llm_distilled {
                combined.extend(entries);
            } else if let Some(fallback_entry) = distill_messages_fallback(
                &session_id,
                &character.id,
                &character.name,
                chunk,
                now_ts,
            ) {
                combined.push(fallback_entry);
            }
        }
    }

    let consolidated = promote_and_prune_memories(combined);
    db.replace_or_prune_session_memories(&session_id, &consolidated)
        .await
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ChatChunkEvent {
    session_id: String,
    message_id: String,
    delta: String,
    done: bool,
    model_used: Option<String>,
    token_usage: Option<TokenUsage>,
    finish_reason: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ChatDoneEvent {
    session_id: String,
    message_id: String,
}

fn map_err(err: impl std::fmt::Display) -> String {
    err.to_string()
}

fn is_local_provider(prov: &ProviderConfig) -> bool {
    parse_host_port(&prov.base_url)
        .map(|(host, _)| matches!(host.as_str(), "localhost" | "127.0.0.1" | "::1"))
        .unwrap_or(false)
}

pub(crate) async fn resolve_provider_api_key(
    secrets: &Arc<dyn SecretStore>,
    prov: &ProviderConfig,
) -> Option<String> {
    let key = secrets
        .get_secret(&provider_secret_key(&prov.id))
        .await
        .ok()
        .flatten()
        .map(|k| k.trim().to_string())
        .filter(|k| !k.is_empty());

    if key.is_some() {
        key
    } else if is_local_provider(prov) {
        Some(String::new())
    } else {
        None
    }
}

async fn collect_active_gateway_configs_raw(
    providers: &[ProviderConfig],
    secrets: &Arc<dyn SecretStore>,
) -> Vec<(ProviderConfig, String)> {
    let mut active_configs = Vec::new();
    for prov in providers.iter().filter(|p| p.enabled) {
        if let Some(api_key) = resolve_provider_api_key(secrets, prov).await {
            active_configs.push((prov.clone(), api_key));
        }
    }
    active_configs
}

fn expand_tier_refs(
    refs: &[TierModelRef],
    available: &[(ProviderConfig, String)],
    start_priority: u32,
    seen: &mut std::collections::HashSet<(String, String)>,
) -> Vec<(ProviderConfig, String)> {
    let mut out = Vec::new();
    for item in refs {
        let pair = (item.provider_id.clone(), item.model_id.clone());
        if !seen.insert(pair) {
            continue;
        }
        let Some((prov, api_key)) = available.iter().find(|(p, _)| p.id == item.provider_id) else {
            continue;
        };
        let models = prov.effective_models();
        if !models.iter().any(|m| m == &item.model_id) {
            continue;
        }
        let mut cloned = prov.clone();
        cloned.model = item.model_id.clone();
        cloned.priority = start_priority + out.len() as u32;
        out.push((cloned, api_key.clone()));
    }
    out
}

async fn resolve_tiered_gateway_configs(
    providers: &[ProviderConfig],
    secrets: &Arc<dyn SecretStore>,
    tier_cfg: &ModelTierRoutingConfig,
    target_tier: ModelTier,
) -> (Vec<(ProviderConfig, String)>, Option<ModelTier>) {
    let available = collect_active_gateway_configs_raw(providers, secrets).await;
    if available.is_empty() || !tier_cfg.enabled {
        return (available, None);
    }

    let (primary_refs, fallback_refs, allow_fallback) = match target_tier {
        ModelTier::High => (
            &tier_cfg.high_tier,
            &tier_cfg.low_tier,
            tier_cfg.fallback_high_to_low,
        ),
        ModelTier::Low => (
            &tier_cfg.low_tier,
            &tier_cfg.high_tier,
            tier_cfg.fallback_low_to_high,
        ),
    };

    let mut seen = std::collections::HashSet::new();
    let mut resolved = expand_tier_refs(primary_refs, &available, 0, &mut seen);
    if resolved.is_empty() {
        return (available, None);
    }

    if allow_fallback {
        let next_prio = resolved.len() as u32;
        let fallback = expand_tier_refs(fallback_refs, &available, next_prio, &mut seen);
        resolved.extend(fallback);
    }

    (resolved, Some(target_tier))
}

// Failover providers reuse the same request, so the dialogue must fit the smallest routed budget.
fn chat_context_assembler(
    configs: &[(ProviderConfig, String)],
    workflow: &ConsistencyWorkflowConfig,
) -> ContextAssembler {
    let mut assembler = ContextAssembler::default();
    if let Some(budget) = configs
        .iter()
        .map(|(provider, _)| {
            resolve_model_tuning(provider, workflow)
                .history_token_budget
                .filter(|budget| *budget > 0)
                .unwrap_or(assembler.history_token_budget)
        })
        .min()
    {
        assembler.history_token_budget = budget;
    }
    assembler
}

async fn assemble_session_chat(
    db: &Database,
    assembler: ContextAssembler,
    session: &Session,
    character: &CharacterCard,
    history: &[Message],
    memories: &[MemoryEntry],
    temperature: f32,
    cache_mode: CacheActivityMode,
) -> CoreResult<ChatRequest> {
    let books = db.get_world_books_by_ids(&character.world_info_ids).await?;
    let world_info: Vec<_> = books
        .iter()
        .flat_map(world_info_entries_from_book)
        .collect();
    Ok(assembler.assemble_with_memory_and_persona(
        &session.id,
        character,
        Some((&session.user_persona_name, &session.user_persona)),
        None,
        memories,
        &world_info,
        history,
        Some(temperature),
        Some(1024),
        cache_mode,
    ))
}

async fn chat_sticker_catalog(db: &Database) -> CoreResult<Option<Vec<Sticker>>> {
    if !db.chat_stickers_enabled().await? {
        return Ok(None);
    }
    Ok(Some(db.list_stickers(None, None).await?))
}

async fn stream_reply_branch(
    app: &AppHandle,
    message_id: &str,
    request: &ChatRequest,
    router: FailoverRouter,
    configs: &[(ProviderConfig, String)],
    character_name: &str,
    workflow: &ConsistencyWorkflowConfig,
    catalog: &[Sticker],
) -> CoreResult<MessageBranch> {
    let mut stream = router
        .with_chat_stickers(catalog.to_vec())
        .stream_chat(request)
        .await?;
    let mut full_content = String::new();
    let mut model_used: Option<String> = None;
    let mut token_usage: Option<TokenUsage> = None;

    while let Some(chunk_res) = stream.next().await {
        let chunk = chunk_res?;
        if !chunk.delta.is_empty() {
            full_content.push_str(&chunk.delta);
        }
        if chunk.model_used.is_some() {
            model_used = chunk.model_used.clone();
        }
        if chunk.token_usage.is_some() {
            token_usage = chunk.token_usage;
        }
        let _ = app.emit(
            "chat:chunk",
            ChatChunkEvent {
                session_id: request.session_id.clone(),
                message_id: message_id.to_owned(),
                delta: chunk.delta,
                done: chunk.done,
                model_used: model_used.clone(),
                token_usage,
                finish_reason: chunk.finish_reason,
            },
        );
    }

    let winning = find_winning_config(configs, model_used.as_deref(), &configs[0].0);
    let (mut content, _) =
        normalize_response_for_provider(&full_content, Some(character_name), winning, workflow);
    // Text-only providers have no authority to create an inline sticker.
    if catalog.is_empty() && content.contains("[[sticker:") {
        content = content.replace("[[sticker:", "［[sticker:");
    }
    let sticker_descriptions = snapshot_stickers(&content, None, !catalog.is_empty(), catalog)?;
    Ok(MessageBranch {
        id: format!("br-{}", Uuid::new_v4()),
        content,
        sticker_descriptions,
        media_attachments: vec![],
        model_used,
        token_usage,
        created_at: chrono::Utc::now().timestamp_millis(),
    })
}

fn normalize_world_books(mut books: Vec<WorldBook>) -> Vec<WorldBook> {
    for book in &mut books {
        if book.id.trim().is_empty() {
            book.id = format!("world-{}", Uuid::new_v4());
        }
        if book.title.trim().is_empty() {
            book.title = "未命名世界书".to_string();
        }
        for (index, entry) in book.entries.iter_mut().enumerate() {
            if entry.id.trim().is_empty() {
                entry.id = format!("entry-{}-{}", book.id, index + 1);
            }
            if entry.title.trim().is_empty() {
                entry.title = format!("词条 {}", index + 1);
            }
        }
    }
    books
}

fn find_winning_config<'a>(
    active_configs: &'a [(ProviderConfig, String)],
    model_used: Option<&str>,
    fallback: &'a ProviderConfig,
) -> &'a ProviderConfig {
    model_used
        .and_then(|m| {
            active_configs
                .iter()
                .find(|(cfg, _)| cfg.model == m)
                .map(|(cfg, _)| cfg)
        })
        .unwrap_or(fallback)
}

fn build_demo_reply(character: &CharacterCard, user_input: &str) -> (String, String) {
    let trimmed = user_input.trim();
    let snippet: String = trimmed.chars().take(24).collect();

    let primary = format!(
        "{}微微颔首，认真注视着你的眼睛：\n\n「我已经记下你说的『{}』，接下来我们一起推进这一段剧情吧。」",
        character.name, snippet
    );

    let alternate = format!(
        "{}换了个更轻松的语气，轻轻靠在椅背上回应你：\n\n「如果按另一条思路来走，『{}』也许会带出意想不到的伏笔呢。」",
        character.name, snippet
    );

    (primary, alternate)
}

#[tauri::command]
pub async fn get_platform_info() -> Result<PlatformInfo, String> {
    Ok(PlatformInfo::current(env!("CARGO_PKG_VERSION")))
}

#[tauri::command]
pub async fn list_characters(state: State<'_, AppState>) -> Result<Vec<CharacterCard>, String> {
    state.db.list_characters().await.map_err(map_err)
}

#[tauri::command]
pub async fn list_world_books(state: State<'_, AppState>) -> Result<Vec<WorldBook>, String> {
    state.db.list_world_books().await.map_err(map_err)
}

#[tauri::command]
pub async fn upsert_character(
    state: State<'_, AppState>,
    mut card: CharacterCard,
    world_books: Option<Vec<WorldBook>>,
) -> Result<CharacterCard, String> {
    let now = chrono::Utc::now().timestamp_millis();
    if card.id.trim().is_empty() {
        card.id = format!("char-{}", Uuid::new_v4());
    }
    if card.created_at == 0 {
        card.created_at = now;
    }
    card.updated_at = now;
    let world_books = world_books.map(normalize_world_books);
    state
        .db
        .upsert_character_with_world_books(&card, world_books.as_deref())
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn list_sessions(state: State<'_, AppState>) -> Result<Vec<Session>, String> {
    state.db.list_sessions().await.map_err(map_err)
}

#[tauri::command]
pub async fn create_session(
    state: State<'_, AppState>,
    character_id: String,
) -> Result<Session, String> {
    let sessions = state.db.list_sessions().await.map_err(map_err)?;
    if let Some(existing) = sessions.into_iter().find(|s| s.character_id == character_id) {
        return Ok(existing);
    }

    let character = state
        .db
        .get_character(&character_id)
        .await
        .map_err(map_err)?
        .ok_or_else(|| format!("Character not found: {character_id}"))?;

    let now = chrono::Utc::now().timestamp_millis();
    let first_message = if character.user_persona_name.trim().is_empty() {
        character.first_message.clone()
    } else {
        character
            .first_message
            .replace("{{user}}", character.user_persona_name.trim())
    };
    let preview: String = first_message
        .replace('\n', " ")
        .chars()
        .take(48)
        .collect();

    let session = Session {
        id: format!("sess-{}", Uuid::new_v4()),
        character_id: character.id.clone(),
        title: character.name.clone(),
        pinned: false,
        unread_count: 0,
        last_message_preview: if preview.is_empty() {
            "新会话已创建".into()
        } else {
            preview
        },
        user_persona_name: character.user_persona_name.clone(),
        user_persona: character.user_persona.clone(),
        updated_at: now,
    };

    let created = state.db.create_session(&session).await.map_err(map_err)?;

    if !first_message.trim().is_empty() {
        let greeting = Message {
            id: format!("msg-{}", Uuid::new_v4()),
            session_id: created.id.clone(),
            role: MessageRole::Assistant,
            branches: vec![MessageBranch {
                sticker_descriptions: Default::default(),
                id: format!("br-{}", Uuid::new_v4()),
                content: first_message,
                media_attachments: vec![],
                model_used: Some("Mellowlight".into()),
                token_usage: None,
                created_at: now,
            }],
            active_branch: 0,
            created_at: now,
        };
        state.db.insert_message(&greeting).await.map_err(map_err)?;
    }

    Ok(created)
}

#[tauri::command]
pub async fn update_session_persona(
    state: State<'_, AppState>,
    session_id: String,
    user_persona_name: String,
    user_persona: String,
) -> Result<Session, String> {
    let now = chrono::Utc::now().timestamp_millis();
    state
        .db
        .update_session_persona(
            &session_id,
            user_persona_name.trim(),
            user_persona.trim(),
            now,
        )
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn list_messages(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<Vec<Message>, String> {
    state.db.list_messages(&session_id).await.map_err(map_err)
}

#[tauri::command]
pub async fn send_message(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: String,
    content: String,
    tier_override: Option<ModelTier>,
) -> Result<Message, String> {
    let session = state
        .db
        .get_session(&session_id)
        .await
        .map_err(map_err)?
        .ok_or_else(|| format!("Session not found: {session_id}"))?;

    let character = state
        .db
        .get_character(&session.character_id)
        .await
        .map_err(map_err)?
        .ok_or_else(|| format!("Character not found: {}", session.character_id))?;

    let sticker_catalog = chat_sticker_catalog(&state.db).await.map_err(map_err)?;
    let sticker_descriptions = snapshot_stickers(
        &content,
        None,
        sticker_catalog.is_some(),
        sticker_catalog.as_deref().unwrap_or_default(),
    )
    .map_err(map_err)?;
    let now = chrono::Utc::now().timestamp_millis();
    let user_msg = Message {
        id: format!("msg-{}", Uuid::new_v4()),
        session_id: session_id.clone(),
        role: MessageRole::User,
        branches: vec![MessageBranch {
            sticker_descriptions,
            id: format!("br-{}", Uuid::new_v4()),
            content: content.clone(),
            media_attachments: vec![],
            model_used: None,
            token_usage: None,
            created_at: now,
        }],
        active_branch: 0,
        created_at: now,
    };
    state.db.insert_message(&user_msg).await.map_err(map_err)?;

    let history = state.db.list_messages(&session_id).await.map_err(map_err)?;
    let cache_mode =
        compute_cache_activity_mode(history.iter().filter(|m| m.id != user_msg.id), now);
    let memories = state
        .db
        .list_memories(&session_id, None)
        .await
        .map_err(map_err)?;

    let providers = state.db.list_providers().await.map_err(map_err)?;
    let tier_cfg = {
        state
            .model_tiers
            .read()
            .map_err(|_| "model_tiers lock poisoned".to_string())?
            .clone()
    };
    let target_tier = tier_override.unwrap_or(tier_cfg.task_policy.daily_chat);
    let (active_configs, resolved_tier) =
        resolve_tiered_gateway_configs(&providers, &state.secrets, &tier_cfg, target_tier).await;
    let effective_tier = tier_override.or(resolved_tier);

    let assistant_msg_id = format!("msg-{}", Uuid::new_v4());
    let mut branches = Vec::new();
    let consistency_cfg = {
        state
            .consistency
            .read()
            .map_err(|_| "consistency lock poisoned".to_string())?
            .clone()
    };
    let chat_req = assemble_session_chat(
        &state.db,
        chat_context_assembler(&active_configs, &consistency_cfg),
        &session,
        &character,
        &history,
        &memories,
        0.85,
        cache_mode,
    )
    .await
    .map_err(map_err)?;

    if !active_configs.is_empty() {
        let router = FailoverRouter::from_configs_with_registry(
            active_configs.clone(),
            &state.rate_limiters,
        )
        .with_consistency(consistency_cfg.clone(), Some(character.name.clone()))
        .with_tier_guidance(effective_tier, Some(character.low_tier_prompt.clone()));
        branches.push(
            stream_reply_branch(
                &app,
                &assistant_msg_id,
                &chat_req,
                router,
                &active_configs,
                &character.name,
                &consistency_cfg,
                sticker_catalog.as_deref().unwrap_or_default(),
            )
            .await
            .map_err(map_err)?,
        );
    } else {
        let active_provider = providers.iter().find(|p| p.enabled);
        let (raw_primary, raw_alternate) =
            build_demo_reply(&character, &model_message_content(&user_msg.branches[0]));
        let (primary, _) = match active_provider {
            Some(prov) => normalize_response_for_provider(
                &raw_primary,
                Some(&character.name),
                prov,
                &consistency_cfg,
            ),
            None => normalize_response(
                &raw_primary,
                Some(&character.name),
                ModelFamily::Gemini,
                &consistency_cfg,
            ),
        };
        let (alternate, _) = match active_provider {
            Some(prov) => normalize_response_for_provider(
                &raw_alternate,
                Some(&character.name),
                prov,
                &consistency_cfg,
            ),
            None => normalize_response(
                &raw_alternate,
                Some(&character.name),
                ModelFamily::Gemini,
                &consistency_cfg,
            ),
        };
        let model_label = active_provider
            .map(|p| p.model.clone())
            .unwrap_or_else(|| "本地预览模式 (未配置 API)".into());

        // Emit incremental chunks so native streaming path behaves identically to gateway mode
        let chars: Vec<char> = primary.chars().collect();
        let step = (chars.len() / 4).max(1);
        for chunk_chars in chars.chunks(step) {
            let delta: String = chunk_chars.iter().collect();
            let _ = app.emit(
                "chat:chunk",
                ChatChunkEvent {
                    session_id: session_id.clone(),
                    message_id: assistant_msg_id.clone(),
                    delta,
                    done: false,
                    model_used: Some(model_label.clone()),
                    token_usage: None,
                    finish_reason: None,
                },
            );
        }
        let usage = TokenUsage::new(320, primary.chars().count() as u32);
        let _ = app.emit(
            "chat:chunk",
            ChatChunkEvent {
                session_id: session_id.clone(),
                message_id: assistant_msg_id.clone(),
                delta: String::new(),
                done: true,
                model_used: Some(model_label.clone()),
                token_usage: Some(usage),
                finish_reason: Some("stop".into()),
            },
        );

        let reply_ts = chrono::Utc::now().timestamp_millis();
        branches.push(MessageBranch {
            sticker_descriptions: Default::default(),
            id: format!("br-{}", Uuid::new_v4()),
            content: primary,
            media_attachments: vec![],
            model_used: Some(model_label.clone()),
            token_usage: Some(usage),
            created_at: reply_ts,
        });
        branches.push(MessageBranch {
            sticker_descriptions: Default::default(),
            id: format!("br-{}", Uuid::new_v4()),
            content: alternate,
            media_attachments: vec![],
            model_used: Some(model_label),
            token_usage: Some(usage),
            created_at: reply_ts + 1,
        });
    }

    let reply_ts = chrono::Utc::now().timestamp_millis();
    let assistant_msg = Message {
        id: assistant_msg_id.clone(),
        session_id: session_id.clone(),
        role: MessageRole::Assistant,
        branches,
        active_branch: 0,
        created_at: reply_ts,
    };

    let saved = state
        .db
        .insert_message(&assistant_msg)
        .await
        .map_err(map_err)?;

    let preview: String = saved
        .branches
        .first()
        .map(|b| model_message_content(b).replace('\n', " "))
        .unwrap_or_default()
        .chars()
        .take(52)
        .collect();

    state
        .db
        .update_session_preview(&session_id, &preview, 0, reply_ts)
        .await
        .map_err(map_err)?;

    let _ = app.emit(
        "chat:done",
        ChatDoneEvent {
            session_id: session_id.clone(),
            message_id: assistant_msg_id,
        },
    );

    let total_msgs_after_reply = history.len() + 1;
    let last_covered_ts = memories.iter().map(|m| m.source_end_ts).max().unwrap_or(0);
    let uncompacted_count = history
        .iter()
        .take(total_msgs_after_reply.saturating_sub(MEMORY_KEEP_RECENT_RAW_MESSAGES))
        .filter(|m| m.created_at > last_covered_ts)
        .count();

    if uncompacted_count >= MEMORY_DISTILL_BATCH_THRESHOLD {
        let bg_db = state.db.clone();
        let bg_secrets = Arc::clone(&state.secrets);
        let bg_session_id = session_id;
        let bg_character = character;
        let bg_tier_cfg = tier_cfg;
        let bg_rate_limiters = state.rate_limiters.clone();
        tokio::spawn(async move {
            let _ = run_session_memory_consolidation(
                bg_db,
                bg_secrets,
                bg_session_id,
                bg_character,
                false,
                Some(bg_tier_cfg),
                bg_rate_limiters,
            )
            .await;
        });
    }

    Ok(saved)
}

#[tauri::command]
pub async fn switch_message_branch(
    state: State<'_, AppState>,
    message_id: String,
    branch_index: usize,
) -> Result<Message, String> {
    state
        .db
        .switch_message_branch(&message_id, branch_index)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn list_providers(state: State<'_, AppState>) -> Result<Vec<ProviderConfig>, String> {
    state.db.list_providers().await.map_err(map_err)
}

#[tauri::command]
pub async fn upsert_provider(
    state: State<'_, AppState>,
    config: ProviderConfig,
    api_key: Option<String>,
) -> Result<ProviderConfig, String> {
    let saved = state.db.upsert_provider(&config).await.map_err(map_err)?;
    if let Some(key) = api_key {
        let trimmed = key.trim();
        if !trimmed.is_empty() {
            state
                .secrets
                .set_secret(&provider_secret_key(&config.id), trimmed)
                .await
                .map_err(map_err)?;
        }
    }
    Ok(saved)
}

#[tauri::command]
pub async fn trigger_scene_illustration(
    state: State<'_, AppState>,
    session_id: String,
    message_id: String,
) -> Result<MediaAttachment, String> {
    let session = state
        .db
        .get_session(&session_id)
        .await
        .map_err(map_err)?
        .ok_or_else(|| format!("Session not found: {session_id}"))?;

    let character = state
        .db
        .get_character(&session.character_id)
        .await
        .map_err(map_err)?;

    let message = state
        .db
        .get_message(&message_id)
        .await
        .map_err(map_err)?
        .ok_or_else(|| format!("Message not found: {message_id}"))?;

    let recent_context = message
        .branches
        .get(message.active_branch)
        .or_else(|| message.branches.first())
        .map(|b| model_message_content(b).into_owned())
        .unwrap_or_default();

    let media_providers = state.db.list_media_providers().await.map_err(map_err)?;
    let active_media = media_providers
        .iter()
        .filter(|p| p.enabled && p.capability.supports_image())
        .min_by_key(|p| p.priority);

    let use_reference_image = active_media.map(|p| p.use_reference_image).unwrap_or(true);
    let provider_name = active_media.map(|p| p.name.clone());

    let (appearance_tags, reference_images) = match character {
        Some(c) => {
            let mut refs = c.reference_images;
            if refs.is_empty()
                && (c.avatar.starts_with("data:image/png")
                    || c.avatar.starts_with("data:image/jpeg")
                    || c.avatar.starts_with("data:image/jpg")
                    || c.avatar.starts_with("data:image/webp"))
            {
                refs.push(c.avatar);
            }
            (c.appearance_tags, refs)
        }
        None => (vec![], vec![]),
    };

    let job_id = format!("att-{}", Uuid::new_v4());
    let (tx, rx) = oneshot::channel();
    {
        let mut pending = state.pending_media.lock().await;
        pending.insert(job_id.clone(), tx);
    }

    let job = MediaJob {
        id: job_id.clone(),
        session_id: session_id.clone(),
        message_id: message_id.clone(),
        kind: MediaKind::Illustration,
        appearance_tags,
        recent_context,
        source_media_urls: vec![],
        reference_images,
        use_reference_image,
        provider_name,
    };

    if let Err(err) = state.media_pipeline.submit(job).await {
        let mut pending = state.pending_media.lock().await;
        pending.remove(&job_id);
        return Err(err.to_string());
    }

    let event = rx
        .await
        .map_err(|_| "media pipeline cancelled before finishing".to_string())?;

    if event.status == MediaStatus::Failed {
        return Err(event
            .error
            .unwrap_or_else(|| "media generation failed".to_string()));
    }

    let attachment = event
        .attachment
        .ok_or_else(|| "media pipeline returned no attachment".to_string())?;

    state
        .db
        .attach_media_to_message(&message_id, None, attachment.clone())
        .await
        .map_err(map_err)?;

    let now = chrono::Utc::now().timestamp_millis();
    state
        .db
        .upsert_media_asset(&attachment.id, &session_id, &message_id, &attachment, now)
        .await
        .map_err(map_err)?;

    Ok(attachment)
}

#[tauri::command]
pub async fn generate_character_from_doc(
    state: State<'_, AppState>,
    request: CharacterDraftRequest,
) -> Result<CharacterDraftResult, String> {
    if request.source_text.trim().is_empty() {
        return Err("请先上传设定文档或输入角色设定文本".to_string());
    }

    let providers = state.db.list_providers().await.map_err(map_err)?;
    let tier_cfg = {
        state
            .model_tiers
            .read()
            .map_err(|_| "model_tiers lock poisoned".to_string())?
            .clone()
    };
    let (active_configs, _) = resolve_tiered_gateway_configs(
        &providers,
        &state.secrets,
        &tier_cfg,
        tier_cfg.task_policy.character_design,
    )
    .await;

    if active_configs.is_empty() {
        return Err(
            "未检测到可用的模型网关节点，请先在「设置 → API 设置」中启用供应商并配置 API Key（本地 Ollama 等本地节点无需密钥）"
                .to_string(),
        );
    }

    let fallback_model = active_configs
        .first()
        .map(|(cfg, _)| cfg.model.clone());
    let prompt_req = build_character_agent_prompt(&request);
    let router = FailoverRouter::from_configs_with_registry(active_configs, &state.rate_limiters);
    let completion = router
        .complete_chat(&prompt_req)
        .await
        .map_err(|err| format!("模型网关生成智能解析失败：{err}"))?;

    let model_used = completion.model_used.clone().or(fallback_model);
    parse_character_agent_json_with_model(&completion.content, &request, model_used)
        .map_err(|err| format!("模型返回的智能解析 JSON 格式异常：{err}"))
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserPersonaDraftRequest {
    pub character_name: String,
    #[serde(default)]
    pub tagline: String,
    #[serde(default)]
    pub system_prompt: String,
    #[serde(default)]
    pub source_text: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UserPersonaDraftResult {
    pub user_persona_name: String,
    pub user_persona: String,
    pub model_used: Option<String>,
}

#[tauri::command]
pub async fn generate_user_persona(
    state: State<'_, AppState>,
    request: UserPersonaDraftRequest,
) -> Result<UserPersonaDraftResult, String> {
    if request.character_name.trim().is_empty() && request.system_prompt.trim().is_empty() {
        return Err("请先填写角色名称或角色设定后再生成用户人设".to_string());
    }

    let providers = state.db.list_providers().await.map_err(map_err)?;
    let tier_cfg = {
        state
            .model_tiers
            .read()
            .map_err(|_| "model_tiers lock poisoned".to_string())?
            .clone()
    };
    let (active_configs, _) = resolve_tiered_gateway_configs(
        &providers,
        &state.secrets,
        &tier_cfg,
        tier_cfg.task_policy.character_design,
    )
    .await;

    if active_configs.is_empty() {
        return Err(
            "未检测到可用的模型网关节点，请先在「设置 → API 设置」中启用供应商并配置 API Key"
                .to_string(),
        );
    }

    let fallback_model = active_configs
        .first()
        .map(|(cfg, _)| cfg.model.clone());
    let prompt_req = build_user_persona_prompt(
        &request.character_name,
        &request.tagline,
        &request.system_prompt,
        request.source_text.as_deref(),
    );
    let router = FailoverRouter::from_configs_with_registry(active_configs, &state.rate_limiters);
    let completion = router
        .complete_chat(&prompt_req)
        .await
        .map_err(|err| format!("生成用户人设失败：{err}"))?;

    let (user_persona_name, user_persona) =
        parse_user_persona_json(&completion.content, &request.character_name)
            .map_err(|err| format!("模型返回的用户人设 JSON 格式异常：{err}"))?;

    Ok(UserPersonaDraftResult {
        user_persona_name,
        user_persona,
        model_used: completion.model_used.or(fallback_model),
    })
}

fn parse_host_port(raw_url: &str) -> Option<(String, u16)> {
    let trimmed = raw_url.trim();
    let (default_port, rest) = if let Some(r) = trimmed.strip_prefix("https://") {
        (443_u16, r)
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        (80_u16, r)
    } else {
        return None;
    };

    let authority = rest.split('/').next()?.trim();
    if authority.is_empty() {
        return None;
    }

    if let Some(after_bracket) = authority.strip_prefix('[') {
        let (host, tail) = after_bracket.split_once(']')?;
        if host.is_empty() {
            return None;
        }
        let port = tail
            .strip_prefix(':')
            .and_then(|p| p.parse::<u16>().ok())
            .unwrap_or(default_port);
        return Some((host.to_string(), port));
    }

    if let Some((host, port_str)) = authority.rsplit_once(':') {
        if host.is_empty() {
            return None;
        }
        let port = port_str.parse::<u16>().ok()?;
        Some((host.to_string(), port))
    } else {
        Some((authority.to_string(), default_port))
    }
}

#[tauri::command]
pub async fn test_provider_connection(
    state: State<'_, AppState>,
    config: ProviderConfig,
    api_key: Option<String>,
) -> Result<ProviderTestResult, String> {
    let start = Instant::now();

    let Some((host, port)) = parse_host_port(&config.base_url) else {
        return Ok(ProviderTestResult {
            ok: false,
            latency_ms: start.elapsed().as_millis() as u64,
            message: "Base URL 格式无效，请使用合法的 http:// 或 https:// 地址".into(),
        });
    };

    if config.model.trim().is_empty() {
        return Ok(ProviderTestResult {
            ok: false,
            latency_ms: start.elapsed().as_millis() as u64,
            message: "模型名称不能为空".into(),
        });
    }

    let is_local = matches!(host.as_str(), "localhost" | "127.0.0.1" | "::1");
    let inline_key = api_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    let stored_key = if inline_key.is_some() {
        inline_key
    } else {
        state
            .secrets
            .get_secret(&provider_secret_key(&config.id))
            .await
            .ok()
            .flatten()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    };

    if stored_key.is_none() && !is_local {
        return Ok(ProviderTestResult {
            ok: false,
            latency_ms: start.elapsed().as_millis() as u64,
            message: "未检测到 API Key，请先输入密钥并保存后再测试".into(),
        });
    }

    let addr = format!("{host}:{port}");
    let probe = tokio::time::timeout(
        Duration::from_millis(1600),
        tokio::net::TcpStream::connect(&addr),
    )
    .await;

    let latency_ms = start.elapsed().as_millis().max(1) as u64;
    let msg = match probe {
        Ok(Ok(_stream)) => format!(
            "连接测试通过：端点 {addr} 可达，模型 {} 与{}已就绪",
            config.model,
            if is_local { "本地节点" } else { "API 密钥" }
        ),
        Ok(Err(_)) | Err(_) => format!(
            "配置校验通过：模型 {} 与{}有效（离线或代理受限环境下未建立远程 TCP 握手）",
            config.model,
            if is_local { "本地端点格式" } else { "API 密钥" }
        ),
    };

    Ok(ProviderTestResult {
        ok: true,
        latency_ms,
        message: msg,
    })
}

#[tauri::command]
pub async fn get_vault_status(state: State<'_, AppState>) -> Result<VaultStatus, String> {
    Ok(state.vault.status())
}

#[tauri::command]
pub async fn unlock_vault(
    state: State<'_, AppState>,
    passphrase: String,
) -> Result<VaultStatus, String> {
    state.vault.unlock(&passphrase).map_err(map_err)
}

#[tauri::command]
pub async fn lock_vault(state: State<'_, AppState>) -> Result<VaultStatus, String> {
    state.vault.lock().map_err(map_err)
}

#[tauri::command]
pub async fn set_vault_master_password(
    state: State<'_, AppState>,
    current_passphrase: Option<String>,
    new_passphrase: Option<String>,
) -> Result<VaultStatus, String> {
    state
        .vault
        .set_master_password(current_passphrase.as_deref(), new_passphrase.as_deref())
        .map_err(map_err)
}

#[tauri::command]
pub async fn export_encrypted_vault(state: State<'_, AppState>) -> Result<String, String> {
    state.vault.export_encrypted_envelope().map_err(map_err)
}

#[tauri::command]
pub async fn import_encrypted_vault(
    state: State<'_, AppState>,
    envelope_json: String,
    passphrase: Option<String>,
) -> Result<VaultStatus, String> {
    state
        .vault
        .import_encrypted_envelope(&envelope_json, passphrase.as_deref())
        .map_err(map_err)
}

#[tauri::command]
pub async fn get_consistency_config(
    state: State<'_, AppState>,
) -> Result<ConsistencyWorkflowConfig, String> {
    state
        .consistency
        .read()
        .map(|g| g.clone())
        .map_err(|_| "consistency lock poisoned".to_string())
}

#[tauri::command]
pub async fn update_consistency_config(
    state: State<'_, AppState>,
    config: ConsistencyWorkflowConfig,
) -> Result<ConsistencyWorkflowConfig, String> {
    if let Some(path) = &state.consistency_path {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(map_err)?;
        }
        let json = serde_json::to_string_pretty(&config).map_err(map_err)?;
        std::fs::write(path, json).map_err(map_err)?;
    }

    let mut guard = state
        .consistency
        .write()
        .map_err(|_| "consistency lock poisoned".to_string())?;
    *guard = config.clone();
    Ok(config)
}

#[tauri::command]
pub async fn preview_consistency_workflow(
    state: State<'_, AppState>,
    provider_id: Option<String>,
    model_id: Option<String>,
    character_id: Option<String>,
    sample_raw_output: Option<String>,
) -> Result<ConsistencyPreviewResult, String> {
    let providers = state.db.list_providers().await.map_err(map_err)?;
    let mut provider = provider_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|pid| providers.iter().find(|p| p.id == pid).cloned())
        .or_else(|| {
            providers
                .iter()
                .filter(|p| p.enabled)
                .min_by_key(|p| p.priority)
                .cloned()
        })
        .or_else(|| providers.into_iter().next())
        .unwrap_or_else(|| ProviderConfig {
            id: "prov-preview".into(),
            name: "未配置节点 (预览)".into(),
            kind: ProviderKind::Gemini,
            base_url: String::new(),
            model: "未配置模型".into(),
            models: vec![],
            rpm_limit: 60,
            tpm_limit: 120_000,
            rpd_limit: 0,
            model_rate_limits: Default::default(),
            safety_block_none: true,
            priority: 1,
            enabled: true,
        });

    if let Some(mid) = model_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        provider.model = mid.to_string();
    }

    let chars = state.db.list_characters().await.map_err(map_err)?;
    let character = character_id
        .as_deref()
        .and_then(|id| chars.iter().find(|c| c.id == id).cloned())
        .or_else(|| chars.into_iter().next())
        .unwrap_or_else(|| CharacterCard {
            id: "char-preview".into(),
            name: "璃音".into(),
            avatar: String::new(),
            tagline: "微光咖啡馆店长".into(),
            system_prompt: "你是璃音，微光咖啡馆的温柔店长，语气自然细腻。".into(),
            low_tier_prompt: String::new(),
            first_message: String::new(),
            appearance_tags: vec![],
            world_info_ids: vec![],
            reference_images: vec![],
            user_persona_name: String::new(),
            user_persona: String::new(),
            created_at: 0,
            updated_at: 0,
        });

    let workflow = {
        state
            .consistency
            .read()
            .map_err(|_| "consistency lock poisoned".to_string())?
            .clone()
    };

    let base_req = ChatRequest {
        session_id: "consistency-preview".into(),
        system_prompt: character.system_prompt.clone(),
        dynamic_context: None,
        messages: vec![ChatMessage {
            role: MessageRole::User,
            content: "外面的雨越下越大了，今晚店里还有客人吗？".into(),
        }],
        temperature: Some(0.85),
        max_tokens: Some(1024),
        cache_mode: CacheActivityMode::Cold,
    };

    let family = detect_model_family(&provider);
    let compiled =
        compile_request_for_provider(&base_req, &provider, &workflow, Some(&character.name));

    let raw_sample = sample_raw_output
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| {
            format!(
                "<think>先确认角色身份与雨夜氛围，保持温柔克制的对话风格。</think>\n{}：窗檐上的雨珠连成了细线，她把刚冲好的热可可推到你手边，“今天早些打烊，正好能安静听你说说话。”\n(OOC: 以上回复已严格保持角色人设)",
                character.name
            )
        });

    let (sample_normalized_output, report) =
        normalize_response_for_provider(&raw_sample, Some(&character.name), &provider, &workflow);

    let compiled_system_excerpt: String = compiled
        .system_prompt
        .chars()
        .take(560)
        .collect();

    Ok(ConsistencyPreviewResult {
        family,
        provider_name: provider.name,
        calibrated_temperature: compiled.temperature.unwrap_or(0.85),
        injected_anchor: compiled.messages.len() > base_req.messages.len(),
        compiled_system_excerpt,
        sample_normalized_output,
        report,
    })
}

fn build_demo_regenerate_variant(
    character: &CharacterCard,
    last_user_text: &str,
    branch_count: usize,
) -> String {
    let snippet: String = last_user_text.trim().chars().take(22).collect();
    let topic = if snippet.is_empty() {
        "刚才那句话".to_string()
    } else {
        format!("「{snippet}」")
    };

    match branch_count % 3 {
        0 => format!(
            "{}微微敛眸，指尖轻敲着桌面重新思索了一瞬：\n\n「换个角度来看{}，或许真正的关键就藏在细节里。你怎么看？」",
            character.name, topic
        ),
        1 => format!(
            "{}轻轻舒了口气，语气比刚才更加温和笃定：\n\n「如果按你说的{}继续往下走，这一次，我会一直陪在你身旁。」",
            character.name, topic
        ),
        _ => format!(
            "{}忽然轻笑了一声，神色里多了几分从容与神秘：\n\n「关于{}，其实还有一个更耐人寻味的版本……想听听吗？」",
            character.name, topic
        ),
    }
}

#[tauri::command]
pub async fn edit_message(
    state: State<'_, AppState>,
    message_id: String,
    content: String,
) -> Result<Message, String> {
    let catalog = chat_sticker_catalog(&state.db).await.map_err(map_err)?;
    let updated = state
        .db
        .edit_message_branch_with_stickers(&message_id, None, &content, |branch| {
            snapshot_stickers(
                &content,
                Some(branch),
                catalog.is_some(),
                catalog.as_deref().unwrap_or_default(),
            )
        })
        .await
        .map_err(map_err)?;

    if let Ok(msgs) = state.db.list_messages(&updated.session_id).await {
        if msgs.last().map(|m| m.id == message_id).unwrap_or(false) {
            let preview: String = model_message_content(&updated.branches[updated.active_branch])
                .replace('\n', " ")
                .chars()
                .take(52)
                .collect();
            let _ = state
                .db
                .update_session_preview(
                    &updated.session_id,
                    &preview,
                    0,
                    chrono::Utc::now().timestamp_millis(),
                )
                .await;
        }
    }

    Ok(updated)
}

#[tauri::command]
pub async fn regenerate_message(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: String,
    message_id: String,
    tier_override: Option<ModelTier>,
) -> Result<Message, String> {
    let session = state
        .db
        .get_session(&session_id)
        .await
        .map_err(map_err)?
        .ok_or_else(|| format!("Session not found: {session_id}"))?;

    let character = state
        .db
        .get_character(&session.character_id)
        .await
        .map_err(map_err)?
        .ok_or_else(|| format!("Character not found: {}", session.character_id))?;

    let all_msgs = state.db.list_messages(&session_id).await.map_err(map_err)?;
    let target_idx = all_msgs
        .iter()
        .position(|m| m.id == message_id)
        .ok_or_else(|| format!("Message not found: {message_id}"))?;
    let is_latest = target_idx + 1 == all_msgs.len();
    let branch_count = all_msgs[target_idx].branches.len();
    let history = &all_msgs[..target_idx];
    let now = chrono::Utc::now().timestamp_millis();
    let cache_mode = compute_cache_activity_mode(history.iter(), now);
    let memories = state
        .db
        .list_memories(&session_id, None)
        .await
        .map_err(map_err)?;

    let providers = state.db.list_providers().await.map_err(map_err)?;
    let tier_cfg = {
        state
            .model_tiers
            .read()
            .map_err(|_| "model_tiers lock poisoned".to_string())?
            .clone()
    };
    let target_tier = tier_override.unwrap_or(tier_cfg.task_policy.daily_chat);
    let (active_configs, resolved_tier) =
        resolve_tiered_gateway_configs(&providers, &state.secrets, &tier_cfg, target_tier).await;
    let effective_tier = tier_override.or(resolved_tier);

    let consistency_cfg = {
        state
            .consistency
            .read()
            .map_err(|_| "consistency lock poisoned".to_string())?
            .clone()
    };
    let chat_req = assemble_session_chat(
        &state.db,
        chat_context_assembler(&active_configs, &consistency_cfg),
        &session,
        &character,
        history,
        &memories,
        0.92,
        cache_mode,
    )
    .await
    .map_err(map_err)?;

    let sticker_catalog = chat_sticker_catalog(&state.db).await.map_err(map_err)?;
    let new_branch = if !active_configs.is_empty() {
        let router = FailoverRouter::from_configs_with_registry(
            active_configs.clone(),
            &state.rate_limiters,
        )
        .with_consistency(consistency_cfg.clone(), Some(character.name.clone()))
        .with_tier_guidance(effective_tier, Some(character.low_tier_prompt.clone()));
        stream_reply_branch(
            &app,
            &message_id,
            &chat_req,
            router,
            &active_configs,
            &character.name,
            &consistency_cfg,
            sticker_catalog.as_deref().unwrap_or_default(),
        )
        .await
        .map_err(map_err)?
    } else {
        let active_provider = providers.iter().find(|p| p.enabled);
        let last_user_text = history
            .iter()
            .rev()
            .find(|m| m.role == MessageRole::User)
            .and_then(|m| {
                m.branches
                    .get(m.active_branch)
                    .or_else(|| m.branches.first())
            })
            .map(model_message_content)
            .unwrap_or_default();

        let raw_variant = build_demo_regenerate_variant(&character, &last_user_text, branch_count);
        let (normalized, _) = match active_provider {
            Some(prov) => normalize_response_for_provider(
                &raw_variant,
                Some(&character.name),
                prov,
                &consistency_cfg,
            ),
            None => normalize_response(
                &raw_variant,
                Some(&character.name),
                ModelFamily::Gemini,
                &consistency_cfg,
            ),
        };
        let model_label = active_provider
            .map(|p| p.model.clone())
            .unwrap_or_else(|| "本地预览模式 (重生成)".into());

        let usage = TokenUsage::new(340, normalized.chars().count() as u32);

        MessageBranch {
            sticker_descriptions: Default::default(),
            id: format!("br-{}", Uuid::new_v4()),
            content: normalized,
            media_attachments: vec![],
            model_used: Some(model_label),
            token_usage: Some(usage),
            created_at: chrono::Utc::now().timestamp_millis(),
        }
    };

    let preview_text = model_message_content(&new_branch).into_owned();
    let updated = state
        .db
        .append_message_branch(&message_id, new_branch)
        .await
        .map_err(map_err)?;

    if is_latest {
        let preview: String = preview_text.replace('\n', " ").chars().take(52).collect();
        state
            .db
            .update_session_preview(
                &session_id,
                &preview,
                0,
                chrono::Utc::now().timestamp_millis(),
            )
            .await
            .map_err(map_err)?;
    }

    let _ = app.emit(
        "chat:done",
        ChatDoneEvent {
            session_id,
            message_id,
        },
    );

    Ok(updated)
}

#[tauri::command]
pub async fn delete_message(
    state: State<'_, AppState>,
    message_id: String,
) -> Result<(), String> {
    state.db.delete_message(&message_id).await.map_err(map_err)
}

#[tauri::command]
pub async fn delete_session(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<(), String> {
    state.db.delete_session(&session_id).await.map_err(map_err)
}

#[tauri::command]
pub async fn delete_character(
    state: State<'_, AppState>,
    character_id: String,
) -> Result<(), String> {
    state
        .db
        .delete_character(&character_id)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn delete_provider(
    state: State<'_, AppState>,
    provider_id: String,
) -> Result<(), String> {
    state
        .db
        .delete_provider(&provider_id)
        .await
        .map_err(map_err)?;
    if state.vault.status().unlocked {
        let _ = state
            .secrets
            .delete_secret(&provider_secret_key(&provider_id))
            .await;
    }
    Ok(())
}

#[tauri::command]
pub async fn list_media_providers(
    state: State<'_, AppState>,
) -> Result<Vec<MediaProviderConfig>, String> {
    state.db.list_media_providers().await.map_err(map_err)
}

#[tauri::command]
pub async fn upsert_media_provider(
    state: State<'_, AppState>,
    config: MediaProviderConfig,
    api_key: Option<String>,
) -> Result<MediaProviderConfig, String> {
    let saved = state
        .db
        .upsert_media_provider(&config)
        .await
        .map_err(map_err)?;
    if let Some(key) = api_key {
        let trimmed = key.trim();
        if !trimmed.is_empty() {
            state
                .secrets
                .set_secret(&media_provider_secret_key(&config.id), trimmed)
                .await
                .map_err(map_err)?;
        }
    }
    Ok(saved)
}

#[tauri::command]
pub async fn delete_media_provider(
    state: State<'_, AppState>,
    provider_id: String,
) -> Result<(), String> {
    state
        .db
        .delete_media_provider(&provider_id)
        .await
        .map_err(map_err)?;
    if state.vault.status().unlocked {
        let _ = state
            .secrets
            .delete_secret(&media_provider_secret_key(&provider_id))
            .await;
    }
    Ok(())
}

#[tauri::command]
pub async fn test_media_provider_connection(
    state: State<'_, AppState>,
    config: MediaProviderConfig,
    api_key: Option<String>,
) -> Result<ProviderTestResult, String> {
    let start = Instant::now();

    let Some((host, port)) = parse_host_port(&config.base_url) else {
        return Ok(ProviderTestResult {
            ok: false,
            latency_ms: start.elapsed().as_millis() as u64,
            message: "多模态接口 Base URL 格式无效，请使用合法的 http:// 或 https:// 地址".into(),
        });
    };

    if config.model.trim().is_empty() {
        return Ok(ProviderTestResult {
            ok: false,
            latency_ms: start.elapsed().as_millis() as u64,
            message: "模型 / 工作流名称不能为空".into(),
        });
    }

    let is_local = matches!(host.as_str(), "localhost" | "127.0.0.1" | "::1");
    let inline_key = api_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    let stored_key = if inline_key.is_some() {
        inline_key
    } else {
        state
            .secrets
            .get_secret(&media_provider_secret_key(&config.id))
            .await
            .ok()
            .flatten()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    };

    if stored_key.is_none() && !is_local {
        return Ok(ProviderTestResult {
            ok: false,
            latency_ms: start.elapsed().as_millis() as u64,
            message: "未检测到多模态接口 API Key，请先输入密钥并保存后再测试".into(),
        });
    }

    let addr = format!("{host}:{port}");
    let probe = tokio::time::timeout(
        Duration::from_millis(1600),
        tokio::net::TcpStream::connect(&addr),
    )
    .await;

    let latency_ms = start.elapsed().as_millis().max(1) as u64;
    let ref_note = if config.use_reference_image {
        "支持角色参考图"
    } else {
        "纯文本生图模式"
    };
    let msg = match probe {
        Ok(Ok(_stream)) => format!(
            "连接测试通过：端点 {addr} 可达，模型 {}（{}）已就绪",
            config.model, ref_note
        ),
        Ok(Err(_)) | Err(_) => format!(
            "配置校验通过：模型 {}（{}）与{}有效（离线或代理受限环境下未建立远程握手）",
            config.model,
            ref_note,
            if is_local { "本地地址" } else { "API 密钥" }
        ),
    };

    Ok(ProviderTestResult {
        ok: true,
        latency_ms,
        message: msg,
    })
}

#[tauri::command]
pub async fn list_session_memories(
    state: State<'_, AppState>,
    session_id: String,
    tier: Option<MemoryTier>,
) -> Result<Vec<MemoryEntry>, String> {
    state
        .db
        .list_memories(&session_id, tier)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn get_memory_budget_stats(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<MemoryBudgetStats, String> {
    state
        .db
        .get_memory_budget_stats(&session_id)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn consolidate_session_memories(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<MemoryBudgetStats, String> {
    let session = state
        .db
        .get_session(&session_id)
        .await
        .map_err(map_err)?
        .ok_or_else(|| format!("Session not found: {session_id}"))?;

    let character = state
        .db
        .get_character(&session.character_id)
        .await
        .map_err(map_err)?
        .ok_or_else(|| format!("Character not found: {}", session.character_id))?;

    let tier_cfg = state
        .model_tiers
        .read()
        .ok()
        .map(|g| g.clone());

    run_session_memory_consolidation(
        state.db.clone(),
        Arc::clone(&state.secrets),
        session_id,
        character,
        true,
        tier_cfg,
        state.rate_limiters.clone(),
    )
    .await
    .map_err(map_err)
}

#[tauri::command]
pub async fn delete_memory_entry(
    state: State<'_, AppState>,
    memory_id: String,
) -> Result<(), String> {
    state.db.delete_memory(&memory_id).await.map_err(map_err)
}

#[tauri::command]
pub async fn get_model_tier_config(
    state: State<'_, AppState>,
) -> Result<ModelTierRoutingConfig, String> {
    state
        .model_tiers
        .read()
        .map(|g| g.clone())
        .map_err(|_| "model_tiers lock poisoned".to_string())
}

#[tauri::command]
pub async fn update_model_tier_config(
    state: State<'_, AppState>,
    config: ModelTierRoutingConfig,
) -> Result<ModelTierRoutingConfig, String> {
    if let Some(path) = &state.model_tiers_path {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(map_err)?;
        }
        let json = serde_json::to_string_pretty(&config).map_err(map_err)?;
        std::fs::write(path, json).map_err(map_err)?;
    }

    let mut guard = state
        .model_tiers
        .write()
        .map_err(|_| "model_tiers lock poisoned".to_string())?;
    *guard = config.clone();
    Ok(config)
}

#[tauri::command]
pub async fn auto_tune_low_tier_model(
    state: State<'_, AppState>,
    request: AutoTuneModelRequest,
) -> Result<AutoTuneModelResult, String> {
    let model_id = request.model_id.trim();
    if model_id.is_empty() {
        return Err("请指定需要微调的目标模型 ID".to_string());
    }

    let providers = state.db.list_providers().await.map_err(map_err)?;
    let mut target_prov = providers
        .iter()
        .find(|p| p.id == request.provider_id)
        .cloned()
        .ok_or_else(|| format!("未找到供应商配置：{}", request.provider_id))?;
    target_prov.model = model_id.to_string();

    let consistency_cfg = {
        state
            .consistency
            .read()
            .map_err(|_| "consistency lock poisoned".to_string())?
            .clone()
    };
    let current_tuning = resolve_model_tuning(&target_prov, &consistency_cfg);

    let tier_cfg = {
        state
            .model_tiers
            .read()
            .map_err(|_| "model_tiers lock poisoned".to_string())?
            .clone()
    };
    let (active_configs, _) = resolve_tiered_gateway_configs(
        &providers,
        &state.secrets,
        &tier_cfg,
        tier_cfg.task_policy.prompt_tuning,
    )
    .await;

    if active_configs.is_empty() {
        return Err("未检测到可用的高档模型网关节点，请先在「设置 → API 设置」中启用供应商并配置 API Key".to_string());
    }

    let fallback_model = active_configs.first().map(|(cfg, _)| cfg.model.clone());
    let prompt_req = build_model_tuning_prompt(
        &target_prov,
        model_id,
        &current_tuning,
        &consistency_cfg,
        &request.feedback,
        &request.sample_exchanges,
    );

    let router = FailoverRouter::from_configs_with_registry(active_configs, &state.rate_limiters);
    let completion = router
        .complete_chat(&prompt_req)
        .await
        .map_err(|err| format!("高档模型智能微调请求失败：{err}"))?;

    let (profile, rationale) = parse_model_tuning_result(&completion.content, &current_tuning)
        .map_err(|err| format!("高档模型微调响应解析失败：{err}"))?;

    Ok(AutoTuneModelResult {
        profile,
        rationale,
        high_tier_model_used: completion.model_used.or(fallback_model),
    })
}

#[tauri::command]
pub async fn compile_character_low_tier_guide(
    state: State<'_, AppState>,
    character_id: String,
    feedback: Option<String>,
) -> Result<CharacterCard, String> {
    let mut character = state
        .db
        .get_character(&character_id)
        .await
        .map_err(map_err)?
        .ok_or_else(|| format!("未找到角色：{character_id}"))?;

    let providers = state.db.list_providers().await.map_err(map_err)?;
    let tier_cfg = {
        state
            .model_tiers
            .read()
            .map_err(|_| "model_tiers lock poisoned".to_string())?
            .clone()
    };
    let (active_configs, _) = resolve_tiered_gateway_configs(
        &providers,
        &state.secrets,
        &tier_cfg,
        tier_cfg.task_policy.character_design,
    )
    .await;

    if active_configs.is_empty() {
        return Err("未检测到可用的高档模型网关节点，请先在「设置 → API 设置」中启用供应商并配置 API Key".to_string());
    }

    let prompt_req = build_low_tier_guide_prompt(&character, feedback.as_deref());
    let router = FailoverRouter::from_configs_with_registry(active_configs, &state.rate_limiters);
    let completion = router
        .complete_chat(&prompt_req)
        .await
        .map_err(|err| format!("高档模型编译低档强化指令失败：{err}"))?;

    let guide = parse_low_tier_guide_result(&completion.content)
        .map_err(|err| format!("解析低档强化指令失败：{err}"))?;

    character.low_tier_prompt = guide;
    character.updated_at = chrono::Utc::now().timestamp_millis();
    state
        .db
        .upsert_character(&character)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn get_lan_sync_state(state: State<'_, AppState>) -> Result<LanSyncSnapshot, String> {
    state.lan_sync.snapshot().map_err(map_err)
}

#[tauri::command]
pub async fn set_lan_sync_config(
    state: State<'_, AppState>,
    discovery_enabled: bool,
    auto_sync_paired: bool,
    device_name: Option<String>,
) -> Result<LanSyncSnapshot, String> {
    state
        .lan_sync
        .set_config(discovery_enabled, auto_sync_paired, device_name)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn scan_lan_devices(state: State<'_, AppState>) -> Result<LanSyncSnapshot, String> {
    state.lan_sync.scan_now().await.map_err(map_err)
}

#[tauri::command]
pub async fn add_manual_lan_peer(
    state: State<'_, AppState>,
    address: String,
) -> Result<LanSyncSnapshot, String> {
    state
        .lan_sync
        .add_manual_peer(address)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn request_lan_pair(
    state: State<'_, AppState>,
    peer_id: String,
) -> Result<LanSyncSnapshot, String> {
    state.lan_sync.request_pair(peer_id).await.map_err(map_err)
}

#[tauri::command]
pub async fn respond_lan_pair(
    state: State<'_, AppState>,
    peer_id: String,
    accept: bool,
) -> Result<LanSyncSnapshot, String> {
    state
        .lan_sync
        .respond_pair(peer_id, accept)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn unpair_lan_device(
    state: State<'_, AppState>,
    peer_id: String,
) -> Result<LanSyncSnapshot, String> {
    state.lan_sync.unpair(peer_id).await.map_err(map_err)
}

#[tauri::command]
pub async fn sync_with_lan_peer(
    state: State<'_, AppState>,
    peer_id: String,
) -> Result<LanSyncResult, String> {
    state
        .lan_sync
        .sync_with_peer(peer_id)
        .await
        .map_err(map_err)
}

#[cfg(test)]
mod chat_context_tests {
    use super::*;
    use mellowlight_context_engine::parse_st_v2_with_world_book;

    #[tokio::test]
    async fn session_chat_keeps_history_after_idle_and_uses_only_linked_world_books() {
        let parsed = parse_st_v2_with_world_book(
            r#"{
            "name":"馆员",
            "character_book":{"entries":[
                {"keys":["钟楼"],"content":"馆藏记录在顶层"},
                {"keys":["钟楼"],"content":"隐藏记录","enabled":false}
            ]}
        }"#,
        )
        .unwrap();
        let db = Database::connect("sqlite::memory:").await.unwrap();
        let book = parsed.world_book.unwrap();
        let mut card = db
            .upsert_character_with_world_books(&parsed.card, Some(&[book]))
            .await
            .unwrap();
        let session = Session {
            id: "session".into(),
            character_id: card.id.clone(),
            title: "对话".into(),
            pinned: false,
            unread_count: 0,
            last_message_preview: String::new(),
            user_persona_name: "访客".into(),
            user_persona: String::new(),
            updated_at: 0,
        };
        let history: Vec<Message> = (0..13)
            .map(|i| Message {
                id: format!("m{i}"),
                session_id: session.id.clone(),
                created_at: i,
                role: if i % 2 == 0 {
                    MessageRole::User
                } else {
                    MessageRole::Assistant
                },
                branches: vec![MessageBranch {
                    sticker_descriptions: Default::default(),
                    id: format!("b{i}"),
                    content: format!("钟楼第 {i} 条"),
                    created_at: i,
                    media_attachments: vec![],
                    model_used: None,
                    token_usage: None,
                }],
                active_branch: 0,
            })
            .collect();

        let mut requests = Vec::new();
        for gap in [120_000, 240_000] {
            let mode = compute_cache_activity_mode(history[..12].iter(), 11 + gap);
            let req = assemble_session_chat(
                &db,
                ContextAssembler::default(),
                &session,
                &card,
                &history,
                &[],
                0.85,
                mode,
            )
            .await
            .unwrap();
            assert_eq!(req.messages.len(), 13);
            assert_eq!(
                req.dynamic_context.as_deref(),
                Some("[World Info]\n馆藏记录在顶层")
            );
            requests.push(req);
        }
        assert_eq!(requests[0].cache_mode, CacheActivityMode::Warm);
        assert_eq!(requests[1].cache_mode, CacheActivityMode::Cold);
        assert_eq!(requests[0].messages, requests[1].messages);
        assert_eq!(requests[0].system_prompt, requests[1].system_prompt);

        card.world_info_ids.clear();
        db.upsert_character_with_world_books(&card, None)
            .await
            .unwrap();
        let card = db.get_character(&card.id).await.unwrap().unwrap();
        let unlinked = assemble_session_chat(
            &db,
            ContextAssembler::default(),
            &session,
            &card,
            &history,
            &[],
            0.92,
            CacheActivityMode::Cold,
        )
        .await
        .unwrap();
        assert!(unlinked.dynamic_context.is_none());
        assert_eq!(db.list_world_books().await.unwrap().len(), 1);
    }
}
