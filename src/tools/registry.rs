use super::{RiskLevel, Tool, ToolResult};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::timeout;

pub struct ToolRegistry {
    tools: HashMap<String, Arc<dyn Tool>>,
}

impl Default for ToolRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl ToolRegistry {
    pub fn new() -> Self {
        Self {
            tools: HashMap::new(),
        }
    }

    pub fn register(&mut self, tool: Arc<dyn Tool>) {
        self.tools.insert(tool.name().to_string(), tool);
    }

    pub async fn get(&self, name: &str) -> Option<Arc<dyn Tool>> {
        self.tools.get(name).cloned()
    }

    pub fn names(&self) -> Vec<&str> {
        self.tools.keys().map(|s| s.as_str()).collect()
    }

    pub fn get_all_schemas(&self) -> Vec<serde_json::Value> {
        self.tools
            .values()
            .map(|tool| {
                serde_json::json!({
                    "type": "function",
                    "function": {
                        "name": tool.name(),
                        "description": tool.description(),
                        "parameters": tool.parameters_schema(),
                    }
                })
            })
            .collect()
    }

    pub async fn execute_with_safety(
        &self,
        name: &str,
        params: serde_json::Value,
        timeout_duration: Duration,
    ) -> Result<ToolResult, anyhow::Error> {
        let tool = match self.get(name).await {
            Some(t) => t,
            None => {
                return Ok(ToolResult {
                    success: false,
                    message: format!("Tool '{}' not found", name),
                    data: None,
                });
            }
        };

        if tool.risk_level() == RiskLevel::Critical {
            return Ok(ToolResult {
                success: false,
                message: "Critical risk tools require explicit user confirmation".to_string(),
                data: None,
            });
        }

        let result = timeout(timeout_duration, tool.execute(params)).await;

        match result {
            Ok(Ok(output)) => Ok(output),
            Ok(Err(e)) => Ok(ToolResult {
                success: false,
                message: format!("Tool execution failed: {}", e),
                data: None,
            }),
            Err(_) => Ok(ToolResult {
                success: false,
                message: format!(
                    "Tool execution timed out after {:?}",
                    timeout_duration
                ),
                data: None,
            }),
        }
    }
}