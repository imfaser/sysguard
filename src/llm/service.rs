use super::{ChatMessage, LlmProvider, RespondOutput};

pub struct LlmService<P: LlmProvider> {
    provider: P,
}

impl<P: LlmProvider> LlmService<P> {
    pub fn new(provider: P) -> Self {
        Self { provider }
    }

    pub async fn chat(
        &self,
        messages: Vec<ChatMessage>,
        tools: Vec<serde_json::Value>,
    ) -> Result<RespondOutput, anyhow::Error> {
        self.provider.chat_with_tools(messages, tools).await
    }
}
