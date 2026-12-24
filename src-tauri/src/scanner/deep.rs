//! Session-local directory index. Directory timestamps invalidate listings, not file contents.
use super::{
    normalize_path_key, normalize_skill_id, text_fingerprint, workspaces::LAYOUTS, ScanRoot,
    SkillEntry,
};
use crate::deletion::is_link;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const MAX_DEPTH: usize = 10;
const MAX_DIRS: usize = 45_000;
const MAX_PER_PROJECT: usize = 6_000;

pub(super) fn ignored(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    let n = n.as_str();
    if n.starts_with('.') {
        return !LAYOUTS
            .iter()
            .any(|(layout, _, _)| layout.split('/').next() == Some(n));
    }
    n.starts_with('$')
        || n.ends_with("-cache")
        || n.starts_with("venv-")
        || matches!(
            n,
            "node_modules"
                | "bower_components"
                | "__pycache__"
                | "venv"
                | "virtualenv"
                | "site-packages"
                | "dist-packages"
                | "anaconda"
                | "anaconda3"
                | "miniconda3"
                | "env"
                | "envs"
                | "cache"
                | "caches"
                | "tmp"
                | "temp"
                | "tempfiles"
                | "target"
                | "build"
                | "dist"
                | "out"
                | "output"
                | "outputs"
                | "coverage"
                | "logs"
                | "backup"
                | "backups"
                | "skill-vet-files"
                | "codex-environment"
                | "shared-tool-environment"
                | "appdata"
                | "programdata"
                | "program files"
                | "program files (x86)"
                | "windows"
                | "system volume information"
                | "library"
                | "steamlibrary"
                | "applications"
                | "programs"
                | "trash"
                | "recycle"
                | "downloads"
        )
}

pub(super) fn is_vendor(project: &Path, dir: &Path) -> bool {
    dir.strip_prefix(project)
        .unwrap_or(dir)
        .components()
        .any(|part| {
            let n = part.as_os_str().to_string_lossy().to_ascii_lowercase();
            matches!(
                n.as_str(),
                "vendor"
                    | "vendored"
                    | "third-party"
                    | "third_party"
                    | "thirdparty"
                    | "external"
                    | "upstream"
                    | "deps"
            ) || n.ends_with("-source")
                || n.starts_with("upstream-")
        })
}

#[derive(Default)]
struct Listing {
    stamp: Option<SystemTime>,
    children: Vec<PathBuf>,
    manifest: bool,
    marker: bool,
    limited: bool,
}

fn listing(dir: &Path, stamp: Option<SystemTime>) -> Option<Listing> {
    let mut data = Listing {
        stamp,
        ..Listing::default()
    };
    let entries = fs::read_dir(dir).ok()?;
    for (i, entry) in entries.enumerate() {
        if i >= 20_000 {
            data.limited = true;
            break;
        }
        let Ok(entry) = entry else { continue };
        let name = entry.file_name();
        let lower = name.to_string_lossy().to_ascii_lowercase();
        let n = lower.as_str();
        if matches!(
            n,
            ".git"
                | ".zwork"
                | ".gitignore"
                | ".vscode"
                | ".idea"
                | "agents.md"
                | "claude.md"
                | "package.json"
                | "cargo.toml"
                | "pyproject.toml"
                | "requirements.txt"
                | "go.mod"
                | "tools"
                | "work"
                | "vendor"
                | "skills"
                | "scripts"
                | "src"
                | "skill.md"
        ) || LAYOUTS
            .iter()
            .any(|(layout, _, _)| layout.split('/').next() == Some(n))
        {
            data.marker = true;
        }
        if ignored(n) {
            continue;
        }
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_file() && n == "skill.md" {
            data.manifest = true;
        }
        if kind.is_dir() && !kind.is_symlink() {
            data.children.push(entry.path());
        }
    }
    data.children.sort();
    Some(data)
}

#[derive(Default)]
pub(crate) struct DeepIndex {
    cache: HashMap<PathBuf, Listing>,
    hits: Vec<ScanRoot>,
    pub(super) limited: bool,
}

impl DeepIndex {
    #[cfg(test)]
    pub(super) fn visited(&self) -> usize {
        self.cache.len()
    }
    pub(super) fn refresh(&mut self, projects: &[(PathBuf, bool)]) {
        self.hits.clear();
        self.limited = false;
        let mut previous = std::mem::take(&mut self.cache);
        let mut queue = VecDeque::new();
        let mut per_project = vec![0usize; projects.len()];
        for (idx, (p, _)) in projects.iter().enumerate() {
            if p.parent().is_none()
                || p.file_name().is_none_or(|n| ignored(&n.to_string_lossy()))
                || p.components().any(|part| {
                    matches!(
                        part.as_os_str()
                            .to_string_lossy()
                            .to_ascii_lowercase()
                            .as_str(),
                        "node_modules"
                            | "site-packages"
                            | ".git"
                            | ".venv"
                            | "__pycache__"
                            | "skill-vet-files"
                            | "codex-environment"
                    )
                })
            {
                continue;
            }
            queue.push_back((idx, p.clone(), 0usize));
        }
        let mut seen = HashSet::new();
        while let Some((idx, dir, depth)) = queue.pop_front() {
            if seen.len() >= MAX_DIRS {
                self.limited = true;
                break;
            }
            if per_project[idx] >= MAX_PER_PROJECT {
                self.limited = true;
                continue;
            }
            if !seen.insert(normalize_path_key(&dir)) {
                continue;
            }
            per_project[idx] += 1;
            let Ok(meta) = fs::symlink_metadata(&dir) else {
                continue;
            };
            if !meta.is_dir() || is_link(&meta) {
                continue;
            }
            let stamp = meta.modified().ok();
            let data = previous
                .remove(&dir)
                .filter(|old| stamp.is_some() && old.stamp == stamp)
                .or_else(|| listing(&dir, stamp));
            let Some(data) = data else { continue };
            let (project, indexed) = &projects[idx];
            let explore = depth > 0 || *indexed || data.marker;
            if explore && data.limited {
                self.limited = true;
            }
            if data.manifest {
                let (agent, key) = dir
                    .parent()
                    .and_then(|p| {
                        LAYOUTS
                            .iter()
                            .rev()
                            .find(|(layout, _, _)| p.ends_with(layout))
                    })
                    .map(|(_, a, k)| (*a, *k))
                    .unwrap_or(("项目目录", "workspace"));
                self.hits.push(ScanRoot {
                    deep: true,
                    project: Some(project.clone()),
                    path: dir.clone(),
                    agent: agent.into(),
                    agent_key: key.into(),
                });
            }
            if explore && depth < MAX_DEPTH && (!data.manifest || depth == 0) {
                for child in &data.children {
                    if queue.len() >= MAX_DIRS {
                        self.limited = true;
                        break;
                    }
                    queue.push_back((idx, child.clone(), depth + 1));
                }
            }
            self.cache.insert(dir, data);
        }
    }

    // An indexed result is never authorization to follow a changed path through a link.
    pub(super) fn append_valid(&self, roots: &mut Vec<ScanRoot>) {
        let custom = roots
            .iter()
            .position(|r| r.agent_key == "custom")
            .unwrap_or(roots.len());
        let valid = self.hits.iter().filter(|r| {
            let Some(project) = r.project.as_deref() else {
                return false;
            };
            let path = &r.path;
            path.starts_with(project)
                && path
                    .ancestors()
                    .take_while(|p| p.starts_with(project))
                    .all(|p| fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && !is_link(&m)))
                && fs::symlink_metadata(path.join("SKILL.md"))
                    .is_ok_and(|m| m.is_file() && !is_link(&m) && m.len() <= 2 * 1024 * 1024)
        });
        roots.splice(custom..custom, valid.cloned());
    }
}

#[derive(Default)]
pub(super) struct Versions {
    by_name: HashMap<String, HashSet<(bool, String)>>,
}

fn fingerprint(doc: &str) -> String {
    text_fingerprint(
        doc.trim_start_matches('\u{feff}')
            .trim()
            .replace("\r\n", "\n")
            .as_str(),
    )
}

impl Versions {
    pub(super) fn add(&mut self, name: &str, slug: &str, doc: &str, global: bool) {
        let id = fingerprint(doc);
        for key in [
            format!("name:{}", name.trim().to_lowercase()),
            format!("slug:{}", normalize_skill_id(slug, name)),
        ] {
            self.by_name
                .entry(key)
                .or_default()
                .insert((global, id.clone()));
        }
    }
    pub(super) fn compare(&self, skill: &SkillEntry) -> Option<String> {
        let id = fingerprint(&skill.local_markdown);
        let mut same = false;
        let mut diff = false;
        let mut global = false;
        let mut project_diff = false;
        for key in [
            format!("name:{}", skill.name.trim().to_lowercase()),
            format!("slug:{}", normalize_skill_id(&skill.slug, &skill.name)),
        ] {
            for (is_global, hash) in self.by_name.get(&key).into_iter().flatten() {
                if *is_global {
                    global = true;
                    same |= hash == &id;
                    diff |= hash != &id;
                } else {
                    project_diff |= hash != &id;
                }
            }
        }
        let status = if skill.project_path.is_none() {
            if diff {
                "全局多版本"
            } else if project_diff {
                "项目文档不同"
            } else {
                return None;
            }
        } else if global && same && diff {
            "部分全局文档相同"
        } else if same {
            "与全局相同"
        } else if diff {
            "与全局不同"
        } else if project_diff {
            "项目文档不同"
        } else {
            return None;
        };
        Some(status.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{deletion, models::StoreData, scanner};

    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let n = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            // The development environment puts TEMP inside an excluded tool cache.
            let path = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("target")
                .join(format!("island-deep-{}-{n}", std::process::id()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
        fn put(&self, path: &str, body: &str) {
            let dir = self.0.join(path);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("SKILL.md"), body).unwrap();
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn filters_noise_and_finds_nested_sources_without_duplicates() {
        let f = Temp::new();
        for name in [
            "node_modules",
            "venv",
            ".venv-train",
            "__pycache__",
            ".cache",
            "tmp",
            "target",
            "site-packages",
            "skill-vet-files",
            ".git",
        ] {
            f.put(&format!("work/{name}/skip"), "skip");
        }
        f.put("tools/demo", "demo");
        f.put("work/source/example", "example");
        f.put("vendor/dep/.claude/skills/third", "third");
        f.put("skills/standard", "standard");
        let mut index = DeepIndex::default();
        index.refresh(&[(f.0.clone(), false)]);
        assert!(!index.limited);
        let mut roots = scanner::workspaces::skill_roots(&f.0);
        index.append_valid(&mut roots);
        let report = scanner::scan_roots(&StoreData::default(), &roots);
        assert_eq!(report.total_installs, 4);
        assert_eq!(report.skills.iter().filter(|s| s.deep).count(), 3);
        let third = report.skills.iter().find(|s| s.third_party).unwrap();
        assert_eq!(third.slug, "third");
        assert_eq!(third.agents, ["Claude"]);
        let (deleted, failed) =
            deletion::delete_selected(third, &report, vec![third.primary_path.clone()], false);
        assert!(
            deleted.is_empty() && !failed.is_empty() && Path::new(&third.primary_skill_md).exists()
        );
    }

    #[test]
    fn detects_edits_additions_and_removals_in_cached_directories() {
        let f = Temp::new();
        let project = f.0.join("demo-project");
        f.put(".agents/skills/example", "original\n");
        f.put("demo-project/plugin/example", "original\r\n");
        let mut index = DeepIndex::default();
        let mut scan = || {
            index.refresh(&[(project.clone(), true)]);
            let mut roots = scanner::known_roots(&f.0);
            index.append_valid(&mut roots);
            scanner::scan_roots(&StoreData::default(), &roots)
        };
        let before = scan();
        assert_eq!(
            before
                .skills
                .iter()
                .find(|s| s.deep)
                .unwrap()
                .comparison
                .as_deref(),
            Some("与全局相同")
        );
        f.put("demo-project/plugin/example", "changed");
        f.put("demo-project/plugin/another", "another");
        let after = scan();
        assert_eq!(after.total_installs, 3);
        assert_eq!(
            after
                .skills
                .iter()
                .find(|s| s.deep && s.slug == "example")
                .unwrap()
                .comparison
                .as_deref(),
            Some("与全局不同")
        );
        fs::remove_file(project.join("plugin/example/SKILL.md")).unwrap();
        assert_eq!(scan().total_installs, 2);
    }
}
