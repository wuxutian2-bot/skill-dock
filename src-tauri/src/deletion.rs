use crate::models::{ScanReport, SkillEntry, SkillInstall};
use crate::scanner;
use std::collections::HashSet;
use std::fs;
use std::path::Path;

pub(crate) fn is_link(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x0400 != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}

fn validate_install(inst: &SkillInstall) -> Result<&Path, String> {
    let path = Path::new(&inst.dir_path);
    let root = Path::new(&inst.root_dir);
    let changed = "安装目录已变化，请重新扫描后再试";
    let parent = path.parent().ok_or(changed)?;
    let relative = parent
        .strip_prefix(root)
        .map_err(|_| "目录不在扫描范围内")?;
    if !path.is_absolute()
        || !relative
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
    {
        return Err("仅支持扫描目录下的绝对路径".into());
    }
    // Never descend through a linked category or a linked scan root to delete its contents.
    for ancestor in parent.ancestors().take_while(|p| p.starts_with(root)) {
        if is_link(&fs::symlink_metadata(ancestor).map_err(|_| changed)?) {
            return Err("上级目录是链接，请到源目录管理该 Skill".into());
        }
    }
    let mut expected = fs::canonicalize(root).map_err(|_| changed)?;
    expected.extend(relative.iter());
    if fs::canonicalize(parent).map_err(|_| changed)? != expected {
        return Err("安装目录超出扫描范围".into());
    }
    let meta = fs::symlink_metadata(path).map_err(|_| changed)?;
    let snapshot = inst.snapshot.as_ref().ok_or(changed)?;
    if is_link(&meta) != inst.is_link
        || (!inst.is_link && (!meta.is_dir() || snapshot.resolved.parent() != Some(&expected)))
        || scanner::install_snapshot(path).as_ref() != Some(snapshot)
    {
        return Err(changed.into());
    }
    Ok(&snapshot.resolved)
}

pub(crate) fn delete_selected(
    previous: &SkillEntry,
    current: &ScanReport,
    requested: Vec<String>,
    trash: bool,
) -> (Vec<String>, Vec<String>) {
    let mut deleted = Vec::new();
    let mut failed = Vec::new();
    let mut seen = HashSet::new();
    let mut selected = Vec::new();
    if previous.deep {
        return (deleted, vec!["深度扫描发现的源目录请在文件管理器中处理".into()]);
    }
    let refreshed = current.skills.iter().find(|s| s.id == previous.id);
    for path in requested {
        if !seen.insert(path.clone()) {
            continue;
        }
        let Some(inst) = previous.installs.iter().find(|i| i.dir_path == path) else {
            failed.push(format!("未扫描到该安装位置：{path}"));
            continue;
        };
        if inst.builtin {
            failed.push(format!("内置 Skill 由 {} 管理，不能删除：{path}", inst.agent));
            continue;
        }
        let still_matches = refreshed.is_some_and(|s| {
            s.installs.iter().any(|i| {
                !i.builtin && i.dir_path == path
                    && i.root_dir == inst.root_dir
                    && i.is_link == inst.is_link
                    && i.link_target == inst.link_target
                    && i.snapshot == inst.snapshot
            })
        });
        if !still_matches {
            failed.push(format!("安装已变化，请重新扫描：{path}"));
            continue;
        }
        selected.push(inst);
    }

    // Unlink first. A failed or unselected link must keep its source available.
    selected.sort_by_key(|i| !i.is_link);
    for inst in selected {
        let path = &inst.dir_path;
        let result = validate_install(inst).and_then(|resolved| {
            if !inst.is_link {
                if let Some(other) = current
                    .skills
                    .iter()
                    .flat_map(|s| &s.installs)
                    .find(|other| {
                        other.dir_path != *path
                            && !deleted.contains(&other.dir_path)
                            && other
                                .snapshot
                                .as_ref()
                                .is_some_and(|s| s.resolved.starts_with(resolved))
                    })
                {
                    return Err(format!("{} 仍依赖此目录，已保留源目录", other.agent));
                }
            }
            delete_dir(
                if inst.is_link {
                    Path::new(path)
                } else {
                    resolved
                },
                inst.is_link,
                trash,
            )
        });
        match result {
            Ok(()) => deleted.push(path.clone()),
            Err(err) => failed.push(format!("{err}：{path}")),
        }
    }
    (deleted, failed)
}

#[cfg(windows)]
fn clear_readonly_recursive(path: &Path) -> std::io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if is_link(&meta) {
        return Ok(());
    }
    let mut perms = meta.permissions();
    if perms.readonly() {
        perms.set_readonly(false);
        fs::set_permissions(path, perms)?;
    }
    if meta.is_dir() {
        for entry in fs::read_dir(path)? {
            clear_readonly_recursive(&entry?.path())?;
        }
    }
    Ok(())
}

fn delete_dir(path: &Path, link: bool, trash: bool) -> Result<(), String> {
    if link {
        #[cfg(windows)]
        let result = fs::remove_dir(path);
        #[cfg(not(windows))]
        let result = fs::remove_file(path);
        return result.map_err(|e| format!("移除链接失败：{e}"));
    }
    if trash {
        return move_to_trash(path);
    }
    #[cfg(windows)]
    clear_readonly_recursive(path).map_err(|e| format!("无法清除只读属性：{e}"))?;
    fs::remove_dir_all(path).map_err(|e| format!("永久删除失败：{e}"))
}

#[cfg(target_os = "linux")]
fn move_to_trash(path: &Path) -> Result<(), String> {
    let result = std::process::Command::new("/usr/bin/gio")
        .args(["trash", "--"])
        .arg(path)
        .output()
        .map_err(|e| format!("无法调用系统回收站：{e}"))?;
    if result.status.success() {
        Ok(())
    } else {
        Err(format!("移入回收站失败：{}", String::from_utf8_lossy(&result.stderr).trim()))
    }
}

#[cfg(target_os = "macos")]
fn move_to_trash(path: &Path) -> Result<(), String> {
    use objc2_foundation::{NSFileManager, NSString, NSURL};
    let path = NSString::from_str(path.to_str().ok_or("路径无效")?);
    let url = NSURL::fileURLWithPath(&path);
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, None)
        .map_err(|e| format!("移入废纸篓失败：{e:?}"))
}

#[cfg(windows)]
fn move_to_trash(path: &Path) -> Result<(), String> {
    use windows::core::HSTRING;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{
        FileOperation, IFileOperation, IShellItem, SHCreateItemFromParsingName, FOFX_EARLYFAILURE,
        FOFX_RECYCLEONDELETE, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOF_WANTNUKEWARNING,
    };

    let clean = path
        .to_str()
        .and_then(|s| s.strip_prefix(r"\\?\"))
        .ok_or("无法解析路径")?;
    if clean.as_bytes().get(1) != Some(&b':') {
        return Err("仅支持本地磁盘回收站".into());
    }
    let run = || -> windows::core::Result<bool> {
        // Drop the COM interfaces before balancing this thread's successful initialization.
        unsafe {
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
            let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(clean), None)?;
            op.SetOperationFlags(
                FOFX_RECYCLEONDELETE
                    | FOF_WANTNUKEWARNING
                    | FOF_NOERRORUI
                    | FOFX_EARLYFAILURE
                    | FOF_NOCONFIRMATION
                    | FOF_SILENT,
            )?;
            op.DeleteItem(&item, None)?;
            op.PerformOperations()?;
            Ok(!op.GetAnyOperationsAborted()?.as_bool())
        }
    };
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
        .ok()
        .map_err(|e| e.to_string())?;
    let result = run();
    unsafe { CoUninitialize() };
    match result {
        Ok(true) if matches!(fs::symlink_metadata(path), Err(e) if e.kind() == std::io::ErrorKind::NotFound) => {
            Ok(())
        }
        Ok(_) => Err("移入回收站已取消或未完成".into()),
        Err(e) => Err(format!("移入回收站失败：{e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::StoreData;
    use crate::scanner::{scan_roots, ScanRoot};
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            let base = std::env::temp_dir().join(format!(
                "skill-island-test-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir(&base).unwrap();
            Self(base)
        }

        fn skill(&self, name: &str) -> PathBuf {
            let dir = self.0.join(name.split('/').collect::<PathBuf>());
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("SKILL.md"), b"# Demo").unwrap();
            dir
        }

        fn scan(&self) -> ScanReport {
            let roots = ["AgentA", "AgentB"].map(|agent| ScanRoot {
                deep: false,
                project: None,
                agent: agent.into(),
                agent_key: agent.into(),
                path: self.0.join(agent),
            });
            scan_roots(&StoreData::default(), &roots)
        }

        fn delete(
            &self,
            before: &ScanReport,
            paths: &[&Path],
            trash: bool,
        ) -> (Vec<String>, Vec<String>) {
            let requested = paths
                .iter()
                .map(|p| p.to_str().unwrap().to_owned())
                .collect();
            delete_selected(&before.skills[0], &self.scan(), requested, trash)
        }

        fn link(&self, name: &str, target: &Path) -> PathBuf {
            let path = self.0.join(name.split('/').collect::<PathBuf>());
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                let status = std::process::Command::new("powershell.exe")
                    .creation_flags(0x08000000)
                    .args(["-NoProfile", "-NonInteractive", "-Command",
                        "New-Item -ItemType Junction -Path $env:TEST_LINK -Target $env:TEST_TARGET -ErrorAction Stop | Out-Null"])
                    .env("TEST_LINK", &path).env("TEST_TARGET", target).status().unwrap();
                assert!(status.success());
            }
            #[cfg(not(windows))]
            std::os::unix::fs::symlink(target, &path).unwrap();
            path
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn only_selected_copy_is_deleted_and_duplicate_requests_are_ignored() {
        let f = Fixture::new();
        let a = f.skill("AgentA/demo");
        let b = f.skill("AgentB/demo");
        let outside = f.skill("outside/demo");
        let before = f.scan();
        assert_eq!(before.total_installs, 2);
        let (deleted, failed) = f.delete(&before, &[&a, &a, &outside, &f.0.join("AgentA")], false);
        assert_eq!(deleted.len(), 1);
        assert_eq!(failed.len(), 2);
        assert!(!a.exists() && b.exists() && outside.exists());
        assert_eq!(f.scan().total_installs, 1);
    }

    #[test]
    fn keeps_a_directory_that_is_no_longer_the_scanned_skill() {
        let f = Fixture::new();
        let dir = f.skill("AgentA/demo");
        let before = f.scan();
        fs::write(dir.join("_meta.json"), br#"{"slug":"different"}"#).unwrap();
        assert_eq!(f.delete(&before, &[&dir], false).1.len(), 1);
        fs::remove_file(dir.join("SKILL.md")).unwrap();
        assert_eq!(f.delete(&before, &[&dir], false).1.len(), 1);
        assert!(dir.exists());
    }

    #[test]
    fn permanently_deletes_readonly_files_without_touching_nested_link_targets() {
        let f = Fixture::new();
        let dir = f.skill("AgentA/demo");
        let git_dir = dir.join(".git");
        fs::create_dir(&git_dir).unwrap();
        let ro = git_dir.join("pack.idx");
        fs::write(&ro, b"readonly").unwrap();
        let mut perms = fs::metadata(&ro).unwrap().permissions();
        perms.set_readonly(true);
        fs::set_permissions(&ro, perms).unwrap();
        let target = f.skill("outside/demo");
        f.link("AgentA/demo/assets", &target);
        assert_eq!(f.delete(&f.scan(), &[&dir], false).1, Vec::<String>::new());
        assert!(!dir.exists() && target.join("SKILL.md").is_file());
    }

    #[test]
    fn protects_shared_source_and_unlinks_only_selected_junction() {
        let f = Fixture::new();
        let source = f.skill("AgentA/demo");
        let link = f.link("AgentB/demo", &source);
        let before = f.scan();
        assert_eq!(before.total_installs, 2);
        assert_eq!(f.delete(&before, &[&source], false).1.len(), 1);
        assert!(link.exists() && source.exists());
        assert_eq!(f.delete(&before, &[&link], true).0.len(), 1);
        assert!(fs::symlink_metadata(&link).is_err());
        assert!(source.join("SKILL.md").is_file());
    }

    #[test]
    fn explicitly_selected_source_and_link_are_removed_together() {
        let f = Fixture::new();
        let source = f.skill("AgentA/demo");
        let link = f.link("AgentB/demo", &source);
        assert_eq!(f.delete(&f.scan(), &[&source, &link], false).0.len(), 2);
        assert!(fs::symlink_metadata(link).is_err() && !source.exists());
    }

    #[test]
    fn refuses_linked_category_and_link_replaced_with_real_directory() {
        let f = Fixture::new();
        let source = f.skill("outside/demo");
        f.link("AgentA/category", source.parent().unwrap());
        let nested = f.0.join("AgentA").join("category").join("demo");
        assert_eq!(f.delete(&f.scan(), &[&nested], false).1.len(), 1);
        let link = f.link("AgentB/demo", &source);
        let before = f.scan();
        delete_dir(&link, true, false).unwrap();
        f.skill("AgentB/demo");
        assert_eq!(f.delete(&before, &[&link], false).1.len(), 1);
        assert!(link.exists() && source.exists());
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "moves one temporary sample to the real Windows Recycle Bin"]
    fn recycle_windows_sample() {
        let f = Fixture::new();
        let dir = f.skill(&format!("AgentA/回收站 样例-{}", std::process::id()));
        println!("SAMPLE={}", dir.display());
        let (deleted, failed) = f.delete(&f.scan(), &[&dir], true);
        assert!(failed.is_empty(), "{failed:?}");
        assert_eq!(deleted.len(), 1);
        assert!(!dir.exists());
    }
}
