use std::pin::Pin;

use async_trait::async_trait;
use mellowlight_core_types::{ChatChunk, ChatRequest, CoreResult, TokenUsage};
use futures::Stream;

pub type ChatStream = Pin<Box<dyn Stream<Item = CoreResult<ChatChunk>> + Send>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatCompletion {
    pub content: String,
    pub model_used: Option<String>,
    pub token_usage: Option<TokenUsage>,
}

#[async_trait]
pub trait ChatProvider: Send + Sync {
    fn id(&self) -> &str;
    fn model(&self) -> &str;
    async fn stream_chat(&self, request: &ChatRequest) -> CoreResult<ChatStream>;
}
