use super::{RiskLevel, Tool, ToolResult};
use async_trait::async_trait;
use regex::Regex;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone)]
pub struct SearchPatternTool {
    max_matches: usize,
}

impl SearchPatternTool {
    pub fn new(max_matches: usize) -> Self {
        Self { max_matches }
    }
}

#[derive(Debug, Deserialize)]
pub struct SearchPatternParams {
    pub content: String,
    pub pattern: String,
    pub case_insensitive: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct MatchResult {
    pub line_number: usize,
    pub line: String,
    pub start: usize,
    pub end: usize,
}

#[async_trait]
impl Tool for SearchPatternTool {
    fn name(&self) -> &str {
        "search_pattern"
    }

    fn description(&self) -> &str {
        "在文本中搜索正则表达式模式"
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "content": {
                    "type": "string",
                    "description": "要搜索的文本内容"
                },
                "pattern": {
                    "type": "string",
                    "description": "正则表达式模式"
                },
                "case_insensitive": {
                    "type": "boolean",
                    "description": "是否大小写不敏感"
                }
            },
            "required": ["content", "pattern"]
        })
    }

    fn risk_level(&self) -> RiskLevel {
        RiskLevel::Low
    }

    async fn execute(&self, params: serde_json::Value) -> Result<ToolResult, anyhow::Error> {
        let params: SearchPatternParams = serde_json::from_value(params)?;

        let regex_pattern = if params.case_insensitive.unwrap_or(false) {
            format!("(?i){}", params.pattern)
        } else {
            params.pattern.clone()
        };

        let re = Regex::new(&regex_pattern).map_err(|e| anyhow::anyhow!("Invalid regex: {}", e))?;

        let mut matches = Vec::new();
        for (line_idx, line) in params.content.lines().enumerate() {
            for mat in re.find_iter(line) {
                matches.push(MatchResult {
                    line_number: line_idx + 1,
                    line: line.to_string(),
                    start: mat.start(),
                    end: mat.end(),
                });
                if matches.len() >= self.max_matches {
                    break;
                }
            }
            if matches.len() >= self.max_matches {
                break;
            }
        }

        Ok(ToolResult {
            success: true,
            message: format!("找到 {} 个匹配", matches.len()),
            data: Some(serde_json::json!({
                "matches": matches,
                "total": matches.len()
            })),
        })
    }
}
