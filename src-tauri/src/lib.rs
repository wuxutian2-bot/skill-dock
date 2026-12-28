mod deletion;
mod installation;
pub mod github;
pub mod island;
pub mod models;
pub mod scanner;
pub mod store;
pub mod translate;
mod update;

use island::{position_pill, set_expanded_state, should_ignore_blur, toggle_island, IslandRuntime};
use models::{AppSettings, DeleteSkillResult, GithubLookupResult, ScanReport, SkillEntry, StoreData};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::Ordering;
use std::sync::Mutex;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager, State, WindowEvent};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

struct AppState {
    store: Mutex<StoreData>,
    last_report: Mutex<Option<ScanReport>>,
    deep: Mutex<scanner::DeepIndex>,
}

impl AppState {
    fn scan(&self, deep: bool, refresh: bool) -> Result<ScanReport,String> {
        // Release the settings lock before accessing project folders.
        let mut snapshot = {
            let store = self.store.lock().map_err(|_| "状态锁异常")?;
            let mut snapshot = StoreData {
                settings: store.settings.clone(),
                summary_zh_cache: store.summary_zh_cache.clone(),
                manual_bindings: store.manual_bindings.clone(),
                ..Default::default()
            };
            // Scanning needs only repository metadata, never full cached READMEs.
            for (id, lookup) in &store.github_cache {
                if let Some(repo) = &lookup.primary {
                    snapshot.github_cache.insert(id.clone(), GithubLookupResult {
                        primary: Some(repo.clone()),
                        ..Default::default()
                    });
                }
            }
            snapshot
        };
        snapshot.settings.deep_scan &= deep;
        let mut index = self.deep.lock().map_err(|_| "扫描锁异常")?;
        Ok(scanner::scan_indexed(&snapshot, &mut index, refresh))
    }
}

#[tauri::command]
async fn scan_skills(app: tauri::AppHandle, deep: Option<bool>) -> Result<ScanReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let report = state.scan(deep.unwrap_or(true),true)?;
        *state.last_report.lock().map_err(|_| "状态锁异常")? = Some(report.clone());
        Ok(report)
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    let guard = state.store.lock().map_err(|_| "状态锁异常".to_string())?;
    Ok(guard.settings.clone())
}

#[tauri::command]
fn save_settings(
    settings: AppSettings,
    state: State<'_, AppState>,
) -> Result<AppSettings, String> {
    let mut guard = state.store.lock().map_err(|_| "状态锁异常".to_string())?;
    store::update_settings_in_store(&mut guard, settings.clone())?;
    Ok(settings)
}

#[tauri::command]
fn save_pill_position(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> Result<Option<f64>, String> {
    let scale = window.scale_factor().unwrap_or(1.0);
    let pos = window
        .outer_position()
        .map_err(|e| format!("读取窗口位置失败: {e}"))?;
    let logical_x = pos.x as f64 / scale;

    // Snap Y back to top margin so the island stays sleek at the top edge
    let monitor = window
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| window.primary_monitor().ok().flatten());
    if let Some(m) = monitor {
        let my = m.work_area().position.y as f64 / m.scale_factor();
        let _ = window.set_position(tauri::LogicalPosition::new(
            logical_x,
            my + island::TOP_MARGIN,
        ));
    }

    let mut guard = state.store.lock().map_err(|_| "状态锁异常".to_string())?;
    guard.settings.pill_x = Some(logical_x);
    store::save_store(&guard)?;
    Ok(Some(logical_x))
}

#[tauri::command]
fn set_island_expanded(
    expanded: bool,
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    runtime: State<'_, IslandRuntime>,
) -> Result<bool, String> {
    let saved_x = state
        .store
        .lock()
        .map(|g| g.settings.pill_x)
        .unwrap_or(None);
    set_expanded_state(&window, &runtime, expanded, saved_x);
    Ok(expanded)
}

#[tauri::command]
async fn lookup_skill_github(
    skill_id: String,
    force_refresh: bool,
    state: State<'_, AppState>,
) -> Result<GithubLookupResult, String> {
    let skill: SkillEntry = {
        let rep = state
            .last_report
            .lock()
            .map_err(|_| "状态锁异常".to_string())?;
        rep.as_ref()
            .and_then(|r| r.skills.iter().find(|s| s.id == skill_id))
            .cloned()
            .ok_or_else(|| "未找到该 Skill，请先刷新列表".to_string())?
    };

    let mut store_snapshot = {
        state
            .store
            .lock()
            .map_err(|_| "状态锁异常".to_string())?
            .clone()
    };

    let result = github::lookup_github_for_skill(&skill, &mut store_snapshot, force_refresh).await;

    if !result.from_cache {
        merge_github_result(&state, &skill, &store_snapshot, false)?;
    }
    Ok(result)
}

#[tauri::command]
async fn bind_skill_github(
    skill_id: String,
    repo_input: String,
    state: State<'_, AppState>,
) -> Result<GithubLookupResult, String> {
    let skill: SkillEntry = {
        let rep = state
            .last_report
            .lock()
            .map_err(|_| "状态锁异常".to_string())?;
        rep.as_ref()
            .and_then(|r| r.skills.iter().find(|s| s.id == skill_id))
            .cloned()
            .ok_or_else(|| "未找到该 Skill，请先刷新列表".to_string())?
    };

    let mut store_snapshot = {
        state
            .store
            .lock()
            .map_err(|_| "状态锁异常".to_string())?
            .clone()
    };

    let result = github::bind_github_repo(&skill, &repo_input, &mut store_snapshot).await?;

    merge_github_result(&state, &skill, &store_snapshot, true)?;
    Ok(result)
}

// A request can finish after deletion. Never write its stale copy of the entire store.
fn merge_github_result(
    state: &AppState,
    skill: &SkillEntry,
    snapshot: &StoreData,
    binding: bool,
) -> Result<(), String> {
    let mut store = state.store.lock().map_err(|_| "状态锁异常".to_string())?;
    let report = state.last_report.lock().map_err(|_| "状态锁异常".to_string())?;
    let current = report.as_ref().and_then(|r| r.skills.iter().find(|s| s.id == skill.id));
    if !current.is_some_and(|s| {
        s.primary_path == skill.primary_path
            && s.explicit_github_repos == skill.explicit_github_repos
    }) {
        return Ok(());
    }
    if binding {
        if let Some(repo) = snapshot.manual_bindings.get(&skill.id) {
            store.manual_bindings.insert(skill.id.clone(), repo.clone());
            store.github_cache.remove(&skill.id);
        }
    } else if store.manual_bindings.get(&skill.id) != snapshot.manual_bindings.get(&skill.id) {
        return Ok(());
    }
    if let Some(cached) = snapshot.github_cache.get(&skill.id) {
        store.github_cache.insert(skill.id.clone(), cached.clone());
    }
    store::save_store(&store)
}

#[tauri::command]
fn unbind_skill_github(skill_id: String, state: State<'_, AppState>) -> Result<(), String> {
    let mut guard = state.store.lock().map_err(|_| "状态锁异常".to_string())?;
    guard.manual_bindings.remove(&skill_id);
    guard.github_cache.remove(&skill_id);
    store::save_store(&guard)
}

#[tauri::command]
fn copy_to_clipboard(text: String) -> Result<(), String> {
    // X11 serves clipboard requests from the owner, which must outlive the command.
    #[cfg(target_os = "linux")]
    {
        static CLIPBOARD: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);
        let mut holder = CLIPBOARD.lock().map_err(|_| "剪贴板不可用")?;
        if holder.is_none() {
            *holder = Some(arboard::Clipboard::new().map_err(|e| e.to_string())?);
        }
        holder.as_mut().ok_or("剪贴板不可用")?
            .set_text(text)
            .map_err(|e| format!("写入剪贴板失败: {e}"))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let mut clipboard =
            arboard::Clipboard::new().map_err(|e| format!("初始化剪贴板失败: {e}"))?;
        clipboard
            .set_text(text)
            .map_err(|e| format!("写入剪贴板失败: {e}"))
    }
}

#[cfg(target_os = "macos")]
const OPENER: &str = "/usr/bin/open";
#[cfg(target_os = "linux")]
const OPENER: &str = "/usr/bin/xdg-open";

#[tauri::command]
fn open_folder(path: String) -> Result<(), String> {
    let p = Path::new(&path);
    if !p.exists() {
        return Err("路径不存在".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        if p.is_file() {
            Command::new("explorer.exe")
                .arg(format!("/select,{}", p.display()))
                .spawn()
                .map_err(|e| format!("打开资源管理器失败: {e}"))?;
        } else {
            Command::new("explorer.exe")
                .arg(p)
                .spawn()
                .map_err(|e| format!("打开目录失败: {e}"))?;
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let mut cmd = Command::new(OPENER);
        #[cfg(target_os = "macos")]
        if p.is_file() { cmd.arg("-R"); }
        #[cfg(target_os = "linux")]
        let p = if p.is_file() { p.parent().ok_or("无法定位上级目录")? } else { p };
        if !p.is_absolute() { return Err("目录需要绝对路径".into()); }
        cmd.arg(p)
            .spawn()
            .map_err(|e| format!("打开目录失败: {e}"))?;
    }
    Ok(())
}

#[tauri::command]
fn open_external_url(url: String) -> Result<(), String> {
    let trimmed = url.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return Err("仅允许打开 http/https 链接".to_string());
    }
    if trimmed.contains(['"', '\'', '\n', '\r']) {
        return Err("链接包含非法字符".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", trimmed])
            .spawn()
            .map_err(|e| format!("打开浏览器失败: {e}"))?;
    }
    #[cfg(not(target_os = "windows"))]
    {
        Command::new(OPENER)
            .arg(trimmed)
            .spawn()
            .map_err(|e| format!("打开浏览器失败: {e}"))?;
    }
    Ok(())
}

#[tauri::command]
fn open_cache_dir() -> Result<(), String> {
    let dir = store::app_data_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("无法打开缓存目录: {e}"))?;
    open_folder(dir.to_string_lossy().to_string())
}

#[tauri::command]
fn reset_pill_position(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    runtime: State<'_, IslandRuntime>,
) -> Result<(), String> {
    let mut guard = state.store.lock().map_err(|_| "状态锁异常".to_string())?;
    guard.settings.pill_x = None;
    store::save_store(&guard)?;
    drop(guard);

    let expanded = runtime.expanded.load(Ordering::SeqCst);
    set_expanded_state(&window, &runtime, expanded, None);
    Ok(())
}

#[tauri::command]
async fn translate_text(
    text: String,
    force: bool,
    state: State<'_, AppState>,
) -> Result<String, String> {
    if !translate::needs_zh_translation(&text) {
        return Ok(text);
    }
    let key = translate::text_fingerprint(&text);
    let settings = {
        let guard = state.store.lock().map_err(|_| "状态锁异常".to_string())?;
        if !force {
            if let Some(cached) = guard.summary_zh_cache.get(&key) {
                return Ok(cached.clone());
            }
        }
        guard.settings.clone()
    };

    let translated = translate::translate_plain_to_zh(&text, &settings).await?;

    if let Ok(mut guard) = state.store.lock() {
        guard.summary_zh_cache.insert(key, translated.clone());
        let _ = store::save_store(&guard);
    }
    Ok(translated)
}

#[tauri::command]
async fn translate_markdown(
    markdown: String,
    force: bool,
    state: State<'_, AppState>,
) -> Result<String, String> {
    if !translate::needs_zh_translation(&markdown) {
        return Ok(markdown);
    }
    let key = translate::text_fingerprint(&markdown);
    let settings = {
        let guard = state.store.lock().map_err(|_| "状态锁异常".to_string())?;
        if !force {
            if let Some(cached) = guard.doc_zh_cache.get(&key) {
                return Ok(cached.clone());
            }
        }
        guard.settings.clone()
    };

    let translated = translate::translate_markdown_to_zh(&markdown, &settings).await?;

    if let Ok(mut guard) = state.store.lock() {
        guard.doc_zh_cache.insert(key, translated.clone());
        let _ = store::save_store(&guard);
    }
    Ok(translated)
}

#[tauri::command]
async fn delete_skill_installs(
    skill_id: String,
    dir_paths: Vec<String>,
    move_to_trash: bool,
    state: State<'_, AppState>,
) -> Result<DeleteSkillResult, String> {
    if dir_paths.is_empty() {
        return Err("请至少选择一处安装目录".to_string());
    }

    let skill: SkillEntry = {
        let rep = state
            .last_report
            .lock()
            .map_err(|_| "状态锁异常".to_string())?;
        rep.as_ref()
            .and_then(|r| r.skills.iter().find(|s| s.id == skill_id))
            .cloned()
            .ok_or_else(|| "未找到该 Skill，请先刷新列表".to_string())?
    };

    let current = state.scan(true,false)?;
    let (deleted_paths, failed) =
        deletion::delete_selected(&skill, &current, dir_paths, move_to_trash);

    // Re-scan and clean up cache if the skill has been completely removed
    let report = {
        let new_report = state.scan(true,false)?;
        let mut store_guard = state.store.lock().map_err(|_| "状态锁异常".to_string())?;
        let still_exists = new_report.skills.iter().any(|s| s.id == skill_id);
        if !still_exists && !deleted_paths.is_empty() {
            let mut changed = false;
            if store_guard.manual_bindings.remove(&skill_id).is_some() {
                changed = true;
            }
            if store_guard.github_cache.remove(&skill_id).is_some() {
                changed = true;
            }
            if changed {
                let _ = store::save_store(&store_guard);
            }
        }
        *state.last_report.lock().map_err(|_| "状态锁异常".to_string())? = Some(new_report.clone());
        new_report
    };

    let moved_to_trash = move_to_trash
        && skill.installs.iter().any(|i| !i.is_link && deleted_paths.contains(&i.dir_path));
    Ok(DeleteSkillResult {
        skill_id,
        deleted_paths,
        failed,
        moved_to_trash,
        report,
    })
}

#[tauri::command]
fn quit_app(app: tauri::AppHandle) {
    app.exit(0);
}

fn collapse_after_blur(window: &tauri::WebviewWindow) {
    let runtime = window.state::<IslandRuntime>();
    if !runtime.expanded.load(Ordering::SeqCst) || should_ignore_blur(&runtime) {
        return;
    }
    let (pinned, px) = window
        .state::<AppState>()
        .store
        .lock()
        .map(|g| (g.settings.pinned, g.settings.pill_x))
        .unwrap_or((false, None));
    if !pinned {
        set_expanded_state(window, &runtime, false, px);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    update::wait_for_previous_instance();
    let mut initial_store = store::load_store();
    initial_store.settings.hotkey = models::HOTKEY.to_string();

    tauri::Builder::default()
        .manage(AppState {
            deep: Mutex::new(scanner::DeepIndex::default()),
            store: Mutex::new(initial_store),
            last_report: Mutex::new(None),
        })
        .manage(IslandRuntime::default())
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let shortcut_ready = register_shortcut(app.handle()).is_ok();
            let suffix = if shortcut_ready {
                format!(" ({})", models::HOTKEY)
            } else {
                if let Ok(mut data) = app.state::<AppState>().store.lock() {
                    data.settings.hotkey.clear();
                }
                String::new()
            };
            let saved_x = app
                .state::<AppState>()
                .store
                .lock()
                .ok()
                .and_then(|g| g.settings.pill_x);

            if let Some(window) = app.get_webview_window("main") {
                #[cfg(target_os = "linux")]
                window.set_resizable(true)?;
                position_pill(&window, saved_x);
                let _ = window.show();

                let win_handle = window.clone();
                window.on_window_event(move |event| {
                    if let WindowEvent::Focused(false) = event {
                        #[cfg(target_os = "linux")]
                        {
                            // X11 grabs keyboard focus before dispatching the shortcut.
                            // Only collapse if the loss of focus persists.
                            let window = win_handle.clone();
                            tauri::async_runtime::spawn(async move {
                                tokio::time::sleep(std::time::Duration::from_millis(150)).await;
                                let handle = window.clone();
                                let _ = window.run_on_main_thread(move || {
                                    if matches!(handle.is_focused(), Ok(false)) {
                                        collapse_after_blur(&handle);
                                    }
                                });
                            });
                        }
                        #[cfg(not(target_os = "linux"))]
                        collapse_after_blur(&win_handle);
                    }
                });
            }

            // System tray
            let show_item = MenuItem::with_id(app, "toggle", format!("展开 / 收起灵动岛{suffix}"), true, None::<&str>)?;
            let rescan_item = MenuItem::with_id(app, "rescan", "重新扫描本机 Skills", true, None::<&str>)?;
            let reset_pos_item = MenuItem::with_id(app, "reset_pos", "居中灵动岛位置", true, None::<&str>)?;
            let cache_item = MenuItem::with_id(app, "open_cache", "打开缓存与配置目录", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "退出 Skill 灵动岛", true, None::<&str>)?;
            let menu = Menu::with_items(
                app,
                &[&show_item, &rescan_item, &reset_pos_item, &cache_item, &quit_item],
            )?;

            let tray_icon = app.default_window_icon().cloned();
            let mut tray_builder = TrayIconBuilder::new()
                .tooltip(format!("Skill 灵动岛{suffix}"))
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "toggle" => {
                        let px = app
                            .state::<AppState>()
                            .store
                            .lock()
                            .ok()
                            .and_then(|g| g.settings.pill_x);
                        toggle_island(app, px);
                    }
                    "rescan" => {
                        let _ = app.emit("island:rescan", ());
                    }
                    "reset_pos" => {
                        if let Ok(mut g) = app.state::<AppState>().store.lock() {
                            g.settings.pill_x = None;
                            let _ = store::save_store(&g);
                        }
                        if let Some(w) = app.get_webview_window("main") {
                            let rt = app.state::<IslandRuntime>();
                            let exp = rt.expanded.load(Ordering::SeqCst);
                            set_expanded_state(&w, &rt, exp, None);
                        }
                    }
                    "open_cache" => {
                        let _ = open_cache_dir();
                    }
                    "quit" => {
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        let px = app
                            .state::<AppState>()
                            .store
                            .lock()
                            .ok()
                            .and_then(|g| g.settings.pill_x);
                        toggle_island(app, px);
                    }
                });

            if let Some(icon) = tray_icon {
                tray_builder = tray_builder.icon(icon);
            }
            if let Err(e) = tray_builder.build(app) {
                eprintln!("系统托盘不可用：{e}");
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            update::check_update,
            update::install_update,
            scan_skills,
            get_settings,
            save_settings,
            save_pill_position,
            reset_pill_position,
            set_island_expanded,
            lookup_skill_github,
            bind_skill_github,
            unbind_skill_github,
            translate_text,
            translate_markdown,
            copy_to_clipboard,
            open_folder,
            open_external_url,
            open_cache_dir,
            installation::install_options,
            installation::install_skill,
            delete_skill_installs,
            quit_app,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Skill Island");
}

fn register_shortcut(app: &tauri::AppHandle) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    if std::env::var_os("DISPLAY").is_none() {
        return Err("当前会话没有 X11 显示服务".into());
    }
    app.plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .map_err(|e| e.to_string())?;
    let mut modifiers = Modifiers::ALT;
    if cfg!(target_os = "macos") {
        modifiers |= Modifiers::SUPER;
    }
    let shortcut = Shortcut::new(Some(modifiers), Code::KeyS);
    app.global_shortcut().on_shortcut(shortcut, |app, _, event| {
        if event.state == ShortcutState::Pressed {
            let px = app.state::<AppState>().store.lock().ok().and_then(|g| g.settings.pill_x);
            toggle_island(app, px);
        }
    }).map_err(|e| e.to_string())
}
