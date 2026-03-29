# Day 6: 部署与成本

## 目标

今天我们实现 **Docker 部署** 和 **CostReport 成本控制**。

## 1. Dockerfile

创建 `Dockerfile`：

```dockerfile
FROM rust:1.75 as builder

WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src

RUN cargo build --release

FROM debian:bookworm-slim

RUN apt-get update && apt-get install -y \
    ca-certificates \
    && rm -rf /var/lib/apt/lists/*

COPY --from=builder /app/target/release/log-analysis-agent /usr/local/bin/

ENV OPENAI_API_KEY=""
ENV RUST_LOG=info

ENTRYPOINT ["log-analysis-agent"]
```

## 2. docker-compose.yml

创建 `docker-compose.yml`：

```yaml
version: '3.8'

services:
  log-analysis-agent:
    build: .
    environment:
      - OPENAI_API_KEY=${OPENAI_API_KEY}
      - RUST_LOG=info
    volumes:
      - ./data:/data
      - /var/log:/var/log:ro
    restart: unless-stopped

  lancedb:
    image: lancedb/lancedb
    ports:
      - "8080:8080"
    volumes:
      - ./lancedb-data:/data
```

## 3. CostReport 结构

创建 `src/cost.rs`：

```rust
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CostEntry {
    pub operation: String,
    pub input_tokens: usize,
    pub output_tokens: usize,
    pub cost_usd: f64,
    pub timestamp: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CostReport {
    pub entries: Vec<CostEntry>,
    pub total_cost_usd: f64,
    pub total_input_tokens: usize,
    pub total_output_tokens: usize,
}

pub struct CostTracker {
    entries: Vec<CostEntry>,
    token_pricing: HashMap<String, (f64, f64)>,
}

impl CostTracker {
    pub fn new() -> Self {
        let mut token_pricing = HashMap::new();
        
        token_pricing.insert(
            "gpt-4o-mini".to_string(),
            (0.00015, 0.0006),
        );
        
        token_pricing.insert(
            "gpt-4o".to_string(),
            (0.005, 0.015),
        );
        
        Self {
            entries: Vec::new(),
            token_pricing,
        }
    }

    pub fn track(&mut self, operation: &str, model: &str, input: usize, output: usize) {
        let (input_price, output_price) = self.token_pricing
            .get(model)
            .copied()
            .unwrap_or((0.0, 0.0));
        
        let cost = (input as f64 * input_price) + (output as f64 * output_price);
        
        self.entries.push(CostEntry {
            operation: operation.to_string(),
            input_tokens: input,
            output_tokens: output,
            cost_usd: cost,
            timestamp: chrono::Utc::now().to_rfc3339(),
        });
    }

    pub fn generate_report(&self) -> CostReport {
        let total_cost_usd = self.entries.iter().map(|e| e.cost_usd).sum();
        let total_input_tokens = self.entries.iter().map(|e| e.input_tokens).sum();
        let total_output_tokens = self.entries.iter().map(|e| e.output_tokens).sum();

        CostReport {
            entries: self.entries.clone(),
            total_cost_usd,
            total_input_tokens,
            total_output_tokens,
        }
    }

    pub fn reset(&mut self) {
        self.entries.clear();
    }
}
```

## 4. CostGuard 包装器

创建 `src/cost_guard.rs`：

```rust
use crate::cost::{CostTracker, CostReport};
use anyhow::Result;

pub struct CostGuard {
    tracker: CostTracker,
    max_cost_usd: f64,
}

impl CostGuard {
    pub fn new(max_cost_usd: f64) -> Self {
        Self {
            tracker: CostTracker::new(),
            max_cost_usd,
        }
    }

    pub fn track_llm(&mut self, operation: &str, model: &str, input: usize, output: usize) {
        self.tracker.track(operation, model, input, output);
    }

    pub fn check_limit(&self) -> Result<()> {
        let report = self.tracker.generate_report();
        
        if report.total_cost_usd > self.max_cost_usd {
            anyhow::bail!(
                "成本超限: ${:.4} > ${:.4}",
                report.total_cost_usd,
                self.max_cost_usd
            );
        }
        
        Ok(())
    }

    pub fn report(&self) -> CostReport {
        self.tracker.generate_report()
    }
}
```

## 5. LLM 成本跟踪

修改 `src/llm.rs` 添加成本跟踪：

```rust
use crate::cost::CostTracker;
use std::sync::Arc;
use tokio::sync::RwLock;

pub struct LlmService {
    client: Client,
    model: String,
    cost_tracker: Arc<RwLock<CostTracker>>,
}

impl LlmService {
    pub fn new(api_key: String) -> Self {
        Self {
            client: Client::new(api_key),
            model: GPT_4O_MINI.to_string(),
            cost_tracker: Arc::new(RwLock::new(CostTracker::new())),
        }
    }

    pub async fn complete(&self, prompt: &str) -> Result<String> {
        let start = std::time::Instant::now();
        let response = self.client
            .completion(&self.model)
            .prompt(prompt)
            .send()
            .await?;

        let elapsed = start.elapsed();
        let input_tokens = prompt.len() / 4;
        let output_tokens = response.choice.len() / 4;

        let mut tracker = self.cost_tracker.write().await;
        tracker.track("complete", &self.model, input_tokens, output_tokens);

        println!(
            "[Cost] {} tokens (in: {}, out: {}) - {}ms",
            input_tokens + output_tokens,
            input_tokens,
            output_tokens,
            elapsed.as_millis()
        );

        Ok(response.choice)
    }

    pub async fn get_cost_report(&self) -> crate::cost::CostReport {
        self.cost_tracker.read().await.generate_report()
    }
}
```

## 6. 环境变量配置

创建 `.env.example`：

```bash
OPENAI_API_KEY=sk-...
MAX_COST_USD=1.0
RUST_LOG=info
DATA_DIR=/data
```

## 7. 构建和运行

```bash
docker build -t log-analysis-agent .
docker run -e OPENAI_API_KEY=$OPENAI_API_KEY log-analysis-agent
```

## 8. 验证

```bash
cargo run
```

输出应该类似：

```
[Cost] 150 tokens (in: 120, out: 30) - 250ms
[Cost] 200 tokens (in: 150, out: 50) - 300ms

=== 成本报告 ===
总成本: $0.0003
输入 tokens: 270
输出 tokens: 80
```

## 学习点

- ✅ Docker 多阶段构建
- ✅ docker-compose 服务编排
- ✅ CostTracker 成本跟踪
- ✅ CostGuard 限额保护
- ✅ 环境变量配置

## 下一步

明天我们将总结 **7 大原则与最佳实践**，完成整个教程。

## 挑战

1. 实现 CostReport 的 HTML 导出
2. 添加 Token 预算告警
