//! SkillRegistry - 本地 Skills 管理
//!
//! 功能：
//! - discover_all(): 发现并加载所有 Skills
//! - install_skill(): 安装新 Skill
//! - remove_skill(): 删除 Skill
//! - reload(): 重新加载

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::{load_skill_from_path, parse_skill_md, LoadedSkill, SkillSource, SkillTrust};

const MAX_DISCOVERED_SKILLS: usize = 100;

#[derive(Debug, thiserror::Error)]
pub enum SkillRegistryError {
    #[error("Skill not found: {0}")]
    NotFound(String),
    
    #[error("Skill '{0}' already exists")]
    AlreadyExists(String),
    
    #[error("Failed to read skill file: {reason}")]
    ReadError { reason: String },
    
    #[error("Failed to parse SKILL.md: {name}: {reason}")]
    ParseError { name: String, reason: String },
    
    #[error("Cannot remove skill '{name}': {reason}")]
    CannotRemove { name: String, reason: String },
}

impl From<std::io::Error> for SkillRegistryError {
    fn from(e: std::io::Error) -> Self {
        SkillRegistryError::ReadError { reason: e.to_string() }
    }
}

impl From<anyhow::Error> for SkillRegistryError {
    fn from(e: anyhow::Error) -> Self {
        SkillRegistryError::ReadError { reason: e.to_string() }
    }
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
        
        if let Some(ref ws_dir) = self.workspace_dir {
            let ws_skills = self.discover_from_dir(ws_dir, SkillTrust::Trusted, SkillSource::Workspace).await;
            for (name, skill) in ws_skills {
                if seen.contains(&name) { continue; }
                seen.insert(name.clone());
                loaded_names.push(name);
                self.skills.push(skill);
            }
        }
        
        let user_skills = self.discover_from_dir(&self.user_dir, SkillTrust::Trusted, SkillSource::User).await;
        for (name, skill) in user_skills {
            if seen.contains(&name) { continue; }
            seen.insert(name.clone());
            loaded_names.push(name);
            self.skills.push(skill);
        }
        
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
                        Ok(skill) => {
                            tracing::debug!("Loaded skill: {}", skill.name());
                            results.push((skill.name().to_string(), skill));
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
                    Ok(skill) => {
                        tracing::info!("Loaded skill: {}", skill.name());
                        results.push((skill.name().to_string(), skill));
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
        
        let parsed = parse_skill_md(content)?;
        
        if parsed.manifest.name != name {
            return Err(SkillRegistryError::ParseError {
                name: name.to_string(),
                reason: format!("name mismatch: expected {}, got {}", name, parsed.manifest.name),
            });
        }
        
        let skill_dir = self.installed_dir.as_ref().unwrap_or(&self.user_dir).join(name);
        tokio::fs::create_dir_all(&skill_dir).await?;
        
        let skill_path = skill_dir.join("SKILL.md");
        tokio::fs::write(&skill_path, content).await?;
        
        let skill = load_skill_from_path(&skill_path, SkillTrust::Installed, SkillSource::User(skill_dir))?;
        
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

pub struct SkillRegistryBuilder {
    registry: SkillRegistry,
}

impl SkillRegistryBuilder {
    pub fn new(user_dir: PathBuf) -> Self {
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