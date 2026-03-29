use super::{ChatMessage, FinishReason, LlmError, LlmProvider, RespondOutput, ToolCall};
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

    async fn chat_with_tools(
        &self,
        messages: Vec<ChatMessage>,
        tools: Vec<serde_json::Value>,
    ) -> Result<RespondOutput, anyhow::Error> {
        use super::RespondResult;
        use rig::{completion::ToolDefinition, message::AssistantContent};

        let chat_messages: Vec<Message> = messages
            .iter()
            .map(|m| match m.role.as_str() {
                "system" => Message::System {
                    content: m.content.clone(),
                },
                "user" => Message::User {
                    content: OneOrMany::one(UserContent::Text(Text {
                        text: m.content.clone(),
                    })),
                },
                "assistant" => Message::Assistant {
                    id: None,
                    content: OneOrMany::one(AssistantContent::Text(Text {
                        text: m.content.clone(),
                    })),
                },
                "tool" => Message::User {
                    content: OneOrMany::one(UserContent::Text(Text {
                        text: m.content.clone(),
                    })),
                },
                _ => Message::User {
                    content: OneOrMany::one(UserContent::Text(Text {
                        text: m.content.clone(),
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

        let mut request = self.model.completion_request(last_message);
        request = request.messages(history);

        if !tools.is_empty() {
            let tool_defs: Vec<ToolDefinition> = tools
                .into_iter()
                .filter_map(|t| serde_json::from_value(t).ok())
                .collect();
            request = request.tools(tool_defs);
        }

        let response = self
            .model
            .completion(request.build())
            .await
            .map_err(|e| LlmError::RequestFailed(e.to_string()))?;

        let mut text_content = String::new();
        let mut tool_calls = Vec::new();

        for content in response.choice.into_iter() {
            match content {
                AssistantContent::Text(t) => {
                    text_content.push_str(&t.text);
                }
                AssistantContent::ToolCall(tc) => {
                    tool_calls.push(ToolCall {
                        id: tc.id,
                        name: tc.function.name,
                        arguments: tc.function.arguments,
                        reasoning: None,
                    });
                }
                _ => {}
            }
        }

        if !tool_calls.is_empty() {
            Ok(RespondOutput {
                result: RespondResult::ToolCalls {
                    tool_calls,
                    content: if text_content.is_empty() {
                        None
                    } else {
                        Some(text_content)
                    },
                },
                finish_reason: FinishReason::ToolCalls,
            })
        } else {
            Ok(RespondOutput {
                result: RespondResult::Text(text_content),
                finish_reason: FinishReason::Stop,
            })
        }
    }
}
