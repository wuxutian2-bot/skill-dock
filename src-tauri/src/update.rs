//! GitHub supplies release metadata. Only the local release key authorizes installation.
use base64::{engine::general_purpose::STANDARD, Engine};
use reqwest::{redirect::Policy, Client, Url};
use ring::{digest, signature};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::sync::Mutex;

mod platform;
#[cfg(test)]
mod tests;

const API: &str = "https://api.github.com/repos/wuxutian2-bot/skill-dock/releases/latest";
const DOWNLOAD: &str = "https://github.com/wuxutian2-bot/skill-dock/releases/download";
const MANIFEST: &str = "SkillIsland-updates.json";
const CURRENT: &str = env!("CARGO_PKG_VERSION");
const MAX_PACKAGE: u64 = 128 * 1024 * 1024;
const PUBLIC_KEY: &str = include_str!("../update.pub");
const UNVERIFIED: &str = "更新包校验失败，已停止安装";
static INSTALL: Mutex<()> = Mutex::const_new(());

// Let the old process release the global shortcut before registering it again.
pub(crate) fn wait_for_previous_instance() {
    let Some(pid) = std::env::var("SKILL_ISLAND_PREVIOUS_PID")
        .ok()
        .and_then(|s| s.parse::<u32>().ok())
    else {
        return;
    };
    std::env::remove_var("SKILL_ISLAND_PREVIOUS_PID");
    #[cfg(windows)]
    {
        use windows::Win32::{
            Foundation::CloseHandle,
            System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE},
        };
        // SAFETY: We request only synchronization and close the owned handle once.
        unsafe {
            if let Ok(handle) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
                WaitForSingleObject(handle, 10000);
                let _ = CloseHandle(handle);
            }
        }
    }
    #[cfg(unix)]
    for _ in 0..100 {
        // SAFETY: getppid takes no arguments and owns no resources.
        if unsafe { libc::getppid() } as u32 != pid {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    state: String,
    digest: Option<String>,
}

#[derive(Deserialize)]
struct SignedAsset {
    size: u64,
    signature: String,
}
type Manifest = HashMap<String, SignedAsset>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Status {
    current: &'static str,
    latest: Option<String>,
    can_install: bool,
}

struct Offer<'a> {
    version: Version,
    package: Option<(&'a Asset, &'a Asset)>,
}

impl Release {
    fn offer(&self, current: &str, suffixes: &[&str]) -> Result<Option<Offer<'_>>, String> {
        if self.draft || self.prerelease {
            return Ok(None);
        }
        let tag = self.tag_name.strip_prefix('v').unwrap_or(&self.tag_name);
        let version = Version::parse(tag).map_err(|_| "GitHub 版本号无效")?;
        let installed = Version::parse(current).map_err(|_| "本机版本号无效")?;
        if !version.pre.is_empty() || !version.cmp_precedence(&installed).is_gt() {
            return Ok(None);
        }
        let find = |name: &str, max: u64| {
            self.assets
                .iter()
                .find(|a| a.name == name && a.state == "uploaded" && (1..=max).contains(&a.size))
        };
        let manifest = find(MANIFEST, 64 * 1024);
        let asset = suffixes
            .iter()
            .find_map(|suffix| find(&format!("SkillIsland-{version}-{suffix}"), MAX_PACKAGE));
        Ok(Some(Offer {
            version,
            package: asset.zip(manifest),
        }))
    }
}

fn trusted_url(url: &Url) -> bool {
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && matches!(
            url.host_str(),
            Some(
                "github.com"
                    | "api.github.com"
                    | "release-assets.githubusercontent.com"
                    | "objects.githubusercontent.com"
            )
        )
}

fn client() -> Result<Client, String> {
    Client::builder()
        .user_agent(concat!("SkillIsland/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .redirect(Policy::custom(|attempt| {
            if attempt.previous().len() < 5 && trusted_url(attempt.url()) {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .connect_timeout(Duration::from_secs(8))
        .build()
        .map_err(|_| "无法初始化更新检查".into())
}

async fn fetch(
    client: &Client,
    url: &str,
    limit: u64,
    progress: Option<&AppHandle>,
) -> Result<Vec<u8>, String> {
    let timeout = if progress.is_some() { 180 } else { 15 };
    let mut response = client
        .get(url)
        .timeout(Duration::from_secs(timeout))
        .send()
        .await
        .map_err(|_| "无法连接 GitHub，请稍后重试")?;
    if !response.status().is_success() {
        return Err(match response.status().as_u16() {
            403 | 429 => "GitHub 暂时限制请求，请稍后重试".into(),
            status => format!("GitHub 请求失败（{status}）"),
        });
    }
    if response.content_length().is_some_and(|len| len > limit) {
        return Err(UNVERIFIED.into());
    }
    let mut data = Vec::new();
    let mut last = 0;
    while let Some(chunk) = response.chunk().await.map_err(|_| "下载中断，请重试")? {
        if data.len() as u64 + chunk.len() as u64 > limit {
            return Err(UNVERIFIED.into());
        }
        data.extend_from_slice(&chunk);
        if let Some(app) = progress {
            let percent = data.len() as u64 * 100 / limit;
            if percent > last {
                let _ = app.emit("update:progress", percent);
                last = percent;
            }
        }
    }
    Ok(data)
}

async fn latest(client: &Client) -> Result<Release, String> {
    match fetch(client, API, 2 * 1024 * 1024, None).await {
        Ok(data) => serde_json::from_slice(&data).map_err(|_| "无法读取 GitHub 版本信息".into()),
        Err(reason) => latest_from_redirect(client).await.map_err(|_| reason),
    }
}

// Public API quotas can be shared across a network. The official /latest
// redirect names the same release without requiring an account or a token.
async fn latest_from_redirect(client: &Client) -> Result<Release, String> {
    let response = client
        .head("https://github.com/wuxutian2-bot/skill-dock/releases/latest")
        .timeout(Duration::from_secs(12))
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|_| "无法打开发布页")?;
    let tag = response
        .url()
        .as_str()
        .strip_prefix("https://github.com/wuxutian2-bot/skill-dock/releases/tag/")
        .ok_or("无法确认最新版本")?;
    let mut release = Release {
        tag_name: tag.into(),
        draft: false,
        prerelease: false,
        assets: vec![],
    };
    if release.offer(CURRENT, &[])?.is_some() {
        let url = format!("{DOWNLOAD}/{tag}/{MANIFEST}");
        if let Ok(data) = fetch(client, &url, 64 * 1024, None).await {
            let entries: Manifest = serde_json::from_slice(&data).map_err(|_| UNVERIFIED)?;
            let asset = |name, size| Asset {
                name,
                size,
                state: "uploaded".into(),
                digest: None,
            };
            release
                .assets
                .push(asset(MANIFEST.into(), data.len() as u64));
            release.assets.extend(
                entries
                    .into_iter()
                    .filter(|(name, _)| name != MANIFEST)
                    .map(|(name, entry)| asset(name, entry.size)),
            );
        }
    }
    Ok(release)
}

#[tauri::command]
pub(crate) async fn check_update() -> Result<Status, String> {
    let release = latest(&client()?).await?;
    let offer = release.offer(CURRENT, platform::suffixes())?;
    Ok(Status {
        current: CURRENT,
        can_install: offer.as_ref().is_some_and(|o| o.package.is_some()),
        latest: offer.map(|o| o.version.to_string()),
    })
}

fn verify(asset: &Asset, bytes: &[u8], manifest: &[u8], public_key: &str) -> Result<(), String> {
    let signatures: Manifest = serde_json::from_slice(manifest).map_err(|_| UNVERIFIED)?;
    let signed = signatures
        .get(&asset.name)
        .filter(|entry| entry.size == asset.size)
        .ok_or(UNVERIFIED)?;
    let sig = STANDARD.decode(&signed.signature).map_err(|_| UNVERIFIED)?;
    let key = STANDARD.decode(public_key.trim()).map_err(|_| UNVERIFIED)?;
    let sha = digest::digest(&digest::SHA256, bytes);
    let hex: String = sha.as_ref().iter().map(|b| format!("{b:02x}")).collect();
    let hash = format!("sha256:{hex}");
    if asset.size != bytes.len() as u64 || asset.digest.as_ref().is_some_and(|d| *d != hash) {
        return Err(UNVERIFIED.into());
    }
    let message = format!("{}\n{hash}", asset.name);
    signature::UnparsedPublicKey::new(&signature::ED25519, key)
        .verify(message.as_bytes(), &sig)
        .map_err(|_| UNVERIFIED.into())
}

#[tauri::command]
pub(crate) async fn install_update(app: AppHandle, version: String) -> Result<(), String> {
    // The renderer selects only the displayed version, never a URL, path, or command.
    let _guard = INSTALL.try_lock().map_err(|_| "正在更新，请稍候")?;
    let client = client()?;
    let release = latest(&client).await?;
    let offer = release
        .offer(CURRENT, platform::suffixes())?
        .filter(|o| o.version.to_string() == version)
        .ok_or("版本已变化，请重新检查更新")?;
    let (asset, manifest) = offer.package.ok_or("当前系统暂无可验证的更新包")?;
    let url = |name: &str| format!("{DOWNLOAD}/{}/{name}", release.tag_name);
    let signatures = fetch(&client, &url(MANIFEST), manifest.size, None).await?;
    let bytes = fetch(&client, &url(&asset.name), asset.size, Some(&app)).await?;
    verify(asset, &bytes, &signatures, PUBLIC_KEY)?;
    let name = asset.name.clone();
    tauri::async_runtime::spawn_blocking(move || platform::install(&name, &bytes))
        .await
        .map_err(|_| "更新进程异常退出")??;
    app.exit(0);
    Ok(())
}
