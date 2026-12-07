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
use crate::provider::{
    ChatProvider, ChatStream, ChatToolCall, ChatToolDefinition, ChatToolExchange, ChatToolTurn,
    ChatToolTurnPart,
};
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

pub fn build_openai_tool_payload_for_endpoint(
    request: &ChatRequest,
    model: &str,
    base_url: &str,
    tools: &[ChatToolDefinition],
    history: &[ChatToolExchange],
) -> Value {
    let mut payload = build_openai_payload_for_endpoint(request, model, base_url);
    payload["stream"] = Value::Bool(false);
    payload
        .as_object_mut()
        .expect("OpenAI payload is always an object")
        .remove("stream_options");

    if let Some(messages) = payload.get_mut("messages").and_then(Value::as_array_mut) {
        for exchange in history {
            messages.push(exchange.assistant.assistant_payload.clone());
            for result in &exchange.results {
                let call_id = result.call_id.as_deref().unwrap_or_default();
                messages.push(json!({
                    "role": "tool",
                    "tool_call_id": call_id,
                    "content": serde_json::to_string(&result.result)
                        .unwrap_or_else(|_| "{\"ok\":false}".to_string())
                }));
            }
        }
    }

    if !tools.is_empty() {
        payload["tools"] = Value::Array(
            tools
                .iter()
                .map(|tool| {
                    json!({
                        "type": "function",
                        "function": {
                            "name": tool.name,
                            "description": tool.description,
                            "parameters": tool.parameters
                        }
                    })
                })
                .collect(),
        );
        payload["tool_choice"] = json!("auto");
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
                .or_else(|| {
                    u.get("cache_creation_input_tokens")
                        .and_then(|v| v.as_u64())
                })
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
                prompt_tokens: u.get("prompt_tokens").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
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

pub fn parse_openai_tool_response(body: &Value, model: &str) -> CoreResult<ChatToolTurn> {
    if let Some(error) = body.get("error") {
        return Err(CoreError::Gateway(format!(
            "OpenAI-compatible tool response error: {error}"
        )));
    }

    let response_model = body
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or(model)
        .to_string();
    let message = body
        .pointer("/choices/0/message")
        .and_then(Value::as_object)
        .ok_or_else(|| {
            CoreError::Gateway(
                "OpenAI-compatible tool response is missing choices[0].message".to_string(),
            )
        })?;

    let mut parts = Vec::new();
    let content = message.get("content");
    let text = match content {
        Some(Value::String(text)) if !text.is_empty() => Some(text.clone()),
        Some(Value::Array(items)) => {
            let text = items
                .iter()
                .filter_map(|item| item.get("text").and_then(Value::as_str))
                .collect::<String>();
            (!text.is_empty()).then_some(text)
        }
        _ => None,
    };
    if let Some(text) = text {
        parts.push(ChatToolTurnPart::Text(text));
    }

    if let Some(tool_calls) = message.get("tool_calls").and_then(Value::as_array) {
        for tool_call in tool_calls {
            let id = tool_call
                .get("id")
                .and_then(Value::as_str)
                .filter(|id| !id.trim().is_empty())
                .ok_or_else(|| {
                    CoreError::Gateway(
                        "OpenAI-compatible tool call is missing non-empty id".to_string(),
                    )
                })?
                .to_string();
            let name = tool_call
                .pointer("/function/name")
                .and_then(Value::as_str)
                .ok_or_else(|| {
                    CoreError::Gateway(
                        "OpenAI-compatible tool call is missing function.name".to_string(),
                    )
                })?;
            let raw_arguments = tool_call
                .pointer("/function/arguments")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let arguments = serde_json::from_str(raw_arguments)
                .unwrap_or_else(|_| Value::String(raw_arguments.to_string()));
            parts.push(ChatToolTurnPart::ToolCall(ChatToolCall {
                id: Some(id),
                name: name.to_string(),
                arguments,
            }));
        }
    }

    let mut assistant_payload = Value::Object(message.clone());
    if assistant_payload.get("role").is_none() {
        assistant_payload["role"] = json!("assistant");
    }

    let token_usage = body.get("usage").and_then(|usage| {
        if usage.is_null() {
            None
        } else {
            let cached_tokens = usage
                .get("prompt_tokens_details")
                .and_then(|details| details.get("cached_tokens"))
                .and_then(Value::as_u64)
                .or_else(|| usage.get("prompt_cache_hit_tokens").and_then(Value::as_u64))
                .map(|value| value as u32);
            let cache_write_tokens = usage
                .get("cache_write_tokens")
                .and_then(Value::as_u64)
                .or_else(|| {
                    usage
                        .get("cache_creation_input_tokens")
                        .and_then(Value::as_u64)
                })
                .map(|value| value as u32);
            Some(TokenUsage {
                prompt_tokens: usage
                    .get("prompt_tokens")
                    .and_then(Value::as_u64)
                    .unwrap_or(0) as u32,
                completion_tokens: usage
                    .get("completion_tokens")
                    .and_then(Value::as_u64)
                    .unwrap_or(0) as u32,
                cached_tokens,
                cache_write_tokens,
            })
        }
    });

    Ok(ChatToolTurn {
        parts,
        assistant_payload,
        model_used: Some(response_model),
        token_usage,
        finish_reason: body
            .pointer("/choices/0/finish_reason")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned),
    })
}

#[async_trait]
impl ChatProvider for OpenAiCompatProvider {
    fn id(&self) -> &str {
        &self.config.id
    }

    fn model(&self) -> &str {
        &self.config.model
    }

    fn supports_native_tools(&self) -> bool {
        true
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
        Ok(byte_stream_to_sse_chunks(
            resp.bytes_stream(),
            move |line| parse_openai_sse_line(line, &model),
        ))
    }

    async fn complete_tool_turn(
        &self,
        request: &ChatRequest,
        tools: &[ChatToolDefinition],
        history: &[ChatToolExchange],
    ) -> CoreResult<ChatToolTurn> {
        let payload = build_openai_tool_payload_for_endpoint(
            request,
            &self.config.model,
            &self.config.base_url,
            tools,
            history,
        );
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

        let body: Value = resp
            .json()
            .await
            .map_err(|err| CoreError::Gateway(format!("invalid OpenAI tool response: {err}")))?;
        parse_openai_tool_response(&body, &self.config.model)
    }
}

#[cfg(test)]
mod tests {
    use mellowlight_core_types::{CacheActivityMode, ChatMessage, MessageRole};

    use super::*;
    use crate::chat_tools::definitions;
    use crate::provider::ChatToolResult;

    fn request() -> ChatRequest {
        ChatRequest {
            session_id: "tool-session".into(),
            system_prompt: "Use stickers naturally.".into(),
            dynamic_context: None,
            messages: vec![ChatMessage {
                role: MessageRole::User,
                content: "今天很开心".into(),
            }],
            temperature: Some(0.7),
            max_tokens: Some(256),
            cache_mode: CacheActivityMode::Cold,
        }
    }

    #[test]
    fn native_tool_payload_sends_declarations_and_continuation_results() {
        let assistant = ChatToolTurn {
            parts: vec![
                ChatToolTurnPart::Text("先说到一半。".into()),
                ChatToolTurnPart::ToolCall(ChatToolCall {
                    id: Some("call-1".into()),
                    name: "search_stickers".into(),
                    arguments: json!({ "query": "开心" }),
                }),
            ],
            assistant_payload: json!({
                "role": "assistant",
                "content": "先说到一半。",
                "tool_calls": [{
                    "id": "call-1",
                    "type": "function",
                    "function": {
                        "name": "search_stickers",
                        "arguments": "{\"query\":\"开心\"}"
                    }
                }]
            }),
            model_used: Some("tool-model".into()),
            token_usage: Some(TokenUsage::new(10, 2)),
            finish_reason: Some("tool_calls".into()),
        };
        let history = vec![ChatToolExchange {
            assistant,
            results: vec![ChatToolResult {
                call_id: Some("call-1".into()),
                name: "search_stickers".into(),
                result: json!({
                    "ok": true,
                    "stickers": [{
                        "id": "happy-cat",
                        "description": "一只开心鼓掌的猫"
                    }]
                }),
            }],
        }];

        let payload = build_openai_tool_payload_for_endpoint(
            &request(),
            "tool-model",
            "",
            &definitions(),
            &history,
        );

        assert_eq!(payload["stream"], false);
        assert!(payload.get("stream_options").is_none());
        assert_eq!(payload["tool_choice"], "auto");
        assert_eq!(payload["tools"][0]["function"]["name"], "search_stickers");
        assert_eq!(payload["tools"][1]["function"]["name"], "send_sticker");
        assert_eq!(payload["messages"][2]["role"], "assistant");
        assert_eq!(payload["messages"][3]["role"], "tool");
        assert_eq!(payload["messages"][3]["tool_call_id"], "call-1");
        assert!(payload["messages"][3]["content"]
            .as_str()
            .unwrap()
            .contains("一只开心鼓掌的猫"));
    }

    #[test]
    fn parses_native_tool_calls_and_usage() {
        let body = json!({
            "model": "tool-model",
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": "前后都要保留。",
                    "tool_calls": [
                        {
                            "id": "call-a",
                            "type": "function",
                            "function": {
                                "name": "send_sticker",
                                "arguments": "{\"sticker_id\":\"happy-cat\"}"
                            }
                        },
                        {
                            "id": "call-b",
                            "type": "function",
                            "function": {
                                "name": "send_sticker",
                                "arguments": "{\"sticker_id\":\"happy-cat\"}"
                            }
                        }
                    ]
                },
                "finish_reason": "tool_calls"
            }],
            "usage": {
                "prompt_tokens": 12,
                "completion_tokens": 7,
                "prompt_tokens_details": { "cached_tokens": 3 }
            }
        });

        let turn = parse_openai_tool_response(&body, "fallback").unwrap();
        assert_eq!(
            turn.parts,
            vec![
                ChatToolTurnPart::Text("前后都要保留。".into()),
                ChatToolTurnPart::ToolCall(ChatToolCall {
                    id: Some("call-a".into()),
                    name: "send_sticker".into(),
                    arguments: json!({ "sticker_id": "happy-cat" }),
                }),
                ChatToolTurnPart::ToolCall(ChatToolCall {
                    id: Some("call-b".into()),
                    name: "send_sticker".into(),
                    arguments: json!({ "sticker_id": "happy-cat" }),
                }),
            ]
        );
        assert_eq!(
            turn.token_usage,
            Some(TokenUsage {
                prompt_tokens: 12,
                completion_tokens: 7,
                cached_tokens: Some(3),
                cache_write_tokens: None,
            })
        );
        assert_eq!(turn.finish_reason.as_deref(), Some("tool_calls"));
    }
}
