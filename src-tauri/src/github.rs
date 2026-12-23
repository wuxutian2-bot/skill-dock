use crate::models::{GithubLookupResult, GithubRepoSummary, SkillEntry, StoreData};
use crate::scanner::extract_github_repos_from_text;
use crate::store::{get_fresh_cached_lookup, now_epoch_secs};
use base64::Engine;
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, AUTHORIZATION, USER_AGENT};
use serde::Deserialize;
use std::process::Command;
use std::time::Duration;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Debug, Deserialize)]
struct GhRepoApi {
    full_name: String,
    html_url: String,
    description: Option<String>,
    stargazers_count: u64,
    forks_count: u64,
    language: Option<String>,
    topics: Option<Vec<String>>,
    default_branch: Option<String>,
    updated_at: Option<String>,
    license: Option<GhLicense>,
}

#[derive(Debug, Deserialize)]
struct GhLicense {
    spdx_id: Option<String>,
    name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GhRepoSearchResp {
    items: Vec<GhRepoApi>,
}

#[derive(Debug, Deserialize)]
struct GhReadmeResp {
    content: Option<String>,
    encoding: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GhCodeSearchResp {
    items: Vec<GhCodeItem>,
}

#[derive(Debug, Deserialize)]
struct GhCodeItem {
    repository: GhCodeRepo,
}

#[derive(Debug, Deserialize)]
struct GhCodeRepo {
    full_name: String,
}

fn read_gh_cli_token() -> Option<String> {
    let mut cmd = Command::new("gh");
    cmd.args(["auth", "token"]);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let output = cmd.output().ok()?;
    if !output.status.success() {
        return None;
    }
    let token = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if token.len() > 10 {
        Some(token)
    } else {
        None
    }
}

fn build_client(token: Option<&str>) -> Result<reqwest::Client, String> {
    let mut headers = HeaderMap::new();
    headers.insert(USER_AGENT, HeaderValue::from_static("SkillIsland/1.0"));
    headers.insert(
        ACCEPT,
        HeaderValue::from_static("application/vnd.github+json"),
    );
    if let Some(tok) = token {
        if let Ok(val) = HeaderValue::from_str(&format!("Bearer {tok}")) {
            headers.insert(AUTHORIZATION, val);
        }
    }
    reqwest::Client::builder()
        .default_headers(headers)
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| format!("创建网络客户端失败: {e}"))
}

fn to_summary(repo: GhRepoApi, match_reason: String, score: i32) -> GithubRepoSummary {
    let license = repo.license.and_then(|l| {
        l.spdx_id
            .filter(|s| s != "NOASSERTION")
            .or(l.name)
    });
    GithubRepoSummary {
        full_name: repo.full_name,
        html_url: repo.html_url,
        description: repo.description,
        stars: repo.stargazers_count,
        forks: repo.forks_count,
        language: repo.language,
        topics: repo.topics.unwrap_or_default(),
        default_branch: repo.default_branch.unwrap_or_else(|| "main".to_string()),
        updated_at: repo.updated_at,
        license,
        match_reason,
        score,
    }
}

pub fn build_browser_search_url(skill: &SkillEntry) -> String {
    let term = if !skill.slug.trim().is_empty() {
        &skill.slug
    } else {
        &skill.name
    };
    let raw = format!("{term} skill");
    let q = urlencoding::encode(&raw);
    format!("https://github.com/search?q={q}&type=repositories")
}

pub fn parse_github_repo_input(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if let Some(repo) = extract_github_repos_from_text(trimmed).into_iter().next() {
        return Some(repo);
    }
    let clean = trimmed
        .trim_matches('/')
        .strip_suffix(".git")
        .unwrap_or(trimmed.trim_matches('/'));
    let parts: Vec<&str> = clean.split('/').collect();
    if parts.len() == 2
        && !parts[0].is_empty()
        && !parts[1].is_empty()
        && parts
            .iter()
            .all(|p| p.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')))
    {
        return Some(format!("{}/{}", parts[0], parts[1]));
    }
    None
}

async fn fetch_repo(client: &reqwest::Client, full_name: &str) -> Result<GhRepoApi, (u16, String)> {
    let url = format!("https://api.github.com/repos/{full_name}");
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| (0u16, format!("网络请求失败: {e}")))?;
    let status = resp.status().as_u16();
    if !resp.status().is_success() {
        return Err((status, format!("GitHub 返回状态码 {status}")));
    }
    resp.json::<GhRepoApi>()
        .await
        .map_err(|e| (status, format!("解析仓库信息失败: {e}")))
}

async fn fetch_readme(client: &reqwest::Client, full_name: &str) -> Option<(String, String)> {
    let url = format!("https://api.github.com/repos/{full_name}/readme");
    let resp = client.get(&url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let payload = resp.json::<GhReadmeResp>().await.ok()?;
    if payload.encoding.as_deref() == Some("base64") {
        let raw_b64 = payload.content?.replace(['\n', '\r'], "");
        let bytes = base64::engine::general_purpose::STANDARD.decode(raw_b64).ok()?;
        let text = String::from_utf8_lossy(&bytes).to_string();
        return Some((text, "README.md".to_string()));
    }
    None
}

fn score_repo_candidate(repo: &GhRepoApi, slug: &str, name: &str) -> (i32, String) {
    let repo_full = repo.full_name.to_lowercase();
    let repo_name = repo_full.split('/').nth(1).unwrap_or(&repo_full);
    let desc = repo.description.as_deref().unwrap_or("").to_lowercase();
    let slug_l = slug.to_lowercase();
    let name_l = name.to_lowercase();
    let slug_compact = slug_l.replace(['-', '_', ' '], "");

    let mut score: i32 = 0;
    let mut reasons: Vec<&str> = Vec::new();

    if repo_name == slug_l || repo_name == name_l {
        score += 120;
        reasons.push("仓库名精确匹配");
    } else if repo_name.contains(&slug_l) || (!slug_compact.is_empty() && repo_name.replace(['-', '_'], "").contains(&slug_compact)) {
        score += 75;
        reasons.push("仓库名包含 Skill 名");
    } else if desc.contains(&slug_l) || desc.contains(&name_l) {
        score += 40;
        reasons.push("简介提及该 Skill");
    }

    let skill_keywords = ["skill", "agent", "claude", "codex", "openclaw", "clawhub", "mcp", "cursor", "antigravity"];
    let topics_joined = repo
        .topics
        .as_deref()
        .unwrap_or(&[])
        .join(" ")
        .to_lowercase();

    let combined = format!("{repo_full} {desc} {topics_joined}");
    let hits = skill_keywords.iter().filter(|kw| combined.contains(**kw)).count();
    if hits > 0 {
        score += (hits as i32).min(4) * 18;
        reasons.push("Agent/Skill 生态相关");
    }

    // Star boost (logarithmic so mega unrelated repos don't always dominate)
    let star_bonus = ((repo.stargazers_count as f64 + 1.0).log10() * 14.0) as i32;
    score += star_bonus;

    let reason = if reasons.is_empty() {
        "GitHub 关键词检索匹配".to_string()
    } else {
        reasons.join(" · ")
    };
    (score, reason)
}

async fn search_github_candidates(
    client: &reqwest::Client,
    skill: &SkillEntry,
    used_gh_auth: bool,
) -> Result<Vec<GithubRepoSummary>, (u16, String)> {
    let mut collected: Vec<GithubRepoSummary> = Vec::new();
    let term = if !skill.slug.trim().is_empty() {
        skill.slug.trim()
    } else {
        skill.name.trim()
    };

    // Query 1: focused skill query
    let queries = vec![
        format!("{term} skill in:name,description,readme"),
        format!("{term} in:name"),
    ];

    for (idx, q) in queries.iter().enumerate() {
        let url = format!(
            "https://api.github.com/search/repositories?q={}&per_page=8&sort=stars&order=desc",
            urlencoding::encode(q)
        );
        let resp = match client.get(&url).send().await {
            Ok(r) => r,
            Err(e) => {
                if collected.is_empty() {
                    return Err((0, format!("连接 GitHub 失败: {e}")));
                }
                break;
            }
        };
        let status = resp.status().as_u16();
        if status == 403 || status == 429 {
            if collected.is_empty() {
                return Err((status, "GitHub API 触发频率限制，请稍后重试或登录 gh CLI".to_string()));
            }
            break;
        }
        if !resp.status().is_success() {
            continue;
        }
        if let Ok(parsed) = resp.json::<GhRepoSearchResp>().await {
            for item in parsed.items {
                if collected
                    .iter()
                    .any(|c| c.full_name.eq_ignore_ascii_case(&item.full_name))
                {
                    continue;
                }
                let (score, reason) = score_repo_candidate(&item, &skill.slug, &skill.name);
                collected.push(to_summary(item, reason, score));
            }
        }
        // If query 1 already found a very strong match, no need for query 2
        if idx == 0 && collected.iter().any(|c| c.score >= 130) {
            break;
        }
    }

    // Optional code search for SKILL.md when authenticated (code search requires auth on GitHub)
    if used_gh_auth && collected.iter().all(|c| c.score < 120) {
        let code_q = format!("\"{term}\" filename:SKILL.md");
        let url = format!(
            "https://api.github.com/search/code?q={}&per_page=5",
            urlencoding::encode(&code_q)
        );
        if let Ok(resp) = client.get(&url).send().await {
            if resp.status().is_success() {
                if let Ok(parsed) = resp.json::<GhCodeSearchResp>().await {
                    for item in parsed.items.into_iter().take(3) {
                        if collected
                            .iter()
                            .any(|c| c.full_name.eq_ignore_ascii_case(&item.repository.full_name))
                        {
                            continue;
                        }
                        if let Ok(repo) = fetch_repo(client, &item.repository.full_name).await {
                            let (base_score, _) = score_repo_candidate(&repo, &skill.slug, &skill.name);
                            collected.push(to_summary(
                                repo,
                                "仓库内含匹配 SKILL.md".to_string(),
                                base_score + 65,
                            ));
                        }
                    }
                }
            }
        }
    }

    collected.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| b.stars.cmp(&a.stars)));
    collected.truncate(6);
    Ok(collected)
}

pub async fn lookup_github_for_skill(
    skill: &SkillEntry,
    store: &mut StoreData,
    force_refresh: bool,
) -> GithubLookupResult {
    if !force_refresh {
        if let Some(cached) = get_fresh_cached_lookup(store, &skill.id) {
            return cached;
        }
    }

    let search_url = build_browser_search_url(skill);
    let token = read_gh_cli_token();
    let used_gh_auth = token.is_some();

    let client = match build_client(token.as_deref()) {
        Ok(c) => c,
        Err(msg) => {
            return GithubLookupResult {
                skill_id: skill.id.clone(),
                status: "offline".to_string(),
                message: Some(msg),
                source: "none".to_string(),
                primary: None,
                readme_markdown: None,
                readme_source: None,
                candidates: Vec::new(),
                search_url,
                fetched_at: now_epoch_secs(),
                from_cache: false,
                used_gh_auth,
            };
        }
    };

    // Tier 1: Manual binding
    if let Some(manual_repo) = store.manual_bindings.get(&skill.id).cloned() {
        let res = fetch_specific_repo(
            &client,
            skill,
            &manual_repo,
            "manual",
            "已手动绑定仓库",
            search_url,
            used_gh_auth,
            Vec::new(),
        )
        .await;
        store.github_cache.insert(skill.id.clone(), res.clone());
        return res;
    }

    // Tier 2: Explicit repo extracted from local .git/config, SKILL.md, or _meta.json
    if let Some(explicit_repo) = skill.explicit_github_repos.first() {
        let mut extra_candidates = Vec::new();
        for other in skill.explicit_github_repos.iter().skip(1).take(3) {
            if let Ok(r) = fetch_repo(&client, other).await {
                extra_candidates.push(to_summary(r, "本地文档中提及的仓库".to_string(), 140));
            }
        }
        let res = fetch_specific_repo(
            &client,
            skill,
            explicit_repo,
            "explicit",
            "从本地 SKILL.md / Git 信息直接解析",
            search_url.clone(),
            used_gh_auth,
            extra_candidates,
        )
        .await;
        if res.status == "found" {
            store.github_cache.insert(skill.id.clone(), res.clone());
            return res;
        }
    }

    // Tier 3: Smart GitHub search
    match search_github_candidates(&client, skill, used_gh_auth).await {
        Ok(candidates) if !candidates.is_empty() => {
            let primary = candidates[0].clone();
            let readme = fetch_readme(&client, &primary.full_name).await;
            let (readme_markdown, readme_source) = match readme {
                Some((md, src)) => (Some(md), Some(src)),
                None => (None, None),
            };
            let result = GithubLookupResult {
                skill_id: skill.id.clone(),
                status: "found".to_string(),
                message: None,
                source: "search".to_string(),
                primary: Some(primary),
                readme_markdown,
                readme_source,
                candidates,
                search_url,
                fetched_at: now_epoch_secs(),
                from_cache: false,
                used_gh_auth,
            };
            store.github_cache.insert(skill.id.clone(), result.clone());
            result
        }
        Ok(_) => {
            let result = GithubLookupResult {
                skill_id: skill.id.clone(),
                status: "not_found".to_string(),
                message: Some("未在 GitHub 找到高匹配仓库，可手动绑定或点下方按钮去网页搜索".to_string()),
                source: "none".to_string(),
                primary: None,
                readme_markdown: None,
                readme_source: None,
                candidates: Vec::new(),
                search_url,
                fetched_at: now_epoch_secs(),
                from_cache: false,
                used_gh_auth,
            };
            store.github_cache.insert(skill.id.clone(), result.clone());
            result
        }
        Err((code, msg)) => {
            let status = if code == 403 || code == 429 {
                "rate_limited"
            } else {
                "offline"
            };
            GithubLookupResult {
                skill_id: skill.id.clone(),
                status: status.to_string(),
                message: Some(msg),
                source: "none".to_string(),
                primary: None,
                readme_markdown: None,
                readme_source: None,
                candidates: Vec::new(),
                search_url,
                fetched_at: now_epoch_secs(),
                from_cache: false,
                used_gh_auth,
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn fetch_specific_repo(
    client: &reqwest::Client,
    skill: &SkillEntry,
    repo_full_name: &str,
    source: &str,
    reason: &str,
    search_url: String,
    used_gh_auth: bool,
    mut extra_candidates: Vec<GithubRepoSummary>,
) -> GithubLookupResult {
    match fetch_repo(client, repo_full_name).await {
        Ok(api_repo) => {
            let summary = to_summary(api_repo, reason.to_string(), 200);
            let readme = fetch_readme(client, &summary.full_name).await;
            let (readme_markdown, readme_source) = match readme {
                Some((md, src)) => (Some(md), Some(src)),
                None => (None, None),
            };
            let mut candidates = vec![summary.clone()];
            candidates.append(&mut extra_candidates);
            GithubLookupResult {
                skill_id: skill.id.clone(),
                status: "found".to_string(),
                message: None,
                source: source.to_string(),
                primary: Some(summary),
                readme_markdown,
                readme_source,
                candidates,
                search_url,
                fetched_at: now_epoch_secs(),
                from_cache: false,
                used_gh_auth,
            }
        }
        Err((code, msg)) => GithubLookupResult {
            skill_id: skill.id.clone(),
            status: if code == 403 || code == 429 {
                "rate_limited".to_string()
            } else {
                "not_found".to_string()
            },
            message: Some(format!("拉取 {repo_full_name} 失败：{msg}")),
            source: source.to_string(),
            primary: None,
            readme_markdown: None,
            readme_source: None,
            candidates: Vec::new(),
            search_url,
            fetched_at: now_epoch_secs(),
            from_cache: false,
            used_gh_auth,
        },
    }
}

pub async fn bind_github_repo(
    skill: &SkillEntry,
    repo_input: &str,
    store: &mut StoreData,
) -> Result<GithubLookupResult, String> {
    let full_name = parse_github_repo_input(repo_input)
        .ok_or_else(|| "请输入有效的 GitHub 仓库地址，例如 owner/repo 或 https://github.com/owner/repo".to_string())?;
    store
        .manual_bindings
        .insert(skill.id.clone(), full_name.clone());
    store.github_cache.remove(&skill.id);
    Ok(lookup_github_for_skill(skill, store, true).await)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_github_inputs() {
        assert_eq!(
            parse_github_repo_input("https://github.com/anthropics/skills"),
            Some("anthropics/skills".to_string())
        );
        assert_eq!(
            parse_github_repo_input("obra/superpowers"),
            Some("obra/superpowers".to_string())
        );
        assert_eq!(parse_github_repo_input("invalid repo string!"), None);
    }

    #[test]
    fn scores_exact_skill_match_higher() {
        let exact = GhRepoApi {
            full_name: "user/brainstorming".to_string(),
            html_url: "https://github.com/user/brainstorming".to_string(),
            description: Some("Claude agent skill for brainstorming".to_string()),
            stargazers_count: 120,
            forks_count: 10,
            language: Some("Markdown".to_string()),
            topics: Some(vec!["claude-skill".to_string()]),
            default_branch: Some("main".to_string()),
            updated_at: None,
            license: None,
        };
        let generic = GhRepoApi {
            full_name: "other/random-tool".to_string(),
            html_url: "https://github.com/other/random-tool".to_string(),
            description: Some("Unrelated utility".to_string()),
            stargazers_count: 5000,
            forks_count: 100,
            language: Some("Go".to_string()),
            topics: None,
            default_branch: Some("main".to_string()),
            updated_at: None,
            license: None,
        };
        let (s1, _) = score_repo_candidate(&exact, "brainstorming", "brainstorming");
        let (s2, _) = score_repo_candidate(&generic, "brainstorming", "brainstorming");
        assert!(s1 > s2, "Expected exact skill match ({s1}) > generic repo ({s2})");
    }
}
