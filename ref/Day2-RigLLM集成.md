# Day 2: Rig LLM 集成

## 目标

今天我们集成 **Rig OpenAI Provider**，使用 GPT-4o-mini 进行日志摘要生成。

同时学习 **适配器模式** —— 为什么 IronClaw 不直接调用 `client.chat()`，而是通过 `RigAdapter` 桥接。

## 架构对比

```
教程方式（直接调用）：
┌─────────────┐     ┌─────────────┐
│  Summarize  │────▶│   Client    │────▶ OpenAI API
│   Tool      │     │ (直接调用)  │
└─────────────┘     └─────────────┘

IronClaw 方式（适配器模式）：
┌─────────────┐     ┌─────────────┐     ┌─────────────┐
│  Summarize  │────▶│ LlmProvider │────▶│ RigAdapter  │────▶ OpenAI API
│   Tool      │     │   Trait     │     │ (桥接层)    │
└─────────────┘     └─────────────┘     └─────────────┘
```

**适配器模式优点：**
- 解耦：Tool 不绑定特定 LLM Provider
- 可测试：可注入 Mock LLM
- 可替换：轻松切换 OpenAI / Claude / Groq

---

## 1. 添加 Rig 依赖

编辑 `Cargo.toml`：

```toml
[dependencies]
rig = { git = "https://github.com/0xPlaygrounds/rig", branch = "main" }
tokio = { version = "1.0", features = ["full"] }
anyhow = "1.0"
serde_json = "1.0"
thiserror = "1.0"
```

---

## 2. LLM Provider Trait（核心抽象）

在 `src/llm/traits.rs` 中定义抽象接口：

```rust
use thiserror::Error;

#[derive(Error, Debug)]
pub enum LlmError {
    #[error("LLM 请求失败: {0}")]
    RequestFailed(String),
    #[error("解析响应失败: {0}")]
    ParseError(String),
}

pub trait LlmProvider: Send + Sync {
    async fn complete(&self, prompt: &str) -> Result<String, LlmError>;
    async fn chat(&self, messages: Vec<(&str, &str)>) -> Result<String, LlmError>;
}
```

**关键点：**
- `dyn LlmProvider` 是 trait object，支持运行时替换
- `Send + Sync` 是 IronClaw 安全要求（见 AGENTS.md）

---

## 3. RigAdapter（适配器实现）

在 `src/llm/rig_adapter.rs` 中：

```rust
use super::traits::{LlmError, LlmProvider};
use rig::providers::openai::{Client, Message};

pub struct RigAdapter {
    client: Client,
    model: String,
}

impl RigAdapter {
    pub fn new(api_key: String, model: &str) -> Self {
        Self {
            client: Client::new(api_key),
            model: model.to_string(),
        }
    }

    pub fn with_defaults(api_key: String) -> Self {
        Self {
            client: Client::new(api_key),
            model: "gpt-4o-mini".to_string(),
        }
    }
}

impl LlmProvider for RigAdapter {
    async fn complete(&self, prompt: &str) -> Result<String, LlmError> {
        self.client
            .completion(&self.model)
            .prompt(prompt)
            .send()
            .await
            .map(|r| r.choice)
            .map_err(|e| LlmError::RequestFailed(e.to_string()))
    }

    async fn chat(&self, messages: Vec<(&str, &str)>) -> Result<String, LlmError> {
        let messages: Vec<Message> = messages
            .into_iter()
            .map(|(role, content)| Message {
                role: role.to_string(),
                content: content.to_string(),
            })
            .collect();

        self.client
            .chat(&self.model)
            .messages(messages)
            .send()
            .await
            .map(|r| r.choice)
            .map_err(|e| LlmError::RequestFailed(e.to_string()))
    }
}
```

---

## 4. LlmService（简化版，供学习用）

在 `src/llm.rs` 中，这是**教程简化版本**：

```rust
use anyhow::Result;
use rig::providers::openai::{Client, GPT_4O_MINI};

pub struct LlmService {
    client: Client,
    model: String,
}

impl LlmService {
    pub fn new(api_key: String) -> Self {
        let client = Client::new(api_key);
        Self {
            client,
            model: GPT_4O_MINI.to_string(),
        }
    }

    pub fn with_model(mut self, model: String) -> Self {
        self.model = model;
        self
    }

    pub async fn complete(&self, prompt: &str) -> Result<String> {
        let response = self.client
            .completion(&self.model)
            .prompt(prompt)
            .send()
            .await?;
        Ok(response.choice)
    }

    pub async fn chat(&self, messages: Vec<(&str, &str)>) -> Result<String> {
        use rig::providers::openai::Message;
        let messages: Vec<Message> = messages
            .into_iter()
            .map(|(role, content)| Message {
                role: role.to_string(),
                content: content.to_string(),
            })
            .collect();
        let response = self.client
            .chat(&self.model)
            .messages(messages)
            .send()
            .await?;
        Ok(response.choice)
    }
}
```

---

## 5. SummarizeTool（使用 Trait）

在 `src/tools/summarize.rs` 中：

```rust
use super::{RiskLevel, Tool, ToolResult};
use crate::llm::traits::LlmProvider;
use async_trait::async_trait;
use serde::Deserialize;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct SummarizeTool {
    llm: Arc<dyn LlmProvider>,
    max_chars: usize,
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
                "content": {
                    "type": "string",
                    "description": "要摘要的日志内容"
                },
                "max_lines": {
                    "type": "integer",
                    "description": "最大处理行数"
                }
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
            params.content
                .lines()
                .take(max_lines)
                .collect::<Vec<_>>()
                .join("\n")
        } else {
            params.content.chars().take(self.max_chars).collect()
        };

        let prompt = format!(
            "你是一个日志分析助手。请简洁地摘要以下日志内容，\
            识别关键事件、错误和警告。\n\n日志内容:\n{}\n\n摘要:",
            content
        );

        let summary = self.llm.complete(&prompt).await
            .map_err(|e| anyhow::anyhow!("LLM error: {}", e))?;

        Ok(ToolResult {
            success: true,
            message: "摘要生成成功".to_string(),
            data: Some(serde_json::json!({
                "summary": summary,
                "original_lines": content.lines().count()
            })),
        })
    }
}
```

**关键变化：**
```rust
// 之前：绑定具体类型
llm: LlmService,

// 现在：绑定 trait
llm: Arc<dyn LlmProvider>,
```

---

## 6. 模块导出

在 `src/llm/mod.rs` 中：

```rust
pub mod traits;
pub mod rig_adapter;

pub use traits::{LlmError, LlmProvider};
pub use rig_adapter::RigAdapter;
```

---

## 7. main.rs（双模式演示）

```rust
mod tools;
mod llm;

use std::sync::Arc;
use tools::{read_log::ReadLogTool, summarize::SummarizeTool};
use llm::{RigAdapter, LlmProvider};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let api_key = std::env::var("OPENAI_API_KEY")
        .expect("OPENAI_API_KEY not set");

    // ===== 模式 1: 使用 Trait + Adapter（推荐/生产模式） =====
    let rig_adapter = RigAdapter::with_defaults(api_key.clone());
    let summarize_with_trait: SummarizeTool = SummarizeTool::new(Arc::new(rig_adapter));

    // ===== 模式 2: 直接使用 LlmService（简化模式/学习用） =====
    let llm_service = llm::LlmService::new(api_key);
    let summarize_simple = tools::summarize::SummarizeTool::new(Arc::new(llm_service));

    let log_params = serde_json::json!({
        "path": "/var/log/syslog",
        "offset": 0,
        "limit": 50
    });

    let read_log = ReadLogTool::new(1000);
    let log_result = read_log.execute(log_params).await?;

    if let Some(data) = log_result.data {
        let content = data["lines"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect::<Vec<_>>()
            .join("\n");

        println!("=== 日志摘要 (Trait+Adapter 模式) ===");
        let sum_params = serde_json::json!({ "content": content, "max_lines": 50 });
        let sum_result = summarize_with_trait.execute(sum_params).await?;
        if let Some(sum_data) = sum_result.data {
            println!("{}", sum_data["summary"]);
        }

        println!("\n=== 日志摘要 (简化模式) ===");
        let sum_result = summarize_simple.execute(sum_params).await?;
        if let Some(sum_data) = sum_result.data {
            println!("{}", sum_data["summary"]);
        }
    }

    Ok(())
}
```

---

## 8. 验证

```bash
export OPENAI_API_KEY=sk-...
cargo run
```

输出应该类似：

```
=== 日志摘要 (Trait+Adapter 模式) ===
1. 系统启动完成 - 08:00:01
2. 网络服务初始化 - 08:00:05
...

=== 日志摘要 (简化模式) ===
1. 系统启动完成 - 08:00:01
2. 网络服务初始化 - 08:00:05
...
```

---

## 学习点

- ✅ Rig OpenAI Provider 集成
- ✅ `LlmProvider` Trait（抽象层）
- ✅ `RigAdapter`（适配器实现）
- ✅ `Arc<dyn LlmProvider>`（依赖注入）
- ✅ 教学简化版 vs 生产模式的区别

---

## 为什么不用 `chat` 直接调用？

教程的 `LlmService.chat()` 直接调用在简单场景没问题，但 IronClaw 选择适配器模式因为：

| 场景 | 直接调用 | 适配器模式 |
|------|---------|-----------|
| 换 LLM Provider | 修改所有 Tool | 只换 Adapter |
| 单元测试 | 需要真实 API | Mock LLM |
| 重试/熔断 | 各处重复 | 统一在 Adapter |

---

## 下一步

明天我们将集成 **Rig-LanceDB RAG**，构建知识库实现智能检索。

---

## 挑战

1. 实现 `TranslateTool` 将日志翻译为中文（使用 `dyn LlmProvider`）
2. 为 `RigAdapter` 添加流式输出支持
3. 编写 Mock LLM 实现用于测试
