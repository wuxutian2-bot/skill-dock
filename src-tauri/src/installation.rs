use crate::{
    deletion::is_link,
    models::{ScanReport, SkillEntry, SkillInstall},
    scanner::{self, ScanRoot},
    AppState,
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::State;

#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Mode {
    Copy,
    Link,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Target {
    key: String,
    label: String,
    path: PathBuf,
    blocked: Option<String>,
    new_root: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Options {
    targets: Vec<Target>,
    warnings: Vec<String>,
    link_blocked: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Outcome {
    installed: Vec<PathBuf>,
    failed: Vec<String>,
    report: ScanReport,
}

fn source<'a>(skill: &'a SkillEntry, dir: &str) -> Result<&'a SkillInstall, String> {
    if skill.deep && skill.project_path.as_deref() == Some(dir) {
        return Err("此 SKILL.md 位于项目根目录，不能将整个项目安装到 Agent".into());
    }
    let src = skill
        .installs
        .iter()
        .find(|i| i.dir_path == dir)
        .ok_or("请选择此 Skill 已扫描的来源")?;
    if src.archive_dir.is_some() {
        return Err("应用包内的 Skill 仅供预览，不能直接安装".into());
    }
    let path = Path::new(dir);
    if src.snapshot.is_none() || scanner::install_snapshot(path) != src.snapshot {
        return Err("来源已变化，请重新扫描再安装".into());
    }
    Ok(src)
}

// Only the backend selects root paths. Never write into a built-in, plugin or custom scan root.
fn targets(
    home: &Path,
    report: &ScanReport,
    skill: &SkillEntry,
    src: &SkillInstall,
) -> Result<Vec<Target>, String> {
    let folder = Path::new(&src.dir_path).file_name().ok_or("来源目录无效")?;
    if folder.to_string_lossy().starts_with('.') {
        return Err("不能将隐藏目录作为 Skill 安装".into());
    }
    let origin = &src.snapshot.as_ref().ok_or("来源不可用")?.resolved;
    let global_id = scanner::normalize_skill_id(&skill.slug, &skill.name);
    let mut out = Vec::new();
    for root in scanner::known_roots(home) {
        let key = root.agent_key.as_str();
        if matches!(key, "antigravity-builtin" | "codex" | "cc-switch") {
            continue;
        }
        if !matches!(
            key,
            "agents" | "claude" | "cursor" | "qoder" | "antigravity"
        ) && !root.path.is_dir()
        {
            continue;
        }
        let dest = root.path.join(folder);
        let existing = report
            .skills
            .iter()
            .filter(|other| other.project_path.is_none() &&
                (other.id == global_id || other.name.eq_ignore_ascii_case(&skill.name)))
            .flat_map(|other| &other.installs)
            .find(|i| {
                Path::new(&i.root_dir) == root.path || (key == "agents" && i.agent_key == "codex")
            });
        let blocked = if let Some(inst) = existing {
            Some(
                if inst.dir_path == src.dir_path {
                    "当前来源"
                } else if inst.is_link {
                    "已有链接"
                } else if key == "agents" && inst.agent_key == "agents" {
                    "共享目录已有"
                } else {
                    "已有同名 Skill"
                }
                .to_string(),
            )
        } else if let Err(e) = validate_root(home, &root, origin) {
            Some(e)
        } else if fs::symlink_metadata(&dest).is_ok() {
            Some("目标已存在，不覆盖".into())
        } else {
            None
        };
        out.push(Target {
            label: if key == "agents" {
                "Codex · Agents 共享".into()
            } else {
                root.agent
            },
            key: root.agent_key,
            path: existing.map(|i| PathBuf::from(&i.dir_path)).unwrap_or(dest),
            blocked,
            new_root: !root.path.exists(),
        });
    }
    Ok(out)
}

fn validate_root(home: &Path, root: &ScanRoot, source: &Path) -> Result<(), String> {
    let mut current = home.to_path_buf();
    for part in root
        .path
        .strip_prefix(home)
        .map_err(|_| "目录超出用户范围")?
    {
        current.push(part);
        match fs::symlink_metadata(&current) {
            Ok(m) if !m.is_dir() || is_link(&m) => return Err("目标包含链接或非目录".into()),
            Ok(_) => {
                let resolved = fs::canonicalize(&current).map_err(|_| "无法核对目录")?;
                if resolved.starts_with(source) {
                    return Err("目标位于来源内".into());
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => break,
            Err(_) => return Err("无法读取目录".into()),
        }
    }
    Ok(())
}

#[derive(Default)]
struct Contents {
    files: Vec<PathBuf>,
    dirs: Vec<PathBuf>,
    omitted: usize,
    private: bool,
}

fn inspect(dir: &Path, rel: &Path, out: &mut Contents) -> Result<(), String> {
    for entry in fs::read_dir(dir.join(rel)).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if matches!(
            name.as_str(),
            ".git" | ".venv" | "node_modules" | "__pycache__" | ".pytest_cache"
        ) {
            out.omitted += 1;
            continue;
        }
        if name == ".env"
            || name.starts_with(".env.")
            || matches!(
                name.as_str(),
                "credentials.json"
                    | "secrets.json"
                    | "auth.json"
                    | ".npmrc"
                    | ".netrc"
                    | "id_rsa"
                    | "id_ed25519"
            )
            || [".key", ".pem", ".p12", ".pfx"]
                .iter()
                .any(|ext| name.ends_with(ext))
        {
            out.private = true;
            out.omitted += 1;
            continue;
        }
        let relative = rel.join(entry.file_name());
        let meta = fs::symlink_metadata(entry.path()).map_err(|e| e.to_string())?;
        if is_link(&meta) || (!meta.is_file() && !meta.is_dir()) {
            return Err(format!(
                "包含嵌套链接或特殊文件，已停止：{}",
                relative.display()
            ));
        }
        if meta.is_dir() {
            out.dirs.push(relative.clone());
            inspect(dir, &relative, out)?;
        } else {
            out.files.push(relative);
        }
    }
    Ok(())
}

fn contents(src: &SkillInstall) -> Result<(Contents, Vec<String>), String> {
    let dir = Path::new(&src.dir_path);
    let mut items = Contents::default();
    inspect(dir, Path::new(""), &mut items)?;
    let body = fs::read_to_string(dir.join("SKILL.md")).map_err(|e| e.to_string())?;
    let parsed = scanner::parse_skill_md(&body);
    if parsed.name.as_deref().is_none_or(|s| s.trim().is_empty())
        || parsed
            .description
            .as_deref()
            .is_none_or(|s| s.trim().is_empty())
    {
        return Err("SKILL.md 缺少 name 或 description，无法确认是可移植的 Skill".into());
    }
    let mut warnings = Vec::new();
    if src.builtin || src.agent_key.contains("builtin")
        || src.agent_key.contains("plugin")
        || dir.components().any(|p| p.as_os_str() == ".system")
    {
        warnings.push("仅迁移 Skill 文件，不迁移原生插件、工具权限或 MCP 配置。".into());
    }
    if items
        .files
        .iter()
        .any(|p| p.extension().is_some_and(|v| v == "py"))
    {
        warnings.push("包含 Python 脚本，请另行配置运行环境。".into());
    }
    if items.files.iter().any(|p| p.ends_with("package.json")) {
        warnings.push("包含 Node.js 项目，依赖需另行安装。".into());
    }
    if items.omitted > 0 {
        warnings.push(format!(
            "复制会跳过 {} 项本地配置、凭据或依赖目录。",
            items.omitted
        ));
    }
    if items.private {
        warnings.push("含敏感配置文件，已禁用共享链接。".into());
    }
    Ok((items, warnings))
}

#[cfg(windows)]
fn link_directory(from: &Path, to: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let source = from.to_str().ok_or("链接来源路径无效")?;
    let source = source.strip_prefix(r"\\?\").unwrap_or(source);
    if source.as_bytes().get(1) != Some(&b':') {
        return Err("共享链接仅支持本地磁盘，请使用独立复制".into());
    }
    let powershell = PathBuf::from(std::env::var_os("SystemRoot").ok_or("无法定位 Windows")?)
        .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let result = std::process::Command::new(powershell)
        .creation_flags(0x08000000)
        .args(["-NoProfile", "-NonInteractive", "-Command",
            "New-Item -ItemType Junction -Path $env:SI_DEST -Target $env:SI_SOURCE -ErrorAction Stop | Out-Null"])
        .env("SI_SOURCE", source).env("SI_DEST", to)
        .status().map_err(|e| e.to_string())?;
    if !result.success() {
        return Err("无法创建目录联接，请使用独立复制".into());
    }
    Ok(())
}

#[cfg(not(windows))]
fn link_directory(from: &Path, to: &Path) -> Result<(), String> {
    std::os::unix::fs::symlink(from, to).map_err(|e| e.to_string())
}

// Unix rename can silently replace a directory or link created after the last scan.
#[cfg(unix)]
fn publish_new(stage: &Path, dest: &Path) -> io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let from = CString::new(stage.as_os_str().as_bytes())?;
    let to = CString::new(dest.as_os_str().as_bytes())?;
    // SAFETY: Both NUL-terminated paths live until the syscall returns.
    #[cfg(target_os = "linux")]
    let result = unsafe {
        libc::renameat2(libc::AT_FDCWD, from.as_ptr(), libc::AT_FDCWD, to.as_ptr(), libc::RENAME_NOREPLACE)
    };
    #[cfg(target_os = "macos")]
    let result = unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) };
    if result == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

#[cfg(windows)]
fn publish_new(stage: &Path, dest: &Path) -> io::Result<()> {
    fs::rename(stage, dest)
}

fn publish(
    home: &Path,
    src: &SkillInstall,
    target: &Target,
    items: &Contents,
    mode: Mode,
) -> Result<(), String> {
    let origin = &src.snapshot.as_ref().ok_or("来源不可用")?.resolved;
    let dest = &target.path;
    let parent = dest.parent().ok_or("目标无效")?;
    let root = scanner::known_roots(home)
        .into_iter()
        .find(|r| r.agent_key == target.key && r.path == parent)
        .ok_or("目标目录已变化")?;
    validate_root(home, &root, origin)?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    validate_root(home, &root, origin)?;
    if fs::symlink_metadata(dest).is_ok() {
        return Err("目标已存在，不覆盖".into());
    }
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let stage = parent.join(format!(".skill-island-tmp-{}-{nonce}", std::process::id()));
    if mode == Mode::Link {
        link_directory(origin, &stage)?;
    } else {
        fs::create_dir(&stage).map_err(|e| e.to_string())?;
    }
    let result = (|| -> Result<(), String> {
        if mode == Mode::Copy {
            for sub in &items.dirs {
                fs::create_dir(stage.join(sub)).map_err(|e| e.to_string())?;
            }
            for file in &items.files {
                let original = origin.join(file);
                let actual = fs::canonicalize(&original).map_err(|e| e.to_string())?;
                if actual != original {
                    return Err("文件指向已改变，已停止".into());
                }
                fs::copy(&original, stage.join(file)).map_err(|e| e.to_string())?;
            }
        } else if fs::canonicalize(&stage).map_err(|e| e.to_string())? != *origin {
            return Err("共享链接核对失败".into());
        }
        if scanner::install_snapshot(Path::new(&src.dir_path)) != src.snapshot
            || !stage.join("SKILL.md").is_file()
        {
            return Err("安装时来源已变化，请重新扫描".into());
        }
        if fs::symlink_metadata(dest).is_ok() {
            return Err("目标已存在，不覆盖".into());
        }
        publish_new(&stage, dest).map_err(|e| e.to_string())
    })();
    if result.is_err() {
        if mode == Mode::Link {
            #[cfg(windows)]
            let _ = fs::remove_dir(stage);
            #[cfg(not(windows))]
            let _ = fs::remove_file(stage);
        } else {
            let _ = fs::remove_dir_all(stage);
        }
    }
    result
}

fn previous_skill(state: &AppState, id: &str) -> Result<SkillEntry, String> {
    state
        .last_report
        .lock()
        .map_err(|_| "状态锁异常")?
        .as_ref()
        .and_then(|r| r.skills.iter().find(|s| s.id == id))
        .cloned()
        .ok_or_else(|| "请重新扫描并选择 Skill".into())
}

#[tauri::command]
pub(crate) async fn install_options(
    skill_id: String,
    source_dir: String,
    state: State<'_, AppState>,
) -> Result<Options, String> {
    let home = dirs::home_dir().ok_or("找不到用户目录")?;
    let skill = previous_skill(&state, &skill_id)?;
    let src = source(&skill, &source_dir)?;
    let (items, warnings) = contents(src)?;
    let report = state.last_report.lock().map_err(|_| "状态锁异常")?;
    let targets = targets(&home, report.as_ref().ok_or("请先扫描")?, &skill, src)?;
    Ok(Options {
        targets,
        warnings,
        link_blocked: items.private,
    })
}

fn install_selected(
    home: &Path,
    report: &ScanReport,
    skill: &SkillEntry,
    source_dir: &str,
    keys: Vec<String>,
    mode: Mode,
) -> Result<(Vec<PathBuf>, Vec<String>), String> {
    if keys.is_empty() {
        return Err("请选择目标 Agent".into());
    }
    let src = source(skill, source_dir)?;
    let now = report
        .skills
        .iter()
        .find(|s| s.id == skill.id)
        .ok_or("来源不在当前扫描范围内")?;
    source(now, source_dir)?;
    let (items, _) = contents(src)?;
    if mode == Mode::Link && items.private {
        return Err("来源包含敏感配置，请使用独立复制".into());
    }
    let options = targets(home, report, skill, src)?;
    let mut seen = HashSet::new();
    let mut installed = Vec::new();
    let mut failed = Vec::new();
    for key in keys {
        if !seen.insert(key.clone()) {
            continue;
        }
        let Some(target) = options.iter().find(|t| t.key == key) else {
            failed.push("不支持的目标目录".into());
            continue;
        };
        if let Some(msg) = &target.blocked {
            failed.push(format!("{}：{msg}", target.label));
            continue;
        }
        match publish(home, src, target, &items, mode) {
            Ok(()) => installed.push(target.path.clone()),
            Err(e) => failed.push(format!("{}：{e}", target.label)),
        }
    }
    Ok((installed, failed))
}

#[tauri::command]
pub(crate) async fn install_skill(
    skill_id: String,
    source_dir: String,
    target_keys: Vec<String>,
    mode: Mode,
    state: State<'_, AppState>,
) -> Result<Outcome, String> {
    let home = dirs::home_dir().ok_or("找不到用户目录")?;
    let skill = previous_skill(&state, &skill_id)?;
    let current = state.scan(true,false)?;
    let (installed, mut failed) =
        install_selected(&home, &current, &skill, &source_dir, target_keys, mode)?;
    let report = state.scan(true,false)?;
    let global_id = scanner::normalize_skill_id(&skill.slug, &skill.name);
    let installed = installed
        .into_iter()
        .filter(|path| {
            let found = report.skills.iter().any(|s| {
                s.id == global_id && s.installs.iter().any(|i| Path::new(&i.dir_path) == path)
            });
            if !found {
                failed.push(format!("已写入但重新扫描未识别：{}", path.display()));
            }
            found
        })
        .collect();
    *state.last_report.lock().map_err(|_| "状态锁异常")? = Some(report.clone());
    Ok(Outcome {
        installed,
        failed,
        report,
    })
}

#[cfg(test)]
mod tests;
