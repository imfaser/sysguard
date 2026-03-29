//! SkillSelector - 确定性评分选择
//!
//! 第一阶段选择，完全确定性，无 LLM 参与：
//! - Keyword 精确匹配: +10 分 (上限 30)
//! - Keyword 子串匹配: +5 分 (上限 30)
//! - Tag 匹配: +3 分 (上限 15)
//! - Regex 匹配: +20 分 (上限 40)
//! - Exclude keyword: veto (0 分)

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

    pub fn select<'a>(&self, message: &str, skills: &'a [&LoadedSkill]) -> Vec<&'a LoadedSkill> {
        prefilter_skills(
            message,
            skills,
            self.max_candidates,
            self.max_context_tokens,
        )
    }
}

pub fn prefilter_skills<'a>(
    message: &str,
    available_skills: &'a [&LoadedSkill],
    max_candidates: usize,
    max_context_tokens: usize,
) -> Vec<&'a LoadedSkill> {
    if available_skills.is_empty() || message.is_empty() {
        return vec![];
    }

    let message_lower = message.to_lowercase();

    let mut scored: Vec<(&LoadedSkill, u32)> = available_skills
        .iter()
        .filter_map(|&skill| {
            let score = score_skill(skill, &message_lower, message);
            if score > 0 {
                Some((skill, score))
            } else {
                None
            }
        })
        .collect();

    scored.sort_by_key(|b| std::cmp::Reverse(b.1));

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

pub fn score_skill(skill: &LoadedSkill, message_lower: &str, message_original: &str) -> u32 {
    const MAX_KEYWORD_SCORE: u32 = 30;
    const MAX_TAG_SCORE: u32 = 15;
    const MAX_REGEX_SCORE: u32 = 40;

    for excl in &skill.lowercased_exclude_keywords {
        if message_lower.contains(excl) {
            return 0;
        }
    }

    let mut score: u32 = 0;

    let mut keyword_score: u32 = 0;
    for kw in &skill.lowercased_keywords {
        if message_lower.split_whitespace().any(|w| w.trim() == kw) {
            keyword_score += 10;
        } else if message_lower.contains(kw) {
            keyword_score += 5;
        }
    }
    score += keyword_score.min(MAX_KEYWORD_SCORE);

    let mut tag_score: u32 = 0;
    for tag in &skill.lowercased_tags {
        if message_lower.contains(tag) {
            tag_score += 3;
        }
    }
    score += tag_score.min(MAX_TAG_SCORE);

    let mut regex_score: u32 = 0;
    for re in &skill.compiled_patterns {
        if re.is_match(message_original) {
            regex_score += 20;
        }
    }
    score += regex_score.min(MAX_REGEX_SCORE);

    score
}
