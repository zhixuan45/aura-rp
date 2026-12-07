use std::pin::Pin;

use async_trait::async_trait;
use futures::Stream;
use mellowlight_core_types::{ChatChunk, ChatRequest, CoreResult, TokenUsage};
use serde::Serialize;
use serde_json::Value;

pub type ChatStream = Pin<Box<dyn Stream<Item = CoreResult<ChatChunk>> + Send>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatCompletion {
    pub content: String,
    pub model_used: Option<String>,
    pub token_usage: Option<TokenUsage>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ChatToolDefinition {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChatToolCall {
    pub id: Option<String>,
    pub name: String,
    pub arguments: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ChatToolTurnPart {
    Text(String),
    ToolCall(ChatToolCall),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChatToolTurn {
    pub parts: Vec<ChatToolTurnPart>,
    pub assistant_payload: Value,
    pub model_used: Option<String>,
    pub token_usage: Option<TokenUsage>,
    pub finish_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChatToolResult {
    pub call_id: Option<String>,
    pub name: String,
    pub result: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChatToolExchange {
    pub assistant: ChatToolTurn,
    pub results: Vec<ChatToolResult>,
}

#[async_trait]
pub trait ChatProvider: Send + Sync {
    fn id(&self) -> &str;
    fn model(&self) -> &str;

    fn supports_native_tools(&self) -> bool {
        false
    }

    async fn stream_chat(&self, request: &ChatRequest) -> CoreResult<ChatStream>;

    async fn complete_tool_turn(
        &self,
        _request: &ChatRequest,
        _tools: &[ChatToolDefinition],
        _history: &[ChatToolExchange],
    ) -> CoreResult<ChatToolTurn> {
        Err(mellowlight_core_types::CoreError::Gateway(format!(
            "provider {} does not support native chat tools",
            self.id()
        )))
    }
}
