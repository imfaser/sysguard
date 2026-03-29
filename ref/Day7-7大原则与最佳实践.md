# Day 7: 7 大原则与最佳实践

## 目标

今天我们总结整个教程，梳理 **AI 不确定性 7 大原则** 和最佳实践。

## 1. AI 不确定性 7 大原则

```
┌─────────────────────────────────────────────────────────────┐
│              AI 不确定性 7 大原则                              │
├─────────────────────────────────────────────────────────────┤
│  1. 边界先行 - RiskLevel 分级                                 │
│  2. 分层隔离 - 多层验证                                       │
│  3. 强约束收敛 - CostGuard                                   │
│  4. 可量化评估 - OutputValidator                             │
│  5. 全链路可观测 - ToolTracer                                │
│  6. 多级容错 - FallbackStrategy                             │
│  7. 闭环收敛 - FeedbackLoop                                  │
└─────────────────────────────────────────────────────────────┘
```

## 2. 原则详解

### 原则 1: 边界先行 - RiskLevel 分级

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RiskLevel {
    Low,       // 只读操作，风险可控
    Medium,    // 写操作，需要确认
    High,      // 敏感操作，需要审批
    Critical,  // 危险操作，禁止或严格审批
}

impl Tool for ReadLogTool {
    fn risk_level(&self) -> RiskLevel {
        RiskLevel::Low  // 读取日志不修改任何内容
    }
}

impl Tool for SendAlertTool {
    fn risk_level(&self) -> RiskLevel {
        RiskLevel::Medium  // 发送告警需要确认
    }
}
```

**实践要点：**
- 每个 Tool 必须声明风险等级
- High/Critical 操作需要人工审批
- 低风险操作可批量执行

### 原则 2: 分层隔离 - 多层验证

```rust
pub struct ValidationLayer {
    input_validator: InputValidator,
    output_validator: OutputValidator,
    content_filter: ContentFilter,
}

impl ValidationLayer {
    pub fn validate_input(&self, params: &Value) -> Result<()> {
        self.input_validator.validate(params)?;
        self.content_filter.check(params)?;
        Ok(())
    }

    pub fn validate_output(&self, output: &str) -> Result<String> {
        let sanitized = self.output_validator.validate(output)?;
        self.content_filter.check_output(&sanitized)?;
        Ok(sanitized)
    }
}
```

**实践要点：**
- 输入验证：参数类型、范围、长度
- 输出验证：脱敏、过滤、格式化
- 分层设计：每层职责单一

### 原则 3: 强约束收敛 - CostGuard

```rust
pub struct CostGuard {
    max_cost_usd: f64,
    max_tokens_per_call: usize,
    budget_reset_interval: Duration,
}

impl CostGuard {
    pub fn check(&self, usage: &Usage) -> Result<()> {
        if usage.cost_usd > self.max_cost_usd {
            return Err(anyhow::anyhow!("成本超限"));
        }
        if usage.input_tokens > self.max_tokens_per_call {
            return Err(anyhow::anyhow!("Token 数量超限"));
        }
        Ok(())
    }
}
```

**实践要点：**
- 设置硬性成本上限
- 监控每次 LLM 调用消耗
- 预算耗尽时优雅降级

### 原则 4: 可量化评估 - OutputValidator

```rust
pub struct OutputValidator {
    min_length: usize,
    max_length: usize,
    required_patterns: Vec<Regex>,
    forbidden_patterns: Vec<Regex>,
}

impl OutputValidator {
    pub fn validate(&self, output: &str) -> Result<ValidatedOutput> {
        if output.len() < self.min_length {
            anyhow::bail!("输出太短");
        }
        if output.len() > self.max_length {
            anyhow::bail!("输出太长");
        }
        for pattern in &self.required_patterns {
            if !pattern.is_match(output) {
                anyhow::bail!("缺少必要模式: {}", pattern);
            }
        }
        for pattern in &self.forbidden_patterns {
            if pattern.is_match(output) {
                anyhow::bail!("包含禁止模式: {}", pattern);
            }
        }
        Ok(ValidatedOutput(output.to_string()))
    }
}
```

**实践要点：**
- 定义输出质量标准
- 验证必需内容和禁止内容
- 不合格输出重试或降级

### 原则 5: 全链路可观测 - ToolTracer

```rust
#[derive(Debug, Clone)]
pub struct ToolTrace {
    pub tool_name: String,
    pub params: Value,
    pub result: Result<Value>,
    pub duration_ms: u64,
    pub timestamp: DateTime<Utc>,
}

pub struct ToolTracer {
    traces: Arc<RwLock<Vec<ToolTrace>>>,
}

impl ToolTracer {
    pub async fn trace<F, T>(&self, tool_name: &str, params: Value, f: F) -> Result<T>
    where
        F: Future<Output = Result<T>>,
    {
        let start = Instant::now();
        let result = f.await;
        let duration = start.elapsed();

        let trace = ToolTrace {
            tool_name: tool_name.to_string(),
            params: params.clone(),
            result: result.as_ref().map(|v| serde_json::to_value(v).unwrap()),
            duration_ms: duration.as_millis() as u64,
            timestamp: Utc::now(),
        };

        self.traces.write().await.push(trace);
        
        result
    }
}
```

**实践要点：**
- 记录每个 Tool 的调用
- 追踪延迟和成功率
- 持久化 trace 用于分析

### 原则 6: 多级容错 - FallbackStrategy

```rust
pub enum FallbackStrategy<T> {
    Primary(Result<T>),
    Secondary(Box<dyn Fn() -> Future<Output = Result<T>> + Send>),
    Default(T),
    None,
}

impl<T> FallbackStrategy<T> {
    pub async fn execute(&self) -> Result<T> {
        match self {
            Self::Primary(Ok(v)) => Ok(v.clone()),
            Self::Primary(Err(_)) => {
                if let Self::Secondary(f) = self {
                    f().await
                } else {
                    anyhow::bail!("Primary failed, no fallback")
                }
            }
            Self::Default(v) => Ok(v.clone()),
            Self::None => anyhow::bail!("All strategies failed"),
        }
    }
}
```

**实践要点：**
- 主策略失败时尝试备用方案
- 最终降级到默认值
- 记录失败原因用于改进

### 原则 7: 闭环收敛 - FeedbackLoop

```rust
pub struct FeedbackLoop {
    collector: FeedbackCollector,
    analyzer: FeedbackAnalyzer,
    adjuster: StrategyAdjuster,
}

impl FeedbackLoop {
    pub async fn process(&mut self, feedback: Feedback) {
        self.collector.add(feedback);
        
        if self.collector.len() >= 10 {
            let analysis = self.analyzer.analyze(
                self.collector.get_recent()
            ).await;
            
            if let Some(adjustment) = analysis.adjustment_needed() {
                self.adjuster.adjust(adjustment).await;
            }
            
            self.collector.reset();
        }
    }
}
```

**实践要点：**
- 收集用户反馈
- 分析模式和改进点
- 自动调整策略

## 3. 项目架构总结

```
log-analysis-agent/
├── src/
│   ├── main.rs           # 入口
│   ├── agent.rs          # Agent 核心
│   ├── llm.rs            # LLM 服务
│   ├── rag.rs            # RAG 服务
│   ├── cost.rs           # 成本跟踪
│   ├── cost_guard.rs     # 成本控制
│   ├── feedback.rs       # 反馈机制
│   ├── test_utils.rs     # 测试工具
│   └── tools/
│       ├── mod.rs
│       ├── read_log.rs
│       ├── search_pattern.rs
│       ├── summarize.rs
│       ├── store_rag.rs
│       ├── search_rag.rs
│       └── send_alert.rs
├── Dockerfile
├── docker-compose.yml
├── .env.example
└── Cargo.toml
```

## 4. 关键设计决策

| 决策 | 选择 | 原因 |
|------|------|------|
| LLM 框架 | Rig | 官方维护，LLM/Embedding/RAG 一体化 |
| 向量数据库 | LanceDB | 本地可用，Rust 原生支持 |
| Tool 模式 | trait + Arc<dyn Tool> | 类型安全，易于扩展 |
| 风险控制 | RiskLevel enum | 简单清晰，易于决策 |
| 成本控制 | CostGuard | 防止 LLM 费用失控 |

## 5. 后续学习路径

```
进阶主题:
├── 多 Agent 协作 (Agent -> MultiAgent)
├── 流式输出 (Streaming Response)
├── 长对话记忆 (Conversation Memory)
├── 工具编排 (Tool Orchestration)
├── Agent 市场 (Tool Registry)
└── 生产级部署 (Kubernetes, Monitoring)
```

## 6. 资源链接

- [Rig GitHub](https://github.com/0xPlaygrounds/rig)
- [IronClaw 文档](./CodeReview-Tutorial/)
- [LanceDB 文档](https://lancedb.github.io/lanceDB/)

## 总结

恭喜你完成 **Log Analysis Agent 实战教程**！

你现在掌握了：
- ✅ IronClaw Tool trait 自定义业务工具
- ✅ Rig LLM/Embedding/RAG 基础设施
- ✅ 风险分级和审批机制
- ✅ 成本控制和预算保护
- ✅ 测试和反馈机制
- ✅ Docker 容器化部署

继续探索 **CodeReview-Tutorial** 深入学习更多实战技巧！
