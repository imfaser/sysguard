use crate::llm::{LlmProvider, LlmService, ReasoningContext, RespondOutput, ToolCall};
use crate::tools::ToolRegistry;
use async_trait::async_trait;
use std::sync::Arc;
use std::time::Duration;

use super::types::*;

pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

pub struct ChatLogAnalysisDelegate<P: LlmProvider> {
    llm: LlmService<P>,
    tools: Arc<ToolRegistry>,
    #[allow(dead_code)]
    system_prompt: String,
    #[allow(dead_code)]
    conversation_id: String,
    reason_ctx: ReasoningContext,
    session: SessionState,
}

impl<P: LlmProvider> ChatLogAnalysisDelegate<P> {
    pub fn new(
        llm: LlmService<P>,
        tools: Arc<ToolRegistry>,
        system_prompt: String,
        conversation_id: String,
    ) -> Self {
        let tool_schemas = tools.get_all_schemas();
        Self {
            llm,
            tools,
            system_prompt: system_prompt.clone(),
            conversation_id: conversation_id.clone(),
            reason_ctx: ReasoningContext::new(&system_prompt, tool_schemas),
            session: SessionState::new(conversation_id),
        }
    }

    pub async fn process<'a>(&'a mut self, user_input: &'a str) -> Result<String, anyhow::Error>
    where
        P: 'static,
    {
        self.reason_ctx.add_user_message(user_input);

        let outcome = run_agentic_loop(self).await?;

        match outcome {
            LoopOutcome::Response(text) => Ok(text),
            LoopOutcome::MaxIterations => Ok("最大迭代次数已达到".to_string()),
            LoopOutcome::Stopped => Ok("已停止".to_string()),
        }
    }
}

#[async_trait]
impl<P: LlmProvider + 'static> LoopDelegate for ChatLogAnalysisDelegate<P> {
    fn max_iterations(&self) -> usize {
        50
    }

    async fn check_signals(&self) -> LoopSignal {
        if self.session.is_stopped() {
            LoopSignal::Stop
        } else {
            LoopSignal::Continue
        }
    }

    async fn before_llm_call(&mut self) -> LoopSignal {
        self.session.increment_iteration();
        LoopSignal::Continue
    }

    async fn call_llm(&self) -> Result<RespondOutput, anyhow::Error> {
        self.llm
            .chat(self.reason_ctx.messages.clone(), self.reason_ctx.available_tools.clone())
            .await
    }

    async fn handle_text_response(
        &mut self,
        text: String,
    ) -> Result<(LoopOutcome, Option<Alert>), anyhow::Error> {
        Ok((LoopOutcome::Response(text), None))
    }

    async fn execute_tool_calls(
        &mut self,
        tool_calls: Vec<ToolCall>,
    ) -> Result<Option<LoopOutcome>, anyhow::Error> {
        for tool_call in &tool_calls {
            let tool_name = &tool_call.name;
            let params = tool_call.arguments.clone();
            let tool_call_id = tool_call.id.clone();

            let result = self
                .tools
                .execute_with_safety(tool_name, params, DEFAULT_TIMEOUT)
                .await?;

            let result_str = if result.success {
                serde_json::to_string_pretty(&result.data).unwrap_or_else(|_| result.message.clone())
            } else {
                result.message.clone()
            };

            self.reason_ctx
                .add_tool_result(&tool_call_id, tool_name, &result_str);
        }

        Ok(None)
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

pub struct JobLogAnalysisDelegate<P: LlmProvider> {
    llm: LlmService<P>,
    tools: Arc<ToolRegistry>,
    #[allow(dead_code)]
    system_prompt: String,
    #[allow(dead_code)]
    job_id: String,
    reason_ctx: ReasoningContext,
    job_state: JobState,
}

impl<P: LlmProvider> JobLogAnalysisDelegate<P> {
    pub fn new(
        llm: LlmService<P>,
        tools: Arc<ToolRegistry>,
        system_prompt: String,
        job_id: String,
    ) -> Self {
        let tool_schemas = tools.get_all_schemas();
        Self {
            llm,
            tools,
            system_prompt: system_prompt.clone(),
            job_id: job_id.clone(),
            reason_ctx: ReasoningContext::new(&system_prompt, tool_schemas),
            job_state: JobState::new(job_id),
        }
    }

    pub async fn run_once<'a>(&'a mut self, job_input: &'a str) -> Result<String, anyhow::Error>
    where
        P: 'static,
    {
        self.reason_ctx.add_user_message(job_input);
        self.job_state.increment_iteration();

        let outcome = run_agentic_loop(self).await?;

        match outcome {
            LoopOutcome::Response(text) => Ok(text),
            LoopOutcome::MaxIterations => Ok("最大迭代次数已达到".to_string()),
            LoopOutcome::Stopped => Ok("已停止".to_string()),
        }
    }
}

#[async_trait]
impl<P: LlmProvider + 'static> LoopDelegate for JobLogAnalysisDelegate<P> {
    fn max_iterations(&self) -> usize {
        10
    }

    async fn check_signals(&self) -> LoopSignal {
        if self.job_state.is_cancelled() {
            LoopSignal::Stop
        } else {
            LoopSignal::Continue
        }
    }

    async fn before_llm_call(&mut self) -> LoopSignal {
        self.job_state.increment_iteration();
        LoopSignal::Continue
    }

    async fn call_llm(&self) -> Result<RespondOutput, anyhow::Error> {
        self.llm
            .chat(self.reason_ctx.messages.clone(), self.reason_ctx.available_tools.clone())
            .await
    }

    async fn handle_text_response(
        &mut self,
        text: String,
    ) -> Result<(LoopOutcome, Option<Alert>), anyhow::Error> {
        Ok((LoopOutcome::Response(text), None))
    }

    async fn execute_tool_calls(
        &mut self,
        tool_calls: Vec<ToolCall>,
    ) -> Result<Option<LoopOutcome>, anyhow::Error> {
        for tool_call in &tool_calls {
            let tool_name = &tool_call.name;
            let params = tool_call.arguments.clone();
            let tool_call_id = tool_call.id.clone();

            let result = self
                .tools
                .execute_with_safety(tool_name, params, DEFAULT_TIMEOUT)
                .await?;

            let result_str = if result.success {
                serde_json::to_string_pretty(&result.data).unwrap_or_else(|_| result.message.clone())
            } else {
                result.message.clone()
            };

            self.reason_ctx
                .add_tool_result(&tool_call_id, tool_name, &result_str);
        }

        Ok(None)
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}