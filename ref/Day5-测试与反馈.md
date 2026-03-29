# Day 5: 测试与反馈

## 目标

今天我们为 Agent 添加**单元测试**、**Mock** 和**反馈机制**。

## 1. 测试基础设施

创建 `src/test_utils.rs`：

```rust
use async_trait::async_trait;
use serde_json::json;
use super::{RiskLevel, Tool, ToolResult};

#[derive(Debug, Clone)]
pub struct MockTool {
    pub name: String,
    pub description: String,
    pub response: ToolResult,
}

impl MockTool {
    pub fn new(name: &str, response: ToolResult) -> Self {
        Self {
            name: name.to_string(),
            description: format!("Mock {}", name),
            response,
        }
    }
}

#[async_trait]
impl Tool for MockTool {
    fn name(&self) -> &str {
        &self.name
    }

    fn description(&self) -> &str {
        &self.description
    }

    fn parameters_schema(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {}
        })
    }

    fn risk_level(&self) -> RiskLevel {
        RiskLevel::Low
    }

    async fn execute(&self, _params: serde_json::Value) -> Result<ToolResult, anyhow::Error> {
        Ok(self.response.clone())
    }
}

pub fn mock_read_log_tool() -> MockTool {
    MockTool::new(
        "read_log",
        ToolResult {
            success: true,
            message: "读取成功".to_string(),
            data: Some(json!({
                "lines": ["line 1", "line 2", "line 3"],
                "total": 3
            })),
        },
    )
}

pub fn mock_summarize_tool() -> MockTool {
    MockTool::new(
        "summarize",
        ToolResult {
            success: true,
            message: "摘要成功".to_string(),
            data: Some(json!({
                "summary": "测试摘要内容"
            })),
        },
    )
}
```

## 2. ReadLogTool 单元测试

在 `src/tools/read_log.rs` 中添加：

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::NamedTempFile;
    use tokio::fs;

    #[tokio::test]
    async fn test_read_log_success() {
        let temp_file = NamedTempFile::new().unwrap();
        let path = temp_file.path().to_str().unwrap();
        
        fs::write(path, "line1\nline2\nline3\n").await.unwrap();

        let tool = ReadLogTool::new(100);
        let params = serde_json::json!({
            "path": path,
            "offset": 0,
            "limit": 10
        });

        let result = tool.execute(params).await;
        assert!(result.is_ok());
        
        let result = result.unwrap();
        assert!(result.success);
        assert_eq!(result.data.as_ref().unwrap()["total_lines"], 3);
    }

    #[tokio::test]
    async fn test_read_log_file_not_found() {
        let tool = ReadLogTool::new(100);
        let params = serde_json::json!({
            "path": "/nonexistent/file.log"
        });

        let result = tool.execute(params).await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_read_log_with_offset() {
        let temp_file = NamedTempFile::new().unwrap();
        let path = temp_file.path().to_str().unwrap();
        
        fs::write(path, "line1\nline2\nline3\nline4\nline5\n").await.unwrap();

        let tool = ReadLogTool::new(100);
        let params = serde_json::json!({
            "path": path,
            "offset": 2,
            "limit": 2
        });

        let result = tool.execute(params).await.unwrap();
        let lines = result.data.unwrap()["lines"].as_array().unwrap();
        
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0], "line3");
        assert_eq!(lines[1], "line4");
    }
}
```

## 3. SearchPatternTool 单元测试

在 `src/tools/search_pattern.rs` 中添加：

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_search_pattern_basic() {
        let tool = SearchPatternTool::new(100);
        let params = serde_json::json!({
            "content": "ERROR: something failed\nINFO: all good\nERROR: failed again",
            "pattern": "ERROR"
        });

        let result = tool.execute(params).await.unwrap();
        assert!(result.success);
        
        let matches = result.data.unwrap()["matches"].as_array().unwrap();
        assert_eq!(matches.len(), 2);
    }

    #[tokio::test]
    async fn test_search_pattern_case_insensitive() {
        let tool = SearchPatternTool::new(100);
        let params = serde_json::json!({
            "content": "error\nError\nERROR",
            "pattern": "error",
            "case_insensitive": true
        });

        let result = tool.execute(params).await.unwrap();
        let matches = result.data.unwrap()["matches"].as_array().unwrap();
        assert_eq!(matches.len(), 3);
    }

    #[tokio::test]
    async fn test_search_pattern_regex() {
        let tool = SearchPatternTool::new(100);
        let params = serde_json::json!({
            "content": "error-123\nerror-456\nwarn-789",
            "pattern": r"error-\d+"
        });

        let result = tool.execute(params).await.unwrap();
        let matches = result.data.unwrap()["matches"].as_array().unwrap();
        assert_eq!(matches.len(), 2);
    }
}
```

## 4. 集成测试

创建 `tests/integration_test.rs`：

```rust
use log_analysis_day5::tools::{Tool, mock_read_log_tool, mock_summarize_tool};

#[tokio::test]
async fn test_mock_tools_chain() {
    let read_log = mock_read_log_tool();
    let params = serde_json::json!({});
    
    let result = read_log.execute(params).await.unwrap();
    assert!(result.success);
    
    let lines = result.data.unwrap()["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 3);
}

#[tokio::test]
async fn test_risk_level() {
    let read_log = mock_read_log_tool();
    assert_eq!(read_log.risk_level(), log_analysis_day5::tools::RiskLevel::Low);
}
```

## 5. 反馈机制

创建 `src/feedback.rs`：

```rust
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Feedback {
    pub session_id: String,
    pub turn: usize,
    pub rating: Rating,
    pub comment: Option<String>,
    pub corrections: Vec<Correction>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum Rating {
    Good,
    Partial,
    Bad,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Correction {
    pub original: String,
    pub corrected: String,
    pub reason: String,
}

pub struct FeedbackCollector {
    feedbacks: Vec<Feedback>,
}

impl FeedbackCollector {
    pub fn new() -> Self {
        Self {
            feedbacks: Vec::new(),
        }
    }

    pub fn add(&mut self, feedback: Feedback) {
        self.feedbacks.push(feedback);
    }

    pub fn get_session_feedback(&self, session_id: &str) -> Vec<&Feedback> {
        self.feedbacks
            .iter()
            .filter(|f| f.session_id == session_id)
            .collect()
    }

    pub fn get_bad_ratings(&self) -> Vec<&Feedback> {
        self.feedbacks
            .iter()
            .filter(|f| matches!(f.rating, Rating::Bad))
            .collect()
    }
}
```

## 6. 验证

```bash
cargo add tempfile --dev
cargo test
```

输出应该类似：

```
running 3 tests
test tools::read_log::tests::test_read_log_success ... ok
test tools::read_log::tests::test_read_log_file_not_found ... ok
test tools::read_log::tests::test_read_log_with_offset ... ok

running 3 tests
test tools::search_pattern::tests::test_search_pattern_basic ... ok
test tools::search_pattern::tests::test_search_pattern_case_insensitive ... ok
test tools::search_pattern::tests::test_search_pattern_regex ... ok
```

## 学习点

- ✅ `#[cfg(test)]` 条件编译
- ✅ `tempfile` 临时文件测试
- ✅ Mock Tool 模式
- ✅ 集成测试
- ✅ FeedbackCollector 反馈收集

## 下一步

明天我们将实现 **部署与成本控制**，包括 Docker 部署和 CostReport。

## 挑战

1. 实现 `TestReporter` 生成 HTML 测试报告
2. 添加性能基准测试 (benchmark)
