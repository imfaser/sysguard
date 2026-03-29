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

use super::{LoadedSkill, SkillManifest, SkillSource, SkillTrust};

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

    let manifest: SkillManifest =
        serde_yml::from_str(yaml).context("Failed to parse YAML frontmatter")?;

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
    let content =
        std::fs::read_to_string(path).with_context(|| format!("Failed to read {:?}", path))?;

    let parsed = parse_skill_md(&content)?;

    let manifest = parsed.manifest;

    if manifest.name.is_empty() || manifest.name.len() > 64 {
        anyhow::bail!("Invalid skill name: {}", manifest.name);
    }

    let mut activation = manifest.activation.clone();
    activation.keywords.truncate(20);
    activation.exclude_keywords.truncate(20);
    activation.patterns.truncate(5);
    activation.tags.truncate(10);

    activation.keywords.retain(|k| k.len() >= 3);
    activation.tags.retain(|t| t.len() >= 3);

    let compiled_patterns = LoadedSkill::compile_patterns(&activation.patterns);

    let lowercased_keywords = activation
        .keywords
        .iter()
        .map(|k| k.to_lowercase())
        .collect();
    let lowercased_exclude_keywords = activation
        .exclude_keywords
        .iter()
        .map(|k| k.to_lowercase())
        .collect();
    let lowercased_tags = activation.tags.iter().map(|t| t.to_lowercase()).collect();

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
