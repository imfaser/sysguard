use super::{LlmError, LlmProvider};
use async_trait::async_trait;
use rig::{
    OneOrMany,
    completion::{CompletionModel, Message},
    message::{AssistantContent, Text, UserContent},
};
use serde::{Serialize, de::DeserializeOwned};

pub struct RigAdapter<M: CompletionModel> {
    model: M,
    #[allow(dead_code)]
    model_name: String,
}

impl<M: CompletionModel> RigAdapter<M> {
    pub fn new(model: M, model_name: impl Into<String>) -> Self {
        Self {
            model,
            model_name: model_name.into(),
        }
    }

    fn extract_text(content: OneOrMany<AssistantContent>) -> String {
        let texts: Vec<String> = content
            .into_iter()
            .filter_map(|c| {
                if let AssistantContent::Text(t) = c {
                    Some(t.text)
                } else {
                    None
                }
            })
            .collect();
        texts.join("")
    }
}

#[async_trait]
impl<M> LlmProvider for RigAdapter<M>
where
    M: CompletionModel + Send + Sync + 'static,
    M::Response: Send + Sync + Serialize + DeserializeOwned,
{
    async fn complete(&self, prompt: &str) -> Result<String, LlmError> {
        let request = self
            .model
            .completion_request(Message::User {
                content: OneOrMany::one(UserContent::Text(Text {
                    text: prompt.to_string(),
                })),
            })
            .build();
        let response = self
            .model
            .completion(request)
            .await
            .map_err(|e| LlmError::RequestFailed(e.to_string()))?;

        Ok(Self::extract_text(response.choice))
    }

    async fn chat(&self, messages: Vec<(&str, &str)>) -> Result<String, LlmError> {
        let chat_messages: Vec<Message> = messages
            .iter()
            .map(|(role, content)| match *role {
                "system" => Message::System {
                    content: content.to_string(),
                },
                "user" => Message::User {
                    content: OneOrMany::one(UserContent::Text(Text {
                        text: content.to_string(),
                    })),
                },
                "assistant" => Message::Assistant {
                    id: None,
                    content: OneOrMany::one(AssistantContent::Text(Text {
                        text: content.to_string(),
                    })),
                },
                _ => Message::User {
                    content: OneOrMany::one(UserContent::Text(Text {
                        text: content.to_string(),
                    })),
                },
            })
            .collect();

        let last_message = chat_messages
            .last()
            .cloned()
            .unwrap_or_else(|| Message::User {
                content: OneOrMany::one(UserContent::Text(Text {
                    text: String::new(),
                })),
            });
        let history_len = chat_messages.len().saturating_sub(1);
        let history: Vec<Message> = chat_messages.into_iter().take(history_len).collect();

        let request = self
            .model
            .completion_request(last_message)
            .messages(history)
            .build();
        let response = self
            .model
            .completion(request)
            .await
            .map_err(|e| LlmError::RequestFailed(e.to_string()))?;

        Ok(Self::extract_text(response.choice))
    }
}
