use async_trait::async_trait;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Alert {
    pub level: String,
    pub title: String,
    pub message: String,
    pub timestamp: String,
}

#[derive(Debug)]
pub enum LoopOutcome {
    Response(String),
    Stopped,
    MaxIterations,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoopSignal {
    Continue,
    Stop,
    Error,
    InjectMessage(String),
}

impl LoopSignal {
    pub fn should_continue(&self) -> bool {
        matches!(self, LoopSignal::Continue)
    }
}

#[derive(Debug)]
pub enum TextAction {
    Output(String),
    Append(String),
    Replace(String),
}

#[derive(Debug, Clone)]
pub struct SessionState {
    pub conversation_id: String,
    pub iteration_count: usize,
    pub last_activity: std::time::Instant,
    stopped: bool,
}

impl SessionState {
    pub fn new(conversation_id: String) -> Self {
        Self {
            conversation_id,
            iteration_count: 0,
            last_activity: std::time::Instant::now(),
            stopped: false,
        }
    }

    pub fn increment_iteration(&mut self) {
        self.iteration_count += 1;
        self.last_activity = std::time::Instant::now();
    }

    pub fn is_stopped(&self) -> bool {
        self.stopped
    }

    pub fn stop(&mut self) {
        self.stopped = true;
    }
}

#[derive(Debug, Clone)]
pub struct JobState {
    pub job_id: String,
    pub iteration_count: usize,
    pub started_at: std::time::Instant,
    cancelled: bool,
}

impl JobState {
    pub fn new(job_id: String) -> Self {
        Self {
            job_id,
            iteration_count: 0,
            started_at: std::time::Instant::now(),
            cancelled: false,
        }
    }

    pub fn increment_iteration(&mut self) {
        self.iteration_count += 1;
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled
    }

    pub fn cancel(&mut self) {
        self.cancelled = true;
    }
}

#[async_trait]
pub trait LoopDelegate: Send + Sync {
    fn max_iterations(&self) -> usize;

    async fn check_signals(&self) -> LoopSignal;

    async fn before_llm_call(&mut self) -> LoopSignal {
        LoopSignal::Continue
    }

    async fn call_llm(&self) -> Result<crate::llm::RespondOutput, anyhow::Error>;

    async fn handle_text_response(
        &mut self,
        text: String,
    ) -> Result<(LoopOutcome, Option<Alert>), anyhow::Error> {
        Ok((LoopOutcome::Response(text), None))
    }

    async fn execute_tool_calls(
        &mut self,
        tool_calls: Vec<crate::llm::ToolCall>,
    ) -> Result<Option<LoopOutcome>, anyhow::Error>;

    async fn inject_message(&mut self, _message: String) {
    }

    fn as_any(&self) -> &dyn std::any::Any;
}

pub async fn run_agentic_loop<D: LoopDelegate>(
    delegate: &mut D,
) -> Result<LoopOutcome, anyhow::Error> {
    let max_iterations = delegate.max_iterations();

    for _ in 0..max_iterations {
        let signal = delegate.check_signals().await;
        match signal {
            LoopSignal::Stop => return Ok(LoopOutcome::Stopped),
            LoopSignal::InjectMessage(msg) => {
                delegate.inject_message(msg).await;
            }
            LoopSignal::Continue | LoopSignal::Error => {}
        }

        let signal = delegate.before_llm_call().await;
        match signal {
            LoopSignal::Stop => return Ok(LoopOutcome::Stopped),
            LoopSignal::InjectMessage(msg) => {
                delegate.inject_message(msg).await;
            }
            LoopSignal::Continue | LoopSignal::Error => {}
        }

        let output = delegate.call_llm().await?;

        match output.result {
            crate::llm::RespondResult::Text(text) => {
                let (outcome, _alert) = delegate.handle_text_response(text).await?;
                return Ok(outcome);
            }
            crate::llm::RespondResult::ToolCalls {
                tool_calls,
                content: _,
            } => {
                if let Some(outcome) = delegate.execute_tool_calls(tool_calls).await? {
                    return Ok(outcome);
                }
            }
        }
    }

    Ok(LoopOutcome::MaxIterations)
}