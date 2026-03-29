use async_trait::async_trait;
use thiserror::Error;
pub mod rig_adapter;
pub use rig_adapter::*;
#[derive(Error, Debug)]
pub enum LlmError {
    #[error("LLM 请求失败: {0}")]
    RequestFailed(String),
    #[error("解析响应失败: {0}")]
    ParseError(String),
}

#[async_trait]
pub trait LlmProvider: Send + Sync {
    async fn complete(&self, prompt: &str) -> Result<String, LlmError>;
    async fn chat(&self, messages: Vec<(&str, &str)>) -> Result<String, LlmError>;
}
