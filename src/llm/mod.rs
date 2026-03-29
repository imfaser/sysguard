use async_trait::async_trait;
use thiserror::Error;
pub mod context;
pub mod rig_adapter;
pub mod service;
pub use context::*;
pub use rig_adapter::*;
pub use service::*;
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
    async fn chat_with_tools(
        &self,
        messages: Vec<ChatMessage>,
        tools: Vec<serde_json::Value>,
    ) -> Result<RespondOutput, anyhow::Error>;
}

#[derive(Debug, Clone)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

impl ChatMessage {
    pub fn user(content: &str) -> Self {
        Self {
            role: "user".to_string(),
            content: content.to_string(),
        }
    }

    pub fn assistant(content: &str) -> Self {
        Self {
            role: "assistant".to_string(),
            content: content.to_string(),
        }
    }

    pub fn system(content: &str) -> Self {
        Self {
            role: "system".to_string(),
            content: content.to_string(),
        }
    }

    pub fn tool_result(tool_call_id: &str, tool_name: &str, content: String) -> Self {
        Self {
            role: "tool".to_string(),
            content: format!("[{}:{}] {}", tool_call_id, tool_name, content),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: serde_json::Value,
    pub reasoning: Option<String>,
}

#[derive(Debug)]
pub enum RespondResult {
    Text(String),
    ToolCalls {
        tool_calls: Vec<ToolCall>,
        content: Option<String>,
    },
}

#[derive(Debug)]
pub struct RespondOutput {
    pub result: RespondResult,
    pub finish_reason: FinishReason,
}

#[derive(Debug, Clone, Copy)]
pub enum FinishReason {
    Stop,
    Length,
    ToolCalls,
}

#[derive(Debug)]
pub struct ReasoningContext {
    pub messages: Vec<ChatMessage>,
    pub available_tools: Vec<serde_json::Value>,
}

impl ReasoningContext {
    pub fn new(system_prompt: &str, tool_schemas: Vec<serde_json::Value>) -> Self {
        let messages = vec![ChatMessage::system(system_prompt)];
        Self {
            messages,
            available_tools: tool_schemas,
        }
    }

    pub fn add_user_message(&mut self, content: &str) {
        self.messages.push(ChatMessage::user(content));
    }

    pub fn add_tool_result(&mut self, tool_call_id: &str, tool_name: &str, result: &str) {
        self.messages.push(ChatMessage::tool_result(
            tool_call_id,
            tool_name,
            result.to_string(),
        ));
    }
}


