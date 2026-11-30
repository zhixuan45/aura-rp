use std::borrow::Cow;
use std::time::Duration;

use async_trait::async_trait;
use mellowlight_core_types::{
    ChatChunk, ChatMessage, ChatRequest, CoreError, CoreResult, MessageRole, ProviderConfig,
    TokenUsage,
};
use reqwest::Client;
use serde_json::{json, Value};

use crate::consistency::inject_dynamic_context;
use crate::provider::{ChatProvider, ChatStream};
use crate::sse::byte_stream_to_sse_chunks;

pub const GEMINI_HARM_CATEGORIES: [&str; 4] = [
    "HARM_CATEGORY_HARASSMENT",
    "HARM_CATEGORY_HATE_SPEECH",
    "HARM_CATEGORY_SEXUALLY_EXPLICIT",
    "HARM_CATEGORY_DANGEROUS_CONTENT",
];

#[derive(Clone)]
pub struct GeminiProvider {
    config: ProviderConfig,
    api_key: String,
    client: Client,
}

impl GeminiProvider {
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
        let base = if base.is_empty() {
            "https://generativelanguage.googleapis.com/v1beta"
        } else {
            base
        };
        format!(
            "{}/models/{}:streamGenerateContent?alt=sse&key={}",
            base, self.config.model, self.api_key
        )
    }
}

pub fn build_gemini_payload(request: &ChatRequest, safety_block_none: bool) -> Value {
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

    // Map injected tail System messages (dynamic_context / Depth-1 anchor) to Gemini "user" role
    // so dynamic recalled context is preserved without mutating static systemInstruction.
    let contents: Vec<Value> = materialized_messages
        .iter()
        .filter(|m| !m.content.trim().is_empty())
        .map(|m| {
            let role = match m.role {
                MessageRole::Assistant => "model",
                MessageRole::User | MessageRole::System => "user",
            };
            json!({
                "role": role,
                "parts": [{ "text": m.content }]
            })
        })
        .collect();

    let mut payload = json!({
        "contents": contents
    });

    if !request.system_prompt.trim().is_empty() {
        payload["systemInstruction"] = json!({
            "parts": [{ "text": request.system_prompt }]
        });
    }

    let mut gen_config = serde_json::Map::new();
    if let Some(temp) = request.temperature {
        gen_config.insert("temperature".to_string(), json!(temp));
    }
    if let Some(max_tokens) = request.max_tokens {
        gen_config.insert("maxOutputTokens".to_string(), json!(max_tokens));
    }
    if !gen_config.is_empty() {
        payload["generationConfig"] = Value::Object(gen_config);
    }

    if safety_block_none {
        let settings: Vec<Value> = GEMINI_HARM_CATEGORIES
            .iter()
            .map(|cat| {
                json!({
                    "category": cat,
                    "threshold": "BLOCK_NONE"
                })
            })
            .collect();
        payload["safetySettings"] = Value::Array(settings);
    }

    payload
}

pub fn parse_gemini_sse_line(line: &str, model: &str) -> CoreResult<Option<ChatChunk>> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with(':') {
        return Ok(None);
    }
    let data = match trimmed.strip_prefix("data:") {
        Some(rest) => rest.trim(),
        None => return Ok(None),
    };
    if data.is_empty() || data == "[DONE]" {
        return Ok(None);
    }

    let value: Value = serde_json::from_str(data)?;

    if let Some(block_reason) = value
        .get("promptFeedback")
        .and_then(|pf| pf.get("blockReason"))
        .and_then(|r| r.as_str())
    {
        return Err(CoreError::Refusal(format!(
            "Gemini blocked prompt: {block_reason}"
        )));
    }

    let candidate = value
        .get("candidates")
        .and_then(|c| c.as_array())
        .and_then(|arr| arr.first());

    let mut text_delta = String::new();
    let mut finish_reason: Option<String> = None;

    if let Some(cand) = candidate {
        if let Some(parts) = cand
            .get("content")
            .and_then(|c| c.get("parts"))
            .and_then(|p| p.as_array())
        {
            for part in parts {
                if let Some(t) = part.get("text").and_then(|v| v.as_str()) {
                    text_delta.push_str(t);
                }
            }
        }
        finish_reason = cand
            .get("finishReason")
            .and_then(|r| r.as_str())
            .map(ToString::to_string);

        if matches!(
            finish_reason.as_deref(),
            Some("SAFETY") | Some("PROHIBITED_CONTENT") | Some("BLOCKLIST")
        ) && text_delta.is_empty()
        {
            return Err(CoreError::Refusal(format!(
                "Gemini finishReason refusal: {}",
                finish_reason.unwrap_or_default()
            )));
        }
    }

    let token_usage = value.get("usageMetadata").map(|u| TokenUsage {
        prompt_tokens: u
            .get("promptTokenCount")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u32,
        completion_tokens: u
            .get("candidatesTokenCount")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u32,
        cached_tokens: u
            .get("cachedContentTokenCount")
            .and_then(|v| v.as_u64())
            .map(|v| v as u32),
        cache_write_tokens: None,
    });

    let done = finish_reason.is_some();

    if text_delta.is_empty() && !done && token_usage.is_none() {
        return Ok(None);
    }

    Ok(Some(ChatChunk {
        delta: text_delta,
        done,
        model_used: Some(model.to_string()),
        token_usage,
        finish_reason,
    }))
}

#[async_trait]
impl ChatProvider for GeminiProvider {
    fn id(&self) -> &str {
        &self.config.id
    }

    fn model(&self) -> &str {
        &self.config.model
    }

    async fn stream_chat(&self, request: &ChatRequest) -> CoreResult<ChatStream> {
        let payload = build_gemini_payload(request, self.config.safety_block_none);
        let resp = self
            .client
            .post(self.endpoint())
            .json(&payload)
            .send()
            .await
            .map_err(|err| {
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
            parse_gemini_sse_line(line, &model)
        }))
    }
}
