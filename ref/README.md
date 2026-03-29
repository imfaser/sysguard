# Log Analysis Agent 实战教程

通过 **每天一个小步骤**，从零构建一个 Linux 系统日志分析 Agent。

**核心理念**：使用 Rig/IronClaw 实现基础设施，专注业务逻辑。

## 学习路径

| 天数 | 内容 | 框架 |
|------|------|------|
| **Day 1** | 业务 Tool 开发 | IronClaw Tool trait |
| **Day 2** | Rig LLM 集成 | rig-openai |
| **Day 3** | Rig-LanceDB RAG | rig-lancedb |
| **Day 4** | Agent 循环与两种处理模式 | ChatDelegate + JobDelegate |
| **Day 4.5** | Skills 动态加载 | SkillRegistry + Loader |
| **Day 5** | 测试与反馈 | 单元测试, Mock |
| **Day 6** | 部署与成本 | Docker, CostReport |
| **Day 7** | 7 大原则与最佳实践 | 总结 |

## 架构图

```
┌─────────────────────────────────────────────────────────────┐
│                   LogAnalysisAgent                           │
├─────────────────────────────────────────────────────────────┤
│                                                             │
│  Skills 动态加载:                                           │
│  ├─ SkillRegistry    本地 Skills 管理                      │
│  ├─ SkillsLoader    评分选择                              │
│  └─ SKILL.md        Skill 定义                            │
│                                                             │
│  两种处理模式 (LoopDelegate):                              │
│  ├─ ChatLogAnalysisDelegate  交互式聊天                    │
│  └─ JobLogAnalysisDelegate   定时任务                      │
│                                                             │
│  共享组件:                                                  │
│  ├─ run_agentic_loop()      工具调用循环                  │
│  ├─ execute_tool_calls()     执行工具                      │
│  └─ ToolRegistry            工具注册表                    │
│                                                             │
│  业务 Tool (自定义):                                       │
│  ├─ ReadLogTool      RiskLevel::Low                     │
│  ├─ SearchPatternTool RiskLevel::Low                     │
│  └─ SendAlertTool    RiskLevel::Medium                  │
│                                                             │
│  基础设施 (Rig):                                          │
│  ├─ LLM           rig::providers::openai                │
│  ├─ Embedding     rig::providers::openai::embeddings    │
│  └─ VectorStore   rig-lancedb                           │
│                                                             │
└─────────────────────────────────────────────────────────────┘
```

## 工具列表

| Tool | RiskLevel | 框架 | 说明 |
|------|-----------|------|------|
| `read_log` | Low | 自定义 | 读取日志文件 |
| `search_pattern` | Low | 自定义 | 正则匹配 |
| `search_rag` | Low | Rig | 向量检索 |
| `store_rag` | Medium | Rig | 向量存储 |
| `summarize` | Medium | Rig LLM | 生成摘要 |
| `send_alert` | Medium/High | 自定义 | 发送告警 |

## AI 不确定性 7 大原则

```
1. 边界先行 - RiskLevel 分级
2. 分层隔离 - 多层验证
3. 强约束收敛 - CostGuard
4. 可量化评估 - OutputValidator
5. 全链路可观测 - ToolTracer
6. 多级容错 - FallbackStrategy
7. 闭环收敛 - FeedbackLoop
```

## 教程目录

```
LogAnalysis-Tutorial/
├── README.md
├── Day1-业务Tool开发.md           # ReadLog, SearchPattern
├── Day2-RigLLM集成.md            # GPT-4o-mini 摘要
├── Day3-RigLanceDB集成.md         # 向量存储检索
├── Day4-Agent循环与两种处理模式.md  # ChatDelegate + JobDelegate
├── Day4.5-Skills动态加载.md       # SkillRegistry + Loader
├── Day5-测试与反馈.md             # 单元测试, Mock
├── Day6-部署与成本.md             # Docker, CostReport
└── Day7-7大原则与最佳实践.md      # 总结
```

## 快速开始

```bash
cargo new log-analysis-agent
cd log-analysis-agent

# 添加依赖 (参考 Day1)
# cargo add rig async-trait tokio serde_json

# 按天学习
# Day1: 阅读 Day1-业务Tool开发.md
cargo run -- chat
```

## 学习成果

- IronClaw Tool trait 自定义业务工具
- Rig LLM/Embedding/RAG 基础设施
- IronClaw ChatDelegate 交互式 Agent
- RiskLevel + ApprovalRequirement 风险控制
- CostGuard 成本控制
- 完整测试和部署
