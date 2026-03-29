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

        prompt.push_str("\n\n# Activated Skills\n");

        for skill in &skills {
            prompt.push_str(&format!(
                "\n<skill name=\"{}\" trust=\"{}\">\n{}\n</skill>\n",
                skill.manifest.name,
                skill.trust,
                escape_skill_content(&skill.prompt_content)
            ));
        }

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
