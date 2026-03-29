use sysguard::skills::{
    attenuate_tools, parse_skill_md, prefilter_skills, score_skill, ActivationCriteria,
    LoadedSkill, PromptBuilder, SkillManifest, SkillSource, SkillTrust, ToolPermission,
};

#[test]
fn test_parse_skill_md_valid() {
    let content = r#"---
name: test-skill
version: 1.0.0
description: A test skill
activation:
  keywords:
    - test
    - hello
  tags:
    - testing
---

This is the prompt content.
"#;

    let parsed = parse_skill_md(content).unwrap();
    assert_eq!(parsed.manifest.name, "test-skill");
    assert_eq!(parsed.manifest.version, "1.0.0");
    assert_eq!(parsed.prompt_content, "This is the prompt content.");
}

#[test]
fn test_parse_skill_md_invalid() {
    let content = "No frontmatter here";
    let result = parse_skill_md(content);
    assert!(result.is_err());
}

#[test]
fn test_score_skill_exact_keyword_match() {
    let skill = create_test_skill(&["hello", "world"], &[], &[]);
    let score = score_skill(&skill, "hello world message", "hello world message");
    assert!(score >= 10); // Exact match should give at least 10 points
}

#[test]
fn test_score_skill_exclude_keyword_veto() {
    let skill = create_test_skill(&["hello"], &[], &["debug"]);
    let score = score_skill(&skill, "hello debug message", "hello debug message");
    assert_eq!(score, 0); // Exclude keyword should veto
}

#[test]
fn test_score_skill_substring_match() {
    let skill = create_test_skill(&["hello"], &[], &[]);
    let score = score_skill(&skill, "say hello there", "say hello there");
    assert!(score >= 5); // Substring match should give at least 5 points
}

#[test]
fn test_prefilter_skills_empty_message() {
    let skills = vec![];
    let result = prefilter_skills("", &skills, 10, 2000);
    assert!(result.is_empty());
}

#[test]
fn test_prefilter_skills_no_match() {
    let skill = create_test_skill(&["xyz"], &[], &[]);
    let skills = vec![&skill];
    let result = prefilter_skills("hello world", &skills, 10, 2000);
    assert!(result.is_empty());
}

#[test]
fn test_prefilter_skills_with_match() {
    let skill = create_test_skill(&["hello"], &[], &[]);
    let skills = vec![&skill];
    let result = prefilter_skills("say hello there", &skills, 10, 2000);
    assert_eq!(result.len(), 1);
    assert_eq!(result[0].name(), "test-skill");
}

#[test]
fn test_attenuate_tools_trusted() {
    let tools = vec![
        ToolPermission {
            name: "read_log".to_string(),
            read_only: false,
        },
        ToolPermission {
            name: "send_alert".to_string(),
            read_only: false,
        },
    ];

    let attenuated = attenuate_tools(tools, SkillTrust::Trusted);
    assert!(!attenuated[0].read_only);
    assert!(!attenuated[1].read_only);
}

#[test]
fn test_attenuate_tools_installed() {
    let tools = vec![
        ToolPermission {
            name: "read_log".to_string(),
            read_only: false,
        },
        ToolPermission {
            name: "send_alert".to_string(),
            read_only: false,
        },
    ];

    let attenuated = attenuate_tools(tools, SkillTrust::Installed);
    assert!(attenuated[0].read_only);
    assert!(attenuated[1].read_only);
}

#[test]
fn test_prompt_builder_empty_skills() {
    let builder = PromptBuilder::new("Base prompt");
    let result = builder.build(vec![], &[], SkillTrust::Trusted);
    assert_eq!(result, "Base prompt");
}

#[test]
fn test_prompt_builder_with_skills() {
    let builder = PromptBuilder::new("Base prompt");
    let skill = create_loaded_skill("test-skill", SkillTrust::Trusted);
    let tools = vec!["read_log".to_string()];

    let result = builder.build(vec![&skill], &tools, SkillTrust::Trusted);
    assert!(result.contains("Activated Skills"));
    assert!(result.contains("test-skill"));
    assert!(result.contains("Full tool access enabled"));
}

#[test]
fn test_prompt_builder_installed_readonly() {
    let builder = PromptBuilder::new("Base prompt");
    let skill = create_loaded_skill("test-skill", SkillTrust::Installed);
    let tools = vec!["read_log".to_string()];

    let result = builder.build(vec![&skill], &tools, SkillTrust::Installed);
    assert!(result.contains("Read-only tool access enabled"));
    assert!(result.contains("read_log"));
}

fn create_test_skill(keywords: &[&str], tags: &[&str], exclude_keywords: &[&str]) -> LoadedSkill {
    let activation = ActivationCriteria {
        keywords: keywords.iter().map(|s| s.to_string()).collect(),
        tags: tags.iter().map(|s| s.to_string()).collect(),
        exclude_keywords: exclude_keywords.iter().map(|s| s.to_string()).collect(),
        patterns: vec![],
        max_context_tokens: 2000,
    };

    let manifest = SkillManifest {
        name: "test-skill".to_string(),
        version: "1.0.0".to_string(),
        description: "A test skill".to_string(),
        activation,
    };

    LoadedSkill {
        manifest,
        prompt_content: "Test prompt".to_string(),
        trust: SkillTrust::Trusted,
        source: SkillSource::User(std::path::PathBuf::from("/tmp")),
        content_hash: "abc123".to_string(),
        compiled_patterns: vec![],
        lowercased_keywords: keywords.iter().map(|s| s.to_lowercase()).collect(),
        lowercased_exclude_keywords: exclude_keywords.iter().map(|s| s.to_lowercase()).collect(),
        lowercased_tags: tags.iter().map(|s| s.to_lowercase()).collect(),
    }
}

fn create_loaded_skill(name: &str, trust: SkillTrust) -> LoadedSkill {
    let activation = ActivationCriteria {
        keywords: vec!["test".to_string()],
        tags: vec![],
        exclude_keywords: vec![],
        patterns: vec![],
        max_context_tokens: 2000,
    };

    let manifest = SkillManifest {
        name: name.to_string(),
        version: "1.0.0".to_string(),
        description: "Test skill".to_string(),
        activation,
    };

    LoadedSkill {
        manifest,
        prompt_content: "Test prompt content".to_string(),
        trust,
        source: SkillSource::User(std::path::PathBuf::from("/tmp")),
        content_hash: "def456".to_string(),
        compiled_patterns: vec![],
        lowercased_keywords: vec!["test".to_string()],
        lowercased_exclude_keywords: vec![],
        lowercased_tags: vec![],
    }
}
