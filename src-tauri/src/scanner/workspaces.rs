//! Only read project indexes and known Skill directories. Never crawl an entire disk.
use super::{normalize_path_key, ScanRoot};
use crate::deletion::is_link;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

pub(super) const LAYOUTS: &[(&str, &str, &str)] = &[
    ("skills", "项目目录", "workspace"),
    (".agents/skills", "Agents", "agents"),
    (".agent/skills", "Antigravity", "antigravity"),
    (".claude/skills", "Claude", "claude"),
    (".codex/skills", "Codex", "codex"),
    (".cursor/skills", "Cursor", "cursor"),
    (".gemini/skills", "Gemini", "gemini"),
    (".gemini/antigravity/skills", "Antigravity", "antigravity"),
    (".antigravity/skills", "Antigravity", "antigravity"),
    (".qoder/skills", "Qoder", "qoder"),
    (".opencode/skills", "OpenCode", "opencode"),
    (".trae/skills", "Trae", "trae"),
    (".windsurf/skills", "Windsurf", "windsurf"),
    (".workbuddy/skills", "WorkBuddy", "workbuddy"),
    (".workbuddy-ai/skills", "WorkBuddy", "workbuddy"),
    (".openclaw/skills", "OpenClaw", "openclaw"),
    (".github/skills", "Copilot", "copilot"),
];

fn real_directory(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && !is_link(&m))
}

pub(crate) fn skill_roots(project: &Path) -> Vec<ScanRoot> {
    LAYOUTS
        .iter()
        .filter_map(|&(layout, agent, key)| {
            let mut path = project.to_owned();
            for part in layout.split('/') {
                path.push(part);
                if !real_directory(&path) {
                    return None;
                }
            }
            Some(ScanRoot {
                deep: false,
                path,
                agent: agent.into(),
                agent_key: key.into(),
                project: Some(project.to_owned()),
            })
        })
        .collect()
}

fn config(path: &Path) -> Option<String> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || is_link(&meta) || meta.len() > 8 * 1024 * 1024 {
        return None;
    }
    fs::read_to_string(path).ok()
}

fn json(path: &Path) -> Option<Value> {
    serde_json::from_str(config(path)?.trim_start_matches('\u{feff}')).ok()
}

fn local_path(raw: &str) -> Option<PathBuf> {
    let path = if raw.starts_with("file:") {
        let url = reqwest::Url::parse(raw).ok()?;
        if url.host_str().is_some_and(|h| h != "localhost") {
            return None;
        }
        url.to_file_path().ok()?
    } else {
        PathBuf::from(raw)
    };
    // Exclude network shares, remote editor sessions, and filesystem roots.
    #[cfg(windows)]
    if !matches!(path.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), std::path::Prefix::Disk(_)))
    {
        return None;
    }
    if !path.is_absolute()
        || path.parent().is_none()
        || path.components().any(|c| matches!(c, Component::ParentDir))
    {
        return None;
    }
    Some(path.components().collect())
}

#[derive(Default)]
struct Workspaces(BTreeMap<String, PathBuf>);

impl Workspaces {
    fn custom(&mut self, path: &Path) {
        self.add(path);
        // Prefer the longest suffix so /repo/.claude/skills belongs to /repo.
        let depth = LAYOUTS
            .iter()
            .filter(|(layout, _, _)| path.ends_with(layout))
            .map(|(layout, _, _)| Path::new(layout).components().count())
            .max();
        if let Some(project) = depth.and_then(|n| path.ancestors().nth(n)) {
            if !project
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with('.'))
            {
                self.add(project);
            }
        }
    }

    fn add(&mut self, p: &Path) {
        if let Some(path) = p.to_str().and_then(local_path) {
            self.0.entry(normalize_path_key(&path)).or_insert(path);
        }
    }

    fn record(&mut self, raw: &str) {
        let Some(p) = local_path(raw) else { return };
        if p.extension().is_some_and(|ext| ext == "code-workspace") {
            if let Some(doc) = json(&p) {
                for folder in doc["folders"].as_array().into_iter().flatten() {
                    if let Some(rel) = folder["path"].as_str() {
                        if let Some(base) = p.parent() {
                            self.add(&base.join(rel));
                        }
                    } else if let Some(uri) = folder["uri"].as_str() {
                        self.add(Path::new(uri));
                    }
                }
            }
        } else {
            self.add(&p);
        }
    }

    fn agent_indexes(&mut self, home: &Path, codex: &Path) {
        if let Some(doc) = json(&codex.join(".codex-global-state.json")) {
            for (key, roots) in doc.as_object().into_iter().flatten() {
                if key.split(':').any(|k| {
                    matches!(
                        k,
                        "electron-saved-workspace-roots"
                            | "active-workspace-roots"
                            | "workspace-roots"
                    )
                }) {
                    for raw in roots
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                    {
                        self.record(raw);
                    }
                }
            }
        }
        if let Some(settings) =
            config(&codex.join("config.toml")).and_then(|s| s.parse::<toml::Table>().ok())
        {
            if let Some(t) = settings.get("projects").and_then(toml::Value::as_table) {
                for (path, info) in t {
                    if info.get("trust_level").and_then(toml::Value::as_str) != Some("untrusted") {
                        self.record(path);
                    }
                }
            }
        }
        for file in [
            ".claude.json",
            ".gemini/projects.json",
            ".gemini/trustedFolders.json",
        ] {
            let Some(doc) = json(&home.join(file)) else {
                continue;
            };
            let entries = if file.ends_with("trustedFolders.json") {
                &doc
            } else {
                &doc["projects"]
            };
            for (key, value) in entries.as_object().into_iter().flatten() {
                if value.as_str() != Some("DO_NOT_TRUST") {
                    self.record(key);
                }
            }
        }
    }

    fn editor_indexes(&mut self, config_dir: &Path) {
        for app in [
            "Code",
            "Code - Insiders",
            "Cursor",
            "Antigravity",
            "Antigravity IDE",
            "Windsurf",
            "Qoder",
            "Trae",
            "Trae CN",
            "WorkBuddy AI",
        ] {
            let user = config_dir.join(app).join("User");
            if let Some(doc) = json(&user.join("globalStorage/storage.json")) {
                for entry in doc["backupWorkspaces"]["folders"]
                    .as_array()
                    .into_iter()
                    .flatten()
                {
                    if let Some(path) = entry["folderUri"].as_str() {
                        self.record(path);
                    }
                }
                if let Some(paths) = doc["profileAssociations"]["workspaces"].as_object() {
                    for key in paths.keys() {
                        self.record(key);
                    }
                }
            }
            let Ok(dirs) = fs::read_dir(user.join("workspaceStorage")) else {
                continue;
            };
            for dir in dirs.flatten().take(1024) {
                if !real_directory(&dir.path()) {
                    continue;
                }
                if let Some(doc) = json(&dir.path().join("workspace.json")) {
                    for key in ["folder", "workspace"] {
                        if let Some(raw) = doc[key].as_str() {
                            self.record(raw);
                        }
                    }
                }
            }
        }
    }

    // Probe only the known Skill layouts under immediate children, even for non-Git projects.
    fn children(&mut self, parent: &Path) {
        if !real_directory(parent) {
            return;
        }
        let Ok(entries) = fs::read_dir(parent) else {
            return;
        };
        for entry in entries.flatten().take(512) {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with('.')
                || name.starts_with('$')
                || matches!(
                    name.as_ref(),
                    "node_modules"
                        | "target"
                        | "Windows"
                        | "Users"
                        | "Program Files"
                        | "Program Files (x86)"
                        | "ProgramData"
                        | "System Volume Information"
                )
            {
                continue;
            }
            let p = entry.path();
            if !real_directory(&p) {
                continue;
            }
            self.add(&p);
        }
    }
}

#[cfg(windows)]
fn fixed_drives() -> Vec<PathBuf> {
    use windows::core::HSTRING;
    use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    // SAFETY: GetLogicalDrives takes no pointers. HSTRING owns each drive root.
    let drives = unsafe { GetLogicalDrives() };
    (0..26)
        .filter(|n| drives & (1 << n) != 0)
        .filter_map(|n| {
            let root = format!("{}:\\", (b'A' + n) as char);
            (unsafe { GetDriveTypeW(&HSTRING::from(&root)) } == 3).then(|| PathBuf::from(root))
        })
        .collect()
}

pub(super) fn discover(home: &Path, custom: &[PathBuf]) -> Vec<(PathBuf, bool)> {
    let mut ws = Workspaces::default();
    let codex = std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(".codex"));
    ws.agent_indexes(home, &codex);
    if let Some(cfg) = dirs::config_dir() {
        ws.editor_indexes(&cfg);
    }
    for p in custom {
        ws.custom(p);
    }
    for folder in [
        "Projects",
        "projects",
        "Developer",
        "Code",
        "workspace",
        "repos",
        "src",
    ] {
        ws.children(&home.join(folder));
    }
    let mut indexed: std::collections::BTreeSet<_> = ws.0.keys().cloned().collect();
    for dir in [dirs::desktop_dir(), dirs::document_dir()]
        .into_iter()
        .flatten()
    {
        ws.children(&dir);
    }
    ws.children(home);
    #[cfg(windows)]
    for drive in fixed_drives() {
        ws.children(&drive);
        for folder in ["Projects", "workspace", "Code", "repos"] {
            let mut group = Workspaces::default();
            group.children(&drive.join(folder));
            indexed.extend(group.0.keys().cloned());
            ws.0.extend(group.0);
        }
    }
    let home_key = normalize_path_key(home);
    ws.0.into_iter()
        .filter_map(|(key, p)| {
            (key != home_key && real_directory(&p)).then_some((p, indexed.contains(&key)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn custom_skill_directories_resolve_to_their_project() {
        let project = std::env::temp_dir().join("example");
        for (layout, _, _) in LAYOUTS {
            let mut ws = Workspaces::default();
            ws.custom(&project.join(layout));
            assert!(ws.0.contains_key(&normalize_path_key(&project)), "{layout}");
        }
    }

    #[test]
    fn reads_local_agent_and_editor_indexes_without_duplicate_projects() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let home = std::env::temp_dir().join(format!("workspace-{}-{nonce}", std::process::id()));
        let codex = home.join(".codex");
        let storage = home.join("Cursor/User/workspaceStorage/1");
        let gemini = home.join(".gemini");
        for dir in [&storage, &gemini, &codex] {
            fs::create_dir_all(dir).unwrap();
        }
        let a = home.join("项目 A");
        let b = home.join("second");
        let c = home.join("third");
        let d = home.join("fourth");
        let e = home.join("fifth");
        let f = home.join("sixth");
        fs::write(
            codex.join(".codex-global-state.json"),
            json!({"local:active-workspace-roots":[a,a,"ssh://remote/project"]}).to_string(),
        )
        .unwrap();
        fs::write(
            codex.join("config.toml"),
            format!("[projects.'{}']\ntrust_level='trusted'", b.display()),
        )
        .unwrap();
        fs::write(
            home.join(".claude.json"),
            json!({"projects":{(c.to_str().unwrap()):{}}}).to_string(),
        )
        .unwrap();
        fs::write(
            gemini.join("projects.json"),
            json!({"projects":{(d.to_str().unwrap()):"id"}}).to_string(),
        )
        .unwrap();
        fs::write(gemini.join("trustedFolders.json"), "malformed").unwrap();
        let workspace = home.join("demo.code-workspace");
        fs::write(
            &workspace,
            json!({"folders":[{"path":"sixth"}]}).to_string(),
        )
        .unwrap();
        let uri = |p: &Path| reqwest::Url::from_directory_path(p).unwrap().to_string();
        fs::write(
            storage.join("workspace.json"),
            json!({"folder":uri(&e),"workspace":workspace}).to_string(),
        )
        .unwrap();
        let mut ws = Workspaces::default();
        ws.agent_indexes(&home, &codex);
        ws.editor_indexes(&home);
        ws.record(&uri(&a));
        ws.record("file://remote/share/folder");
        assert_eq!(ws.0.len(), 6);
        for p in [a, b, c, d, e, f] {
            assert!(ws.0.contains_key(&normalize_path_key(&p)));
        }
        fs::remove_dir_all(home).unwrap();
    }
}
