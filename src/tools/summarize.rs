use super::{RiskLevel, Tool, ToolResult};
use crate::llm::LlmProvider;
use async_trait::async_trait;
use serde::Deserialize;
use std::sync::Arc;

pub struct SummarizeTool {
    llm: Arc<dyn LlmProvider>,
    max_chars: usize,
}

impl std::fmt::Debug for SummarizeTool {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SummarizeTool")
            .field("max_chars", &self.max_chars)
            .finish()
    }
}

impl Clone for SummarizeTool {
    fn clone(&self) -> Self {
        Self {
            llm: Arc::clone(&self.llm),
            max_chars: self.max_chars,
        }
    }
}

impl SummarizeTool {
    pub fn new(llm: Arc<dyn LlmProvider>) -> Self {
        Self {
            llm,
            max_chars: 4000,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct SummarizeParams {
    pub content: String,
    pub max_lines: Option<usize>,
}

#[async_trait]
impl Tool for SummarizeTool {
    fn name(&self) -> &str {
        "summarize"
    }
    fn description(&self) -> &str {
        "使用 LLM 生成日志摘要"
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "content": { "type": "string", "description": "要摘要的日志内容" },
                "max_lines": { "type": "integer", "description": "最大处理行数" }
            },
            "required": ["content"]
        })
    }

    fn risk_level(&self) -> RiskLevel {
        RiskLevel::Medium
    }

    async fn execute(&self, params: serde_json::Value) -> Result<ToolResult, anyhow::Error> {
        let params: SummarizeParams = serde_json::from_value(params)?;
        let content = if let Some(max_lines) = params.max_lines {
            params
                .content
                .lines()
                .take(max_lines)
                .collect::<Vec<_>>()
                .join("\n")
        } else {
            params.content.chars().take(self.max_chars).collect()
        };
        let prompt = format!(
            "你是一个日志分析助手。请简洁地摘要以下日志内容，识别关键事件、错误和警告。\n\n日志内容:\n{}\n\n摘要:",
            content
        );
        let summary = self.llm.complete(&prompt).await?;
        Ok(ToolResult {
            success: true,
            message: "摘要生成成功".to_string(),
            data: Some(serde_json::json!({ "summary": summary })),
        })
    }
}
