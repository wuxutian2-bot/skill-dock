use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::SystemTime;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct InstallSnapshot {
    pub resolved: PathBuf,
    pub created: Option<SystemTime>,
    pub manifest_modified: SystemTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillInstall {
    #[serde(default)]
    pub builtin: bool,
    #[serde(default)]
    pub archive_dir: Option<String>,
    pub agent: String,
    pub agent_key: String,
    pub root_dir: String,
    pub dir_path: String,
    pub skill_md_path: String,
    pub version: Option<String>,
    pub is_link: bool,
    pub link_target: Option<String>,
    #[serde(skip)]
    pub(crate) snapshot: Option<InstallSnapshot>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillEntry {
    pub id: String,
    pub project_path: Option<String>,
    pub deep: bool,
    pub third_party: bool,
    pub comparison: Option<String>,
    pub slug: String,
    pub name: String,
    pub description: String,
    pub description_zh: Option<String>,
    pub needs_translation: bool,
    pub version: Option<String>,
    pub agents: Vec<String>,
    pub installs: Vec<SkillInstall>,
    pub primary_path: String,
    pub primary_skill_md: String,
    pub local_markdown: String,
    pub explicit_github_repos: Vec<String>,
    pub cached_github_repo: Option<String>,
    pub cached_github_stars: Option<u64>,
    pub has_manual_binding: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentStat {
    pub agent: String,
    pub count: usize,
    pub root_dirs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanReport {
    pub deep_limited: bool,
    pub skills: Vec<SkillEntry>,
    pub total_unique: usize,
    pub total_installs: usize,
    pub agent_stats: Vec<AgentStat>,
    pub scanned_roots: Vec<String>,
    pub scanned_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteSkillResult {
    pub skill_id: String,
    pub deleted_paths: Vec<String>,
    pub failed: Vec<String>,
    pub moved_to_trash: bool,
    pub report: ScanReport,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubRepoSummary {
    pub full_name: String,
    pub html_url: String,
    pub description: Option<String>,
    pub stars: u64,
    pub forks: u64,
    pub language: Option<String>,
    pub topics: Vec<String>,
    pub default_branch: String,
    pub updated_at: Option<String>,
    pub license: Option<String>,
    pub match_reason: String,
    pub score: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubLookupResult {
    pub skill_id: String,
    pub status: String, // "found" | "not_found" | "rate_limited" | "offline"
    pub message: Option<String>,
    pub source: String, // "manual" | "explicit" | "search" | "none"
    pub primary: Option<GithubRepoSummary>,
    pub readme_markdown: Option<String>,
    pub readme_source: Option<String>, // "README.md" | "SKILL.md"
    pub candidates: Vec<GithubRepoSummary>,
    pub search_url: String,
    pub fetched_at: u64,
    pub from_cache: bool,
    pub used_gh_auth: bool,
}

fn default_true() -> bool {
    true
}

pub const HOTKEY: &str = if cfg!(target_os = "macos") { "⌥⌘S" } else { "Alt+S" };

fn default_hotkey() -> String {
    HOTKEY.to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    #[serde(default = "default_true")]
    pub deep_scan: bool,
    #[serde(default)]
    pub custom_dirs: Vec<String>,
    #[serde(default)]
    pub hover_expand: bool,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub pill_x: Option<f64>,
    #[serde(default = "default_hotkey")]
    pub hotkey: String,
    #[serde(default = "default_true")]
    pub auto_translate_zh: bool,
    #[serde(default)]
    pub ai_api_base: String,
    #[serde(default)]
    pub ai_api_key: String,
    #[serde(default)]
    pub ai_model: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            deep_scan: true,
            custom_dirs: Vec::new(),
            hover_expand: false,
            pinned: false,
            pill_x: None,
            hotkey: default_hotkey(),
            auto_translate_zh: true,
            ai_api_base: String::new(),
            ai_api_key: String::new(),
            ai_model: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct StoreData {
    #[serde(default)]
    pub settings: AppSettings,
    #[serde(default)]
    pub manual_bindings: HashMap<String, String>,
    #[serde(default)]
    pub github_cache: HashMap<String, GithubLookupResult>,
    #[serde(default)]
    pub summary_zh_cache: HashMap<String, String>,
    #[serde(default)]
    pub doc_zh_cache: HashMap<String, String>,
}
