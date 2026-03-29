//! Skills 动态加载系统
//!
//! 实现完整的本地 Skills 管理：
//! - SkillRegistry: 本地 Skills 管理 (发现/加载/安装/删除)
//! - SkillSelector: prefilter_skills() 确定性评分选择
//! - Attenuation: attenuate_tools() Trust 级别衰减
//! - PromptBuilder: Skill prompt → LLM context

pub mod parser;
pub mod registry;
pub mod selector;
pub mod attenuation;
pub mod prompt;

pub use parser::{parse_skill_md, load_skill_from_path, ParsedSkill};
pub use registry::{SkillRegistry, SkillRegistryError, SkillRegistryBuilder};
pub use selector::{SkillSelector, prefilter_skills, score_skill};
pub use attenuation::{attenuate_tools, ToolPermission};
pub use prompt::PromptBuilder;

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillTrust {
    /// 用户放置的 Skill (local/workspace)，完整工具权限
    Trusted = 1,
    /// 注册表安装的 Skill，只读工具权限
    Installed = 0,
}

impl std::fmt::Display for SkillTrust {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Installed => write!(f, "installed"),
            Self::Trusted => write!(f, "trusted"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillSource {
    Workspace(PathBuf),
    User(PathBuf),
    Bundled(PathBuf),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct ActivationCriteria {
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub exclude_keywords: Vec<String>,
    #[serde(default)]
    pub patterns: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default = "default_max_context_tokens")]
    pub max_context_tokens: usize,
}

fn default_max_context_tokens() -> usize {
    2000
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillManifest {
    pub name: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub activation: ActivationCriteria,
}

fn default_version() -> String {
    "0.0.0".to_string()
}

#[derive(Debug, Clone)]
pub struct LoadedSkill {
    pub manifest: SkillManifest,
    pub prompt_content: String,
    pub trust: SkillTrust,
    pub source: SkillSource,
    pub content_hash: String,
    pub compiled_patterns: Vec<regex::Regex>,
    pub lowercased_keywords: Vec<String>,
    pub lowercased_exclude_keywords: Vec<String>,
    pub lowercased_tags: Vec<String>,
}

impl LoadedSkill {
    pub fn name(&self) -> &str {
        &self.manifest.name
    }
    
    pub fn version(&self) -> &str {
        &self.manifest.version
    }
    
    pub fn compile_patterns(patterns: &[String]) -> Vec<regex::Regex> {
        patterns.iter()
            .filter_map(|p| {
                regex::RegexBuilder::new(p)
                    .size_limit(1 << 16)
                    .build()
                    .ok()
            })
            .collect()
    }
}

pub fn escape_skill_content(content: &str) -> String {
    content
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}