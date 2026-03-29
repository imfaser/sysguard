use super::{RiskLevel, Tool, ToolResult};
use async_trait::async_trait;
use serde::Deserialize;

#[derive(Debug, Clone)]
pub struct SendAlertTool;

impl Default for SendAlertTool {
    fn default() -> Self {
        Self::new()
    }
}

impl SendAlertTool {
    pub fn new() -> Self {
        Self
    }
}

#[derive(Debug, Deserialize)]
pub struct SendAlertParams {
    pub level: String,
    pub title: String,
    pub message: String,
}

#[async_trait]
impl Tool for SendAlertTool {
    fn name(&self) -> &str {
        "send_alert"
    }

    fn description(&self) -> &str {
        "发送告警通知"
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "level": {
                    "type": "string",
                    "description": "告警级别",
                    "enum": ["info", "warning", "error", "critical"]
                },
                "title": {
                    "type": "string",
                    "description": "告警标题"
                },
                "message": {
                    "type": "string",
                    "description": "告警详情"
                }
            },
            "required": ["level", "title", "message"]
        })
    }

    fn risk_level(&self) -> RiskLevel {
        RiskLevel::Medium
    }

    async fn execute(&self, params: serde_json::Value) -> Result<ToolResult, anyhow::Error> {
        let params: SendAlertParams = serde_json::from_value(params)?;

        let valid_levels = ["info", "warning", "error", "critical"];
        if !valid_levels.contains(&params.level.as_str()) {
            return Ok(ToolResult {
                success: false,
                message: format!(
                    "Invalid level '{}'. Must be one of: {}",
                    params.level,
                    valid_levels.join(", ")
                ),
                data: None,
            });
        }

        let timestamp = chrono::Utc::now().to_rfc3339();

        println!("[ALERT][{}][{}] {}", timestamp, params.level.to_uppercase(), params.title);
        println!("  {}", params.message);

        Ok(ToolResult {
            success: true,
            message: format!("Alert sent successfully at {}", timestamp),
            data: Some(serde_json::json!({
                "level": params.level,
                "title": params.title,
                "timestamp": timestamp
            })),
        })
    }
}