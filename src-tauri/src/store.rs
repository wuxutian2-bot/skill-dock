use crate::models::{AppSettings, GithubLookupResult, StoreData};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub const CACHE_TTL_SECS: u64 = 7 * 24 * 3600;

pub fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn app_data_dir() -> PathBuf {
    let base = dirs::data_local_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("SkillIsland")
}

pub fn store_file_path() -> PathBuf {
    app_data_dir().join("store.json")
}

pub fn load_store() -> StoreData {
    let path = store_file_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(parsed) = serde_json::from_str::<StoreData>(&raw) {
            return parsed;
        }
    }
    StoreData::default()
}

pub fn save_store(data: &StoreData) -> Result<(), String> {
    let dir = app_data_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("无法创建配置目录: {e}"))?;
    let path = store_file_path();
    let json = serde_json::to_string_pretty(data).map_err(|e| format!("序列化失败: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json).map_err(|e| format!("写入缓存失败: {e}"))?;
    fs::rename(&tmp, &path).or_else(|_| {
        fs::remove_file(&path).ok();
        fs::rename(&tmp, &path)
    }).map_err(|e| format!("更新缓存失败: {e}"))?;
    Ok(())
}

pub fn get_fresh_cached_lookup(
    store: &StoreData,
    skill_id: &str,
) -> Option<GithubLookupResult> {
    let entry = store.github_cache.get(skill_id)?;
    let now = now_epoch_secs();
    let is_manual = store.manual_bindings.contains_key(skill_id);
    // Manual bindings never expire unless explicitly refreshed; failed lookups expire faster (10 min).
    let ttl = if is_manual {
        u64::MAX / 2
    } else if entry.status == "found" {
        CACHE_TTL_SECS
    } else {
        600
    };
    if now.saturating_sub(entry.fetched_at) <= ttl {
        let mut cloned = entry.clone();
        cloned.from_cache = true;
        return Some(cloned);
    }
    None
}

pub fn update_settings_in_store(store: &mut StoreData, settings: AppSettings) -> Result<(), String> {
    store.settings = settings;
    save_store(store)
}
