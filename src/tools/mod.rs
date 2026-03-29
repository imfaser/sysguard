use async_trait::async_trait;
use serde::{Deserialize, Serialize};
pub mod read_log;
pub mod registry;
pub mod search_pattern;
pub mod send_alert;
pub mod summarize;
pub use read_log::*;
pub use registry::*;
pub use search_pattern::*;
pub use send_alert::*;
pub use summarize::*;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RiskLevel {
    Low,
    Medium,
    High,
    Critical,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolResult {
    pub success: bool,
    pub message: String,
    pub data: Option<serde_json::Value>,
}

#[async_trait]
pub trait Tool: Send + Sync {
    fn name(&self) -> &str;
    fn description(&self) -> &str;
    fn parameters_schema(&self) -> serde_json::Value;
    fn risk_level(&self) -> RiskLevel;

    async fn execute(&self, params: serde_json::Value) -> Result<ToolResult, anyhow::Error>;
}
