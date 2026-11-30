use std::borrow::Cow;
use std::time::Duration;

use async_trait::async_trait;
use mellowlight_core_types::{
    CacheActivityMode, ChatChunk, ChatMessage, ChatRequest, CoreError, CoreResult, MessageRole,
    ProviderConfig, TokenUsage,
};
use reqwest::Client;
use serde_json::{json, Value};

use crate::consistency::inject_dynamic_context;
use crate::provider::{ChatProvider, ChatStream};
use crate::sse::byte_stream_to_sse_chunks;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpenAiCompatTarget {
    DeepSeek,
    Claude,
    OpenRouter,
    OpenAi,
    LocalOrGeneric,
}

fn detect_openai_compat_target(model: &str, base_url: &str) -> OpenAiCompatTarget {
    let m = model.to_lowercase();
    let b = base_url.to_lowercase();

    if m.contains("deepseek") || b.contains("deepseek") {
        return OpenAiCompatTarget::DeepSeek;
    }

    if b.contains("localhost")
        || b.contains("127.0.0.1")
        || b.contains("::1")
        || b.contains("11434")
        || m.contains("ollama")
        || m.contains("qwen")
        || m.contains("llama")
        || m.contains("mistral")
    {
        return OpenAiCompatTarget::LocalOrGeneric;
    }

    if m.contains("claude") || m.contains("anthropic/") || b.contains("anthropic") {
        return OpenAiCompatTarget::Claude;
    }

    if m.starts_with("gpt-")
        || m.starts_with("o1")
        || m.starts_with("o3")
        || m.starts_with("o4")
        || m.starts_with("openai/")
        || b.contains("api.openai.com")
    {
        return OpenAiCompatTarget::OpenAi;
    }

    if b.contains("openrouter.ai") {
        return OpenAiCompatTarget::OpenRouter;
    }

    OpenAiCompatTarget::LocalOrGeneric
}

#[derive(Clone)]
pub struct OpenAiCompatProvider {
    config: ProviderConfig,
    api_key: String,
    client: Client,
}

impl OpenAiCompatProvider {
    pub fn new(config: ProviderConfig, api_key: impl Into<String>) -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(60))
            .build()
            .unwrap_or_else(|_| Client::new());
        Self {
            config,
            api_key: api_key.into(),
            client,
        }
    }

    pub fn with_client(mut self, client: Client) -> Self {
        self.client = client;
        self
    }

    fn endpoint(&self) -> String {
        let base = self.config.base_url.trim_end_matches('/');
        if base.ends_with("/chat/completions") {
            base.to_string()
        } else {
            format!("{base}/chat/completions")
        }
    }
}

pub fn build_openai_payload(request: &ChatRequest, model: &str) -> Value {
    build_openai_payload_for_endpoint(request, model, "")
}

pub fn build_openai_payload_for_endpoint(
    request: &ChatRequest,
    model: &str,
    base_url: &str,
) -> Value {
    let target = detect_openai_compat_target(model, base_url);
    let mut messages = Vec::new();
    if !request.system_prompt.trim().is_empty() {
        let use_ephemeral_cache_control = request.cache_mode == CacheActivityMode::Warm
            && matches!(
                target,
                OpenAiCompatTarget::Claude | OpenAiCompatTarget::OpenRouter
            );
        if use_ephemeral_cache_control {
            messages.push(json!({
                "role": "system",
                "content": [{
                    "type": "text",
                    "text": request.system_prompt,
                    "cache_control": { "type": "ephemeral" }
                }]
            }));
        } else {
            messages.push(json!({
                "role": "system",
                "content": request.system_prompt
            }));
        }
    }

    let materialized_messages: Cow<'_, [ChatMessage]> = if request
        .dynamic_context
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty())
    {
        let mut cloned = request.messages.clone();
        inject_dynamic_context(&mut cloned, request.dynamic_context.as_deref());
        Cow::Owned(cloned)
    } else {
        Cow::Borrowed(&request.messages)
    };

    for msg in materialized_messages.iter() {
        let role = match msg.role {
            MessageRole::System => "system",
            MessageRole::User => "user",
            MessageRole::Assistant => "assistant",
        };
        messages.push(json!({
            "role": role,
            "content": msg.content
        }));
    }

    let mut payload = json!({
        "model": model,
        "messages": messages,
        "stream": true,
        "stream_options": { "include_usage": true }
    });

    if request.cache_mode == CacheActivityMode::Warm
        && target == OpenAiCompatTarget::OpenAi
        && !request.session_id.trim().is_empty()
    {
        payload["prompt_cache_key"] = json!(request.session_id);
    }

    if let Some(temp) = request.temperature {
        payload["temperature"] = json!(temp);
    }
    if let Some(max_tokens) = request.max_tokens {
        payload["max_tokens"] = json!(max_tokens);
    }

    payload
}

pub fn parse_openai_sse_line(line: &str, model: &str) -> CoreResult<Option<ChatChunk>> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with(':') {
        return Ok(None);
    }
    let data = match trimmed.strip_prefix("data:") {
        Some(rest) => rest.trim(),
        None => return Ok(None),
    };
    if data.is_empty() {
        return Ok(None);
    }
    if data == "[DONE]" {
        return Ok(Some(ChatChunk {
            delta: String::new(),
            done: true,
            model_used: Some(model.to_string()),
            token_usage: None,
            finish_reason: Some("stop".to_string()),
        }));
    }

    let value: Value = serde_json::from_str(data)?;

    let response_model = value
        .get("model")
        .and_then(|v| v.as_str())
        .unwrap_or(model)
        .to_string();

    let choice = value
        .get("choices")
        .and_then(|c| c.as_array())
        .and_then(|arr| arr.first());

    let mut delta = String::new();
    let mut finish_reason = None;

    if let Some(c) = choice {
        if let Some(content) = c
            .get("delta")
            .and_then(|d| d.get("content"))
            .and_then(|s| s.as_str())
        {
            delta.push_str(content);
        }
        finish_reason = c
            .get("finish_reason")
            .and_then(|r| r.as_str())
            .map(ToString::to_string);
    }

    let token_usage = value.get("usage").and_then(|u| {
        if u.is_null() {
            None
        } else {
            let cached_tokens = u
                .get("prompt_tokens_details")
                .and_then(|d| d.get("cached_tokens"))
                .and_then(|v| v.as_u64())
                .or_else(|| u.get("prompt_cache_hit_tokens").and_then(|v| v.as_u64()))
                .map(|v| v as u32);
            let cache_write_tokens = u
                .get("cache_write_tokens")
                .and_then(|v| v.as_u64())
                .or_else(|| u.get("cache_creation_input_tokens").and_then(|v| v.as_u64()))
                .or_else(|| {
                    u.get("prompt_tokens_details")
                        .and_then(|d| {
                            d.get("cache_write_tokens")
                                .or_else(|| d.get("cache_creation_tokens"))
                        })
                        .and_then(|v| v.as_u64())
                })
                .map(|v| v as u32);
            Some(TokenUsage {
                prompt_tokens: u
                    .get("prompt_tokens")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0) as u32,
                completion_tokens: u
                    .get("completion_tokens")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0) as u32,
                cached_tokens,
                cache_write_tokens,
            })
        }
    });

    let done = finish_reason.is_some();

    if delta.is_empty() && !done && token_usage.is_none() {
        return Ok(None);
    }

    Ok(Some(ChatChunk {
        delta,
        done,
        model_used: Some(response_model),
        token_usage,
        finish_reason,
    }))
}

#[async_trait]
impl ChatProvider for OpenAiCompatProvider {
    fn id(&self) -> &str {
        &self.config.id
    }

    fn model(&self) -> &str {
        &self.config.model
    }

    async fn stream_chat(&self, request: &ChatRequest) -> CoreResult<ChatStream> {
        let payload =
            build_openai_payload_for_endpoint(request, &self.config.model, &self.config.base_url);
        let mut req_builder = self.client.post(self.endpoint()).json(&payload);
        if !self.api_key.is_empty() {
            req_builder = req_builder.bearer_auth(&self.api_key);
        }

        let resp = req_builder.send().await.map_err(|err| {
            if err.is_timeout() {
                CoreError::Timeout(err.to_string())
            } else {
                CoreError::Gateway(err.to_string())
            }
        })?;

        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(CoreError::HttpStatus {
                status: status.as_u16(),
                message: body,
            });
        }

        let model = self.config.model.clone();
        Ok(byte_stream_to_sse_chunks(resp.bytes_stream(), move |line| {
            parse_openai_sse_line(line, &model)
        }))
    }
}
