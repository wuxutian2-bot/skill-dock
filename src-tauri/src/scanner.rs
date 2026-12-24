use crate::models::{AgentStat, ScanReport, SkillEntry, SkillInstall, StoreData};
use crate::store::now_epoch_secs;
use crate::translate::{needs_zh_translation, text_fingerprint};
use regex::Regex;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub(crate) mod workspaces;
mod deep;
mod native;
pub(crate) use deep::DeepIndex;

#[derive(Debug, Clone)]
pub struct ScanRoot {
    pub deep: bool,
    pub agent: String,
    pub agent_key: String,
    pub path: PathBuf,
    pub project: Option<PathBuf>,
}

#[derive(Debug, Deserialize)]
struct MetaJson {
    slug: Option<String>,
    version: Option<String>,
    repo: Option<String>,
    repository: Option<serde_json::Value>,
    homepage: Option<String>,
    url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ParsedSkillMd {
    pub name: Option<String>,
    pub description: Option<String>,
    pub body: String,
}

pub(crate) fn known_roots(home: &Path) -> Vec<ScanRoot> {
    let known: &[(&str, &str, &[&str])] = &[
        ("Agents", "agents", &[".agents", "skills"]),
        ("Claude", "claude", &[".claude", "skills"]),
        ("Codex", "codex", &[".codex", "skills"]),
        ("Antigravity", "antigravity", &[".gemini", "antigravity", "skills"]),
        (
            "Antigravity 内置",
            "antigravity-builtin",
            &[".gemini", "antigravity", "builtin", "skills"],
        ),
        ("Qoder", "qoder", &[".qoder", "skills"]),
        ("CC-Switch", "cc-switch", &[".cc-switch", "skills"]),
        ("Cursor", "cursor", &[".cursor", "skills"]),
        ("OpenClaw", "openclaw", &[".openclaw", "skills"]),
        ("OpenCode", "opencode", &[".opencode", "skills"]),
        ("Trae", "trae", &[".trae", "skills"]),
        ("Windsurf", "windsurf", &[".windsurf", "skills"]),
        ("Croli", "croli", &[".croli", "skills"]),
        ("DSH", "dsh", &[".dsh", "skills"]),
        ("Grok", "grok", &[".grok", "skills"]),
        ("WorkBuddy", "workbuddy", &[".workbuddy-ai", "skills"]),
    ];
    known.iter().map(|&(agent, key, parts)| ScanRoot {
        deep: false,
        project: None,
        agent: agent.into(),
        agent_key: key.into(),
        path: parts.iter().fold(home.to_owned(), |dir, part| dir.join(part)),
    }).collect()
}

fn discover_scan_roots(custom_dirs: &[String], mut index: Option<&mut DeepIndex>) -> Vec<ScanRoot> {
    // App-owned roots take precedence over overlapping custom or project scans.
    let mut roots = native::discover();
    let mut seen_paths: BTreeSet<String> = roots.iter().map(|r| normalize_path_key(&r.path)).collect();

    let mut push_root = |agent: &str, agent_key: &str, path: PathBuf, project: Option<PathBuf>| {
        if !path.is_dir() {
            return;
        }
        let norm = normalize_path_key(&path);
        if seen_paths.insert(norm) {
            roots.push(ScanRoot {
                deep: false,
                agent: agent.to_string(),
                agent_key: agent_key.to_string(),
                path,
                project,
            });
        }
    };

    if let Some(home) = dirs::home_dir() {
        for root in known_roots(&home) {
            push_root(&root.agent, &root.agent_key, root.path, None);
        }
        push_root("Grok", "grok", home.join(".grokbot/skills"), None);

        // Antigravity plugins: ~/.gemini/config/plugins/<plugin>/skills
        let plugins_dir = home.join(".gemini").join("config").join("plugins");
        if let Ok(entries) = fs::read_dir(&plugins_dir) {
            for entry in entries.flatten() {
                let p = entry.path().join("skills");
                if p.is_dir() {
                    let plugin_name = entry.file_name().to_string_lossy().to_string();
                    let label = format!("Antigravity 插件 ({plugin_name})");
                    push_root(&label, "antigravity-plugin", p, None);
                }
            }
        }

        // Catch-all for any other hidden dot-directory directly under %USERPROFILE% with a `skills` subfolder
        if let Ok(entries) = fs::read_dir(&home) {
            for entry in entries.flatten() {
                let fname = entry.file_name().to_string_lossy().to_string();
                if fname.starts_with('.') && entry.path().is_dir() {
                    let sk = entry.path().join("skills");
                    if sk.is_dir() {
                        let clean = fname.trim_start_matches('.').to_string();
                        let title = capitalize_agent(&clean);
                        push_root(&title, &clean.to_lowercase(), sk, None);
                    }
                }
            }
        }
    }

    let mut custom = Vec::new();
    for raw in custom_dirs {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let p = match (trimmed.strip_prefix("~/"), dirs::home_dir()) {
            (Some(relative), Some(home)) => home.join(relative),
            _ => PathBuf::from(trimmed),
        };
        custom.push(p);
    }

    let mut projects = BTreeSet::new();
    if let Some(home) = dirs::home_dir() {
        let workspaces = workspaces::discover(&home, &custom);
        for (workspace, _) in &workspaces {
            for root in workspaces::skill_roots(workspace) {
                projects.insert(normalize_path_key(&workspace));
                push_root(&root.agent, &root.agent_key, root.path, root.project);
            }
        }
        if let Some(index) = index.as_deref_mut() {
            index.refresh(&workspaces);
        }
    }
    for path in custom {
        // A configured project contributes only its Skill layouts, not unrelated subfolders.
        if !projects.contains(&normalize_path_key(&path)) {
            push_root("自定义目录", "custom", path, None);
        }
    }
    roots
}

fn capitalize_agent(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => "Custom".to_string(),
    }
}

fn normalize_path_key(p: &Path) -> String {
    #[cfg(windows)]
    {
        p.to_string_lossy().replace('/', "\\").to_lowercase()
    }
    #[cfg(unix)]
    {
        p.to_string_lossy().into_owned()
    }
}

pub fn scan_all_skills(store: &StoreData) -> ScanReport {
    scan_indexed(store, &mut DeepIndex::default(), true)
}

pub(crate) fn scan_indexed(store: &StoreData, index: &mut DeepIndex, refresh: bool) -> ScanReport {
    let enabled = store.settings.deep_scan;
    let mut roots = discover_scan_roots(&store.settings.custom_dirs, (enabled && refresh).then_some(&mut *index));
    if enabled {
        index.append_valid(&mut roots);
    }
    let mut report = scan_roots(store, &roots);
    report.deep_limited = enabled && index.limited;
    report
}

pub(crate) fn scan_roots(store: &StoreData, roots: &[ScanRoot]) -> ScanReport {
    let scanned_roots: Vec<String> = roots
        .iter()
        .map(|r| r.path.to_string_lossy().to_string())
        .collect();

    struct RawSkill {
        deep: bool,
        third_party: bool,
        canonical_id: String,
        project_path: Option<String>,
        slug: String,
        name: String,
        description: String,
        version: Option<String>,
        install: SkillInstall,
        markdown: String,
        github_repos: Vec<String>,
    }

    let mut raw_skills: Vec<RawSkill> = Vec::new();
    let mut seen_installs = BTreeSet::new();
    let mut agent_roots_map: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut agent_count_map: BTreeMap<String, usize> = BTreeMap::new();

    for root in roots {
        let native = native::builtin(&root.agent_key);
        let croli = native::croli_manifest(root);
        let entries = if native && root.path.ends_with("app.asar") {
            native::packed(root)
        } else {
            let dirs = if root.deep { vec![root.path.clone()] }
                else { collect_skill_dirs(&root.path, if native { 0 } else { 2 }, root.project.is_none()) };
            dirs.into_iter().map(|p| (p, None)).collect()
        };
        for (dir, packed) in entries {
            if !seen_installs.insert(normalize_path_key(&dir)) {
                continue;
            }
            let skill_md = dir.join("SKILL.md");
            let archive_dir = packed.as_ref().and_then(|_| root.path.parent())
                .map(|p| p.to_string_lossy().into_owned());
            let content = match packed {
                Some(doc) => doc,
                None if skill_md.is_file() => match fs::read_to_string(&skill_md) {
                    Ok(c) => c,
                    Err(_) => continue,
                },
                None => continue,
            };
            let parsed = parse_skill_md(&content);
            let meta = read_meta_json(&dir);
            let folder_name = dir
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "unknown".to_string());

            let version = meta
                .as_ref()
                .and_then(|m| m.version.clone())
                .or_else(|| extract_version_from_folder(&folder_name));

            let slug = meta
                .as_ref()
                .and_then(|m| m.slug.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| strip_version_suffix(&folder_name));

            let display_name = parsed
                .name
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| slug.clone());

            let description = parsed
                .description
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| extract_fallback_summary(&parsed.body));

            let mut canonical_id = normalize_skill_id(&slug, &display_name);
            // Keep project variants separate from global copies and from other projects.
            let third_party = root.project.as_deref().is_some_and(|project| deep::is_vendor(project, &dir));
            if let Some(project) = &root.project {
                let scope = if root.deep { &dir } else { project };
                let prefix = if root.deep { "deep:" } else { "" };
                canonical_id = format!("project:{prefix}{}|{canonical_id}", normalize_path_key(scope));
            }

            let (is_link, link_target) = inspect_link(&dir);

            let mut github_repos = extract_github_repos_from_text(&content);
            if let Some(git_repo) = extract_github_repo_from_git_config(&dir) {
                if !github_repos.contains(&git_repo) {
                    github_repos.insert(0, git_repo);
                }
            }
            if let Some(m) = &meta {
                for extra in extract_github_repos_from_meta(m) {
                    if !github_repos.contains(&extra) {
                        github_repos.insert(0, extra);
                    }
                }
            }

            let install = SkillInstall {
                builtin: native || (dir.parent() == Some(root.path.as_path()) && croli.contains(&folder_name)),
                archive_dir,
                agent: root.agent.clone(),
                agent_key: root.agent_key.clone(),
                root_dir: root.path.to_string_lossy().to_string(),
                dir_path: dir.to_string_lossy().to_string(),
                skill_md_path: skill_md.to_string_lossy().to_string(),
                version: version.clone(),
                is_link,
                link_target,
                snapshot: install_snapshot(&dir),
            };

            *agent_count_map.entry(root.agent.clone()).or_insert(0) += 1;
            agent_roots_map
                .entry(root.agent.clone())
                .or_default()
                .insert(root.path.to_string_lossy().to_string());

            raw_skills.push(RawSkill {
                deep: root.deep,
                third_party,
                canonical_id,
                project_path: root.project.as_ref().map(|p| p.to_string_lossy().into_owned()),
                slug,
                name: display_name,
                description,
                version,
                install,
                markdown: content,
                github_repos,
            });
        }
    }

    let total_installs = raw_skills.len();
    let mut grouped: HashMap<String, SkillEntry> = HashMap::new();
    let mut versions = deep::Versions::default();
    for raw in &raw_skills {
        versions.add(&raw.name, &raw.slug, &raw.markdown, raw.project_path.is_none());
    }

    for raw in raw_skills {
        match grouped.get_mut(&raw.canonical_id) {
            Some(existing) => {
                if !existing.agents.contains(&raw.install.agent) {
                    existing.agents.push(raw.install.agent.clone());
                }
                // Prefer richer description / longer markdown / explicit version
                if raw.description.len() > existing.description.len() {
                    existing.needs_translation = needs_zh_translation(&raw.description);
                    existing.description_zh = store
                        .summary_zh_cache
                        .get(&text_fingerprint(&raw.description))
                        .cloned();
                    existing.description = raw.description;
                }
                if existing.version.is_none() && raw.version.is_some() {
                    existing.version = raw.version;
                }
                if raw.markdown.len() > existing.local_markdown.len() {
                    existing.local_markdown = raw.markdown;
                    existing.primary_path = raw.install.dir_path.clone();
                    existing.primary_skill_md = raw.install.skill_md_path.clone();
                }
                for repo in raw.github_repos {
                    if !existing.explicit_github_repos.contains(&repo) {
                        existing.explicit_github_repos.push(repo);
                    }
                }
                existing.installs.push(raw.install);
            }
            None => {
                let cached = store.github_cache.get(&raw.canonical_id);
                let cached_repo = store
                    .manual_bindings
                    .get(&raw.canonical_id)
                    .cloned()
                    .or_else(|| {
                        cached
                            .and_then(|c| c.primary.as_ref())
                            .map(|p| p.full_name.clone())
                    });
                let cached_stars = cached.and_then(|c| c.primary.as_ref()).map(|p| p.stars);
                let has_manual = store.manual_bindings.contains_key(&raw.canonical_id);

                let needs_tr = needs_zh_translation(&raw.description);
                let desc_zh = store
                    .summary_zh_cache
                    .get(&text_fingerprint(&raw.description))
                    .cloned();

                grouped.insert(
                    raw.canonical_id.clone(),
                    SkillEntry {
                        deep: raw.deep,
                        third_party: raw.third_party,
                        comparison: None,
                        id: raw.canonical_id,
                        project_path: raw.project_path,
                        slug: raw.slug,
                        name: raw.name,
                        description: raw.description,
                        description_zh: desc_zh,
                        needs_translation: needs_tr,
                        version: raw.version,
                        agents: vec![raw.install.agent.clone()],
                        primary_path: raw.install.dir_path.clone(),
                        primary_skill_md: raw.install.skill_md_path.clone(),
                        installs: vec![raw.install],
                        local_markdown: raw.markdown,
                        explicit_github_repos: raw.github_repos,
                        cached_github_repo: cached_repo,
                        cached_github_stars: cached_stars,
                        has_manual_binding: has_manual,
                    },
                );
            }
        }
    }

    let mut skills: Vec<SkillEntry> = grouped.into_values().collect();
    for s in &mut skills {
        s.comparison = versions.compare(s);
        s.agents.sort();
        s.installs.sort_by(|a, b| a.agent.cmp(&b.agent));
    }
    skills.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase())
        .then_with(|| a.project_path.cmp(&b.project_path))
        .then_with(|| a.id.cmp(&b.id)));

    let mut agent_stats: Vec<AgentStat> = agent_count_map
        .into_iter()
        .map(|(agent, count)| AgentStat {
            root_dirs: agent_roots_map
                .remove(&agent)
                .map(|s| s.into_iter().collect())
                .unwrap_or_default(),
            agent,
            count,
        })
        .collect();
    agent_stats.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.agent.cmp(&b.agent)));

    let total_unique = skills.len();

    ScanReport {
        deep_limited: false,
        skills,
        total_unique,
        total_installs,
        agent_stats,
        scanned_roots,
        scanned_at: now_epoch_secs(),
    }
}

fn collect_skill_dirs(dir: &Path, remaining: usize, follow_categories: bool) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return found;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let fname = entry.file_name().to_string_lossy().to_string();
        if (!follow_categories && fname != ".system" && deep::ignored(&fname)) ||
            fname.starts_with(".skill-island-tmp-") || fname == "node_modules" || fname == ".git" || fname == "target" || fname == "__pycache__" {
            continue;
        }
        if path.join("SKILL.md").is_file() {
            found.push(path);
        } else if remaining > 0 && (follow_categories ||
            fs::symlink_metadata(&path).is_ok_and(|m| !crate::deletion::is_link(&m))) {
            // Allow descending into .system or category folders (e.g., .codex/skills/.system/<skill>)
            found.extend(collect_skill_dirs(&path, remaining - 1, follow_categories));
        }
    }
    found
}

pub(crate) fn install_snapshot(path: &Path) -> Option<crate::models::InstallSnapshot> {
    let manifest = fs::metadata(path.join("SKILL.md")).ok()?;
    if !manifest.is_file() || path.to_str().is_none() {
        return None;
    }
    Some(crate::models::InstallSnapshot {
        resolved: fs::canonicalize(path).ok()?,
        created: fs::symlink_metadata(path).ok()?.created().ok(),
        manifest_modified: manifest.modified().ok()?,
    })
}

fn inspect_link(path: &Path) -> (bool, Option<String>) {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(_) => return (false, None),
    };
    let is_link = meta.file_type().is_symlink();
    #[cfg(windows)]
    let target = fs::read_link(path)
        .ok()
        .map(|p| p.to_string_lossy().trim_start_matches(r"\\?\").to_string());
    #[cfg(unix)]
    let target = is_link.then(|| {
        fs::canonicalize(path).or_else(|_| fs::read_link(path))
            .ok().map(|p| p.to_string_lossy().into_owned())
    }).flatten();
    (is_link || target.is_some(), target)
}

fn read_meta_json(dir: &Path) -> Option<MetaJson> {
    let meta_path = dir.join("_meta.json");
    let raw = fs::read_to_string(meta_path).ok()?;
    serde_json::from_str::<MetaJson>(&raw).ok()
}

fn extract_github_repos_from_meta(meta: &MetaJson) -> Vec<String> {
    let mut out = Vec::new();
    let mut inspect = |s: &str| {
        for r in extract_github_repos_from_text(s) {
            if !out.contains(&r) {
                out.push(r);
            }
        }
    };
    if let Some(r) = &meta.repo {
        inspect(r);
    }
    if let Some(h) = &meta.homepage {
        inspect(h);
    }
    if let Some(u) = &meta.url {
        inspect(u);
    }
    if let Some(val) = &meta.repository {
        if let Some(s) = val.as_str() {
            inspect(s);
        } else if let Some(u) = val.get("url").and_then(|v| v.as_str()) {
            inspect(u);
        }
    }
    out
}

fn extract_github_repo_from_git_config(dir: &Path) -> Option<String> {
    let cfg = dir.join(".git").join("config");
    let raw = fs::read_to_string(cfg).ok()?;
    extract_github_repos_from_text(&raw).into_iter().next()
}

pub fn parse_skill_md(content: &str) -> ParsedSkillMd {
    let cleaned = content.trim_start_matches('\u{feff}');
    let normalized = cleaned.replace("\r\n", "\n");
    if !normalized.starts_with("---\n") {
        return ParsedSkillMd {
            name: None,
            description: None,
            body: normalized,
        };
    }

    let rest = &normalized[4..];
    let Some(end_idx) = rest.find("\n---") else {
        return ParsedSkillMd {
            name: None,
            description: None,
            body: normalized,
        };
    };

    let yaml = &rest[..end_idx];
    let after = &rest[end_idx + 4..];
    let body = after.trim_start_matches('\n').to_string();

    let mut name: Option<String> = None;
    let mut description: Option<String> = None;

    let lines: Vec<&str> = yaml.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim_start();
        if let Some((k, v)) = trimmed.split_once(':') {
            let key = k.trim().to_lowercase();
            let val = v.trim();
            if key == "name" || key == "description" {
                let extracted = if val == "|" || val == ">" || val == "|-" || val == ">-" {
                    let mut buf = Vec::new();
                    i += 1;
                    while i < lines.len() {
                        let next_line = lines[i];
                        if next_line.starts_with(' ') || next_line.starts_with('\t') || next_line.trim().is_empty() {
                            buf.push(next_line.trim());
                            i += 1;
                        } else {
                            break;
                        }
                    }
                    let joined = buf.join(" ").trim().to_string();
                    if key == "name" {
                        name = Some(joined);
                    } else {
                        description = Some(joined);
                    }
                    continue;
                } else {
                    let mut val_str = unquote_yaml(val);
                    // Handle indented continuation lines for plain multiline scalars
                    while i + 1 < lines.len()
                        && (lines[i + 1].starts_with("  ") || lines[i + 1].starts_with('\t'))
                        && !lines[i + 1].trim_start().contains(':')
                    {
                        i += 1;
                        if !val_str.is_empty() {
                            val_str.push(' ');
                        }
                        val_str.push_str(lines[i].trim());
                    }
                    val_str
                };
                if key == "name" && !extracted.is_empty() {
                    name = Some(extracted);
                } else if key == "description" && !extracted.is_empty() {
                    description = Some(extracted);
                }
            }
        }
        i += 1;
    }

    ParsedSkillMd {
        name,
        description,
        body,
    }
}

fn unquote_yaml(s: &str) -> String {
    let t = s.trim();
    if (t.starts_with('"') && t.ends_with('"') && t.len() >= 2)
        || (t.starts_with('\'') && t.ends_with('\'') && t.len() >= 2)
    {
        t[1..t.len() - 1]
            .replace("\\\"", "\"")
            .replace("\\n", " ")
            .trim()
            .to_string()
    } else {
        t.to_string()
    }
}

fn extract_fallback_summary(body: &str) -> String {
    for line in body.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') || t.starts_with("```") || t.starts_with("---") {
            continue;
        }
        let clean = t.trim_start_matches(['-', '*', '>', ' ']).trim();
        if !clean.is_empty() {
            return clean.chars().take(180).collect();
        }
    }
    "暂无本地描述，点击右侧从 GitHub 检索详细注解".to_string()
}

pub fn extract_version_from_folder(folder: &str) -> Option<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"-v?(\d+\.\d+(?:\.\d+)?)$").unwrap());
    re.captures(folder).map(|c| c[1].to_string())
}

pub fn strip_version_suffix(folder: &str) -> String {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"-v?\d+\.\d+(?:\.\d+)?$").unwrap());
    re.replace(folder, "").to_string()
}

pub fn normalize_skill_id(slug: &str, name: &str) -> String {
    let base = if !slug.trim().is_empty() { slug } else { name };
    let stripped = strip_version_suffix(base.trim());
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in stripped.to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() || ('\u{4e00}'..='\u{9fff}').contains(&ch) {
            out.push(ch);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    let res = out.trim_matches('-').to_string();
    if res.is_empty() {
        "skill".to_string()
    } else {
        res
    }
}

pub fn extract_github_repos_from_text(text: &str) -> Vec<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"(?i)(?:https?://github\.com/|git@github\.com:)([A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+)")
            .unwrap()
    });
    let mut repos: Vec<String> = Vec::new();
    let ignored_owners = ["topics", "search", "explore", "marketplace", "settings", "orgs", "features", "pricing"];
    for cap in re.captures_iter(text) {
        let mut full = cap[1].trim_end_matches(['.', ',', ';', ')', ']', '"', '\'', '/']).to_string();
        if let Some(stripped) = full.strip_suffix(".git") {
            full = stripped.to_string();
        }
        let parts: Vec<&str> = full.split('/').collect();
        if parts.len() != 2 {
            continue;
        }
        if ignored_owners.contains(&parts[0].to_lowercase().as_str()) {
            continue;
        }
        if parts[1].eq_ignore_ascii_case("issues")
            || parts[1].eq_ignore_ascii_case("pull")
            || parts[1].eq_ignore_ascii_case("blob")
        {
            continue;
        }
        if !repos.iter().any(|r| r.eq_ignore_ascii_case(&full)) {
            repos.push(full);
        }
    }
    repos
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tolerates_incomplete_manifest_during_rescan() {
        assert_eq!(parse_skill_md("---").body, "---");
    }

    #[test]
    fn parses_single_and_multiline_frontmatter() {
        let md = "---\nname: brainstorming\ndescription: >-\n  Explore user intent\n  before building.\n---\n# Title\nBody";
        let parsed = parse_skill_md(md);
        assert_eq!(parsed.name.as_deref(), Some("brainstorming"));
        assert_eq!(
            parsed.description.as_deref(),
            Some("Explore user intent before building.")
        );
        assert!(parsed.body.starts_with("# Title"));
    }

    #[test]
    fn strips_version_and_normalizes_id() {
        assert_eq!(strip_version_suffix("1password-1.0.1"), "1password");
        assert_eq!(extract_version_from_folder("debug-pro-1.0.0").as_deref(), Some("1.0.0"));
        assert_eq!(normalize_skill_id("ui-ux-pro-max-0.1.0", "UI UX"), "ui-ux-pro-max");
        assert_eq!(normalize_skill_id("antigravity_guide", "Guide"), "antigravity-guide");
    }

    #[test]
    fn extracts_github_repos_cleanly() {
        let text = "See https://github.com/obra/superpowers.git and git@github.com:anthropics/skills.git or https://github.com/topics/ai";
        let repos = extract_github_repos_from_text(text);
        assert_eq!(repos, vec!["obra/superpowers", "anthropics/skills"]);
    }

    #[test]
    fn scans_local_machine_skills_without_panicking() {
        let mut index = DeepIndex::default();
        let report = scan_indexed(&StoreData::default(), &mut index, true);
        println!("Limited: {}, visited: {}", report.deep_limited, index.visited());
        for s in report.skills.iter().filter(|s|s.project_path.is_some()) {
            println!("Project: {} deep={} vendor={} {:?}", s.name, s.deep, s.third_party, s.comparison);
        }
        println!(
            "Local scan found {} unique skills across {} installs in {} roots:",
            report.total_unique,
            report.total_installs,
            report.scanned_roots.len()
        );
        for st in &report.agent_stats {
            println!("  - {}: {} skills", st.agent, st.count);
        }
        assert!(report.total_unique <= report.total_installs);
    }
}
