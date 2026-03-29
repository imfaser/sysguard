#![warn(clippy::all)]
#![deny(clippy::perf)]
pub mod agent;
pub mod llm;
pub mod skills;
pub mod tools;

pub use agent::types::{Alert, JobState, LoopOutcome, LoopSignal, SessionState, TextAction};
pub use agent::delegate::{ChatLogAnalysisDelegate, JobLogAnalysisDelegate, DEFAULT_TIMEOUT};
pub use agent::types::LoopDelegate;
pub use tools::{RiskLevel, Tool, ToolResult, ToolRegistry};
pub use skills::{
    SkillRegistry, SkillRegistryError, SkillRegistryBuilder,
    SkillSelector, prefilter_skills, score_skill,
    attenuate_tools, ToolPermission,
    PromptBuilder, parse_skill_md, load_skill_from_path, ParsedSkill,
    LoadedSkill, SkillTrust, SkillSource, SkillManifest, ActivationCriteria,
};