# Day 4: Agent 循环与两种处理模式

## 目标

理解 IronClaw 的真实架构：

```
Channels (输入传输层)
├── REPLChannel      → CLI 命令行输入
├── HttpChannel      → HTTP 请求
├── WebhookChannel   → Webhook 触发
└── ...
         ↓
   IncomingMessage
         ↓
   Agent Loop (Intent Routing)
         ├───→ Scheduler (parallel jobs)
         └───→ Routines Engine (定时/事件触发)

         ↓
   ┌─────────────────────────────────────┐
   │  LoopDelegate (trait)                │
   │                                     │
   │  ┌─────────────┐  ┌─────────────┐   │
   │  │ChatDelegate │  │JobDelegate  │   │
   │  │ (交互式)    │  │ (定时任务)   │   │
   │  └─────────────┘  └─────────────┘   │
   └─────────────────────────────────────┘
         ↓
   ToolRegistry (共享工具)
```

**核心概念**：
- **Channel** = 输入传输（CLI、HTTP、Webhook）
- **LoopDelegate** = 处理策略（Chat vs Job vs Container）
- Chat 和 Job 是**两种处理模式**，不是 Channel

---

## 1. LoopDelegate Trait

```rust
// src/agent/delegate.rs
#[async_trait]
pub trait LoopDelegate: Send + Sync {
    async fn check_signals(&self) -> LoopSignal;
    
    async fn before_llm_call(&self, reason_ctx: &mut ReasoningContext, iteration: usize) -> Option<LoopOutcome>;
    
    async fn call_llm(&self) -> Result<RespondOutput, Error>;
    
    async fn handle_text_response(&self, text: &str) -> Result<TextAction, Error>;
    
    async fn execute_tool_calls(
        &self,
        tool_calls: Vec<ToolCall>,
        content: Option<String>,
    ) -> Result<Option<LoopOutcome>, Error>;
}
```

---

## 2. 共享的工具执行

```rust
// src/tools/execute.rs
pub async fn execute_tool_with_safety(
    tools: &ToolRegistry,
    tool_name: &str,
    params: serde_json::Value,
    job_ctx: &JobContext,
) -> Result<String, Error> {
    // 1. Lookup - 找到工具
    let tool = tools.get(tool_name).await
        .ok_or_else(|| ToolError::NotFound { name: tool_name.to_string() })?;
    
    // 2. Validate - 验证参数
    let validation = safety.validator().validate_tool_params(&params)?;
    if !validation.is_valid {
        return Err(ToolError::InvalidParameters { ... }.into());
    }
    
    // 3. Timeout - 执行（带超时）
    let result = tokio::time::timeout(
        tool.execution_timeout(),
        tool.execute(params, job_ctx)
    ).await;
    
    // 4. Serialize - 序列化为 JSON
    serde_json::to_string_pretty(&result.result)
}
```

---

## 3. ChatDelegate - 交互式聊天

```rust
// src/agent/chat_delegate.rs
pub struct ChatLogAnalysisDelegate {
    llm: LlmService,
    tools: Arc<ToolRegistry>,
    session: SessionState,
    reason_ctx: ReasoningContext,
    max_iterations: usize,
}

impl ChatLogAnalysisDelegate {
    pub fn new(
        llm: LlmService,
        tools: Arc<ToolRegistry>,
        system_prompt: &str,
    ) -> Self {
        let tool_schemas = tools.get_all_schemas();
        Self {
            llm,
            tools,
            session: SessionState::new(),
            reason_ctx: ReasoningContext::new(system_prompt, tool_schemas),
            max_iterations: 50,
        }
    }
    
    pub async fn process(&mut self, user_input: &str) -> Result<String, anyhow::Error> {
        self.reason_ctx.add_user_message(user_input);
        
        let outcome = run_agentic_loop(self, &mut self.reason_ctx, self.max_iterations).await?;
        
        match outcome {
            LoopOutcome::Response(text) => Ok(text),
            LoopOutcome::MaxIterations => Ok("达到最大迭代次数".to_string()),
            _ => Ok("处理完成".to_string()),
        }
    }
}

#[async_trait]
impl LoopDelegate for ChatLogAnalysisDelegate {
    async fn check_signals(&self) -> LoopSignal {
        // 检查是否有停止信号
        if self.session.is_stopped() {
            LoopSignal::Stop
        } else {
            LoopSignal::Continue
        }
    }
    
    async fn call_llm(&self) -> Result<RespondOutput, Error> {
        self.llm.chat(
            self.reason_ctx.messages.clone(),
            self.reason_ctx.available_tools.clone(),
        ).await
    }
    
    async fn execute_tool_calls(
        &self,
        tool_calls: Vec<ToolCall>,
        content: Option<String>,
    ) -> Result<Option<LoopOutcome>, Error> {
        // 1. 添加 assistant 消息
        self.reason_ctx.messages.push(
            ChatMessage::assistant_with_tool_calls(content.as_deref().unwrap_or(""), &tool_calls)
        );
        
        // 2. 逐个执行工具
        for tool_call in &tool_calls {
            let tool_name = &tool_call.name;
            let params = tool_call.arguments.clone();
            let tool_call_id = &tool_call.id;
            
            // 查找工具
            let tool = match self.tools.get(tool_name).await {
                Some(t) => t,
                None => {
                    self.reason_ctx.add_tool_result(tool_call_id, tool_name, 
                        &format!("Tool '{}' not found", tool_name));
                    continue;
                }
            };
            
            // 执行工具（带超时）
            let result = tokio::time::timeout(
                tool.execution_timeout(),
                tool.execute(params, &JobContext::default())
            ).await;
            
            match result {
                Ok(Ok(output)) => {
                    let result_str = serde_json::to_string_pretty(&output.result)?;
                    self.reason_ctx.add_tool_result(tool_call_id, tool_name, &result_str);
                }
                Ok(Err(e)) => {
                    self.reason_ctx.add_tool_result(tool_call_id, tool_name, 
                        &format!("Tool execution failed: {}", e));
                }
                Err(_) => {
                    self.reason_ctx.add_tool_result(tool_call_id, tool_name, 
                        &format!("Tool '{}' timed out", tool_name));
                }
            }
        }
        
        Ok(None) // 继续循环
    }
    
    async fn handle_text_response(&self, text: &str) -> Result<TextAction, Error> {
        Ok(TextAction::Return(LoopOutcome::Response(text.to_string())))
    }
}
```

---

## 4. JobDelegate - 定时任务

```rust
// src/agent/job_delegate.rs
pub struct JobLogAnalysisDelegate {
    llm: LlmService,
    tools: Arc<ToolRegistry>,
    job_state: JobState,
    reason_ctx: ReasoningContext,
    max_iterations: usize,
}

impl JobLogAnalysisDelegate {
    pub fn new(
        llm: LlmService,
        tools: Arc<ToolRegistry>,
        system_prompt: &str,
    ) -> Self {
        let tool_schemas = tools.get_all_schemas();
        Self {
            llm,
            tools,
            job_state: JobState::new(),
            reason_ctx: ReasoningContext::new(system_prompt, tool_schemas),
            max_iterations: 10, // Job 模式迭代次数较少
        }
    }
    
    pub async fn run_once(&mut self, log_path: &str) -> Result<Vec<Alert>, anyhow::Error> {
        // 1. 读取日志
        let read_log = self.tools.get("read_log").await
            .expect("read_log tool not found");
        
        let log_result = read_log.execute(
            serde_json::json!({ "path": log_path, "max_lines": 100 }),
            &JobContext::default()
        ).await?;
        
        // 2. 构建分析 prompt
        let analysis_prompt = format!(
            "分析以下日志，检测错误和警告：\n{}",
            log_result.result
        );
        
        self.reason_ctx.add_user_message(&analysis_prompt);
        
        // 3. 运行 agentic loop
        let outcome = run_agentic_loop(self, &mut self.reason_ctx, self.max_iterations).await?;
        
        // 4. 解析告警
        match outcome {
            LoopOutcome::Response(text) => {
                self.parse_alerts_from_response(&text)
            }
            _ => Ok(Vec::new()),
        }
    }
    
    fn parse_alerts_from_response(&self, text: &str) -> Result<Vec<Alert>, anyhow::Error> {
        // 简单解析 - 实际应该用 LLM structured output
        let mut alerts = Vec::new();
        
        if text.contains("error") || text.contains("错误") {
            alerts.push(Alert {
                level: "error".to_string(),
                title: "检测到错误".to_string(),
                message: text[..text.len().min(500)].to_string(),
                timestamp: chrono::Utc::now().to_rfc3339(),
            });
        }
        
        Ok(alerts)
    }
}

#[async_trait]
impl LoopDelegate for JobLogAnalysisDelegate {
    async fn check_signals(&self) -> LoopSignal {
        if self.job_state.is_cancelled() {
            LoopSignal::Stop
        } else {
            LoopSignal::Continue
        }
    }
    
    async fn call_llm(&self) -> Result<RespondOutput, Error> {
        self.llm.chat(
            self.reason_ctx.messages.clone(),
            self.reason_ctx.available_tools.clone(),
        ).await
    }
    
    async fn execute_tool_calls(
        &self,
        tool_calls: Vec<ToolCall>,
        content: Option<String>,
    ) -> Result<Option<LoopOutcome>, Error> {
        // 与 ChatDelegate 相同的执行逻辑
        self.reason_ctx.messages.push(
            ChatMessage::assistant_with_tool_calls(content.as_deref().unwrap_or(""), &tool_calls)
        );
        
        for tool_call in &tool_calls {
            let tool = match self.tools.get(&tool_call.name).await {
                Some(t) => t,
                None => {
                    self.reason_ctx.add_tool_result(&tool_call.id, &tool_call.name,
                        &format!("Tool '{}' not found", tool_call.name));
                    continue;
                }
            };
            
            let result = tokio::time::timeout(
                tool.execution_timeout(),
                tool.execute(tool_call.arguments.clone(), &JobContext::default())
            ).await;
            
            match result {
                Ok(Ok(output)) => {
                    let result_str = serde_json::to_string_pretty(&output.result)?;
                    self.reason_ctx.add_tool_result(&tool_call.id, &tool_call.name, &result_str);
                }
                Ok(Err(e)) => {
                    self.reason_ctx.add_tool_result(&tool_call.id, &tool_call.name,
                        &format!("Tool execution failed: {}", e));
                }
                Err(_) => {
                    self.reason_ctx.add_tool_result(&tool_call.id, &tool_call.name,
                        &format!("Tool '{}' timed out", tool_call.name));
                }
            }
        }
        
        Ok(None)
    }
    
    async fn handle_text_response(&self, text: &str) -> Result<TextAction, Error> {
        Ok(TextAction::Return(LoopOutcome::Response(text.to_string())))
    }
}
```

---

## 5. 辅助类型

```rust
// src/agent/types.rs
#[derive(Debug, Clone)]
pub struct Alert {
    pub level: String,
    pub title: String,
    pub message: String,
    pub timestamp: String,
}

pub enum LoopOutcome {
    Response(String),
    Stopped,
    MaxIterations,
}

pub enum TextAction {
    Return(LoopOutcome),
    Continue,
}

pub enum LoopSignal {
    Continue,
    Stop,
    InjectMessage(String),
}

pub struct SessionState {
    stopped: bool,
}

impl SessionState {
    pub fn new() -> Self { Self { stopped: false } }
    pub fn is_stopped(&self) -> bool { self.stopped }
}

pub struct JobState {
    cancelled: bool,
}

impl JobState {
    pub fn new() -> Self { Self { cancelled: false } }
    pub fn is_cancelled(&self) -> bool { self.cancelled }
}
```

---

## 6. ToolRegistry 扩展

```rust
// src/tools/registry.rs
impl ToolRegistry {
    // ... 原有方法 ...
    
    pub async fn get(&self, name: &str) -> Option<Arc<dyn Tool>> {
        self.tools.get(name).cloned()
    }
    
    pub fn get_all_schemas(&self) -> Vec<serde_json::Value> {
        self.tools.values()
            .map(|tool| serde_json::json!({
                "name": tool.name(),
                "description": tool.description(),
                "parameters": tool.parameters_schema()
            }))
            .collect()
    }
}
```

---

## 7. main.rs - 整合两种模式

```rust
// src/main.rs
mod llm;
mod tools;
mod agent;

use std::sync::Arc;
use llm::service::LlmService;
use tools::{Tool, ToolRegistry, ReadLogTool, SearchPatternTool, SendAlertTool};
use agent::chat_delegate::ChatLogAnalysisDelegate;
use agent::job_delegate::JobLogAnalysisDelegate;

enum RunMode {
    Chat,
    Job { paths: Vec<String>, interval_secs: u64 },
}

async fn run_chat_mode(llm: LlmService, registry: Arc<ToolRegistry>) -> Result<(), anyhow::Error> {
    let system_prompt = r#"
你是一个日志分析助手。
可用工具: read_log, search_pattern, send_alert
当发现错误时使用 send_alert 发送告警。
"#;

    let mut delegate = ChatLogAnalysisDelegate::new(llm, registry, system_prompt);

    println!("=== Log Analysis Chat ===\n");
    println!("输入 'quit' 退出\n");

    loop {
        print!("用户> ");
        std::io::Write::flush(&mut std::io::stdout().unwrap());

        let mut input = String::new();
        std::io::stdin().read_line(&mut input)?;
        let input = input.trim();

        if input == "quit" {
            break;
        }

        match delegate.process(input).await {
            Ok(response) => println!("Agent> {}\n", response),
            Err(e) => println!("错误: {}\n", e),
        }
    }

    Ok(())
}

async fn run_job_mode(
    llm: LlmService,
    registry: Arc<ToolRegistry>,
    paths: Vec<String>,
    interval_secs: u64,
) -> Result<(), anyhow::Error> {
    let system_prompt = r#"
你是一个日志分析助手。
定期检查日志文件，检测错误和警告。
发现问题时使用 send_alert 发送告警。
"#;

    let mut delegate = JobLogAnalysisDelegate::new(llm, registry, system_prompt);

    println!("=== Log Monitor Job ===");
    println!("监控路径: {:?}", paths);
    println!("间隔: {} 秒\n", interval_secs);

    let mut ticker = tokio::time::interval(tokio::time::Duration::from_secs(interval_secs));

    loop {
        ticker.tick().await;

        for path in &paths {
            println!("\n检查日志: {}", path);

            match delegate.run_once(path).await {
                Ok(alerts) => {
                    if alerts.is_empty() {
                        println!("未发现问题");
                    } else {
                        for alert in &alerts {
                            println!("🚨 [{}] {}", alert.level, alert.title);
                        }
                    }
                }
                Err(e) => {
                    println!("错误: {}", e);
                }
            }
        }
    }
}

#[tokio::main]
async fn main() -> Result<(), anyhow::Error> {
    let args: Vec<String> = std::env::args().collect();
    
    let run_mode = if args.contains(&"--job".to_string()) {
        let paths: Vec<String> = args.iter()
            .skip_while(|s| *s != "--job")
            .skip(1)
            .take_while(|s| !s.starts_with("--"))
            .cloned()
            .collect();
        
        let interval = args.iter()
            .find(|s| s.starts_with("--interval="))
            .and_then(|s| s.split('=').nth(1))
            .and_then(|n| n.parse().ok())
            .unwrap_or(60);
        
        RunMode::Job { paths, interval_secs: interval }
    } else {
        RunMode::Chat
    };
    
    let api_key = std::env::var("OPENAI_API_KEY")
        .expect("OPENAI_API_KEY not set");
    
    let llm = Arc::new(LlmService::new(api_key, "gpt-4o"));
    
    let mut registry = ToolRegistry::new();
    registry.register(Arc::new(ReadLogTool::new(1000)?));
    registry.register(Arc::new(SearchPatternTool::new(100)?));
    registry.register(Arc::new(SendAlertTool::new()));
    let registry = Arc::new(registry);
    
    match run_mode {
        RunMode::Chat => {
            run_chat_mode((*llm).clone(), registry).await?;
        }
        RunMode::Job { paths, interval_secs } => {
            run_job_mode((*llm).clone(), registry, paths, interval_secs).await?;
        }
    }
    
    Ok(())
}
```

---

## 8. 架构总结

```
┌─────────────────────────────────────────────────────────────────┐
│                          main.rs                                 │
├─────────────────────────────────────────────────────────────────┤
│                                                                  │
│  RunMode::Chat                                                  │
│      ↓                                                           │
│  ChatLogAnalysisDelegate                                         │
│      ├── implements LoopDelegate                                │
│      ├── process(user_input) → response                        │
│      └── 长期会话状态                                            │
│                                                                  │
│  RunMode::Job                                                   │
│      ↓                                                           │
│  JobLogAnalysisDelegate                                          │
│      ├── implements LoopDelegate                                │
│      ├── run_once(log_path) → Vec<Alert>                       │
│      └── 独立任务状态                                            │
│                                                                  │
└─────────────────────────────────────────────────────────────────┘

┌─────────────────────────────────────────────────────────────────┐
│              共享: ToolRegistry + Tools                         │
├─────────────────────────────────────────────────────────────────┤
│  ReadLogTool | SearchPatternTool | SendAlertTool               │
└─────────────────────────────────────────────────────────────────┘

┌─────────────────────────────────────────────────────────────────┐
│              共享: run_agentic_loop()                            │
├─────────────────────────────────────────────────────────────────┤
│  for iteration {                                                │
│      call_llm() → RespondOutput                                 │
│          ├── Text → handle_text_response() → Return             │
│          └── ToolCalls → execute_tool_calls() → Continue        │
│  }                                                              │
└─────────────────────────────────────────────────────────────────┘
```

---

## 关键区别

| | ChatLogAnalysisDelegate | JobLogAnalysisDelegate |
|--|------------------------|----------------------|
| **用途** | 交互式聊天 | 定时任务 |
| **状态** | 长期会话 SessionState | 独立任务 JobState |
| **触发** | 用户输入 | 定时器 |
| **迭代次数** | 50 | 10 |
| **检查信号** | session.stopped | job.cancelled |

---

## 学习点

- ✅ **LoopDelegate trait** - 统一的处理接口
- ✅ **ChatDelegate** - 交互式聊天实现
- ✅ **JobDelegate** - 定时任务实现
- ✅ **run_agentic_loop** - 共享的循环逻辑
- ✅ **execute_tool_calls** - 共享的工具执行
- ✅ **ToolRegistry** - 共享的工具注册表

---

## 下一步

明天我们添加**测试与反馈**机制。
