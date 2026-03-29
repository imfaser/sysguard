# Day 1: 业务 Tool 开发

## 目标

今天我们学习 **IronClaw Tool trait**，创建两个业务 Tool：`ReadLogTool` 和 `SearchPatternTool`。

## 1. 创建项目

```bash
cargo new log-analysis-day1
cd log-analysis-day1
```

## 2. 添加依赖

编辑 `Cargo.toml`：

```toml
[dependencies]
anyhow = "1.0"
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"
async-trait = "0.1"
tokio = { version = "1.0", features = ["full"] }
```

## 3. 定义 Tool trait

在 `src/tools/mod.rs` 中：

```rust
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::path::Path;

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
```

## 4. ReadLogTool 实现

在 `src/tools/read_log.rs` 中：

```rust
use super::{RiskLevel, Tool, ToolResult};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};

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
```

## 5. SearchPatternTool 实现

在 `src/tools/search_pattern.rs` 中：

```rust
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
        
        let re = Regex::new(&regex_pattern)
            .map_err(|e| anyhow::anyhow!("Invalid regex: {}", e))?;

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
```

## 6. main.rs 集成

```rust
mod tools;

use tools::{read_log::ReadLogTool, search_pattern::SearchPatternTool, Tool};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let read_log = ReadLogTool::new(1000);
    let search = SearchPatternTool::new(100);

    println!("=== Tool 测试 ===");
    println!("Tool: {}", read_log.name());
    println!("描述: {}", read_log.description());
    println!("风险等级: {:?}", read_log.risk_level());

    let params = serde_json::json!({
        "path": "/var/log/syslog",
        "offset": 0,
        "limit": 10
    });

    match read_log.execute(params).await {
        Ok(result) => {
            println!("结果: {}", result.message);
            if let Some(data) = result.data {
                println!("数据: {}", serde_json::to_string_pretty(&data)?);
            }
        }
        Err(e) => {
            println!("错误: {}", e);
        }
    }

    Ok(())
}
```

## 7. 验证

```bash
cargo add regex
cargo run
```

输出应该类似：

```
=== Tool 测试 ===
Tool: read_log
描述: 读取日志文件内容，支持分页
风险等级: Low
结果: 读取 10 行 (0..10)
数据: { ... }
```

## 学习点

- ✅ IronClaw Tool trait 接口定义
- ✅ `#[async_trait]` 异步工具模式
- ✅ RiskLevel 风险等级分类
- ✅ serde JSON 参数解析
- ✅ 正则表达式匹配

## 下一步

明天我们将集成 **Rig LLM**，使用 GPT-4o-mini 进行日志摘要生成。

## 挑战

1. 添加 `WriteLogTool` 用于追加日志（注意 RiskLevel 应为 Medium）
2. 实现 `GrepTool` 支持多文件模式匹配
