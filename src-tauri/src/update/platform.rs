use std::{fs, io, path::Path, process::Command};

pub(super) fn suffixes() -> &'static [&'static str] {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        #[cfg(windows)]
        ("windows", "x86_64") if installed() => {
            &["Windows-x64-Setup.exe", "Windows-x64-Test-Setup.exe"]
        }
        ("windows", "x86_64") => &["Windows-x64-Portable.exe", "Windows-x64-Test-Portable.exe"],
        ("macos", "aarch64" | "x86_64") => &["macOS-Universal.dmg", "macOS-Universal-Test.dmg"],
        ("linux", "x86_64") => &["Ubuntu-24.04-amd64.deb"],
        ("linux", "aarch64") => &["Ubuntu-24.04-arm64.deb"],
        _ => &[],
    }
}

#[cfg(windows)]
fn installed() -> bool {
    use winreg::{
        enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY},
        RegKey,
    };
    let Ok(exe) = std::env::current_exe().and_then(fs::canonicalize) else {
        return false;
    };
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    [KEY_WOW64_64KEY, KEY_WOW64_32KEY].into_iter().any(|view| {
        let Ok(reg) = hkcu.open_subkey_with_flags(
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall\SkillIsland",
            KEY_READ | view,
        ) else {
            return false;
        };
        let Ok(location) = reg.get_value::<String, _>("InstallLocation") else {
            return false;
        };
        let main = reg
            .get_value::<String, _>("MainBinaryName")
            .unwrap_or_else(|_| "skill-island.exe".into());
        fs::canonicalize(Path::new(location.trim_matches('"')).join(main)).is_ok_and(|p| p == exe)
    })
}

#[cfg(any(windows, target_os = "macos", test))]
fn replace_and_start(
    current: &Path,
    staged: &Path,
    backup: &Path,
    launch: impl FnOnce() -> io::Result<()>,
) -> Result<(), String> {
    fs::rename(current, backup)
        .map_err(|e| format!("无法备份旧版，请检查目录权限或文件占用（{e}）"))?;
    if let Err(e) = fs::rename(staged, current).and_then(|_| launch()) {
        if current.exists() {
            let _ = fs::rename(current, staged);
        }
        fs::rename(backup, current)
            .map_err(|_| format!("恢复失败，旧版位于 {}", backup.display()))?;
        return Err(format!("新版启动失败，已恢复旧版（{e}）"));
    }
    Ok(())
}

fn restart(exe: &Path) -> io::Result<()> {
    Command::new(exe)
        .env("SKILL_ISLAND_PREVIOUS_PID", std::process::id().to_string())
        .spawn()
        .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacement_rolls_back_on_launch_failure() {
        let d = tempfile::tempdir().unwrap();
        let current = d.path().join("current");
        let stage = d.path().join("stage");
        let backup = d.path().join("backup");
        fs::write(&current, "previous").unwrap();
        fs::write(&stage, "next").unwrap();
        assert!(
            replace_and_start(&current, &stage, &backup, || Err(io::Error::other(
                "failed"
            )))
            .is_err()
        );
        assert_eq!(fs::read(&current).unwrap(), b"previous");
        replace_and_start(&current, &stage, &backup, || Ok(())).unwrap();
        assert_eq!(fs::read(&current).unwrap(), b"next");
        assert_eq!(fs::read(&backup).unwrap(), b"previous");
    }
}

#[cfg(windows)]
pub(super) fn install(name: &str, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let current = std::env::current_exe().map_err(|e| e.to_string())?;
    let setup = name.ends_with("-Setup.exe");
    if setup != installed() {
        return Err("安装位置已变化，请重新检查更新".into());
    }
    let dir = if setup {
        let dir = crate::store::app_data_dir().join("updates");
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        dir
    } else {
        current.parent().ok_or("无法定位便携版")?.to_path_buf()
    };
    let mut stage =
        tempfile::NamedTempFile::new_in(&dir).map_err(|e| format!("无法写入更新目录（{e}）"))?;
    stage
        .write_all(bytes)
        .and_then(|_| stage.as_file().sync_all())
        .map_err(|e| e.to_string())?;
    if setup {
        let path = dir.join("SkillIsland-Setup.exe");
        drop(stage.persist(&path).map_err(|e| e.to_string())?);
        // Tauri NSIS: passive update, preserve shortcuts and restart on success.
        Command::new(path)
            .args(["/P", "/UPDATE", "/R"])
            .spawn()
            .map_err(|e| format!("无法启动安装程序（{e}）"))?;
        return Ok(());
    }
    // Persist clears the Windows temporary-file attribute before replacing the running exe.
    let staged = tempfile::tempdir_in(&dir).map_err(|e| e.to_string())?;
    let path = staged.path().join("SkillIsland.exe");
    drop(stage.persist(&path).map_err(|e| e.to_string())?);
    let backup = current.with_extension("exe.skillisland-previous");
    replace_and_start(&current, &path, &backup, || restart(&current))
}

#[cfg(target_os = "linux")]
pub(super) fn install(name: &str, bytes: &[u8]) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let package = dir.path().join(name);
    fs::write(&package, bytes).map_err(|e| e.to_string())?;
    let status = Command::new("/usr/bin/pkexec")
        .args(["/usr/bin/apt-get", "install", "-y"])
        .arg(package)
        .status()
        .map_err(|_| "无法启动系统授权，请确认已安装 pkexec")?;
    if !status.success() {
        return Err("系统未完成安装，请检查授权及 APT 状态".into());
    }
    restart(&exe).map_err(|e| format!("安装完成，请手动重启（{e}）"))
}

#[cfg(target_os = "macos")]
pub(super) fn install(name: &str, bytes: &[u8]) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let app = exe
        .ancestors()
        .nth(3)
        .filter(|p| p.extension().is_some_and(|s| s == "app"))
        .ok_or("请从应用程序目录启动 SkillIsland")?;
    let temp = tempfile::tempdir_in(app.parent().ok_or("未找到应用目录")?)
        .map_err(|_| "无法写入应用目录，请检查权限")?;
    let package = temp.path().join(name);
    let mount = temp.path().join("volume");
    let staged = temp.path().join("SkillIsland.app");
    fs::write(&package, bytes).map_err(|e| e.to_string())?;
    let run = |cmd: &mut Command| cmd.status().is_ok_and(|s| s.success());
    if !run(Command::new("/usr/bin/hdiutil")
        .args(["attach", "-readonly", "-nobrowse", "-mountpoint"])
        .arg(&mount)
        .arg(package))
    {
        return Err("无法挂载更新包".into());
    }
    let copied = run(Command::new("/usr/bin/ditto")
        .arg(mount.join("SkillIsland.app"))
        .arg(&staged));
    if !run(Command::new("/usr/bin/hdiutil").arg("detach").arg(&mount)) {
        temp.keep();
        return Err("无法卸载更新磁盘，请在访达中推出".into());
    }
    if !copied
        || !run(Command::new("/usr/bin/codesign")
            .args(["--verify", "--deep", "--strict"])
            .arg(&staged))
    {
        return Err("应用签名检查失败，已停止更新".into());
    }
    let backup = temp.path().join("previous.app");
    let result = replace_and_start(app, &staged, &backup, || restart(&exe));
    if result.is_err() && backup.exists() {
        temp.keep();
    }
    result
}
