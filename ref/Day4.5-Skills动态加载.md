# Day 4.5: Skills 动态加载（完整实现）

## 目标

实现完整的本地 Skills 动态加载系统：

```
用户消息
    ↓
SkillSelector        ← prefilter_skills() 确定性评分
    ↓
SkillRegistry       ← 本地 Skills 管理 (发现/加载/安装/删除)
    ↓
Attenuation         ← attenuate_tools() Trust 级别衰减
    ↓
Prompt Integration  ← Skill prompt → LLM context
```

---

## 1. 系统架构

```
┌─────────────────────────────────────────────────────────────┐
│                     SkillsSystem                             │
├─────────────────────────────────────────────────────────────┤
│                                                              │
│  ┌──────────────┐    ┌──────────────┐    ┌──────────────┐ │
│  │SkillRegistry │    │SkillSelector │    │ Attenuation  │ │
│  │              │    │              │    │              │ │
│  │ discover()   │───▶│ select()     │───▶│ attenuate()  │ │
│  │ install()    │    │ score()      │    │              │ │
│  │ remove()     │    │              │    │              │ │
│  └──────────────┘    └──────────────┘    └──────────────┘ │
│          │                  │                   │          │
│          └──────────────────┴───────────────────┘          │
│                             │                              │
│                    ┌────────▼────────┐                    │
│                    │ PromptBuilder   │                    │
│                    │ build_context() │                    │
│                    └─────────────────┘                    │
└─────────────────────────────────────────────────────────────┘
```

---

## 2. 项目结构

```
src/
├── main.rs
├── skills/
│   ├── mod.rs              (核心类型 + Trust)
│   ├── registry.rs         (SkillRegistry)
│   ├── selector.rs         (SkillSelector + prefilter_skills)
│   ├── attenuation.rs      (attenuate_tools)
│   ├── parser.rs           (SKILL.md 解析)
│   └── prompt.rs           (PromptBuilder)
└── ...
```

---

## 3. Step by Step

### Step 1: 创建 `src/skills/mod.rs` - 核心类型

```rust
//! Skills 动态加载系统
//! 
//! 实现完整的本地 Skills 管理：
//! - SkillRegistry: 本地 Skills 管理 (发现/加载/安装/删除)
//! - SkillSelector: prefilter_skills() 确定性评分选择
//! - Attenuation: attenuate_tools() Trust 级别衰减
//! - PromptBuilder: Skill prompt → LLM context

pub mod registry;
pub mod selector;
pub mod attenuation;
pub mod parser;
pub mod prompt;

pub use registry::SkillRegistry;
pub use selector::{SkillSelector, prefilter_skills};
pub use attenuation::attenuate_tools;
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

#[derive(Debug, Clone, Serialize, Deserialize)]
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
```

---

### Step 2: 创建 `src/skills/parser.rs` - SKILL.md 解析

```rust
//! SKILL.md 解析器
//! 
//! 支持 YAML frontmatter 格式：
//! ---
//! name: skill-name
//! version: "1.0.0"
//! description: 描述
//! activation:
//!   keywords: ["keyword1", "keyword2"]
//!   patterns: ["regex1", "regex2"]
//!   tags: ["tag1", "tag2"]
//!   max_context_tokens: 2000
//! ---
//! 
//! Prompt 内容...

use anyhow::{Context, Result};
use std::path::Path;

use super::{ActivationCriteria, LoadedSkill, SkillManifest, SkillSource, SkillTrust};

pub struct ParsedSkill {
    pub manifest: SkillManifest,
    pub prompt_content: String,
}

pub fn parse_skill_md(content: &str) -> Result<ParsedSkill> {
    let content = content.replace("\r\n", "\n").replace('\r', "\n");
    
    let parts: Vec<&str> = content.split("\n---").collect();
    
    if parts.len() < 2 {
        anyhow::bail!("Invalid SKILL.md format: missing frontmatter");
    }
    
    let yaml = parts[0].trim_start_matches("---").trim();
    let prompt_content = parts[1..].join("\n---").trim().to_string();
    
    let manifest: SkillManifest = serde_yml::from_str(yaml)
        .context("Failed to parse YAML frontmatter")?;
    
    Ok(ParsedSkill {
        manifest,
        prompt_content,
    })
}

pub fn load_skill_from_path(
    path: &Path,
    trust: SkillTrust,
    source: SkillSource,
) -> Result<LoadedSkill> {
    let content = std::fs::read_to_string(path)
        .with_context(|| format!("Failed to read {:?}", path))?;
    
    let parsed = parse_skill_md(&content)?;
    
    let manifest = parsed.manifest;
    
    // 验证 name
    if manifest.name.is_empty() || manifest.name.len() > 64 {
        anyhow::bail!("Invalid skill name: {}", manifest.name);
    }
    
    // 限制 keywords/tags 数量
    let mut activation = manifest.activation.clone();
    activation.keywords.truncate(20);
    activation.exclude_keywords.truncate(20);
    activation.patterns.truncate(5);
    activation.tags.truncate(10);
    
    // 过滤短 keywords/tags
    activation.keywords.retain(|k| k.len() >= 3);
    activation.tags.retain(|t| t.len() >= 3);
    
    // 编译正则
    let compiled_patterns = LoadedSkill::compile_patterns(&activation.patterns);
    
    // 预计算小写版本
    let lowercased_keywords = activation.keywords.iter()
        .map(|k| k.to_lowercase())
        .collect();
    let lowercased_exclude_keywords = activation.exclude_keywords.iter()
        .map(|k| k.to_lowercase())
        .collect();
    let lowercased_tags = activation.tags.iter()
        .map(|t| t.to_lowercase())
        .collect();
    
    // 计算 content hash
    let content_hash = format!("{:x}", md5::compute(&parsed.prompt_content));
    
    Ok(LoadedSkill {
        manifest: SkillManifest {
            activation,
            ..manifest
        },
        prompt_content: parsed.prompt_content,
        trust,
        source,
        content_hash,
        compiled_patterns,
        lowercased_keywords,
        lowercased_exclude_keywords,
        lowercased_tags,
    })
}
```

---

### Step 3: 创建 `src/skills/registry.rs` - SkillRegistry

```rust
//! SkillRegistry - 本地 Skills 管理
//! 
//! 功能：
//! - discover_all(): 发现并加载所有 Skills
//! - install_skill(): 安装新 Skill
//! - remove_skill(): 删除 Skill
//! - reload(): 重新加载

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use anyhow::{Context, Result};

use super::{LoadedSkill, SkillSource, SkillTrust, load_skill_from_path, parse_skill_md};

const MAX_DISCOVERED_SKILLS: usize = 100;

#[derive(Debug, thiserror::Error)]
pub enum SkillRegistryError {
    #[error("Skill not found: {0}")]
    NotFound(String),
    
    #[error("Skill '{0}' already exists")]
    AlreadyExists(String),
    
    #[error("Failed to read skill file: {reason}")]
    ReadError { reason: String },
    
    #[error("Failed to parse SKILL.md: {reason}")]
    ParseError { name: String, reason: String },
    
    #[error("Cannot remove skill '{0}': {reason}")]
    CannotRemove { name: String, reason: String },
}

pub struct SkillRegistry {
    skills: Vec<LoadedSkill>,
    user_dir: PathBuf,
    workspace_dir: Option<PathBuf>,
    installed_dir: Option<PathBuf>,
}

impl SkillRegistry {
    pub fn new(user_dir: PathBuf) -> Self {
        Self {
            skills: Vec::new(),
            user_dir,
            workspace_dir: None,
            installed_dir: None,
        }
    }
    
    pub fn with_workspace_dir(mut self, dir: PathBuf) -> Self {
        self.workspace_dir = Some(dir);
        self
    }
    
    pub fn with_installed_dir(mut self, dir: PathBuf) -> Self {
        self.installed_dir = Some(dir);
        self
    }
    
    pub async fn discover_all(&mut self) -> Vec<String> {
        let mut loaded_names = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        
        // 1. Workspace (最高优先级)
        if let Some(ref ws_dir) = self.workspace_dir {
            let ws_skills = self.discover_from_dir(ws_dir, SkillTrust::Trusted, SkillSource::Workspace).await;
            for (name, skill) in ws_skills {
                if seen.contains(&name) { continue; }
                seen.insert(name.clone());
                loaded_names.push(name);
                self.skills.push(skill);
            }
        }
        
        // 2. User dir
        let user_skills = self.discover_from_dir(&self.user_dir, SkillTrust::Trusted, SkillSource::User).await;
        for (name, skill) in user_skills {
            if seen.contains(&name) { continue; }
            seen.insert(name.clone());
            loaded_names.push(name);
            self.skills.push(skill);
        }
        
        // 3. Installed dir (最低优先级)
        if let Some(ref inst_dir) = self.installed_dir {
            let inst_skills = self.discover_from_dir(inst_dir, SkillTrust::Installed, SkillSource::User).await;
            for (name, skill) in inst_skills {
                if seen.contains(&name) { continue; }
                seen.insert(name.clone());
                loaded_names.push(name);
                self.skills.push(skill);
            }
        }
        
        loaded_names
    }
    
    async fn discover_from_dir<F>(
        &self,
        dir: &Path,
        trust: SkillTrust,
        make_source: F,
    ) -> Vec<(String, LoadedSkill)>
    where
        F: Fn(PathBuf) -> SkillSource,
    {
        let mut results = Vec::new();
        
        if !dir.exists() {
            return results;
        }
        
        let mut entries = match tokio::fs::read_dir(dir).await {
            Ok(e) => e,
            Err(e) => {
                tracing::warn!("Failed to read skills directory {:?}: {}", dir, e);
                return results;
            }
        };
        
        let mut count = 0;
        while let Ok(Some(entry)) = entries.next_entry().await {
            if count >= MAX_DISCOVERED_SKILLS { break; }
            
            let path = entry.path();
            
            if path.is_dir() {
                let skill_md = path.join("SKILL.md");
                if skill_md.exists() {
                    count += 1;
                    let source = make_source(path.clone());
                    match load_skill_from_path(&skill_md, trust, source) {
                        Ok((name, skill)) => {
                            tracing::debug!("Loaded skill: {}", name);
                            results.push((name, skill));
                        }
                        Err(e) => {
                            tracing::warn!("Failed to load skill from {:?}: {}", path, e);
                        }
                    }
                }
            } else if path.file_name().and_then(|n| n.to_str()) == Some("SKILL.md") {
                count += 1;
                let source = make_source(dir.to_path_buf());
                match load_skill_from_path(&path, trust, source) {
                    Ok((name, skill)) => {
                        tracing::info!("Loaded skill: {}", name);
                        results.push((name, skill));
                    }
                    Err(e) => {
                        tracing::warn!("Failed to load skill from {:?}: {}", path, e);
                    }
                }
            }
        }
        
        results
    }
    
    pub fn skills(&self) -> &[LoadedSkill] {
        &self.skills
    }
    
    pub fn count(&self) -> usize {
        self.skills.len()
    }
    
    pub fn has(&self, name: &str) -> bool {
        self.skills.iter().any(|s| s.manifest.name == name)
    }
    
    pub fn find_by_name(&self, name: &str) -> Option<&LoadedSkill> {
        self.skills.iter().find(|s| s.manifest.name == name)
    }
    
    pub async fn install_skill(&mut self, name: &str, content: &str) -> Result<String, SkillRegistryError> {
        if self.has(name) {
            return Err(SkillRegistryError::AlreadyExists(name.to_string()));
        }
        
        let parsed = parse_skill_md(content)
            .map_err(|e| SkillRegistryError::ParseError {
                name: name.to_string(),
                reason: e.to_string(),
            })?;
        
        if parsed.manifest.name != name {
            anyhow::bail!("Skill name mismatch: expected {}, got {}", name, parsed.manifest.name);
        }
        
        let skill_dir = self.installed_dir.as_ref().unwrap_or(&self.user_dir).join(name);
        tokio::fs::create_dir_all(&skill_dir)
            .await
            .map_err(|e| SkillRegistryError::ReadError {
                reason: e.to_string(),
            })?;
        
        let skill_path = skill_dir.join("SKILL.md");
        tokio::fs::write(&skill_path, content)
            .await
            .map_err(|e| SkillRegistryError::ReadError {
                reason: e.to_string(),
            })?;
        
        let skill = load_skill_from_path(&skill_path, SkillTrust::Installed, SkillSource::User(skill_dir))
            .map_err(|e| SkillRegistryError::ReadError {
                reason: e.to_string(),
            })?;
        
        let installed_name = skill.manifest.name.clone();
        self.skills.push(skill);
        
        Ok(installed_name)
    }
    
    pub fn validate_remove(&self, name: &str) -> Result<PathBuf, SkillRegistryError> {
        let idx = self.skills.iter()
            .position(|s| s.manifest.name == name)
            .ok_or_else(|| SkillRegistryError::NotFound(name.to_string()))?;
        
        let skill = &self.skills[idx];
        
        match &skill.source {
            SkillSource::User(path) => Ok(path.clone()),
            SkillSource::Workspace(_) => Err(SkillRegistryError::CannotRemove {
                name: name.to_string(),
                reason: "workspace skills cannot be removed".to_string(),
            }),
            SkillSource::Bundled(_) => Err(SkillRegistryError::CannotRemove {
                name: name.to_string(),
                reason: "bundled skills cannot be removed".to_string(),
            }),
        }
    }
    
    pub async fn remove_skill(&mut self, name: &str) -> Result<(), SkillRegistryError> {
        let path = self.validate_remove(name)?;
        
        let skill_md = path.join("SKILL.md");
        if skill_md.exists() {
            tokio::fs::remove_file(&skill_md).await
                .map_err(|e| SkillRegistryError::ReadError {
                    reason: e.to_string(),
                })?;
        }
        
        let idx = self.skills.iter()
            .position(|s| s.manifest.name == name)
            .unwrap();
        self.skills.remove(idx);
        
        Ok(())
    }
    
    pub async fn reload(&mut self) -> Vec<String> {
        self.skills.clear();
        self.discover_all().await
    }
}
```

---

### Step 4: 创建 `src/skills/selector.rs` - SkillSelector

```rust
//! SkillSelector - 确定性评分选择
//! 
//! 第一阶段选择，完全确定性，无 LLM 参与：
//! - Keyword 精确匹配: +10 分 (上限 30)
//! - Keyword 子串匹配: +5 分 (上限 30)
//! - Tag 匹配: +3 分 (上限 15)
//! - Regex 匹配: +20 分 (上限 40)
//! - Exclude keyword: veto (0 分)

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use super::LoadedSkill;

pub struct SkillSelector {
    max_candidates: usize,
    max_context_tokens: usize,
}

impl SkillSelector {
    pub fn new(max_candidates: usize, max_context_tokens: usize) -> Self {
        Self {
            max_candidates,
            max_context_tokens,
        }
    }
    
    pub fn select(&self, message: &str, skills: &[&LoadedSkill]) -> Vec<&LoadedSkill> {
        prefilter_skills(message, skills, self.max_candidates, self.max_context_tokens)
    }
}

pub fn prefilter_skills<'a>(
    message: &str,
    available_skills: &'a [LoadedSkill],
    max_candidates: usize,
    max_context_tokens: usize,
) -> Vec<&'a LoadedSkill> {
    if available_skills.is_empty() || message.is_empty() {
        return vec![];
    }
    
    let message_lower = message.to_lowercase();
    
    // 评分
    let mut scored: Vec<(&LoadedSkill, u32)> = available_skills
        .iter()
        .filter_map(|skill| {
            let score = score_skill(skill, &message_lower, message);
            if score > 0 {
                Some((skill, score))
            } else {
                None
            }
        })
        .collect();
    
    // 按分数排序
    scored.sort_by(|a, b| b.1.cmp(&a.1));
    
    // 应用候选人限制和 context budget
    let mut result = Vec::new();
    let mut budget = max_context_tokens;
    
    for (skill, _) in scored {
        if result.len() >= max_candidates {
            break;
        }
        
        let cost = skill.manifest.activation.max_context_tokens.max(1);
        if cost <= budget {
            budget -= cost;
            result.push(skill);
        }
    }
    
    result
}

fn score_skill(skill: &LoadedSkill, message_lower: &str, message_original: &str) -> u32 {
    const MAX_KEYWORD_SCORE: u32 = 30;
    const MAX_TAG_SCORE: u32 = 15;
    const MAX_REGEX_SCORE: u32 = 40;
    
    // Exclusion veto
    for excl in &skill.lowercased_exclude_keywords {
        if message_lower.contains(excl) {
            return 0;
        }
    }
    
    let mut score: u32 = 0;
    
    // Keyword scoring
    let mut keyword_score: u32 = 0;
    for kw in &skill.lowercased_keywords {
        if message_lower.split_whitespace().any(|w| w.trim() == kw) {
            keyword_score += 10;
        } else if message_lower.contains(kw) {
            keyword_score += 5;
        }
    }
    score += keyword_score.min(MAX_KEYWORD_SCORE);
    
    // Tag scoring
    let mut tag_score: u32 = 0;
    for tag in &skill.lowercased_tags {
        if message_lower.contains(tag) {
            tag_score += 3;
        }
    }
    score += tag_score.min(MAX_TAG_SCORE);
    
    // Regex scoring
    let mut regex_score: u32 = 0;
    for re in &skill.compiled_patterns {
        if re.is_match(message_original) {
            regex_score += 20;
        }
    }
    score += regex_score.min(MAX_REGEX_SCORE);
    
    score
}
```

---

### Step 5: 创建 `src/skills/attenuation.rs` - Attenuation

```rust
//! Attenuation - Trust 级别衰减
//! 
//! 安全原则：最低信任级别生效，防止权限升级
//! 
//! SkillTrust::Trusted  → 完整工具权限
//! SkillTrust::Installed → 只读工具权限

use super::SkillTrust;

#[derive(Debug, Clone)]
pub struct ToolPermission {
    pub name: String,
    pub read_only: bool,
}

pub fn attenuate_tools(
    all_tools: Vec<ToolPermission>,
    trust: SkillTrust,
) -> Vec<ToolPermission> {
    match trust {
        SkillTrust::Trusted => {
            // 完整权限
            all_tools
        }
        SkillTrust::Installed => {
            // 只读权限
            all_tools.into_iter()
                .map(|mut tool| {
                    tool.read_only = true;
                    tool
                })
                .collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_trusted_has_full_access() {
        let tools = vec![
            ToolPermission { name: "read_log".to_string(), read_only: false },
            ToolPermission { name: "send_alert".to_string(), read_only: false },
        ];
        
        let attenuated = attenuate_tools(tools, SkillTrust::Trusted);
        
        assert!(!attenuated[0].read_only);
        assert!(!attenuated[1].read_only);
    }
    
    #[test]
    fn test_installed_read_only() {
        let tools = vec![
            ToolPermission { name: "read_log".to_string(), read_only: false },
            ToolPermission { name: "send_alert".to_string(), read_only: false },
        ];
        
        let attenuated = attenuate_tools(tools, SkillTrust::Installed);
        
        assert!(attenuated[0].read_only);
        assert!(attenuated[1].read_only);
    }
}
```

---

### Step 6: 创建 `src/skills/prompt.rs` - PromptBuilder

```rust
//! PromptBuilder - Skill prompt → LLM context

use super::{escape_skill_content, LoadedSkill, SkillTrust};

pub struct PromptBuilder {
    base_prompt: String,
}

impl PromptBuilder {
    pub fn new(base_prompt: &str) -> Self {
        Self {
            base_prompt: base_prompt.to_string(),
        }
    }
    
    pub fn build(
        &self,
        skills: Vec<&LoadedSkill>,
        attenuated_tools: &[String],
        trust: SkillTrust,
    ) -> String {
        if skills.is_empty() {
            return self.base_prompt.clone();
        }
        
        let mut prompt = self.base_prompt.clone();
        
        // 添加 activated skills section
        prompt.push_str("\n\n# Activated Skills\n");
        
        for skill in &skills {
            prompt.push_str(&format!(
                "\n<skill name=\"{}\" trust=\"{}\">\n{}\n</skill>\n",
                skill.manifest.name,
                skill.trust,
                escape_skill_content(&skill.prompt_content)
            ));
        }
        
        // 添加工具权限信息
        prompt.push_str("\n# Tool Permissions\n");
        match trust {
            SkillTrust::Trusted => {
                prompt.push_str("Full tool access enabled.\n");
            }
            SkillTrust::Installed => {
                prompt.push_str("Read-only tool access enabled.\n");
                prompt.push_str("Available tools: ");
                prompt.push_str(&attenuated_tools.join(", "));
                prompt.push('\n');
            }
        }
        
        prompt
    }
}
```

---

### Step 7: 创建 `src/skills/mod.rs` 完整版

更新之前的简化版，添加工厂方法：

```rust
// 在 mod.rs 中添加

impl SkillRegistry {
    pub fn builder(user_dir: PathBuf) -> SkillRegistryBuilder {
        SkillRegistryBuilder::new(user_dir)
    }
}

pub struct SkillRegistryBuilder {
    registry: SkillRegistry,
}

impl SkillRegistryBuilder {
    fn new(user_dir: PathBuf) -> Self {
        Self {
            registry: SkillRegistry::new(user_dir),
        }
    }
    
    pub fn workspace_dir(mut self, dir: PathBuf) -> Self {
        self.registry.workspace_dir = Some(dir);
        self
    }
    
    pub fn installed_dir(mut self, dir: PathBuf) -> Self {
        self.registry.installed_dir = Some(dir);
        self
    }
    
    pub fn build(self) -> SkillRegistry {
        self.registry
    }
}
```

---

## 4. 使用示例

### main.rs 集成

```rust
mod skills;

use skills::{
    SkillRegistry, SkillSelector, PromptBuilder,
    attenuate_tools, ToolPermission,
};
use std::sync::Arc;
use tokio::sync::RwLock;

struct AgentState {
    registry: RwLock<SkillRegistry>,
    selector: SkillSelector,
    base_prompt: String,
    all_tools: Vec<ToolPermission>,
}

impl AgentState {
    async fn process(&self, user_message: &str) -> String {
        // 1. 获取所有 Skills
        let registry = self.registry.read().await;
        let skills: Vec<&_> = registry.skills().iter().collect();
        
        // 2. 选择匹配的 Skills
        let selected = self.selector.select(user_message, &skills);
        
        if selected.is_empty() {
            return self.base_prompt.clone();
        }
        
        // 3. 计算最低 Trust 级别
        let lowest_trust = selected.iter()
            .map(|s| s.trust)
            .min()
            .unwrap_or(skills::SkillTrust::Installed);
        
        // 4. 衰减工具权限
        let attenuated_tools = attenuate_tools(
            self.all_tools.clone(),
            lowest_trust
        );
        
        // 5. 构建增强的 prompt
        let prompt_builder = PromptBuilder::new(&self.base_prompt);
        let tool_names: Vec<String> = attenuated_tools.iter()
            .map(|t| t.name.clone())
            .collect();
        
        prompt_builder.build(selected, &tool_names, lowest_trust)
    }
}
```

---

## 5. 目录结构

```
skills/                              # Skills 根目录
├── log-analysis-expert/             # Skill 1
│   └── SKILL.md                    # Skill 定义
├── summarize-helper/                # Skill 2
│   └── SKILL.md
└── SKILL.md                        # 扁平布局 (可选)
```

---

## 6. SKILL.md 示例

```yaml
---
name: log-analysis-expert
version: 1.0.0
description: 日志分析专家技能
activation:
  keywords:
    - log
    - 日志
    - error
    - 错误
    - analyze
    - 分析
  exclude_keywords:
    - debug
    - 调试
  patterns:
    - "(?i)\\b(error|exception|fail)\\b.*\\blog\\b"
  tags:
    - analysis
    - monitoring
  max_context_tokens: 2000
---

你是一个专业的日志分析助手。

## 你的专长
1. 使用 read_log 读取日志文件
2. 使用 search_pattern 搜索错误模式
3. 发现问题时使用 send_alert 发送告警

## 常见错误模式
- ERROR: 应用程序错误
- Exception: Java/.NET 异常
- failed: 操作失败
- timeout: 请求超时

## 分析步骤
1. 读取日志内容
2. 识别错误级别 (ERROR/WARN/INFO)
3. 提取关键信息 (时间、组件、错误码)
4. 生成摘要和建议
```

---

## 7. Trust 模型总结

| Skill 来源 | SkillTrust | 工具权限 |
|-----------|------------|---------|
| `workspace/` | Trusted | 完整权限 |
| `~/.ironclaw/skills/` | Trusted | 完整权限 |
| `~/.ironclaw/installed/` | Installed | 只读权限 |

**安全原则**: 最低 Trust 级别生效，防止权限升级

---

## 8. 学习点

- ✅ **SkillRegistry** - 本地 Skills 发现/加载/安装/删除
- ✅ **SkillSelector** - 确定性评分选择 (prefilter_skills)
- ✅ **Attenuation** - Trust 级别衰减 (attenuate_tools)
- ✅ **PromptBuilder** - Skill prompt → LLM context
- ✅ **Trust 模型** - Trusted vs Installed
- ✅ **SKILL.md 格式** - YAML frontmatter + prompt

---

## 下一步

明天我们添加**测试与反馈**机制。
