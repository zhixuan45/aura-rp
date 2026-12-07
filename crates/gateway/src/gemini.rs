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
use crate::provider::{
    ChatProvider, ChatStream, ChatToolCall, ChatToolDefinition, ChatToolExchange, ChatToolTurn,
    ChatToolTurnPart,
};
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
        self.endpoint_for_method("streamGenerateContent?alt=sse")
    }

    fn endpoint_for_method(&self, method: &str) -> String {
        let base = self.config.base_url.trim_end_matches('/');
        let base = if base.is_empty() {
            "https://generativelanguage.googleapis.com/v1beta"
        } else {
            base
        };
        let separator = if method.contains('?') { '&' } else { '?' };
        format!(
            "{}/models/{}:{method}{separator}key={}",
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

pub fn build_gemini_tool_payload(
    request: &ChatRequest,
    safety_block_none: bool,
    tools: &[ChatToolDefinition],
    history: &[ChatToolExchange],
) -> Value {
    let mut payload = build_gemini_payload(request, safety_block_none);
    if let Some(contents) = payload.get_mut("contents").and_then(Value::as_array_mut) {
        for exchange in history {
            contents.push(exchange.assistant.assistant_payload.clone());
            let response_parts: Vec<Value> = exchange
                .results
                .iter()
                .map(|result| {
                    let mut function_response = json!({
                        "name": result.name,
                        "response": result.result
                    });
                    if let Some(id) = result.call_id.as_deref() {
                        function_response["id"] = json!(id);
                    }
                    json!({ "functionResponse": function_response })
                })
                .collect();
            if !response_parts.is_empty() {
                contents.push(json!({
                    "role": "user",
                    "parts": response_parts
                }));
            }
        }
    }

    if !tools.is_empty() {
        payload["tools"] = json!([{
            "functionDeclarations": tools
                .iter()
                .map(|tool| {
                    json!({
                        "name": tool.name,
                        "description": tool.description,
                        "parameters": gemini_function_parameters(&tool.parameters)
                    })
                })
                .collect::<Vec<_>>()
        }]);
        payload["toolConfig"] = json!({
            "functionCallingConfig": {
                "mode": "AUTO"
            }
        });
    }

    payload
}

fn gemini_function_parameters(value: &Value) -> Value {
    match value {
        Value::Object(object) => Value::Object(
            object
                .iter()
                .filter(|(key, _)| key.as_str() != "additionalProperties")
                .map(|(key, value)| (key.clone(), gemini_function_parameters(value)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(gemini_function_parameters).collect()),
        _ => value.clone(),
    }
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

pub fn parse_gemini_tool_response(body: &Value, model: &str) -> CoreResult<ChatToolTurn> {
    if let Some(block_reason) = body
        .pointer("/promptFeedback/blockReason")
        .and_then(Value::as_str)
    {
        return Err(CoreError::Refusal(format!(
            "Gemini blocked prompt: {block_reason}"
        )));
    }

    let candidate = body
        .pointer("/candidates/0")
        .ok_or_else(|| CoreError::Gateway("Gemini tool response has no candidate".to_string()))?;
    let raw_parts = candidate
        .pointer("/content/parts")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let finish_reason = candidate
        .get("finishReason")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);

    let mut parts = Vec::new();
    for part in &raw_parts {
        if let Some(text) = part.get("text").and_then(Value::as_str) {
            let is_thought = part
                .get("thought")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if !text.is_empty() && !is_thought {
                parts.push(ChatToolTurnPart::Text(text.to_string()));
            }
        }
        if let Some(function_call) = part.get("functionCall") {
            let name = function_call
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| {
                    CoreError::Gateway("Gemini functionCall is missing name".to_string())
                })?;
            let arguments = match function_call.get("args") {
                Some(Value::String(raw)) => {
                    serde_json::from_str(raw).unwrap_or_else(|_| Value::String(raw.to_string()))
                }
                Some(value) => value.clone(),
                None => json!({}),
            };
            parts.push(ChatToolTurnPart::ToolCall(ChatToolCall {
                id: function_call
                    .get("id")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned),
                name: name.to_string(),
                arguments,
            }));
        }
    }

    if parts.is_empty()
        && matches!(
            finish_reason.as_deref(),
            Some("SAFETY") | Some("PROHIBITED_CONTENT") | Some("BLOCKLIST")
        )
    {
        return Err(CoreError::Refusal(format!(
            "Gemini finishReason refusal: {}",
            finish_reason.as_deref().unwrap_or_default()
        )));
    }

    let token_usage = body.get("usageMetadata").map(|usage| TokenUsage {
        prompt_tokens: usage
            .get("promptTokenCount")
            .and_then(Value::as_u64)
            .unwrap_or(0) as u32,
        completion_tokens: usage
            .get("candidatesTokenCount")
            .and_then(Value::as_u64)
            .unwrap_or(0) as u32,
        cached_tokens: usage
            .get("cachedContentTokenCount")
            .and_then(Value::as_u64)
            .map(|value| value as u32),
        cache_write_tokens: None,
    });

    Ok(ChatToolTurn {
        parts,
        assistant_payload: json!({
            "role": "model",
            "parts": raw_parts
        }),
        model_used: Some(model.to_string()),
        token_usage,
        finish_reason,
    })
}

#[async_trait]
impl ChatProvider for GeminiProvider {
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
        Ok(byte_stream_to_sse_chunks(
            resp.bytes_stream(),
            move |line| parse_gemini_sse_line(line, &model),
        ))
    }

    async fn complete_tool_turn(
        &self,
        request: &ChatRequest,
        tools: &[ChatToolDefinition],
        history: &[ChatToolExchange],
    ) -> CoreResult<ChatToolTurn> {
        let payload =
            build_gemini_tool_payload(request, self.config.safety_block_none, tools, history);
        let resp = self
            .client
            .post(self.endpoint_for_method("generateContent"))
            .json(&payload)
            .send()
            .await
            .map_err(|err| {
                if err.is_timeout() {
                    CoreError::Timeout(err.without_url().to_string())
                } else {
                    CoreError::Gateway(err.without_url().to_string())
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
            .map_err(|err| CoreError::Gateway(format!("invalid Gemini tool response: {}", err.without_url())))?;
        parse_gemini_tool_response(&body, &self.config.model)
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
            session_id: "gemini-tools".into(),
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
    fn native_tool_payload_preserves_interleaved_parts_and_thought_signature() {
        let assistant_parts = vec![
            json!({ "text": "前文。" }),
            json!({
                "functionCall": {
                    "id": "gemini-call-1",
                    "name": "send_sticker",
                    "args": { "sticker_id": "happy-cat" }
                },
                "thoughtSignature": "sig-123"
            }),
            json!({ "text": "后文。" }),
        ];
        let history = vec![ChatToolExchange {
            assistant: ChatToolTurn {
                parts: vec![
                    ChatToolTurnPart::Text("前文。".into()),
                    ChatToolTurnPart::ToolCall(ChatToolCall {
                        id: Some("gemini-call-1".into()),
                        name: "send_sticker".into(),
                        arguments: json!({ "sticker_id": "happy-cat" }),
                    }),
                    ChatToolTurnPart::Text("后文。".into()),
                ],
                assistant_payload: json!({
                    "role": "model",
                    "parts": assistant_parts
                }),
                model_used: Some("gemini-tool".into()),
                token_usage: Some(TokenUsage::new(9, 4)),
                finish_reason: Some("STOP".into()),
            },
            results: vec![ChatToolResult {
                call_id: Some("gemini-call-1".into()),
                name: "send_sticker".into(),
                result: json!({
                    "ok": true,
                    "stickerId": "happy-cat",
                    "description": "一只开心鼓掌的猫"
                }),
            }],
        }];

        let payload = build_gemini_tool_payload(&request(), true, &definitions(), &history);

        assert_eq!(
            payload["tools"][0]["functionDeclarations"][0]["name"],
            "search_stickers"
        );
        assert!(payload
            .get("tools")
            .is_some_and(|tools| !tools.to_string().contains("additionalProperties")));
        assert_eq!(payload["contents"][1]["parts"][0]["text"], "前文。");
        assert_eq!(
            payload["contents"][1]["parts"][1]["functionCall"]["name"],
            "send_sticker"
        );
        assert_eq!(
            payload["contents"][1]["parts"][1]["thoughtSignature"],
            "sig-123"
        );
        assert_eq!(payload["contents"][1]["parts"][2]["text"], "后文。");
        assert_eq!(
            payload["contents"][2]["parts"][0]["functionResponse"]["name"],
            "send_sticker"
        );
        assert_eq!(
            payload["contents"][2]["parts"][0]["functionResponse"]["id"],
            "gemini-call-1"
        );
        assert_eq!(
            payload["contents"][2]["parts"][0]["functionResponse"]["response"]["description"],
            "一只开心鼓掌的猫"
        );
        assert!(!payload["contents"][2].to_string().contains("[[sticker:"));
    }

    #[test]
    fn parses_interleaved_gemini_tool_parts_in_order() {
        let body = json!({
            "candidates": [{
                "content": {
                    "role": "model",
                    "parts": [
                        { "text": "前文。" },
                        {
                            "functionCall": {
                                "id": "gemini-call-1",
                                "name": "send_sticker",
                                "args": { "sticker_id": "happy-cat" }
                            },
                            "thoughtSignature": "sig-123"
                        },
                        { "text": "后文。" }
                    ]
                },
                "finishReason": "STOP"
            }],
            "usageMetadata": {
                "promptTokenCount": 15,
                "candidatesTokenCount": 6,
                "cachedContentTokenCount": 2
            }
        });

        let turn = parse_gemini_tool_response(&body, "gemini-tool").unwrap();
        assert_eq!(
            turn.parts,
            vec![
                ChatToolTurnPart::Text("前文。".into()),
                ChatToolTurnPart::ToolCall(ChatToolCall {
                    id: Some("gemini-call-1".into()),
                    name: "send_sticker".into(),
                    arguments: json!({ "sticker_id": "happy-cat" }),
                }),
                ChatToolTurnPart::Text("后文。".into()),
            ]
        );
        assert_eq!(
            turn.assistant_payload["parts"][1]["thoughtSignature"],
            "sig-123"
        );
        assert_eq!(
            turn.token_usage,
            Some(TokenUsage {
                prompt_tokens: 15,
                completion_tokens: 6,
                cached_tokens: Some(2),
                cache_write_tokens: None,
            })
        );
    }

    #[test]
    fn thought_text_stays_in_protocol_payload_but_not_visible_parts() {
        let body = json!({
            "candidates": [{
                "content": {
                    "role": "model",
                    "parts": [
                        { "text": "internal plan", "thought": true },
                        { "text": "visible reply" }
                    ]
                },
                "finishReason": "STOP"
            }]
        });

        let turn = parse_gemini_tool_response(&body, "gemini-tool").unwrap();
        assert_eq!(
            turn.parts,
            vec![ChatToolTurnPart::Text("visible reply".into())]
        );
        assert_eq!(turn.assistant_payload["parts"][0]["text"], "internal plan");
        assert_eq!(turn.assistant_payload["parts"][0]["thought"], true);
    }

    #[test]
    fn parallel_function_responses_keep_their_matching_call_ids() {
        let history = vec![ChatToolExchange {
            assistant: ChatToolTurn {
                parts: vec![
                    ChatToolTurnPart::ToolCall(ChatToolCall {
                        id: Some("gemini-call-a".into()),
                        name: "send_sticker".into(),
                        arguments: json!({ "sticker_id": "happy-cat" }),
                    }),
                    ChatToolTurnPart::ToolCall(ChatToolCall {
                        id: Some("gemini-call-b".into()),
                        name: "send_sticker".into(),
                        arguments: json!({ "sticker_id": "happy-cat" }),
                    }),
                ],
                assistant_payload: json!({
                    "role": "model",
                    "parts": [
                        {
                            "functionCall": {
                                "id": "gemini-call-a",
                                "name": "send_sticker",
                                "args": { "sticker_id": "happy-cat" }
                            }
                        },
                        {
                            "functionCall": {
                                "id": "gemini-call-b",
                                "name": "send_sticker",
                                "args": { "sticker_id": "happy-cat" }
                            }
                        }
                    ]
                }),
                model_used: Some("gemini-tool".into()),
                token_usage: None,
                finish_reason: Some("STOP".into()),
            },
            results: vec![
                ChatToolResult {
                    call_id: Some("gemini-call-a".into()),
                    name: "send_sticker".into(),
                    result: json!({ "ok": true }),
                },
                ChatToolResult {
                    call_id: Some("gemini-call-b".into()),
                    name: "send_sticker".into(),
                    result: json!({ "ok": true }),
                },
            ],
        }];

        let payload = build_gemini_tool_payload(&request(), false, &[], &history);
        assert_eq!(
            payload["contents"][2]["parts"][0]["functionResponse"]["id"],
            "gemini-call-a"
        );
        assert_eq!(
            payload["contents"][2]["parts"][1]["functionResponse"]["id"],
            "gemini-call-b"
        );
    }
}
