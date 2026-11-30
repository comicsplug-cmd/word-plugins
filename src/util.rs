use anyhow::{Context, Result};
use serde::de::DeserializeOwned;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::path::Path;
use std::time::Duration;

pub const USER_AGENT: &str = "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Mobile Safari/537.36";

pub const STRONG_CHALLENGE_MARKERS: &[&str] = &[
    "just a moment...",
    "attention required! | cloudflare",
    "enable javascript and cookies to continue",
    "checking your browser",
    "verify you are human",
    "cf-chl",
    "cf_chl",
    "anubis",
    "bot verification",
    "access denied",
    "you are being redirected...",
    "one moment...",
    "unusual traffic",
];

pub const WEAK_CHALLENGE_MARKERS: &[&str] = &["captcha", "cloudflare"];

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub fn now_iso() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

pub fn http_client(timeout_secs: u64) -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(timeout_secs.max(5)))
        .redirect(reqwest::redirect::Policy::limited(10))
        .build()
        .context("build HTTP client")
}

pub async fn read_json_url_or_file<T: DeserializeOwned>(
    client: &reqwest::Client,
    source: &str,
) -> Result<T> {
    let text = if source.starts_with("http://") || source.starts_with("https://") {
        let response = client
            .get(source)
            .send()
            .await
            .with_context(|| format!("fetch {source}"))?;
        anyhow::ensure!(
            response.status().is_success(),
            "{} returned {}",
            source,
            response.status()
        );
        response
            .text()
            .await
            .with_context(|| format!("read response from {source}"))?
    } else {
        tokio::fs::read_to_string(source)
            .await
            .with_context(|| format!("read {source}"))?
    };

    serde_json::from_str(&text).with_context(|| format!("parse JSON from {source}"))
}

pub async fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            tokio::fs::create_dir_all(parent)
                .await
                .with_context(|| format!("create {}", parent.display()))?;
        }
    }
    let text = serde_json::to_string_pretty(value).context("serialize JSON")?;
    tokio::fs::write(path, format!("{text}\n"))
        .await
        .with_context(|| format!("write {}", path.display()))
}

pub fn html_title(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let start = lower.find("<title")?;
    let open_end = lower[start..].find('>')? + start;
    let close = lower[open_end..].find("</title>")? + open_end;
    let raw = html[open_end + 1..close].trim();
    let mut title = decode_entities(raw);
    if title.len() > 200 {
        title.truncate(200);
    }
    if title.is_empty() {
        None
    } else {
        Some(title)
    }
}

fn decode_entities(value: &str) -> String {
    value
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
        .replace('\u{00a0}', " ")
}

pub fn detect_challenge_markers(html: &str) -> Vec<String> {
    let lower = html.to_ascii_lowercase();
    let mut found = Vec::new();
    for marker in STRONG_CHALLENGE_MARKERS
        .iter()
        .chain(WEAK_CHALLENGE_MARKERS.iter())
    {
        if lower.contains(marker) && !found.iter().any(|item| item == marker) {
            found.push((*marker).to_string());
        }
    }
    found
}

pub fn is_strong_marker(marker: &str) -> bool {
    let marker = marker.to_ascii_lowercase();
    STRONG_CHALLENGE_MARKERS
        .iter()
        .any(|candidate| marker.contains(candidate))
}

pub fn host_of(url: &str) -> Option<String> {
    url::Url::parse(url)
        .ok()
        .and_then(|parsed| parsed.host_str().map(str::to_string))
        .map(|host| host.trim_start_matches("www.").to_ascii_lowercase())
}

pub fn is_http_url(url: &str) -> bool {
    url::Url::parse(url)
        .map(|parsed| matches!(parsed.scheme(), "http" | "https"))
        .unwrap_or(false)
}

pub fn validate_source_id(id: &str) -> Result<()> {
    anyhow::ensure!(!id.is_empty(), "source id is empty");
    anyhow::ensure!(
        id.chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.')),
        "source id '{id}' contains unsupported characters"
    );
    anyhow::ensure!(id != "." && id != "..", "invalid source id '{id}'");
    Ok(())
}

pub fn plugin_language(language: &str) -> String {
    match language.trim().to_ascii_lowercase().as_str() {
        "english" | "en" => "en".to_string(),
        "spanish" | "español" | "es" => "es".to_string(),
        "french" | "français" | "fr" => "fr".to_string(),
        "german" | "deutsch" | "de" => "de".to_string(),
        "portuguese" | "português" | "pt" => "pt".to_string(),
        "italian" | "italiano" | "it" => "it".to_string(),
        "russian" | "русский" | "ru" => "ru".to_string(),
        "japanese" | "日本語" | "ja" => "ja".to_string(),
        "chinese" | "中文" | "zh" => "zh".to_string(),
        "korean" | "한국어" | "ko" => "ko".to_string(),
        "indonesian" | "bahasa indonesia" | "id" => "id".to_string(),
        "vietnamese" | "tiếng việt" | "vi" => "vi".to_string(),
        "thai" | "ไทย" | "th" => "th".to_string(),
        "turkish" | "türkçe" | "tr" => "tr".to_string(),
        "arabic" | "العربية" | "ar" => "ar".to_string(),
        "hindi" | "हिन्दी" | "hi" => "hi".to_string(),
        other => other.to_string(),
    }
}
