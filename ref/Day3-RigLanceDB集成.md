# Day 3: Rig-LanceDB RAG 集成

## 目标

今天我们集成 **rig-lancedb**，构建向量知识库实现日志智能检索。

## 1. 添加依赖

编辑 `Cargo.toml`：

```toml
[dependencies]
rig = { git = "https://github.com/0xPlaygrounds/rig", branch = "main" }
rig-lancedb = { git = "https://github.com/0xPlaygrounds/rig", branch = "main" }
tokio = { version = "1.0", features = ["full"] }
anyhow = "1.0"
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"
```

## 2. 创建 RAG 服务

在 `src/rag.rs` 中：

```rust
use anyhow::Result;
use rig::embeddings::Embedding;
use rig_lancedb::LanceDbIndex;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry {
    pub id: String,
    pub timestamp: String,
    pub source: String,
    pub content: String,
    pub level: String,
}

pub struct RagService {
    index: LanceDbIndex,
}

impl RagService {
    pub async fn new(data_dir: &str) -> Result<Self> {
        let index = LanceDbIndex::new(data_dir, "logs").await?;
        Ok(Self { index })
    }

    pub async fn store(&self, entry: LogEntry, embedding: Vec<f32>) -> Result<()> {
        self.index
            .upsert(vec![rig::embeddings::Embeddable {
                id: entry.id.clone(),
                content: format!(
                    "[{}] {} - {}: {}",
                    entry.timestamp, entry.level, entry.source, entry.content
                ),
                metadata: Some(serde_json::to_value(&entry)?),
            }])
            .await?;

        Ok(())
    }

    pub async fn search(&self, query: &str, limit: usize) -> Result<Vec<LogEntry>> {
        let results = self.index
            .top_n(query, limit)
            .await?;

        let entries = results
            .into_iter()
            .filter_map(|r| {
                r.metadata
                    .and_then(|m| serde_json::from_value(m).ok())
            })
            .collect();

        Ok(entries)
    }
}
```

## 3. 创建 StoreRagTool

在 `src/tools/store_rag.rs` 中：

```rust
use super::{RiskLevel, Tool, ToolResult};
use crate::rag::{LogEntry, RagService};
use async_trait::async_trait;
use rig::embeddings::Embedding;
use serde::Deserialize;

#[derive(Debug, Clone)]
pub struct StoreRagTool {
    rag: RagService,
}

impl StoreRagTool {
    pub fn new(rag: RagService) -> Self {
        Self { rag }
    }
}

#[derive(Debug, Deserialize)]
pub struct StoreRagParams {
    pub id: String,
    pub timestamp: String,
    pub source: String,
    pub content: String,
    pub level: String,
}

#[async_trait]
impl Tool for StoreRagTool {
    fn name(&self) -> &str {
        "store_rag"
    }

    fn description(&self) -> &str {
        "存储日志到向量知识库"
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "id": {"type": "string", "description": "唯一标识"},
                "timestamp": {"type": "string", "description": "时间戳"},
                "source": {"type": "string", "description": "日志来源"},
                "content": {"type": "string", "description": "日志内容"},
                "level": {"type": "string", "description": "日志级别"}
            },
            "required": ["id", "timestamp", "content"]
        })
    }

    fn risk_level(&self) -> RiskLevel {
        RiskLevel::Medium
    }

    async fn execute(&self, params: serde_json::Value) -> Result<ToolResult, anyhow::Error> {
        let params: StoreRagParams = serde_json::from_value(params)?;

        let entry = LogEntry {
            id: params.id,
            timestamp: params.timestamp,
            source: params.source,
            content: params.content,
            level: params.level,
        };

        let content_for_embedding = format!("{}: {}", entry.source, entry.content);
        
        self.rag.store(entry, vec![]).await?;

        Ok(ToolResult {
            success: true,
            message: "日志已存储到知识库".to_string(),
            data: None,
        })
    }
}
```

## 4. 创建 SearchRagTool

在 `src/tools/search_rag.rs` 中：

```rust
use super::{RiskLevel, Tool, ToolResult};
use crate::rag::RagService;
use async_trait::async_trait;
use serde::Deserialize;

#[derive(Debug, Clone)]
pub struct SearchRagTool {
    rag: RagService,
}

impl SearchRagTool {
    pub fn new(rag: RagService) -> Self {
        Self { rag }
    }
}

#[derive(Debug, Deserialize)]
pub struct SearchRagParams {
    pub query: String,
    pub limit: Option<usize>,
}

#[async_trait]
impl Tool for SearchRagTool {
    fn name(&self) -> &str {
        "search_rag"
    }

    fn description(&self) -> &str {
        "从向量知识库搜索相关日志"
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "query": {"type": "string", "description": "搜索查询"},
                "limit": {"type": "integer", "description": "返回数量"}
            },
            "required": ["query"]
        })
    }

    fn risk_level(&self) -> RiskLevel {
        RiskLevel::Low
    }

    async fn execute(&self, params: serde_json::Value) -> Result<ToolResult, anyhow::Error> {
        let params: SearchRagParams = serde_json::from_value(params)?;
        let limit = params.limit.unwrap_or(5);

        let results = self.rag.search(&params.query, limit).await?;

        Ok(ToolResult {
            success: true,
            message: format!("找到 {} 条相关日志", results.len()),
            data: Some(serde_json::json!({
                "results": results
            })),
        })
    }
}
```

## 5. 集成到 main.rs

```rust
mod tools;
mod llm;
mod rag;

use tools::{store_rag::StoreRagTool, search_rag::SearchRagTool};
use rag::RagService;
use llm::LlmService;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let rag = RagService::new("./data").await?;
    let store_tool = StoreRagTool::new(rag.clone());
    let search_tool = SearchRagTool::new(rag.clone());

    let store_params = serde_json::json!({
        "id": "log-001",
        "timestamp": "2024-01-15T10:30:00",
        "source": "nginx",
        "content": "Connection refused from 192.168.1.100",
        "level": "error"
    });

    let result = store_tool.execute(store_params).await?;
    println!("存储结果: {}", result.message);

    let search_params = serde_json::json!({
        "query": "connection refused network error",
        "limit": 3
    });

    let result = search_tool.execute(search_params).await?;
    println!("搜索结果: {}", result.message);
    
    if let Some(data) = result.data {
        println!("{}", serde_json::to_string_pretty(&data)?);
    }

    Ok(())
}
```

## 6. 验证

```bash
mkdir -p data
cargo run
```

输出应该类似：

```
存储结果: 日志已存储到知识库
搜索结果: 找到 1 条相关日志
[
  {
    "id": "log-001",
    "timestamp": "2024-01-15T10:30:00",
    "source": "nginx",
    "content": "Connection refused from 192.168.1.100",
    "level": "error"
  }
]
```

## 学习点

- ✅ rig-lancedb 向量数据库集成
- ✅ Embedding 语义嵌入
- ✅ 相似度搜索 (top_n)
- ✅ 日志知识库构建

## 下一步

明天我们将实现 **Agent 循环与告警**，使用 ChatDelegate 构建交互式 Agent。

## 挑战

1. 实现批量存储 `BatchStoreTool`
2. 添加过滤条件的 `FilteredSearchTool`
