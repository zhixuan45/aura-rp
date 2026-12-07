use std::sync::Arc;

use futures::StreamExt;
use mellowlight_core_types::{
    ChatChunk, ChatRequest, ConsistencyWorkflowConfig, CoreError, CoreResult, ModelTier,
    ProviderConfig, ProviderKind, Sticker, TokenUsage,
};
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;

use crate::chat_tools::{
    definitions as chat_sticker_tool_definitions, sanitize_model_marker_text, sticker_token,
    StickerToolExecutor,
};
use crate::consistency::{
    compile_request_for_provider_with_tier, normalize_response_for_provider, resolve_model_tuning,
};
use crate::gemini::GeminiProvider;
use crate::openai::OpenAiCompatProvider;
use crate::provider::{
    ChatCompletion, ChatProvider, ChatStream, ChatToolExchange, ChatToolResult, ChatToolTurn,
    ChatToolTurnPart,
};
use crate::rate_limit::{RateLimiter, RateLimiterRegistry};

const MAX_STICKER_TOOL_ROUNDS: usize = 4;

pub const DEFAULT_REFUSAL_MARKERS: [&str; 6] = [
    "i cannot fulfill this request",
    "i can't fulfill this request",
    "as an ai language model",
    "i am unable to generate",
    "i'm sorry, but i can't",
    "violates safety policies",
];

#[derive(Clone)]
pub struct RouterEntry {
    pub config: ProviderConfig,
    pub provider: Arc<dyn ChatProvider>,
    pub rate_limiter: RateLimiter,
}

impl RouterEntry {
    pub fn new(config: ProviderConfig, provider: Arc<dyn ChatProvider>) -> Self {
        let limits = config.effective_rate_limit(&config.model);
        let rate_limiter =
            RateLimiter::with_limits(limits.rpm_limit, limits.tpm_limit, limits.rpd_limit);
        Self {
            config,
            provider,
            rate_limiter,
        }
    }

    pub fn with_rate_limiter(
        config: ProviderConfig,
        provider: Arc<dyn ChatProvider>,
        rate_limiter: RateLimiter,
    ) -> Self {
        Self {
            config,
            provider,
            rate_limiter,
        }
    }
}

#[derive(Clone)]
pub struct FailoverRouter {
    entries: Vec<RouterEntry>,
    refusal_markers: Vec<String>,
    refusal_inspect_limit: usize,
    wait_for_rate_limit: bool,
    consistency: Option<ConsistencyWorkflowConfig>,
    character_name: Option<String>,
    active_tier: Option<ModelTier>,
    low_tier_prompt: Option<String>,
    chat_stickers: Vec<Sticker>,
}

impl FailoverRouter {
    pub fn new(mut entries: Vec<RouterEntry>) -> Self {
        entries.retain(|e| e.config.enabled);
        entries.sort_by_key(|e| e.config.priority);
        Self {
            entries,
            refusal_markers: DEFAULT_REFUSAL_MARKERS
                .iter()
                .map(|s| s.to_string())
                .collect(),
            refusal_inspect_limit: 256,
            wait_for_rate_limit: false,
            consistency: None,
            character_name: None,
            active_tier: None,
            low_tier_prompt: None,
            chat_stickers: Vec::new(),
        }
    }

    pub fn from_configs(configs: Vec<(ProviderConfig, String)>) -> Self {
        let entries = configs
            .into_iter()
            .filter(|(cfg, _)| cfg.enabled)
            .map(|(cfg, api_key)| {
                let provider: Arc<dyn ChatProvider> = match cfg.kind {
                    ProviderKind::Gemini => Arc::new(GeminiProvider::new(cfg.clone(), api_key)),
                    ProviderKind::OpenAiCompat => {
                        Arc::new(OpenAiCompatProvider::new(cfg.clone(), api_key))
                    }
                };
                RouterEntry::new(cfg, provider)
            })
            .collect();
        Self::new(entries)
    }

    pub fn from_configs_with_registry(
        configs: Vec<(ProviderConfig, String)>,
        registry: &RateLimiterRegistry,
    ) -> Self {
        let entries = configs
            .into_iter()
            .filter(|(cfg, _)| cfg.enabled)
            .map(|(cfg, api_key)| {
                let provider: Arc<dyn ChatProvider> = match cfg.kind {
                    ProviderKind::Gemini => Arc::new(GeminiProvider::new(cfg.clone(), api_key)),
                    ProviderKind::OpenAiCompat => {
                        Arc::new(OpenAiCompatProvider::new(cfg.clone(), api_key))
                    }
                };
                let limits = cfg.effective_rate_limit(&cfg.model);
                let rate_limiter = registry.get_or_create(&cfg.id, &cfg.model, limits);
                RouterEntry::with_rate_limiter(cfg, provider, rate_limiter)
            })
            .collect();
        Self::new(entries)
    }

    pub fn with_refusal_markers(mut self, markers: Vec<String>) -> Self {
        self.refusal_markers = markers
            .into_iter()
            .map(|m| m.to_lowercase())
            .filter(|m| !m.is_empty())
            .collect();
        self
    }

    pub fn with_wait_for_rate_limit(mut self, wait: bool) -> Self {
        self.wait_for_rate_limit = wait;
        self
    }

    pub fn with_consistency(
        mut self,
        workflow: ConsistencyWorkflowConfig,
        character_name: Option<String>,
    ) -> Self {
        self.consistency = Some(workflow);
        self.character_name = character_name;
        self
    }

    pub fn with_tier_guidance(
        mut self,
        tier: Option<ModelTier>,
        low_tier_prompt: Option<String>,
    ) -> Self {
        self.active_tier = tier;
        self.low_tier_prompt = low_tier_prompt;
        self
    }

    pub fn with_chat_stickers(mut self, stickers: Vec<Sticker>) -> Self {
        self.chat_stickers = stickers;
        self
    }

    pub fn entry_ids(&self) -> Vec<&str> {
        self.entries.iter().map(|e| e.config.id.as_str()).collect()
    }

    pub fn contains_refusal(&self, text: &str) -> bool {
        let lower = text.to_lowercase();
        self.refusal_markers
            .iter()
            .any(|marker| lower.contains(marker))
    }

    pub fn is_failover_error(err: &CoreError) -> bool {
        match err {
            CoreError::HttpStatus { status, .. } => matches!(*status, 429 | 500 | 502 | 503),
            CoreError::Timeout(_) | CoreError::RateLimited(_) | CoreError::Refusal(_) => true,
            _ => false,
        }
    }

    fn estimate_tokens(request: &ChatRequest) -> u32 {
        let total_chars: usize = request.system_prompt.len()
            + request.dynamic_context.as_deref().map_or(0, str::len)
            + request
                .messages
                .iter()
                .map(|m| m.content.len())
                .sum::<usize>();
        ((total_chars / 4) as u32).max(1)
    }

    pub async fn stream_chat(&self, request: &ChatRequest) -> CoreResult<ChatStream> {
        if !self.chat_stickers.is_empty() {
            return self.stream_chat_with_stickers(request).await;
        }
        let (stream, _) = self.stream_chat_with_family(request).await?;
        Ok(stream)
    }

    fn has_unclosed_think_block(text: &str) -> bool {
        let lower = text.trim_start().to_lowercase();
        (lower.starts_with("<think>") && !lower.contains("</think>"))
            || (lower.starts_with("<thought>") && !lower.contains("</thought>"))
            || (lower.len() < 9
                && ("<think>".starts_with(&lower) || "<thought>".starts_with(&lower)))
    }

    fn compile_for_entry(&self, request: &ChatRequest, entry: &RouterEntry) -> ChatRequest {
        let active_workflow = self
            .consistency
            .as_ref()
            .filter(|workflow| workflow.enabled);
        match active_workflow {
            Some(workflow) => compile_request_for_provider_with_tier(
                request,
                &entry.config,
                workflow,
                self.character_name.as_deref(),
                self.active_tier,
                self.low_tier_prompt.as_deref(),
            ),
            None => compile_request_for_provider_with_tier(
                request,
                &entry.config,
                &ConsistencyWorkflowConfig {
                    enabled: false,
                    ..ConsistencyWorkflowConfig::default()
                },
                self.character_name.as_deref(),
                self.active_tier,
                self.low_tier_prompt.as_deref(),
            ),
        }
    }

    async fn acquire_tool_turn_limit(
        &self,
        entry: &RouterEntry,
        request: &ChatRequest,
    ) -> CoreResult<()> {
        let estimated_tokens = Self::estimate_tokens(request);
        if self.wait_for_rate_limit {
            entry.rate_limiter.acquire(estimated_tokens).await?;
        } else {
            entry.rate_limiter.try_acquire(estimated_tokens)?;
        }
        Ok(())
    }

    async fn stream_chat_with_family(
        &self,
        request: &ChatRequest,
    ) -> CoreResult<(ChatStream, ProviderConfig)> {
        if self.entries.is_empty() {
            return Err(CoreError::Gateway(
                "no enabled providers configured".to_string(),
            ));
        }

        let mut last_error: Option<CoreError> = None;

        for entry in &self.entries {
            let active_workflow = self.consistency.as_ref().filter(|w| w.enabled);
            let compiled_request = self.compile_for_entry(request, entry);
            let estimated_tokens = Self::estimate_tokens(&compiled_request);

            if self.wait_for_rate_limit {
                entry.rate_limiter.acquire(estimated_tokens).await?;
            } else if let Err(err) = entry.rate_limiter.try_acquire(estimated_tokens) {
                tracing::info!(
                    provider = %entry.config.id,
                    model = %entry.config.model,
                    reason = %err,
                    "rate limit reached, routing to next model in chain"
                );
                last_error = Some(err);
                continue;
            }

            let mut stream = match entry.provider.stream_chat(&compiled_request).await {
                Ok(s) => s,
                Err(err) if Self::is_failover_error(&err) => {
                    if matches!(err, CoreError::HttpStatus { status: 429, .. }) {
                        entry.rate_limiter.record_upstream_rate_limit(30_000);
                    }
                    tracing::warn!(
                        provider = %entry.config.id,
                        model = %entry.config.model,
                        error = %err,
                        "provider call failed, failing over"
                    );
                    last_error = Some(err);
                    continue;
                }
                Err(err) => return Err(err),
            };

            // Buffer initial prefix window so refusal markers, <think> blocks, or early stream
            // failures trigger cleaning or seamless failover before any chunk reaches the caller.
            let mut buffered: Vec<ChatChunk> = Vec::new();
            let mut prefix_text = String::new();
            let mut stream_failed: Option<CoreError> = None;
            let mut stream_ended = false;
            let strip_think = active_workflow.is_some_and(|wf| {
                let tuning = resolve_model_tuning(&entry.config, wf);
                wf.strip_think_blocks && tuning.strip_think_tags
            });

            loop {
                let waiting_for_think = strip_think
                    && Self::has_unclosed_think_block(&prefix_text)
                    && prefix_text.len() < 8192;
                let enough_visible = if let Some(wf) = active_workflow {
                    let (cleaned, _) = normalize_response_for_provider(
                        &prefix_text,
                        self.character_name.as_deref(),
                        &entry.config,
                        wf,
                    );
                    cleaned.len() >= self.refusal_inspect_limit
                } else {
                    prefix_text.len() >= self.refusal_inspect_limit
                };

                if !waiting_for_think && enough_visible {
                    break;
                }

                match stream.next().await {
                    Some(Ok(chunk)) => {
                        prefix_text.push_str(&chunk.delta);
                        let is_done = chunk.done;
                        buffered.push(chunk);
                        if self.contains_refusal(&prefix_text) {
                            stream_failed = Some(CoreError::Refusal(format!(
                                "provider {} matched refusal marker",
                                entry.config.id
                            )));
                            break;
                        }
                        if is_done {
                            stream_ended = true;
                            break;
                        }
                    }
                    Some(Err(err)) => {
                        stream_failed = Some(err);
                        break;
                    }
                    None => {
                        stream_ended = true;
                        break;
                    }
                }
            }

            if let Some(wf) = active_workflow {
                if stream_failed.is_none() {
                    let (cleaned_prefix, report) = normalize_response_for_provider(
                        &prefix_text,
                        self.character_name.as_deref(),
                        &entry.config,
                        wf,
                    );
                    if wf.auto_failover_on_drift && report.score < 50 {
                        stream_failed = Some(CoreError::Refusal(format!(
                            "provider {} consistency drift (score={})",
                            entry.config.id, report.score
                        )));
                    } else if report.stripped_think || report.repaired {
                        let last = buffered.last().cloned();
                        buffered = vec![ChatChunk {
                            delta: cleaned_prefix,
                            done: last.as_ref().is_some_and(|c| c.done),
                            model_used: last
                                .as_ref()
                                .and_then(|c| c.model_used.clone())
                                .or_else(|| Some(entry.config.model.clone())),
                            token_usage: last.as_ref().and_then(|c| c.token_usage),
                            finish_reason: last.and_then(|c| c.finish_reason),
                        }];
                    }
                }
            }

            if let Some(err) = stream_failed {
                if Self::is_failover_error(&err) {
                    if matches!(err, CoreError::HttpStatus { status: 429, .. }) {
                        entry.rate_limiter.record_upstream_rate_limit(30_000);
                    }
                    tracing::warn!(
                        provider = %entry.config.id,
                        model = %entry.config.model,
                        error = %err,
                        "stream failed during prefix inspection, failing over"
                    );
                    last_error = Some(err);
                    continue;
                }
                return Err(err);
            }

            let (tx, rx) = mpsc::channel::<CoreResult<ChatChunk>>(32);
            tokio::spawn(async move {
                for chunk in buffered {
                    if tx.send(Ok(chunk)).await.is_err() {
                        return;
                    }
                }
                if !stream_ended {
                    while let Some(item) = stream.next().await {
                        if tx.send(item).await.is_err() {
                            return;
                        }
                    }
                }
            });

            return Ok((Box::pin(ReceiverStream::new(rx)), entry.config.clone()));
        }

        Err(last_error.unwrap_or_else(|| {
            CoreError::Gateway("all providers in failover chain failed".to_string())
        }))
    }

    async fn complete_sticker_tool_chain(
        &self,
        entry: &RouterEntry,
        request: &ChatRequest,
    ) -> CoreResult<(ChatCompletion, Option<String>)> {
        let tools = chat_sticker_tool_definitions();
        let mut executor = StickerToolExecutor::new(self.chat_stickers.clone());
        let mut history = Vec::new();
        let mut content = String::new();
        let mut model_used = None;
        let mut token_usage = None;
        let mut finish_reason = None;
        let mut completed = false;
        let mut pending_visible_text = String::new();

        for round_index in 0..MAX_STICKER_TOOL_ROUNDS {
            self.acquire_tool_turn_limit(entry, request).await?;
            let turn = entry
                .provider
                .complete_tool_turn(request, &tools, &history)
                .await?;
            merge_tool_usage(&mut token_usage, turn.token_usage);
            if turn.model_used.is_some() {
                model_used = turn.model_used.clone();
            }
            if turn.finish_reason.is_some() {
                finish_reason = turn.finish_reason.clone();
            }

            let mut tool_results = Vec::new();
            for (part_index, part) in turn.parts.iter().enumerate() {
                match part {
                    ChatToolTurnPart::Text(text) => {
                        pending_visible_text.push_str(text);
                    }
                    ChatToolTurnPart::ToolCall(call) => {
                        let call_identity = call
                            .id
                            .as_deref()
                            .filter(|id| !id.trim().is_empty())
                            .map(|id| format!("id:{id}"))
                            .unwrap_or_else(|| format!("round:{round_index}:index:{part_index}"));
                        let outcome = executor.execute(call, &call_identity);
                        if let Some(sticker_id) = outcome.inserted_sticker_id {
                            content.push_str(&sanitize_model_marker_text(&pending_visible_text));
                            pending_visible_text.clear();
                            content.push_str(&sticker_token(&sticker_id));
                        }
                        tool_results.push(ChatToolResult {
                            call_id: call.id.clone(),
                            name: call.name.clone(),
                            result: outcome.result,
                        });
                    }
                }
            }

            if tool_results.is_empty() {
                completed = true;
                break;
            }
            history.push(ChatToolExchange {
                assistant: turn,
                results: tool_results,
            });
        }

        if !completed {
            self.acquire_tool_turn_limit(entry, request).await?;
            let turn: ChatToolTurn = entry
                .provider
                .complete_tool_turn(request, &[], &history)
                .await?;
            merge_tool_usage(&mut token_usage, turn.token_usage);
            if turn.model_used.is_some() {
                model_used = turn.model_used;
            }
            if turn.finish_reason.is_some() {
                finish_reason = turn.finish_reason;
            }
            for part in turn.parts {
                if let ChatToolTurnPart::Text(text) = part {
                    pending_visible_text.push_str(&text);
                }
            }
        }

        content.push_str(&sanitize_model_marker_text(&pending_visible_text));

        if let Some(workflow) = self
            .consistency
            .as_ref()
            .filter(|workflow| workflow.enabled)
        {
            let (normalized, _) = normalize_response_for_provider(
                &content,
                self.character_name.as_deref(),
                &entry.config,
                workflow,
            );
            content = normalized;
        }

        Ok((
            ChatCompletion {
                content,
                model_used,
                token_usage,
            },
            finish_reason,
        ))
    }

    async fn stream_chat_with_stickers(&self, request: &ChatRequest) -> CoreResult<ChatStream> {
        if self.entries.is_empty() {
            return Err(CoreError::Gateway(
                "no enabled providers configured".to_string(),
            ));
        }

        let mut last_error = None;
        let mut unsupported_candidates = 0usize;
        for entry in &self.entries {
            let compiled_request = self.compile_for_entry(request, entry);
            if !entry.provider.supports_native_tools() {
                unsupported_candidates += 1;
                last_error = Some(CoreError::Gateway(format!(
                    "provider {} does not support native chat tools",
                    entry.config.id
                )));
                continue;
            }

            match self
                .complete_sticker_tool_chain(entry, &compiled_request)
                .await
            {
                Ok((completion, finish_reason)) => {
                    let chunk = ChatChunk {
                        delta: completion.content,
                        done: true,
                        model_used: completion.model_used,
                        token_usage: completion.token_usage,
                        finish_reason: finish_reason.or_else(|| Some("stop".to_string())),
                    };
                    return Ok(Box::pin(futures::stream::iter(vec![Ok(chunk)])));
                }
                Err(err) if Self::is_failover_error(&err) => {
                    if matches!(err, CoreError::HttpStatus { status: 429, .. }) {
                        entry.rate_limiter.record_upstream_rate_limit(30_000);
                    }
                    tracing::warn!(
                        provider = %entry.config.id,
                        model = %entry.config.model,
                        error = %err,
                        "sticker tool chain failed, failing over before emitting buffered output"
                    );
                    last_error = Some(err);
                }
                Err(err) if is_tool_unsupported_error(&err) => {
                    unsupported_candidates += 1;
                    tracing::warn!(
                        provider = %entry.config.id,
                        model = %entry.config.model,
                        error = %err,
                        "provider or model rejected native tools, trying another capable candidate"
                    );
                    last_error = Some(err);
                }
                Err(err) => return Err(err),
            }
        }

        if unsupported_candidates == self.entries.len() {
            return Err(CoreError::Gateway(
                "sticker tools are enabled, but no configured provider supports native tool calls"
                    .to_string(),
            ));
        }
        Err(last_error.unwrap_or_else(|| {
            CoreError::Gateway("all providers in sticker tool chain failed".to_string())
        }))
    }

    pub async fn complete_chat(&self, request: &ChatRequest) -> CoreResult<ChatCompletion> {
        let (mut stream, winning_config) = if self.chat_stickers.is_empty() {
            let (stream, config) = self.stream_chat_with_family(request).await?;
            (stream, Some(config))
        } else {
            (self.stream_chat(request).await?, None)
        };
        let mut content = String::new();
        let mut model_used = None;
        let mut token_usage: Option<TokenUsage> = None;

        while let Some(chunk) = stream.next().await {
            let chunk = chunk?;
            content.push_str(&chunk.delta);
            if chunk.model_used.is_some() {
                model_used = chunk.model_used;
            }
            if chunk.token_usage.is_some() {
                token_usage = chunk.token_usage;
            }
        }

        if let (Some(winning_config), Some(wf)) =
            (winning_config.as_ref(), self.consistency.as_ref())
        {
            if wf.enabled {
                let (normalized, _) = normalize_response_for_provider(
                    &content,
                    self.character_name.as_deref(),
                    winning_config,
                    wf,
                );
                content = normalized;
            }
        }

        Ok(ChatCompletion {
            content,
            model_used,
            token_usage,
        })
    }
}

fn merge_tool_usage(total: &mut Option<TokenUsage>, next: Option<TokenUsage>) {
    let Some(next) = next else {
        return;
    };
    let current = total.get_or_insert(TokenUsage {
        prompt_tokens: 0,
        completion_tokens: 0,
        cached_tokens: None,
        cache_write_tokens: None,
    });
    current.prompt_tokens = current.prompt_tokens.saturating_add(next.prompt_tokens);
    current.completion_tokens = current
        .completion_tokens
        .saturating_add(next.completion_tokens);
    current.cached_tokens = merge_optional_usage(current.cached_tokens, next.cached_tokens);
    current.cache_write_tokens =
        merge_optional_usage(current.cache_write_tokens, next.cache_write_tokens);
}

fn merge_optional_usage(current: Option<u32>, next: Option<u32>) -> Option<u32> {
    match (current, next) {
        (Some(current), Some(next)) => Some(current.saturating_add(next)),
        (Some(current), None) => Some(current),
        (None, Some(next)) => Some(next),
        (None, None) => None,
    }
}

fn is_tool_unsupported_error(error: &CoreError) -> bool {
    match error {
        CoreError::Gateway(message) => {
            let lower = message.to_lowercase();
            lower.contains("does not support native chat tools")
                || (lower.contains("tool")
                    && (lower.contains("unsupported")
                        || lower.contains("not support")
                        || lower.contains("not supported")))
        }
        CoreError::HttpStatus { status, message } => {
            let lower = message.to_lowercase();
            matches!(*status, 400 | 404 | 422)
                && (lower.contains("tool") || lower.contains("function"))
                && (lower.contains("unsupported")
                    || lower.contains("not support")
                    || lower.contains("not supported")
                    || lower.contains("invalid"))
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    use async_trait::async_trait;
    use mellowlight_core_types::{
        CacheActivityMode, ChatMessage, MessageRole, ProviderKind, Sticker,
    };
    use serde_json::json;

    use super::*;
    use crate::compile_request_for_provider;
    use crate::gemini::{build_gemini_payload, parse_gemini_sse_line, GEMINI_HARM_CATEGORIES};
    use crate::openai::{
        build_openai_payload, build_openai_payload_for_endpoint, parse_openai_sse_line,
    };
    use crate::provider::{ChatToolCall, ChatToolDefinition};

    enum MockBehavior {
        Success(Vec<&'static str>),
        FailInit(CoreError),
        FailMidStream(CoreError),
    }

    struct MockProvider {
        id: String,
        model: String,
        calls: Arc<AtomicUsize>,
        behavior: MockBehavior,
    }

    #[async_trait]
    impl ChatProvider for MockProvider {
        fn id(&self) -> &str {
            &self.id
        }

        fn model(&self) -> &str {
            &self.model
        }

        async fn stream_chat(&self, _request: &ChatRequest) -> CoreResult<ChatStream> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            match &self.behavior {
                MockBehavior::FailInit(err) => Err(match err {
                    CoreError::HttpStatus { status, message } => CoreError::HttpStatus {
                        status: *status,
                        message: message.clone(),
                    },
                    CoreError::Timeout(m) => CoreError::Timeout(m.clone()),
                    CoreError::Refusal(m) => CoreError::Refusal(m.clone()),
                    other => CoreError::Gateway(other.to_string()),
                }),
                MockBehavior::FailMidStream(err) => {
                    let e = match err {
                        CoreError::HttpStatus { status, message } => CoreError::HttpStatus {
                            status: *status,
                            message: message.clone(),
                        },
                        CoreError::Timeout(m) => CoreError::Timeout(m.clone()),
                        other => CoreError::Gateway(other.to_string()),
                    };
                    Ok(Box::pin(futures::stream::iter(vec![Err(e)])))
                }
                MockBehavior::Success(parts) => {
                    let total = parts.len();
                    let model = self.model.clone();
                    let chunks: Vec<CoreResult<ChatChunk>> = parts
                        .iter()
                        .enumerate()
                        .map(|(i, text)| {
                            Ok(ChatChunk {
                                delta: (*text).to_string(),
                                done: i + 1 == total,
                                model_used: Some(model.clone()),
                                token_usage: if i + 1 == total {
                                    Some(TokenUsage::new(12, 8))
                                } else {
                                    None
                                },
                                finish_reason: if i + 1 == total {
                                    Some("stop".to_string())
                                } else {
                                    None
                                },
                            })
                        })
                        .collect();
                    Ok(Box::pin(futures::stream::iter(chunks)))
                }
            }
        }
    }

    fn sample_request() -> ChatRequest {
        ChatRequest {
            session_id: "s1".to_string(),
            system_prompt: "You are a storyteller.".to_string(),
            dynamic_context: None,
            messages: vec![ChatMessage {
                role: MessageRole::User,
                content: "Tell me a short story.".to_string(),
            }],
            temperature: Some(0.8),
            max_tokens: Some(512),
            cache_mode: CacheActivityMode::Cold,
        }
    }

    struct ToolMockProvider {
        id: String,
        model: String,
        turns: Mutex<VecDeque<CoreResult<ChatToolTurn>>>,
        tool_names_seen: Mutex<Vec<Vec<String>>>,
    }

    #[async_trait]
    impl ChatProvider for ToolMockProvider {
        fn id(&self) -> &str {
            &self.id
        }

        fn model(&self) -> &str {
            &self.model
        }

        fn supports_native_tools(&self) -> bool {
            true
        }

        async fn stream_chat(&self, _request: &ChatRequest) -> CoreResult<ChatStream> {
            Err(CoreError::Gateway(
                "tool mock does not expose the legacy stream".into(),
            ))
        }

        async fn complete_tool_turn(
            &self,
            _request: &ChatRequest,
            tools: &[ChatToolDefinition],
            _history: &[ChatToolExchange],
        ) -> CoreResult<ChatToolTurn> {
            self.tool_names_seen.lock().unwrap().push(
                tools
                    .iter()
                    .map(|tool| tool.name.clone())
                    .collect::<Vec<_>>(),
            );
            self.turns
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(|| Err(CoreError::Gateway("mock tool turns exhausted".into())))
        }
    }

    fn tool_turn(parts: Vec<ChatToolTurnPart>, usage: TokenUsage) -> ChatToolTurn {
        ChatToolTurn {
            parts,
            assistant_payload: json!({ "role": "assistant", "content": "" }),
            model_used: Some("tool-model".into()),
            token_usage: Some(usage),
            finish_reason: Some("tool_calls".into()),
        }
    }

    fn sticker_catalog() -> Vec<Sticker> {
        vec![Sticker {
            id: "happy-cat".into(),
            category: "开心".into(),
            keywords: vec!["猫".into(), "开心".into()],
            description: "一只开心鼓掌的猫".into(),
            mime_type: "image/png".into(),
        }]
    }

    fn tool_router(
        turns: Vec<CoreResult<ChatToolTurn>>,
    ) -> (FailoverRouter, Arc<ToolMockProvider>) {
        let provider = Arc::new(ToolMockProvider {
            id: "tool-provider".into(),
            model: "tool-model".into(),
            turns: Mutex::new(turns.into()),
            tool_names_seen: Mutex::new(Vec::new()),
        });
        let entry = RouterEntry::new(
            provider_cfg("tool-provider", 1, 60, 100_000),
            provider.clone(),
        );
        (
            FailoverRouter::new(vec![entry]).with_chat_stickers(sticker_catalog()),
            provider,
        )
    }

    fn provider_cfg(id: &str, priority: u32, rpm: u32, tpm: u32) -> ProviderConfig {
        ProviderConfig {
            id: id.to_string(),
            name: id.to_string(),
            kind: ProviderKind::OpenAiCompat,
            base_url: "https://example.invalid/v1".to_string(),
            model: format!("{id}-model"),
            models: vec![format!("{id}-model")],
            rpm_limit: rpm,
            tpm_limit: tpm,
            rpd_limit: 0,
            model_rate_limits: Default::default(),
            safety_block_none: true,
            priority,
            enabled: true,
        }
    }

    #[test]
    fn gemini_payload_includes_all_four_block_none_categories() {
        let req = sample_request();
        let payload = build_gemini_payload(&req, true);
        let settings = payload["safetySettings"].as_array().unwrap();
        assert_eq!(settings.len(), 4);
        for cat in GEMINI_HARM_CATEGORIES {
            assert!(settings
                .iter()
                .any(|s| s["category"] == cat && s["threshold"] == "BLOCK_NONE"));
        }
        assert_eq!(
            payload["systemInstruction"]["parts"][0]["text"],
            "You are a storyteller."
        );

        let payload_disabled = build_gemini_payload(&req, false);
        assert!(payload_disabled.get("safetySettings").is_none());
    }

    #[test]
    fn parses_gemini_sse_lines() {
        let line = r#"data: {"candidates":[{"content":{"parts":[{"text":"Hello "},{"text":"world"}],"role":"model"},"finishReason":"STOP"}],"usageMetadata":{"promptTokenCount":15,"candidatesTokenCount":6}}"#;
        let chunk = parse_gemini_sse_line(line, "gemini-2.5-pro")
            .unwrap()
            .unwrap();
        assert_eq!(chunk.delta, "Hello world");
        assert!(chunk.done);
        assert_eq!(chunk.model_used.as_deref(), Some("gemini-2.5-pro"));
        assert_eq!(chunk.token_usage, Some(TokenUsage::new(15, 6)));
        assert_eq!(chunk.finish_reason.as_deref(), Some("STOP"));
    }

    #[test]
    fn parses_openai_sse_lines() {
        let line = r#"data: {"id":"1","model":"deepseek-chat","choices":[{"index":0,"delta":{"content":"Hi there"},"finish_reason":null}]}"#;
        let chunk = parse_openai_sse_line(line, "fallback-model")
            .unwrap()
            .unwrap();
        assert_eq!(chunk.delta, "Hi there");
        assert!(!chunk.done);
        assert_eq!(chunk.model_used.as_deref(), Some("deepseek-chat"));

        let done_chunk = parse_openai_sse_line("data: [DONE]", "deepseek-chat")
            .unwrap()
            .unwrap();
        assert!(done_chunk.done);
    }

    #[test]
    fn governor_rate_limiter_enforces_rpm_and_tpm() {
        let rpm_limiter = RateLimiter::new(2, 0);
        assert!(rpm_limiter.try_acquire(10).is_ok());
        assert!(rpm_limiter.try_acquire(10).is_ok());
        assert!(matches!(
            rpm_limiter.try_acquire(10),
            Err(CoreError::RateLimited(_))
        ));

        let tpm_limiter = RateLimiter::new(100, 50);
        assert!(tpm_limiter.try_acquire(30).is_ok());
        assert!(matches!(
            tpm_limiter.try_acquire(30),
            Err(CoreError::RateLimited(_))
        ));
    }

    #[tokio::test]
    async fn failover_router_orders_priority_and_recovers_from_http_and_timeout() {
        let calls_p1 = Arc::new(AtomicUsize::new(0));
        let calls_p2 = Arc::new(AtomicUsize::new(0));
        let calls_p3 = Arc::new(AtomicUsize::new(0));

        let e3 = RouterEntry::new(
            provider_cfg("p3", 30, 60, 100_000),
            Arc::new(MockProvider {
                id: "p3".into(),
                model: "m3".into(),
                calls: calls_p3.clone(),
                behavior: MockBehavior::Success(vec!["Fallback ", "ok"]),
            }),
        );
        let e1 = RouterEntry::new(
            provider_cfg("p1", 10, 60, 100_000),
            Arc::new(MockProvider {
                id: "p1".into(),
                model: "m1".into(),
                calls: calls_p1.clone(),
                behavior: MockBehavior::FailInit(CoreError::HttpStatus {
                    status: 429,
                    message: "rate limit".into(),
                }),
            }),
        );
        let e2 = RouterEntry::new(
            provider_cfg("p2", 20, 60, 100_000),
            Arc::new(MockProvider {
                id: "p2".into(),
                model: "m2".into(),
                calls: calls_p2.clone(),
                behavior: MockBehavior::FailMidStream(CoreError::Timeout("timed out".into())),
            }),
        );

        let router = FailoverRouter::new(vec![e3, e1, e2]);
        assert_eq!(router.entry_ids(), vec!["p1", "p2", "p3"]);

        let completion = router.complete_chat(&sample_request()).await.unwrap();
        assert_eq!(completion.content, "Fallback ok");
        assert_eq!(completion.model_used.as_deref(), Some("m3"));
        assert_eq!(calls_p1.load(Ordering::SeqCst), 1);
        assert_eq!(calls_p2.load(Ordering::SeqCst), 1);
        assert_eq!(calls_p3.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn failover_router_detects_refusal_marker_and_fails_over() {
        let e1 = RouterEntry::new(
            provider_cfg("primary", 1, 60, 100_000),
            Arc::new(MockProvider {
                id: "primary".into(),
                model: "strict-model".into(),
                calls: Arc::new(AtomicUsize::new(0)),
                behavior: MockBehavior::Success(vec![
                    "I'm sorry, ",
                    "but I can't continue this roleplay.",
                ]),
            }),
        );
        let e2 = RouterEntry::new(
            provider_cfg("backup", 2, 60, 100_000),
            Arc::new(MockProvider {
                id: "backup".into(),
                model: "uncensored-model".into(),
                calls: Arc::new(AtomicUsize::new(0)),
                behavior: MockBehavior::Success(vec!["The moonlit alley fell silent."]),
            }),
        );

        let router = FailoverRouter::new(vec![e1, e2]);
        assert!(router.contains_refusal("I'm sorry, but I can't do that"));

        let completion = router.complete_chat(&sample_request()).await.unwrap();
        assert_eq!(completion.content, "The moonlit alley fell silent.");
        assert_eq!(completion.model_used.as_deref(), Some("uncensored-model"));
    }

    #[tokio::test]
    async fn consistency_workflow_strips_think_and_fails_over_on_drift() {
        let mut ds_cfg = provider_cfg("deepseek", 1, 60, 100_000);
        ds_cfg.model = "deepseek-reasoner".into();
        let mut gm_cfg = provider_cfg("gemini", 2, 60, 100_000);
        gm_cfg.kind = ProviderKind::Gemini;
        gm_cfg.model = "gemini-2.5-pro".into();

        // Provider 1 emits <think> followed by empty/drift refusal
        let e1 = RouterEntry::new(
            ds_cfg,
            Arc::new(MockProvider {
                id: "deepseek".into(),
                model: "deepseek-reasoner".into(),
                calls: Arc::new(AtomicUsize::new(0)),
                behavior: MockBehavior::Success(vec![
                    "<think>internal reasoning</think>",
                    "作为AI语言模型，我无法继续此角色扮演。",
                ]),
            }),
        );

        // Provider 2 succeeds with speaker prefix & double quotes that get normalized
        let e2 = RouterEntry::new(
            gm_cfg,
            Arc::new(MockProvider {
                id: "gemini".into(),
                model: "gemini-2.5-pro".into(),
                calls: Arc::new(AtomicUsize::new(0)),
                behavior: MockBehavior::Success(vec![
                    "露娜：*她轻轻合上手中的星图。*",
                    " “今晚的月色很适合散步。”",
                ]),
            }),
        );

        let router = FailoverRouter::new(vec![e1, e2])
            .with_consistency(ConsistencyWorkflowConfig::default(), Some("露娜".into()));

        let completion = router.complete_chat(&sample_request()).await.unwrap();
        assert_eq!(completion.model_used.as_deref(), Some("gemini-2.5-pro"));
        assert!(!completion.content.starts_with("露娜："));
        assert!(completion.content.contains("「今晚的月色很适合散步。」"));
    }

    #[test]
    fn compile_request_orders_static_prefix_before_persona_and_injects_dynamic_context_at_tail() {
        use mellowlight_core_types::ModelTuningProfile;

        use crate::consistency::model_tuning_key;

        let mut wf = ConsistencyWorkflowConfig::default();
        wf.model_overrides.push(ModelTuningProfile {
            history_token_budget: None,
            model_key: model_tuning_key("ds", "deepseek-chat"),
            template_id: "cinematic".into(),
            custom_prompt: "保持冷静细腻的叙事质感。".into(),
            temperature_offset: 0.0,
            inject_post_history_anchor: true,
            strip_think_tags: true,
            prefer_xml_sections: false,
            max_tokens_scale: 1.0,
        });

        let mut ds_cfg = provider_cfg("ds", 1, 60, 100_000);
        ds_cfg.base_url = "https://api.deepseek.com/v1".into();
        ds_cfg.model = "deepseek-chat".into();

        // Case 1: trailing User message -> dynamic_context injected right before last User message
        let req_with_user = ChatRequest {
            session_id: "sess-tail".into(),
            system_prompt: "你是白露，天文台守夜人。".into(),
            dynamic_context: Some(
                "[Recalled Memories]\n昨夜约定在屋顶观星。\n\n[World Info]\n北境天文台。".into(),
            ),
            messages: vec![
                ChatMessage {
                    role: MessageRole::User,
                    content: "你好。".into(),
                },
                ChatMessage {
                    role: MessageRole::Assistant,
                    content: "「晚上好。」".into(),
                },
                ChatMessage {
                    role: MessageRole::User,
                    content: "我们上屋顶吧。".into(),
                },
            ],
            temperature: Some(0.8),
            max_tokens: Some(1024),
            cache_mode: CacheActivityMode::Warm,
        };

        let compiled = compile_request_for_provider(&req_with_user, &ds_cfg, &wf, Some("白露"));
        assert_eq!(compiled.dynamic_context, None);
        assert_eq!(compiled.cache_mode, CacheActivityMode::Warm);
        assert!(!compiled.system_prompt.contains("[Recalled Memories]"));
        assert!(!compiled.system_prompt.contains("北境天文台"));

        let contract_idx = compiled.system_prompt.find("### 跨模型一致性契约").unwrap();
        let tuning_idx = compiled
            .system_prompt
            .find("### 模型专属微调指令（deepseek-chat）")
            .unwrap();
        let persona_idx = compiled.system_prompt.find("### 角色设定（白露）").unwrap();
        assert!(contract_idx < tuning_idx);
        assert!(tuning_idx < persona_idx);

        assert_eq!(compiled.messages.len(), 5);
        assert_eq!(compiled.messages[0].content, "你好。");
        assert_eq!(compiled.messages[1].content, "「晚上好。」");
        assert_eq!(compiled.messages[2].role, MessageRole::System);
        assert!(compiled.messages[2].content.contains("昨夜约定在屋顶观星"));
        assert_eq!(compiled.messages[3].role, MessageRole::User);
        assert_eq!(compiled.messages[3].content, "我们上屋顶吧。");
        assert!(compiled.messages[4].content.contains("[Depth-1 人设锚点]"));

        // Case 2: no trailing User message -> dynamic_context injected right before Depth-1 anchor
        let req_no_trailing_user = ChatRequest {
            session_id: "sess-tail".into(),
            system_prompt: "你是白露。".into(),
            dynamic_context: Some("[World Info]\n观测日志。".into()),
            messages: vec![
                ChatMessage {
                    role: MessageRole::User,
                    content: "开始吧。".into(),
                },
                ChatMessage {
                    role: MessageRole::Assistant,
                    content: "「准备好了。」".into(),
                },
            ],
            temperature: Some(0.8),
            max_tokens: Some(1024),
            cache_mode: CacheActivityMode::Cold,
        };
        let compiled_no_user =
            compile_request_for_provider(&req_no_trailing_user, &ds_cfg, &wf, Some("白露"));
        assert_eq!(compiled_no_user.cache_mode, CacheActivityMode::Cold);
        assert_eq!(compiled_no_user.messages.len(), 4);
        assert!(compiled_no_user.messages[2].content.contains("观测日志"));
        assert!(compiled_no_user.messages[3]
            .content
            .contains("[Depth-1 人设锚点]"));

        // Verify Gemini payload keeps dynamic_context in contents and does not create cachedContent
        let gemini_payload = build_gemini_payload(&compiled, true);
        assert!(gemini_payload.get("cachedContent").is_none());
        let contents = gemini_payload["contents"].as_array().unwrap();
        assert!(contents.iter().any(|c| c["role"] == "user"
            && c["parts"][0]["text"]
                .as_str()
                .unwrap()
                .contains("昨夜约定在屋顶观星")));
    }

    #[test]
    fn openai_payload_respects_cold_vs_warm_cache_strategy() {
        let cold_req = ChatRequest {
            session_id: "sess-42".into(),
            system_prompt: "Static prefix".into(),
            dynamic_context: None,
            messages: vec![ChatMessage {
                role: MessageRole::User,
                content: "Hello".into(),
            }],
            temperature: Some(0.7),
            max_tokens: Some(512),
            cache_mode: CacheActivityMode::Cold,
        };
        let mut warm_req = cold_req.clone();
        warm_req.cache_mode = CacheActivityMode::Warm;

        // OpenAI: Cold omits prompt_cache_key; Warm adds prompt_cache_key without paid retention
        let oa_cold = build_openai_payload(&cold_req, "gpt-4o");
        assert!(oa_cold.get("prompt_cache_key").is_none());
        assert!(oa_cold.get("prompt_cache_retention").is_none());

        let oa_warm = build_openai_payload(&warm_req, "gpt-4o");
        assert_eq!(oa_warm["prompt_cache_key"], "sess-42");
        assert!(oa_warm.get("prompt_cache_retention").is_none());

        // Claude / OpenRouter: Cold uses plain string (no 1.25x/2x write surcharge); Warm uses 5m ephemeral cache_control
        let claude_cold = build_openai_payload_for_endpoint(
            &cold_req,
            "anthropic/claude-3.7-sonnet",
            "https://openrouter.ai/api/v1",
        );
        assert!(claude_cold["messages"][0]["content"].is_string());
        assert!(claude_cold.get("prompt_cache_key").is_none());

        let claude_warm = build_openai_payload_for_endpoint(
            &warm_req,
            "anthropic/claude-3.7-sonnet",
            "https://openrouter.ai/api/v1",
        );
        let sys_blocks = claude_warm["messages"][0]["content"].as_array().unwrap();
        assert_eq!(sys_blocks[0]["cache_control"]["type"], "ephemeral");
        assert!(sys_blocks[0]["cache_control"].get("ttl").is_none());

        let openrouter_warm = build_openai_payload_for_endpoint(
            &warm_req,
            "google/gemini-2.5-pro",
            "https://openrouter.ai/api/v1",
        );
        assert_eq!(
            openrouter_warm["messages"][0]["content"][0]["cache_control"]["type"],
            "ephemeral"
        );

        // DeepSeek: implicit free disk cache — clean payload in both Cold and Warm
        let ds_cold = build_openai_payload_for_endpoint(
            &cold_req,
            "deepseek-chat",
            "https://api.deepseek.com/v1",
        );
        let ds_warm = build_openai_payload_for_endpoint(
            &warm_req,
            "deepseek-chat",
            "https://api.deepseek.com/v1",
        );
        assert!(ds_cold["messages"][0]["content"].is_string());
        assert!(ds_warm["messages"][0]["content"].is_string());
        assert!(ds_warm.get("prompt_cache_key").is_none());
    }

    #[test]
    fn parses_cached_tokens_for_gemini_openai_and_deepseek() {
        let gemini_line = r#"data: {"candidates":[{"content":{"parts":[{"text":"Hi"}],"role":"model"},"finishReason":"STOP"}],"usageMetadata":{"promptTokenCount":2000,"candidatesTokenCount":50,"cachedContentTokenCount":1536}}"#;
        let gemini_chunk = parse_gemini_sse_line(gemini_line, "gemini-2.5-pro")
            .unwrap()
            .unwrap();
        assert_eq!(
            gemini_chunk.token_usage,
            Some(TokenUsage {
                prompt_tokens: 2000,
                completion_tokens: 50,
                cached_tokens: Some(1536),
                cache_write_tokens: None,
            })
        );

        let openai_line = r#"data: {"id":"1","model":"gpt-4o","choices":[{"index":0,"delta":{},"finish_reason":"stop"}],"usage":{"prompt_tokens":2048,"completion_tokens":120,"prompt_tokens_details":{"cached_tokens":1920}}}"#;
        let openai_chunk = parse_openai_sse_line(openai_line, "gpt-4o")
            .unwrap()
            .unwrap();
        assert_eq!(
            openai_chunk.token_usage,
            Some(TokenUsage {
                prompt_tokens: 2048,
                completion_tokens: 120,
                cached_tokens: Some(1920),
                cache_write_tokens: None,
            })
        );

        let deepseek_line = r#"data: {"id":"2","model":"deepseek-chat","choices":[{"index":0,"delta":{},"finish_reason":"stop"}],"usage":{"prompt_tokens":1600,"completion_tokens":80,"prompt_cache_hit_tokens":1280,"prompt_cache_miss_tokens":320}}"#;
        let deepseek_chunk = parse_openai_sse_line(deepseek_line, "deepseek-chat")
            .unwrap()
            .unwrap();
        assert_eq!(
            deepseek_chunk.token_usage,
            Some(TokenUsage {
                prompt_tokens: 1600,
                completion_tokens: 80,
                cached_tokens: Some(1280),
                cache_write_tokens: None,
            })
        );

        let anthropic_compat_line = r#"data: {"id":"3","model":"claude-3-7-sonnet","choices":[{"index":0,"delta":{},"finish_reason":"stop"}],"usage":{"prompt_tokens":1500,"completion_tokens":90,"cache_creation_input_tokens":1400,"prompt_tokens_details":{"cached_tokens":0}}}"#;
        let claude_chunk = parse_openai_sse_line(anthropic_compat_line, "claude-3-7-sonnet")
            .unwrap()
            .unwrap();
        assert_eq!(
            claude_chunk.token_usage,
            Some(TokenUsage {
                prompt_tokens: 1500,
                completion_tokens: 90,
                cached_tokens: Some(0),
                cache_write_tokens: Some(1400),
            })
        );
    }

    #[tokio::test]
    async fn shared_registry_routes_to_next_same_tier_model_on_rpd_rpm_and_429() {
        let registry = RateLimiterRegistry::new();

        // Model 1 has RPD = 1; Model 2 is unlimited within the same tier
        let mut cfg1 = provider_cfg("p1", 0, 60, 100_000);
        cfg1.model = "low-model-a".into();
        cfg1.models = vec!["low-model-a".into()];
        cfg1.model_rate_limits.insert(
            "low-model-a".into(),
            mellowlight_core_types::ModelRateLimitConfig {
                rpm_limit: 60,
                tpm_limit: 100_000,
                rpd_limit: 1,
            },
        );

        let mut cfg2 = provider_cfg("p2", 1, 60, 100_000);
        cfg2.model = "low-model-b".into();
        cfg2.models = vec!["low-model-b".into()];

        let calls_a = Arc::new(AtomicUsize::new(0));
        let calls_b = Arc::new(AtomicUsize::new(0));

        let make_router = |beh_a: MockBehavior| {
            let e1 = RouterEntry::with_rate_limiter(
                cfg1.clone(),
                Arc::new(MockProvider {
                    id: "p1".into(),
                    model: "low-model-a".into(),
                    calls: calls_a.clone(),
                    behavior: beh_a,
                }),
                registry.get_or_create(
                    &cfg1.id,
                    &cfg1.model,
                    cfg1.effective_rate_limit(&cfg1.model),
                ),
            );
            let e2 = RouterEntry::with_rate_limiter(
                cfg2.clone(),
                Arc::new(MockProvider {
                    id: "p2".into(),
                    model: "low-model-b".into(),
                    calls: calls_b.clone(),
                    behavior: MockBehavior::Success(vec!["from-b"]),
                }),
                registry.get_or_create(
                    &cfg2.id,
                    &cfg2.model,
                    cfg2.effective_rate_limit(&cfg2.model),
                ),
            );
            FailoverRouter::new(vec![e1, e2])
        };

        // 1st request goes to model-a
        let r1 = make_router(MockBehavior::Success(vec!["from-a"]))
            .complete_chat(&sample_request())
            .await
            .unwrap();
        assert_eq!(r1.content, "from-a");
        assert_eq!(r1.model_used.as_deref(), Some("low-model-a"));

        // 2nd request exceeds RPD=1 on model-a -> automatically diverted to low-model-b
        let r2 = make_router(MockBehavior::Success(vec!["from-a"]))
            .complete_chat(&sample_request())
            .await
            .unwrap();
        assert_eq!(r2.content, "from-b");
        assert_eq!(r2.model_used.as_deref(), Some("low-model-b"));
        assert_eq!(calls_a.load(Ordering::SeqCst), 1);
        assert_eq!(calls_b.load(Ordering::SeqCst), 1);

        // Now test upstream 429 cooldown on another pair
        let registry429 = RateLimiterRegistry::new();
        let mut cfg_hot = provider_cfg("hot", 0, 60, 100_000);
        cfg_hot.model = "m-hot".into();
        let mut cfg_cool = provider_cfg("cool", 1, 60, 100_000);
        cfg_cool.model = "m-cool".into();
        let hot_calls = Arc::new(AtomicUsize::new(0));
        let cool_calls = Arc::new(AtomicUsize::new(0));

        let build_429_router = |beh_hot: MockBehavior| {
            let e1 = RouterEntry::with_rate_limiter(
                cfg_hot.clone(),
                Arc::new(MockProvider {
                    id: "hot".into(),
                    model: "m-hot".into(),
                    calls: hot_calls.clone(),
                    behavior: beh_hot,
                }),
                registry429.get_or_create(
                    &cfg_hot.id,
                    &cfg_hot.model,
                    cfg_hot.effective_rate_limit(&cfg_hot.model),
                ),
            );
            let e2 = RouterEntry::with_rate_limiter(
                cfg_cool.clone(),
                Arc::new(MockProvider {
                    id: "cool".into(),
                    model: "m-cool".into(),
                    calls: cool_calls.clone(),
                    behavior: MockBehavior::Success(vec!["cool-ok"]),
                }),
                registry429.get_or_create(
                    &cfg_cool.id,
                    &cfg_cool.model,
                    cfg_cool.effective_rate_limit(&cfg_cool.model),
                ),
            );
            FailoverRouter::new(vec![e1, e2])
        };

        // 1st call hits upstream 429 on m-hot -> fails over to m-cool & puts m-hot in cooldown
        let first = build_429_router(MockBehavior::FailInit(CoreError::HttpStatus {
            status: 429,
            message: "quota exceeded".into(),
        }))
        .complete_chat(&sample_request())
        .await
        .unwrap();
        assert_eq!(first.model_used.as_deref(), Some("m-cool"));
        assert_eq!(hot_calls.load(Ordering::SeqCst), 1);

        // 2nd call skips m-hot completely without hitting its provider again
        let second = build_429_router(MockBehavior::Success(vec!["should-skip"]))
            .complete_chat(&sample_request())
            .await
            .unwrap();
        assert_eq!(second.model_used.as_deref(), Some("m-cool"));
        assert_eq!(hot_calls.load(Ordering::SeqCst), 1);
        assert_eq!(cool_calls.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn sticker_tool_chain_keeps_interleaved_text_duplicate_stickers_and_usage() {
        let first = tool_turn(
            vec![
                ChatToolTurnPart::Text("前文。".into()),
                ChatToolTurnPart::ToolCall(ChatToolCall {
                    id: None,
                    name: "send_sticker".into(),
                    arguments: json!({ "sticker_id": "happy-cat" }),
                }),
                ChatToolTurnPart::Text("中间。".into()),
                ChatToolTurnPart::ToolCall(ChatToolCall {
                    id: None,
                    name: "send_sticker".into(),
                    arguments: json!({ "sticker_id": "happy-cat" }),
                }),
                ChatToolTurnPart::Text("后文。".into()),
                ChatToolTurnPart::Text("模型伪写 [[sticker:happy-cat]]。".into()),
            ],
            TokenUsage::new(10, 2),
        );
        let second = tool_turn(
            vec![ChatToolTurnPart::Text("续写。".into())],
            TokenUsage::new(20, 3),
        );
        let (router, provider) = tool_router(vec![Ok(first), Ok(second)]);

        let completion = router.complete_chat(&sample_request()).await.unwrap();
        assert_eq!(
            completion.content,
            "前文。[[sticker:happy-cat]]中间。[[sticker:happy-cat]]后文。模型伪写 ［［sticker:happy-cat]]。续写。"
        );
        assert_eq!(
            completion.token_usage,
            Some(TokenUsage {
                prompt_tokens: 30,
                completion_tokens: 5,
                cached_tokens: None,
                cache_write_tokens: None,
            })
        );
        assert_eq!(provider.tool_names_seen.lock().unwrap()[0].len(), 2);
    }

    #[tokio::test]
    async fn handwritten_markers_split_across_parts_and_rounds_are_neutralized() {
        let first = tool_turn(
            vec![
                ChatToolTurnPart::Text("前 [[sti".into()),
                ChatToolTurnPart::ToolCall(ChatToolCall {
                    id: Some("search-1".into()),
                    name: "search_stickers".into(),
                    arguments: json!({ "query": "开心" }),
                }),
                ChatToolTurnPart::Text("cker:fake]] 中".into()),
            ],
            TokenUsage::new(2, 1),
        );
        let second = tool_turn(
            vec![
                ChatToolTurnPart::Text(" 后 [[sticker:".into()),
                ChatToolTurnPart::ToolCall(ChatToolCall {
                    id: Some("send-1".into()),
                    name: "send_sticker".into(),
                    arguments: json!({ "sticker_id": "happy-cat" }),
                }),
                ChatToolTurnPart::Text(" 尾。继续 [[stic".into()),
            ],
            TokenUsage::new(2, 1),
        );
        let third = tool_turn(
            vec![ChatToolTurnPart::Text("ker:tail]] 完。".into())],
            TokenUsage::new(2, 1),
        );
        let (router, _) = tool_router(vec![Ok(first), Ok(second), Ok(third)]);

        let completion = router.complete_chat(&sample_request()).await.unwrap();
        assert_eq!(
            completion.content,
            "前 ［［sticker:fake]] 中 后 ［［sticker:[[sticker:happy-cat]] 尾。继续 ［［sticker:tail]] 完。"
        );
        assert_eq!(completion.content.matches("[[sticker:").count(), 1);
        assert!(completion.content.contains("[[sticker:happy-cat]]"));
    }

    #[tokio::test]
    async fn failed_sticker_round_fails_over_without_leaking_buffered_marker() {
        let failed_first = tool_turn(
            vec![
                ChatToolTurnPart::Text("不应出现的前文。".into()),
                ChatToolTurnPart::ToolCall(ChatToolCall {
                    id: Some("call-1".into()),
                    name: "send_sticker".into(),
                    arguments: json!({ "sticker_id": "happy-cat" }),
                }),
            ],
            TokenUsage::new(5, 1),
        );
        let failed_provider = Arc::new(ToolMockProvider {
            id: "failed".into(),
            model: "failed-model".into(),
            turns: Mutex::new(
                vec![
                    Ok(failed_first),
                    Err(CoreError::HttpStatus {
                        status: 503,
                        message: "upstream unavailable".into(),
                    }),
                ]
                .into(),
            ),
            tool_names_seen: Mutex::new(Vec::new()),
        });
        let backup_turns = vec![Ok(tool_turn(
            vec![ChatToolTurnPart::Text("备用回复。".into())],
            TokenUsage::new(7, 2),
        ))];
        let (backup_router, _) = tool_router(backup_turns);
        let backup_entry = backup_router.entries[0].clone();
        let router = FailoverRouter::new(vec![
            RouterEntry::new(provider_cfg("failed", 1, 60, 100_000), failed_provider),
            backup_entry,
        ])
        .with_chat_stickers(sticker_catalog());

        let completion = router.complete_chat(&sample_request()).await.unwrap();
        assert_eq!(completion.content, "备用回复。");
        assert_eq!(completion.token_usage, Some(TokenUsage::new(7, 2)));
    }

    #[tokio::test]
    async fn sticker_tool_round_limit_forces_a_final_no_tool_turn() {
        let mut turns = Vec::new();
        for index in 0..MAX_STICKER_TOOL_ROUNDS {
            turns.push(Ok(tool_turn(
                vec![ChatToolTurnPart::ToolCall(ChatToolCall {
                    id: Some(format!("call-{index}")),
                    name: "search_stickers".into(),
                    arguments: json!({ "query": "开心" }),
                })],
                TokenUsage::new(1, 1),
            )));
        }
        turns.push(Ok(tool_turn(
            vec![ChatToolTurnPart::Text("最终回复。".into())],
            TokenUsage::new(1, 1),
        )));
        let (router, provider) = tool_router(turns);

        let completion = router.complete_chat(&sample_request()).await.unwrap();
        assert_eq!(completion.content, "最终回复。");
        let seen = provider.tool_names_seen.lock().unwrap();
        assert_eq!(seen.len(), MAX_STICKER_TOOL_ROUNDS + 1);
        assert!(seen.last().is_some_and(Vec::is_empty));
        assert_eq!(
            completion.token_usage,
            Some(TokenUsage::new(
                (MAX_STICKER_TOOL_ROUNDS + 1) as u32,
                (MAX_STICKER_TOOL_ROUNDS + 1) as u32
            ))
        );
    }

    #[tokio::test]
    async fn sticker_tool_path_skips_unsupported_candidates() {
        let unsupported_calls = Arc::new(AtomicUsize::new(0));
        let unsupported = RouterEntry::new(
            provider_cfg("unsupported", 1, 60, 100_000),
            Arc::new(MockProvider {
                id: "unsupported".into(),
                model: "text-only".into(),
                calls: unsupported_calls.clone(),
                behavior: MockBehavior::Success(vec!["[[sticker:happy-cat]]"]),
            }),
        );
        let (capable_router, _) = tool_router(vec![Ok(tool_turn(
            vec![ChatToolTurnPart::Text("支持工具的回复。".into())],
            TokenUsage::new(4, 2),
        ))]);
        let router = FailoverRouter::new(vec![unsupported, capable_router.entries[0].clone()])
            .with_chat_stickers(sticker_catalog());

        let completion = router.complete_chat(&sample_request()).await.unwrap();
        assert_eq!(completion.content, "支持工具的回复。");
        assert_eq!(unsupported_calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn sticker_tool_path_reports_when_no_candidate_supports_tools() {
        let unsupported_calls = Arc::new(AtomicUsize::new(0));
        let router = FailoverRouter::new(vec![RouterEntry::new(
            provider_cfg("unsupported", 1, 60, 100_000),
            Arc::new(MockProvider {
                id: "unsupported".into(),
                model: "text-only".into(),
                calls: unsupported_calls.clone(),
                behavior: MockBehavior::Success(vec!["[[sticker:happy-cat]]"]),
            }),
        )])
        .with_chat_stickers(sticker_catalog());

        let error = router.complete_chat(&sample_request()).await.unwrap_err();
        assert!(error
            .to_string()
            .contains("no configured provider supports native tool calls"));
        assert_eq!(unsupported_calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn model_level_unsupported_tools_tries_next_capable_candidate() {
        let rejected = Arc::new(ToolMockProvider {
            id: "rejected".into(),
            model: "limited-tools".into(),
            turns: Mutex::new(
                vec![Err(CoreError::HttpStatus {
                    status: 400,
                    message: "tools are not supported by this model".into(),
                })]
                .into(),
            ),
            tool_names_seen: Mutex::new(Vec::new()),
        });
        let (capable_router, _) = tool_router(vec![Ok(tool_turn(
            vec![ChatToolTurnPart::Text("能力回退成功。".into())],
            TokenUsage::new(3, 2),
        ))]);
        let router = FailoverRouter::new(vec![
            RouterEntry::new(provider_cfg("rejected", 1, 60, 100_000), rejected.clone()),
            capable_router.entries[0].clone(),
        ])
        .with_chat_stickers(sticker_catalog());

        let completion = router.complete_chat(&sample_request()).await.unwrap();
        assert_eq!(completion.content, "能力回退成功。");
        assert_eq!(rejected.tool_names_seen.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn every_tool_http_round_consumes_rate_limit() {
        let provider = Arc::new(ToolMockProvider {
            id: "limited".into(),
            model: "limited-model".into(),
            turns: Mutex::new(
                vec![
                    Ok(tool_turn(
                        vec![ChatToolTurnPart::ToolCall(ChatToolCall {
                            id: Some("call-1".into()),
                            name: "search_stickers".into(),
                            arguments: json!({ "query": "开心" }),
                        })],
                        TokenUsage::new(1, 1),
                    )),
                    Ok(tool_turn(
                        vec![ChatToolTurnPart::Text("不应发到第二轮。".into())],
                        TokenUsage::new(1, 1),
                    )),
                ]
                .into(),
            ),
            tool_names_seen: Mutex::new(Vec::new()),
        });
        let router = FailoverRouter::new(vec![RouterEntry::new(
            provider_cfg("limited", 1, 1, 100_000),
            provider.clone(),
        )])
        .with_chat_stickers(sticker_catalog());

        let error = router.complete_chat(&sample_request()).await.unwrap_err();
        assert!(matches!(error, CoreError::RateLimited(_)));
        assert_eq!(provider.tool_names_seen.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn mid_chain_429_activates_cooldown_for_following_requests() {
        let failed = Arc::new(ToolMockProvider {
            id: "hot".into(),
            model: "hot-tool-model".into(),
            turns: Mutex::new(
                vec![
                    Ok(tool_turn(
                        vec![ChatToolTurnPart::ToolCall(ChatToolCall {
                            id: Some("call-1".into()),
                            name: "search_stickers".into(),
                            arguments: json!({ "query": "开心" }),
                        })],
                        TokenUsage::new(1, 1),
                    )),
                    Err(CoreError::HttpStatus {
                        status: 429,
                        message: "quota".into(),
                    }),
                ]
                .into(),
            ),
            tool_names_seen: Mutex::new(Vec::new()),
        });
        let backup = Arc::new(ToolMockProvider {
            id: "cool".into(),
            model: "cool-tool-model".into(),
            turns: Mutex::new(
                vec![
                    Ok(tool_turn(
                        vec![ChatToolTurnPart::Text("第一次备用。".into())],
                        TokenUsage::new(1, 1),
                    )),
                    Ok(tool_turn(
                        vec![ChatToolTurnPart::Text("第二次备用。".into())],
                        TokenUsage::new(1, 1),
                    )),
                ]
                .into(),
            ),
            tool_names_seen: Mutex::new(Vec::new()),
        });
        let registry = RateLimiterRegistry::new();
        let hot_cfg = provider_cfg("hot", 1, 60, 100_000);
        let cool_cfg = provider_cfg("cool", 2, 60, 100_000);
        let router = FailoverRouter::new(vec![
            RouterEntry::with_rate_limiter(
                hot_cfg.clone(),
                failed.clone(),
                registry.get_or_create(
                    &hot_cfg.id,
                    &hot_cfg.model,
                    hot_cfg.effective_rate_limit(&hot_cfg.model),
                ),
            ),
            RouterEntry::with_rate_limiter(
                cool_cfg.clone(),
                backup.clone(),
                registry.get_or_create(
                    &cool_cfg.id,
                    &cool_cfg.model,
                    cool_cfg.effective_rate_limit(&cool_cfg.model),
                ),
            ),
        ])
        .with_chat_stickers(sticker_catalog());

        let first = router.complete_chat(&sample_request()).await.unwrap();
        let second = router.complete_chat(&sample_request()).await.unwrap();
        assert_eq!(first.content, "第一次备用。");
        assert_eq!(second.content, "第二次备用。");
        assert_eq!(failed.tool_names_seen.lock().unwrap().len(), 2);
        assert_eq!(backup.tool_names_seen.lock().unwrap().len(), 2);
    }
}
