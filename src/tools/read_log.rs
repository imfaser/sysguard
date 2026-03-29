use super::{RiskLevel, Tool, ToolResult};
use async_trait::async_trait;
use serde::Deserialize;

#[derive(Debug, Clone)]
pub struct ReadLogTool {
    max_lines: usize,
}

impl ReadLogTool {
    pub fn new(max_lines: usize) -> Self {
        Self { max_lines }
    }
}

#[derive(Debug, Deserialize)]
pub struct ReadLogParams {
    pub path: String,
    pub offset: Option<usize>,
    pub limit: Option<usize>,
}

#[async_trait]
impl Tool for ReadLogTool {
    fn name(&self) -> &str {
        "read_log"
    }

    fn description(&self) -> &str {
        "读取日志文件内容，支持分页"
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "日志文件路径"
                },
                "offset": {
                    "type": "integer",
                    "description": "起始行号"
                },
                "limit": {
                    "type": "integer",
                    "description": "读取行数"
                }
            },
            "required": ["path"]
        })
    }

    fn risk_level(&self) -> RiskLevel {
        RiskLevel::Low
    }

    async fn execute(&self, params: serde_json::Value) -> Result<ToolResult, anyhow::Error> {
        let params: ReadLogParams = serde_json::from_value(params)?;

        let content = tokio::fs::read_to_string(&params.path).await?;
        let lines: Vec<&str> = content.lines().collect();

        let offset = params.offset.unwrap_or(0);
        let limit = params.limit.unwrap_or(self.max_lines);

        let total_lines = lines.len();
        let end = std::cmp::min(offset + limit, total_lines);

        let selected_lines = if offset < total_lines {
            lines[offset..end].to_vec()
        } else {
            vec![]
        };

        Ok(ToolResult {
            success: true,
            message: format!("读取 {} 行 ({}..{})", selected_lines.len(), offset, end),
            data: Some(serde_json::json!({
                "total_lines": total_lines,
                "offset": offset,
                "limit": limit,
                "lines": selected_lines
            })),
        })
    }
}
