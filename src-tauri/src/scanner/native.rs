//! Application-owned skills. These roots never become installation targets.
use super::ScanRoot;
use crate::deletion::is_link;
use semver::Version;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

mod asar;
#[cfg(test)]
mod tests;

const APPS: &[(&str, &str, &str)] = &[
    ("WorkBuddy", "workbuddy-builtin", "WorkBuddyAI"),
    ("DSH", "dsh-builtin", "DeepSeek Harness"),
    ("Croli", "croli-builtin", "Croli"),
    ("Grok", "grok-builtin", "Grok Bot"),
];

pub(super) fn builtin(key: &str) -> bool {
    APPS.iter().any(|(_, k, _)| *k == key)
}

fn directory(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && !is_link(&m))
}

fn small_text(path: &Path) -> Option<String> {
    let m = fs::symlink_metadata(path).ok()?;
    if !m.is_file() || is_link(&m) || m.len() > 1024 * 1024 {
        return None;
    }
    fs::read_to_string(path).ok()
}

pub(super) fn croli_manifest(root: &ScanRoot) -> BTreeSet<String> {
    if root.agent_key != "croli" || root.project.is_some() {
        return BTreeSet::new();
    }
    small_text(&root.path.join(".manifest.json"))
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|doc| Some(doc.get("experts")?.as_object()?.keys().cloned().collect()))
        .unwrap_or_default()
}

#[cfg(windows)]
fn registered() -> Vec<(String, PathBuf)> {
    use winreg::{
        enums::{
            HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY,
        },
        RegKey,
    };
    let mut out = Vec::new();
    for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        for view in [KEY_WOW64_64KEY, KEY_WOW64_32KEY] {
            let Ok(list) = RegKey::predef(hive).open_subkey_with_flags(
                r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
                KEY_READ | view,
            ) else {
                continue;
            };
            for name in list.enum_keys().flatten() {
                let Ok(app) = list.open_subkey_with_flags(name, KEY_READ | view) else {
                    continue;
                };
                let Ok(display) = app.get_value::<String, _>("DisplayName") else {
                    continue;
                };
                let Some((_, key, _)) = APPS.iter().find(|(_, _, product)| {
                    let label = if *product == "WorkBuddyAI" {
                        "WorkBuddy AI"
                    } else {
                        product
                    };
                    display == label
                        || display.starts_with(&format!("{label} "))
                        || display == *product
                }) else {
                    continue;
                };
                // WorkBuddy registers only DisplayIcon, including a trailing icon index.
                let location = app
                    .get_value::<String, _>("InstallLocation")
                    .ok()
                    .map(|s| PathBuf::from(s.trim().trim_matches('"')))
                    .filter(|p| local_install(p));
                let dir = location.or_else(|| {
                    let icon = app.get_value::<String, _>("DisplayIcon").ok()?;
                    let path = icon
                        .rsplit_once(',')
                        .filter(|(_, i)| i.trim().parse::<i32>().is_ok())
                        .map_or(icon.as_str(), |(p, _)| p);
                    Some(
                        Path::new(path.trim().trim_matches('"'))
                            .parent()?
                            .to_path_buf(),
                    )
                });
                if let Some(dir) = dir.filter(|p| local_install(p)) {
                    out.push((key.to_string(), dir));
                }
            }
        }
    }
    out
}

#[cfg(windows)]
fn local_install(p: &Path) -> bool {
    use std::path::{Component, Prefix};
    p.is_absolute()
        && p.parent().is_some()
        && matches!(p.components().next(),Some(Component::Prefix(c)) if matches!(c.kind(),Prefix::Disk(_)))
        && !p.components().any(|c| c == Component::ParentDir)
}

fn installations() -> Vec<(String, PathBuf)> {
    #[cfg(windows)]
    let mut out = registered();
    #[cfg(not(windows))]
    let mut out = Vec::new();
    for &(_, key, product) in APPS {
        #[cfg(windows)]
        for base in [
            dirs::data_local_dir().map(|p| p.join("Programs")),
            std::env::var_os("ProgramFiles").map(PathBuf::from),
            std::env::var_os("ProgramFiles(x86)").map(PathBuf::from),
        ]
        .into_iter()
        .flatten()
        {
            out.push((key.into(), base.join(product)));
        }
        #[cfg(target_os = "macos")]
        for base in [
            Some(PathBuf::from("/Applications")),
            dirs::home_dir().map(|p| p.join("Applications")),
        ]
        .into_iter()
        .flatten()
        {
            out.push((key.into(), base.join(format!("{product}.app/Contents"))));
            if product == "WorkBuddyAI" {
                out.push((key.into(), base.join("WorkBuddy AI.app/Contents")));
            }
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        for dir in [
            product.to_string(),
            product.to_lowercase().replace(' ', "-"),
        ] {
            out.push((key.into(), Path::new("/opt").join(dir)));
        }
    }
    out
}

#[cfg(target_os = "macos")]
const RESOURCES: &str = "Resources";
#[cfg(not(target_os = "macos"))]
const RESOURCES: &str = "resources";

fn resources(app: &Path) -> Option<PathBuf> {
    if !directory(app) {
        return None;
    }
    let versions = app.join("versions");
    if directory(&versions) {
        // A staged update can have a higher version than the one in use.
        let active = small_text(&app.join("activation.record")).and_then(|s| {
            let mut lines = s.lines();
            if lines.next()? != "WB-ACTIVATION-1" {
                return None;
            }
            Version::parse(lines.nth(2)?).ok()
        });
        let best = fs::read_dir(versions)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let v = Version::parse(e.file_name().to_str()?).ok()?;
                let dir = e.path().join(RESOURCES);
                (directory(&e.path()) && directory(&dir)).then_some((
                    active.as_ref() == Some(&v),
                    v,
                    dir,
                ))
            })
            .max();
        if let Some((_, _, dir)) = best {
            return Some(dir);
        }
    }
    let direct = app.join(RESOURCES);
    directory(&direct).then_some(direct)
}

// Only probe known layouts, never plugin marketplaces, templates or arbitrary dependencies.
fn layouts(key: &str) -> impl Iterator<Item = &'static str> {
    let extra: &[&str] = match key {
        "workbuddy-builtin" => &[
            "resources/plugins/workbuddy-builtin/skills",
            "resources/plugins/workbuddy-builtin/builtin-plugins/*/skills",
            "plugins/workbuddy-builtin/skills",
            "plugins/workbuddy-builtin/builtin-plugins/*/skills",
        ],
        "dsh-builtin" => &[
            "dsh/node_modules/@deepseek-ai/dsh-*/skills",
            "dsh/node_modules/@deepseek-ai/dsh-*/assets",
        ],
        _ => &[],
    };
    [
        "skills",
        "builtin/skills",
        "resources/skills",
        "resources/builtin/skills",
    ]
    .into_iter()
    .chain(extra.iter().copied())
}

fn expand(base: &Path, pattern: &str) -> Vec<PathBuf> {
    let mut dirs = vec![base.to_owned()];
    for part in pattern.split('/') {
        if let Some(prefix) = part.strip_suffix('*') {
            dirs = dirs
                .into_iter()
                .flat_map(|dir| fs::read_dir(dir).into_iter().flatten().flatten())
                .filter(|e| e.file_name().to_string_lossy().starts_with(prefix))
                .map(|e| e.path())
                .filter(|p| directory(p))
                .collect();
        } else {
            dirs = dirs
                .into_iter()
                .map(|d| d.join(part))
                .filter(|p| directory(p))
                .collect();
        }
        if dirs.is_empty() {
            break;
        }
    }
    dirs
}

fn append(roots: &mut Vec<ScanRoot>, agent: &str, key: &str, res: &Path) {
    let mut push = |path| {
        roots.push(ScanRoot {
            deep: false,
            agent: agent.into(),
            agent_key: key.into(),
            path,
            project: None,
        })
    };
    for base in [res.to_owned(), res.join("app.asar.unpacked")] {
        if directory(&base) {
            for layout in layouts(key) {
                for path in expand(&base, layout) {
                    push(path)
                }
            }
        }
    }
    let archive = res.join("app.asar");
    if fs::symlink_metadata(&archive).is_ok_and(|m| m.is_file() && !is_link(&m)) {
        push(archive);
    }
}

pub(super) fn discover() -> Vec<ScanRoot> {
    let mut roots = Vec::new();
    let mut seen = BTreeSet::new();
    for (key, path) in installations() {
        if !seen.insert(super::normalize_path_key(&path)) {
            continue;
        }
        let Some((agent, _, _)) = APPS.iter().find(|(_, k, _)| *k == key) else {
            continue;
        };
        if let Some(res) = resources(&path) {
            append(&mut roots, agent, &key, &res);
        }
    }
    roots
}

pub(super) fn packed(root: &ScanRoot) -> Vec<(PathBuf, Option<String>)> {
    asar::read(&root.path, &root.agent_key).unwrap_or_default()
}
