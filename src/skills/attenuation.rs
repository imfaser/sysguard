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

pub fn attenuate_tools(all_tools: Vec<ToolPermission>, trust: SkillTrust) -> Vec<ToolPermission> {
    match trust {
        SkillTrust::Trusted => all_tools,
        SkillTrust::Installed => all_tools
            .into_iter()
            .map(|mut tool| {
                tool.read_only = true;
                tool
            })
            .collect(),
    }
}
