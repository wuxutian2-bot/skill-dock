use crate::models::AppSettings;
use crate::store::now_epoch_secs;
use regex::Regex;
use reqwest::header::{HeaderMap, HeaderValue, CONTENT_TYPE, USER_AGENT};
use serde_json::Value;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

const BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

#[derive(Clone)]
struct BingSession {
    ig: String,
    iid: String,
    key: String,
    token: String,
    fetched_at: u64,
    client: reqwest::Client,
}

static BING_SESSION: OnceLock<Mutex<Option<BingSession>>> = OnceLock::new();

pub fn text_fingerprint(text: &str) -> String {
    let mut h = DefaultHasher::new();
    text.hash(&mut h);
    format!("{:016x}", h.finish())
}

pub fn needs_zh_translation(text: &str) -> bool {
    let mut cjk = 0usize;
    let mut ascii_letters = 0usize;
    for ch in text.chars() {
        if ('\u{4e00}'..='\u{9fff}').contains(&ch) || ('\u{3400}'..='\u{4dbf}').contains(&ch) {
            cjk += 1;
        } else if ch.is_ascii_alphabetic() {
            ascii_letters += 1;
        }
    }
    if ascii_letters < 12 {
        return false;
    }
    let total = cjk + ascii_letters;
    if total == 0 {
        return false;
    }
    // If CJK accounts for less than 12% of letters, treat as non-Chinese
    (cjk * 100) / total < 12
}

async fn get_or_refresh_bing_session(force_refresh: bool) -> Result<BingSession, String> {
    let lock = BING_SESSION.get_or_init(|| Mutex::new(None));
    if !force_refresh {
        if let Ok(guard) = lock.lock() {
            if let Some(sess) = guard.as_ref() {
                if now_epoch_secs().saturating_sub(sess.fetched_at) < 720 {
                    return Ok(sess.clone());
                }
            }
        }
    }

    let mut headers = HeaderMap::new();
    headers.insert(USER_AGENT, HeaderValue::from_static(BROWSER_UA));

    let client = reqwest::Client::builder()
        .cookie_store(true)
        .default_headers(headers)
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| format!("初始化翻译客户端失败: {e}"))?;

    let html = client
        .get("https://cn.bing.com/translator")
        .send()
        .await
        .map_err(|e| format!("连接必应翻译失败: {e}"))?
        .text()
        .await
        .map_err(|e| format!("读取必应翻译页面失败: {e}"))?;

    static RE_IG: OnceLock<Regex> = OnceLock::new();
    static RE_IID: OnceLock<Regex> = OnceLock::new();
    static RE_TOKEN: OnceLock<Regex> = OnceLock::new();

    let ig = RE_IG
        .get_or_init(|| Regex::new(r#"IG:"([A-Za-z0-9]+)""#).unwrap())
        .captures(&html)
        .map(|c| c[1].to_string())
        .unwrap_or_default();

    let iid = RE_IID
        .get_or_init(|| Regex::new(r#"data-iid="([^"]+)""#).unwrap())
        .captures(&html)
        .map(|c| c[1].to_string())
        .unwrap_or_else(|| "translator.5028".to_string());

    let token_caps = RE_TOKEN
        .get_or_init(|| {
            Regex::new(r#"params_AbusePreventionHelper\s*=\s*\[(\d+),"([^"]+)""#).unwrap()
        })
        .captures(&html)
        .ok_or_else(|| "未能提取必应翻译会话令牌".to_string())?;

    let sess = BingSession {
        ig,
        iid,
        key: token_caps[1].to_string(),
        token: token_caps[2].to_string(),
        fetched_at: now_epoch_secs(),
        client,
    };

    if let Ok(mut guard) = lock.lock() {
        *guard = Some(sess.clone());
    }
    Ok(sess)
}

async fn translate_chunk_bing(text: &str, retry_fresh: bool) -> Result<String, String> {
    let sess = get_or_refresh_bing_session(retry_fresh).await?;
    let url = format!(
        "https://cn.bing.com/ttranslatev3?isVertical=1&IG={}&IID={}.1",
        sess.ig, sess.iid
    );
    let body = format!(
        "fromLang=auto-detect&text={}&to=zh-Hans&token={}&key={}",
        urlencoding::encode(text),
        urlencoding::encode(&sess.token),
        sess.key
    );

    let resp = sess
        .client
        .post(&url)
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await
        .map_err(|e| format!("必应翻译请求失败: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("必应翻译返回状态码 {}", resp.status().as_u16()));
    }

    let val: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析必应翻译结果失败: {e}"))?;

    if let Some(translated) = val
        .get(0)
        .and_then(|v| v.get("translations"))
        .and_then(|t| t.get(0))
        .and_then(|t| t.get("text"))
        .and_then(|s| s.as_str())
    {
        return Ok(translated.to_string());
    }

    Err(format!("必应翻译返回异常结构: {val}"))
}

async fn translate_chunk_mymemory(text: &str) -> Result<String, String> {
    // Use direct connection first (bypasses shared proxy IP rate limits on MyMemory)
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| format!("MyMemory 客户端失败: {e}"))?;

    let url = format!(
        "https://api.mymemory.translated.net/get?q={}&langpair=en|zh-CN",
        urlencoding::encode(text)
    );
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("MyMemory 请求失败: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("MyMemory 状态码 {}", resp.status().as_u16()));
    }

    let val: Value = resp
        .json()
        .await
        .map_err(|e| format!("MyMemory 解析失败: {e}"))?;

    let status_code = val
        .get("responseStatus")
        .and_then(|v| v.as_u64())
        .unwrap_or(200);
    if status_code != 200 {
        return Err(format!("MyMemory 响应状态 {status_code}"));
    }

    val.get("responseData")
        .and_then(|d| d.get("translatedText"))
        .and_then(|s| s.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| "MyMemory 无翻译结果".to_string())
}

async fn translate_chunk_openai(text: &str, settings: &AppSettings) -> Result<String, String> {
    let base = settings.ai_api_base.trim().trim_end_matches('/');
    let key = settings.ai_api_key.trim();
    let model = if settings.ai_model.trim().is_empty() {
        "gpt-4o-mini"
    } else {
        settings.ai_model.trim()
    };

    if base.is_empty() || key.is_empty() {
        return Err("未配置自定义 AI 接口".to_string());
    }

    let endpoint = if base.ends_with("/chat/completions") {
        base.to_string()
    } else {
        format!("{base}/chat/completions")
    };

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|e| format!("初始化 AI 翻译客户端失败: {e}"))?;

    let payload = serde_json::json!({
        "model": model,
        "temperature": 0.1,
        "messages": [
            {
                "role": "system",
                "content": "你是专业的技术文档翻译助手。将输入内容准确、简洁地翻译成简体中文。严格保留 Markdown 格式、占位符（如 __CODE0__）以及命令/代码原样，不要添加额外解释。"
            },
            {
                "role": "user",
                "content": text
            }
        ]
    });

    let resp = client
        .post(&endpoint)
        .bearer_auth(key)
        .json(&payload)
        .send()
        .await
        .map_err(|e| format!("AI 翻译请求失败: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("AI 接口返回状态码 {}", resp.status().as_u16()));
    }

    let val: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析 AI 返回失败: {e}"))?;

    val.get("choices")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("content"))
        .and_then(|s| s.as_str())
        .map(|s| s.trim().to_string())
        .ok_or_else(|| "AI 返回缺少译文内容".to_string())
}

async fn translate_single_chunk(text: &str, settings: &AppSettings) -> Result<String, String> {
    if text.trim().is_empty() {
        return Ok(text.to_string());
    }

    // 1. Optional user-configured OpenAI-compatible API
    if !settings.ai_api_base.trim().is_empty() && !settings.ai_api_key.trim().is_empty() {
        if let Ok(res) = translate_chunk_openai(text, settings).await {
            if !res.trim().is_empty() {
                return Ok(res);
            }
        }
    }

    // 2. Primary free engine: Bing Translator (with 1 auto-refresh retry if session expired)
    match translate_chunk_bing(text, false).await {
        Ok(res) => return Ok(res),
        Err(_) => {
            if let Ok(res) = translate_chunk_bing(text, true).await {
                return Ok(res);
            }
        }
    }

    // 3. Fallback free engine: MyMemory direct (split if > 420 chars)
    if text.chars().count() <= 440 {
        return translate_chunk_mymemory(text).await;
    }

    let subchunks = split_text_chunks(text, 400);
    let mut out = Vec::with_capacity(subchunks.len());
    for sc in subchunks {
        out.push(translate_chunk_mymemory(&sc).await?);
    }
    Ok(out.join("\n"))
}

pub fn split_text_chunks(text: &str, max_chars: usize) -> Vec<String> {
    let mut chunks: Vec<String> = Vec::new();
    let mut current = String::new();

    for line in text.lines() {
        let line_len = line.chars().count();
        if !current.is_empty() && current.chars().count() + line_len + 1 > max_chars {
            chunks.push(std::mem::take(&mut current));
        }
        if line_len > max_chars {
            // Split oversized single line by sentence/space
            let mut buf = String::new();
            for word in line.split_inclusive(|c: char| c.is_whitespace() || matches!(c, '.' | ';' | '!' | '?')) {
                if !buf.is_empty() && buf.chars().count() + word.chars().count() > max_chars {
                    chunks.push(std::mem::take(&mut buf));
                }
                buf.push_str(word);
            }
            if !buf.is_empty() {
                if !current.is_empty() {
                    current.push('\n');
                }
                current.push_str(&buf);
            }
        } else {
            if !current.is_empty() {
                current.push('\n');
            }
            current.push_str(line);
        }
    }

    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}

fn protect_inline_tokens(input: &str) -> (String, Vec<(String, String)>) {
    static RE_INLINE: OnceLock<Regex> = OnceLock::new();
    let re = RE_INLINE.get_or_init(|| {
        Regex::new(r"(`[^`\n]+`|https?://[^\s)\]>]+)").unwrap()
    });
    let mut placeholders: Vec<(String, String)> = Vec::new();
    let mut result = String::with_capacity(input.len());
    let mut last = 0;

    for m in re.find_iter(input) {
        result.push_str(&input[last..m.start()]);
        let token = format!("__TK{}__", placeholders.len());
        placeholders.push((token.clone(), m.as_str().to_string()));
        result.push_str(&token);
        last = m.end();
    }
    result.push_str(&input[last..]);
    (result, placeholders)
}

fn restore_inline_tokens(translated: &str, placeholders: &[(String, String)]) -> String {
    let mut out = translated.to_string();
    for (token, original) in placeholders {
        out = out.replace(token, original);
        // Handle occasional translator spacing around underscores
        let spaced = token.replace("__", "__ ");
        if out.contains(&spaced) {
            out = out.replace(&spaced, original);
        }
    }
    out
}

pub async fn translate_plain_to_zh(text: &str, settings: &AppSettings) -> Result<String, String> {
    if !needs_zh_translation(text) {
        return Ok(text.to_string());
    }
    let (masked, tokens) = protect_inline_tokens(text);
    let chunks = split_text_chunks(&masked, 800);
    let mut translated_parts = Vec::with_capacity(chunks.len());
    for chunk in chunks {
        let part = translate_single_chunk(&chunk, settings).await?;
        translated_parts.push(part);
    }
    let joined = translated_parts.join("\n");
    Ok(restore_inline_tokens(&joined, &tokens))
}

pub async fn translate_markdown_to_zh(md: &str, settings: &AppSettings) -> Result<String, String> {
    if !needs_zh_translation(md) {
        return Ok(md.to_string());
    }

    let normalized = md.replace("\r\n", "\n");
    // Strip YAML frontmatter from display translation (metadata is already shown in header)
    let body = if normalized.starts_with("---\n") {
        if let Some(end) = normalized[4..].find("\n---") {
            normalized[4 + end + 4..].trim_start_matches('\n')
        } else {
            normalized.as_str()
        }
    } else {
        normalized.as_str()
    };

    // Limit total translated length to keep response snappy for giant READMEs
    const MAX_PROSE_CHARS: usize = 10_000;
    let mut prose_budget = MAX_PROSE_CHARS;
    let mut truncated = false;

    enum Segment {
        Raw(String),
        Prose(String),
    }

    let mut segments: Vec<Segment> = Vec::new();
    let mut in_fence = false;
    let mut fence_marker = String::new();
    let mut current_raw = String::new();
    let mut current_prose = String::new();

    let flush_prose = |buf: &mut String, segs: &mut Vec<Segment>| {
        if !buf.is_empty() {
            segs.push(Segment::Prose(std::mem::take(buf)));
        }
    };
    let flush_raw = |buf: &mut String, segs: &mut Vec<Segment>| {
        if !buf.is_empty() {
            segs.push(Segment::Raw(std::mem::take(buf)));
        }
    };

    for line in body.lines() {
        let trimmed = line.trim_start();
        if !in_fence && (trimmed.starts_with("```") || trimmed.starts_with("~~~")) {
            flush_prose(&mut current_prose, &mut segments);
            in_fence = true;
            fence_marker = trimmed.chars().take(3).collect();
            current_raw.push_str(line);
            current_raw.push('\n');
            continue;
        }
        if in_fence {
            current_raw.push_str(line);
            current_raw.push('\n');
            if trimmed.starts_with(&fence_marker) {
                in_fence = false;
                flush_raw(&mut current_raw, &mut segments);
            }
            continue;
        }

        // Preserve pure badge / HTML / divider lines untouched
        if trimmed.is_empty()
            || trimmed.starts_with("<img")
            || trimmed.starts_with("<p align")
            || trimmed.starts_with("</p>")
            || trimmed.starts_with("<div")
            || trimmed.starts_with("</div>")
            || trimmed.starts_with("[![")
            || trimmed.starts_with("![")
            || trimmed == "---"
            || trimmed == "***"
        {
            flush_prose(&mut current_prose, &mut segments);
            current_raw.push_str(line);
            current_raw.push('\n');
            flush_raw(&mut current_raw, &mut segments);
            continue;
        }

        current_prose.push_str(line);
        current_prose.push('\n');
    }
    flush_prose(&mut current_prose, &mut segments);
    flush_raw(&mut current_raw, &mut segments);

    let mut output = String::with_capacity(body.len());

    for seg in segments {
        match seg {
            Segment::Raw(raw) => output.push_str(&raw),
            Segment::Prose(prose) => {
                if !needs_zh_translation(&prose) {
                    output.push_str(&prose);
                    continue;
                }
                if prose_budget == 0 {
                    truncated = true;
                    output.push_str(&prose);
                    continue;
                }
                let char_len = prose.chars().count();
                if char_len > prose_budget {
                    truncated = true;
                    prose_budget = 0;
                    output.push_str(&prose);
                    continue;
                }
                prose_budget = prose_budget.saturating_sub(char_len);

                let (masked, tokens) = protect_inline_tokens(&prose);
                let chunks = split_text_chunks(&masked, 820);
                let mut parts = Vec::with_capacity(chunks.len());
                for chunk in chunks {
                    let t = translate_single_chunk(&chunk, settings).await?;
                    parts.push(t);
                }
                let restored = restore_inline_tokens(&parts.join("\n"), &tokens);
                output.push_str(&restored);
                if !restored.ends_with('\n') {
                    output.push('\n');
                }
            }
        }
    }

    if truncated {
        output.push_str("\n\n> 💡 文档较长，已优先翻译前 10,000 字正文；下方保留原文，也可随时点击右上角切换完整原文。\n");
    }

    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_english_vs_chinese_accurately() {
        assert!(needs_zh_translation(
            "Comprehensive citation management for academic research."
        ));
        assert!(!needs_zh_translation(
            "使用 AMiner 开放平台 API 进行学术数据查询与分析。"
        ));
        assert!(!needs_zh_translation("v1.0.0"));
    }

    #[test]
    fn protects_and_restores_inline_code_and_urls() {
        let s = "Run `npx skills add foo/bar` and visit https://github.com/foo/bar now.";
        let (masked, tokens) = protect_inline_tokens(s);
        assert!(!masked.contains("npx skills"));
        assert!(!masked.contains("https://github.com"));
        let restored = restore_inline_tokens(&masked, &tokens);
        assert_eq!(restored, s);
    }

    #[test]
    fn splits_long_text_within_budget() {
        let text = "Line one is short.\nLine two is also short.\nLine three continues here.";
        let chunks = split_text_chunks(text, 30);
        assert!(chunks.len() >= 2);
        assert!(chunks.iter().all(|c| c.chars().count() <= 35));
    }
}
