//! Generic XenForo live search, first-post download-link parser, and masked-link resolver.
//!
//! Uses user-configured base URLs (from `DownloadSource` with `kind: "xenforo"`) and
//! per-domain cookies from `site-auth.json`, with rate limiting and local disk caching.

use crate::ddl;
use crate::http;
use crate::paths::HubPaths;
use crate::site_auth::{self, SiteAuthTestResult};
use crate::sources;
use crate::store;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const MIN_REQUEST_INTERVAL: Duration = Duration::from_millis(1500);
const SEARCH_CACHE_TTL_SECS: u64 = 6 * 3600;

static LAST_FORUM_REQUEST: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();

fn pace_request() {
    let lock = LAST_FORUM_REQUEST.get_or_init(|| Mutex::new(None));
    let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(prev) = *guard {
        let elapsed = prev.elapsed();
        if elapsed < MIN_REQUEST_INTERVAL {
            std::thread::sleep(MIN_REQUEST_INTERVAL - elapsed);
        }
    }
    *guard = Some(Instant::now());
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn normalize_base_url(base_url: &str) -> Result<(String, String)> {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        bail!("Forum source URL is empty");
    }
    let url = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("https://{}", trimmed)
    };
    let domain = site_auth::normalize_domain(&url);
    if domain.is_empty() {
        bail!("Invalid forum source URL: {}", base_url);
    }
    Ok((url, domain))
}

fn cache_slug(domain: &str) -> String {
    domain
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn url_encode_query(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ForumSearchItem {
    pub thread_id: u64,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub creator: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rating: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub likes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub views: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_url: Option<String>,
    pub url: String,
    #[serde(default)]
    pub score: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ForumMirror {
    pub host: String,
    pub label: String,
    pub url: String,
    pub is_masked: bool,
    pub in_app_supported: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ForumBuild {
    pub label: String,
    pub platform: String,
    pub kind: String,
    pub mirrors: Vec<ForumMirror>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ForumThreadBuilds {
    pub thread_id: u64,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    pub signed_in: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archive_password: Option<String>,
    pub builds: Vec<ForumBuild>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ForumResolvedLink {
    pub url: String,
    pub host: String,
    pub in_app_supported: bool,
    pub requires_browser: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct CachedSearchEntry {
    at: u64,
    items: Vec<ForumSearchItem>,
}

fn forum_headers(paths: &HubPaths, base_url: &str, domain: &str) -> Result<BTreeMap<String, String>> {
    let auth = site_auth::load_store(paths);
    let headers = site_auth::headers_for_url(&auth, &format!("{}/", base_url));
    if !headers.contains_key("Cookie") {
        bail!(
            "Cookies for {} are not configured. Add them in Settings -> Site Auth.",
            domain
        );
    }
    Ok(headers)
}

fn looks_like_cloudflare(status: u16, body: &str) -> bool {
    if status == 403 || status == 503 {
        let lower = body.to_ascii_lowercase();
        if lower.contains("cf-browser-verification")
            || lower.contains("just a moment")
            || lower.contains("attention required")
            || lower.contains("cloudflare")
        {
            return true;
        }
    }
    false
}

/// Tests whether configured cookies allow authenticated access to a XenForo latest-updates endpoint.
pub fn test_auth(paths: &HubPaths, base_url: &str) -> SiteAuthTestResult {
    let (base, domain) = match normalize_base_url(base_url) {
        Ok(v) => v,
        Err(e) => {
            return SiteAuthTestResult {
                domain: site_auth::normalize_domain(base_url),
                ok: false,
                status: "invalid_url".to_string(),
                message: e.to_string(),
            };
        }
    };

    let auth = site_auth::load_store(paths);
    let headers = site_auth::headers_for_url(&auth, &format!("{}/", base));
    if !headers.contains_key("Cookie") {
        return SiteAuthTestResult {
            domain: domain.clone(),
            ok: false,
            status: "missing_cookies".to_string(),
            message: format!("No cookies saved for {}", domain),
        };
    }

    pace_request();
    let url = format!("{}/sam/latest_alpha/latest_data.php?cmd=list&cat=games&rows=1&page=1", base);
    let resp = match http::request_with_map("GET", &url, None, &headers, 25, true) {
        Ok(r) => r,
        Err(e) => {
            return SiteAuthTestResult {
                domain,
                ok: false,
                status: "network_error".to_string(),
                message: e.to_string(),
            };
        }
    };

    if looks_like_cloudflare(resp.status, &resp.body) {
        return SiteAuthTestResult {
            domain,
            ok: false,
            status: "cloudflare_blocked".to_string(),
            message: "Blocked by Cloudflare (HTTP 403). Update cf_clearance and match your browser User-Agent.".to_string(),
        };
    }

    if resp.status == 429 || resp.body.contains("limited amount of requests") {
        return SiteAuthTestResult {
            domain: domain.clone(),
            ok: false,
            status: "rate_limited".to_string(),
            message: format!("Rate limited by {}. Wait a moment and try again.", domain),
        };
    }

    if let Ok(json) = serde_json::from_str::<Value>(&resp.body) {
        if json.get("status").and_then(Value::as_str) == Some("ok") {
            return SiteAuthTestResult {
                domain: domain.clone(),
                ok: true,
                status: "ok".to_string(),
                message: format!("Authenticated with {}", domain),
            };
        }
        if let Some(msg) = json.get("msg").and_then(Value::as_str) {
            return SiteAuthTestResult {
                domain: domain.clone(),
                ok: false,
                status: "not_logged_in".to_string(),
                message: format!("{} rejected session: {}", domain, msg),
            };
        }
    }

    // Standard XenForo 2 forums do not expose `/sam/latest_alpha/latest_data.php`;
    // fall back to checking `data-logged-in` on the forum root page.
    pace_request();
    let root_url = format!("{}/", base);
    let root_resp = match http::request_with_map("GET", &root_url, None, &headers, 25, true) {
        Ok(r) => r,
        Err(e) => {
            return SiteAuthTestResult {
                domain,
                ok: false,
                status: "network_error".to_string(),
                message: e.to_string(),
            };
        }
    };
    if looks_like_cloudflare(root_resp.status, &root_resp.body) {
        return SiteAuthTestResult {
            domain,
            ok: false,
            status: "cloudflare_blocked".to_string(),
            message: "Blocked by Cloudflare (HTTP 403). Update cf_clearance and match your browser User-Agent.".to_string(),
        };
    }
    if root_resp.body.contains("data-logged-in=\"true\"") {
        return SiteAuthTestResult {
            domain: domain.clone(),
            ok: true,
            status: "ok".to_string(),
            message: format!("Authenticated with {} (XenForo)", domain),
        };
    }
    if root_resp.body.contains("data-logged-in=\"false\"") {
        return SiteAuthTestResult {
            domain: domain.clone(),
            ok: false,
            status: "not_logged_in".to_string(),
            message: format!("{} did not recognize your session — update cookies in Settings.", domain),
        };
    }

    SiteAuthTestResult {
        domain: domain.clone(),
        ok: false,
        status: format!("http_{}", root_resp.status),
        message: format!("Unexpected response from {} (HTTP {})", domain, root_resp.status),
    }
}

fn extract_thread_id_from_href(href: &str) -> Option<u64> {
    let lower = href.to_ascii_lowercase();
    let idx = lower.find("/threads/")?;
    let rest = &href[idx + "/threads/".len()..];
    let seg = rest.split(['/', '?', '#']).next().unwrap_or("");
    let num_part = seg.rsplit('.').next().unwrap_or(seg);
    if num_part.is_empty() || !num_part.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    num_part.parse::<u64>().ok()
}

fn strip_html_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

fn parse_xenforo_search_html(base: &str, html: &str, query: &str) -> Vec<ForumSearchItem> {
    let norm_query = sources::normalize_title(query);
    let mut seen_ids = std::collections::HashSet::new();
    let mut items = Vec::new();

    let lower = html.to_ascii_lowercase();
    let mut cursor = 0usize;
    while let Some(pos) = lower[cursor..].find("<h3") {
        let start = cursor + pos;
        let Some(end_rel) = lower[start..].find("</h3>") else {
            break;
        };
        let block = &html[start..start + end_rel + 5];
        let block_lower = &lower[start..start + end_rel + 5];
        cursor = start + end_rel + 5;

        if !block_lower.contains("contentrow-title") {
            continue;
        }
        let Some(a_pos) = block_lower.find("<a ") else {
            continue;
        };
        let a_slice = &block[a_pos..];
        let a_lower = &block_lower[a_pos..];
        let Some(href_pos) = a_lower.find("href=\"") else {
            continue;
        };
        let href_start = href_pos + 6;
        let Some(href_end) = a_slice[href_start..].find('"') else {
            continue;
        };
        let href = &a_slice[href_start..href_start + href_end];
        let Some(thread_id) = extract_thread_id_from_href(href) else {
            continue;
        };
        if !seen_ids.insert(thread_id) {
            continue;
        }

        let Some(gt_pos) = a_slice.find('>') else {
            continue;
        };
        let Some(close_a) = a_lower[gt_pos..].find("</a>") else {
            continue;
        };
        let inner = &a_slice[gt_pos + 1..gt_pos + close_a];
        let mut cleaned_inner = inner;
        while let Some(span_start) = cleaned_inner.to_ascii_lowercase().find("<span") {
            let lower_rem = cleaned_inner[span_start..].to_ascii_lowercase();
            if let Some(span_end) = lower_rem.find("</span>") {
                if lower_rem[..span_end].contains("label") && span_start == 0 {
                    cleaned_inner = cleaned_inner[span_start + span_end + 7..].trim_start();
                    continue;
                }
            }
            break;
        }
        let title = decode_html_entities(&strip_html_tags(cleaned_inner))
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if title.is_empty() {
            continue;
        }

        let norm_title = sources::normalize_title(&title);
        let score = if !norm_query.is_empty() && norm_title == norm_query {
            100
        } else if !norm_query.is_empty()
            && (norm_title.contains(&norm_query) || norm_query.contains(&norm_title))
        {
            85
        } else {
            65
        };

        items.push(ForumSearchItem {
            thread_id,
            title,
            creator: None,
            version: None,
            rating: None,
            likes: None,
            views: None,
            updated_at: None,
            cover_url: None,
            url: format!("{}/threads/{}/", base, thread_id),
            score,
        });
    }

    items.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.title.cmp(&b.title)));
    items.truncate(24);
    items
}

fn search_html_xenforo(
    base: &str,
    domain: &str,
    query: &str,
    headers: &BTreeMap<String, String>,
) -> Result<Vec<ForumSearchItem>> {
    pace_request();
    let url = format!(
        "{}/search/search?keywords={}&t=post&c[title_only]=1&o=relevance",
        base,
        url_encode_query(query)
    );
    let resp = http::request_with_map("GET", &url, None, headers, 25, true)
        .with_context(|| format!("Failed to query {} HTML search", domain))?;
    if looks_like_cloudflare(resp.status, &resp.body) {
        bail!(
            "Cloudflare blocked the {} request. Update cf_clearance and User-Agent in Settings -> Site Auth.",
            domain
        );
    }
    if resp.status == 429 {
        bail!(
            "{} rate limit reached. Please wait a minute before searching again.",
            domain
        );
    }
    if resp.body.contains("data-logged-in=\"false\"")
        && resp.body.to_ascii_lowercase().contains("you must be logged")
    {
        bail!(
            "{} requires an authenticated session. Update cookies in Settings -> Site Auth.",
            domain
        );
    }
    Ok(parse_xenforo_search_html(base, &resp.body, query))
}

fn search_cache_path(paths: &HubPaths, domain: &str) -> std::path::PathBuf {
    paths
        .providers_cache_dir()
        .join(format!("xenforo-{}.json", cache_slug(domain)))
}

/// Searches a XenForo latest-updates endpoint using a 6-hour local cache.
pub fn search(
    paths: &HubPaths,
    base_url: &str,
    query: &str,
    refresh: bool,
) -> Result<Vec<ForumSearchItem>> {
    let (base, domain) = normalize_base_url(base_url)?;
    let trimmed = query.trim();
    if trimmed.len() < 2 {
        return Ok(Vec::new());
    }

    let cache_key = trimmed.to_ascii_lowercase();
    let cache_file = search_cache_path(paths, &domain);
    let now = unix_now();
    let mut cache: HashMap<String, CachedSearchEntry> =
        store::read_json(&cache_file).unwrap_or_default();

    if !refresh {
        if let Some(entry) = cache.get(&cache_key) {
            if now.saturating_sub(entry.at) < SEARCH_CACHE_TTL_SECS {
                return Ok(entry.items.clone());
            }
        }
    }

    let headers = forum_headers(paths, &base, &domain)?;
    pace_request();
    let url = format!(
        "{}/sam/latest_alpha/latest_data.php?cmd=list&cat=games&page=1&sort=likes&rows=24&search={}",
        base,
        url_encode_query(trimmed)
    );
    let resp = http::request_with_map("GET", &url, None, &headers, 25, true)
        .with_context(|| format!("Failed to query {} search", domain))?;

    if looks_like_cloudflare(resp.status, &resp.body) {
        bail!(
            "Cloudflare blocked the {} request. Update cf_clearance and User-Agent in Settings -> Site Auth.",
            domain
        );
    }
    if resp.status == 429 || resp.body.contains("limited amount of requests") {
        bail!(
            "{} rate limit reached. Please wait a minute before searching again.",
            domain
        );
    }

    let mut items = if resp.status == 404 || serde_json::from_str::<Value>(&resp.body).is_err() {
        search_html_xenforo(&base, &domain, trimmed, &headers)?
    } else {
        let payload: Value = serde_json::from_str(&resp.body)
            .with_context(|| format!("Invalid JSON returned by {}", domain))?;
        if payload.get("status").and_then(Value::as_str) != Some("ok") {
            let msg = payload
                .get("msg")
                .and_then(Value::as_str)
                .unwrap_or("request refused (check your cookies)");
            bail!("{} error: {}", domain, msg);
        }

        let rows = payload
            .pointer("/msg/data")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        let norm_query = sources::normalize_title(trimmed);
        let mut parsed_items = Vec::with_capacity(rows.len());
        for row in rows {
            let Some(thread_id) = row.get("thread_id").and_then(Value::as_u64) else {
                continue;
            };
            let title = row
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if title.is_empty() {
                continue;
            }
            let norm_title = sources::normalize_title(&title);
            let score = if norm_title == norm_query {
                100
            } else if norm_title.contains(&norm_query) || norm_query.contains(&norm_title) {
                85
            } else {
                65
            };

            parsed_items.push(ForumSearchItem {
                thread_id,
                title,
                creator: row
                    .get("creator")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
                version: row
                    .get("version")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
                rating: row.get("rating").and_then(Value::as_f64),
                likes: row.get("likes").and_then(Value::as_u64),
                views: row.get("views").and_then(Value::as_u64),
                updated_at: row
                    .get("date")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
                cover_url: row
                    .get("cover")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| s.starts_with("https://"))
                    .map(str::to_string),
                url: format!("{}/threads/{}/", base, thread_id),
                score,
            });
        }
        parsed_items
    };

    items.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| b.likes.unwrap_or(0).cmp(&a.likes.unwrap_or(0)))
    });

    cache.retain(|_, v| now.saturating_sub(v.at) < SEARCH_CACHE_TTL_SECS);
    cache.insert(
        cache_key,
        CachedSearchEntry {
            at: now,
            items: items.clone(),
        },
    );
    let _ = store::write_json(&cache_file, &cache);

    Ok(items)
}

pub fn extract_thread_id(input: &str) -> Option<u64> {
    let trimmed = input.trim();
    if let Ok(id) = trimmed.parse::<u64>() {
        return Some(id);
    }
    let idx = trimmed.find("/threads/")?;
    let rest = &trimmed[idx + "/threads/".len()..];
    let seg = rest.split('/').next().unwrap_or("");
    let digits = seg.rsplit('.').next().unwrap_or(seg);
    digits.parse::<u64>().ok()
}

/// Fetches a thread page and parses its first-post download mirrors and archive password.
pub fn fetch_thread_builds(
    paths: &HubPaths,
    base_url: &str,
    thread_url_or_id: &str,
) -> Result<ForumThreadBuilds> {
    let (base, domain) = normalize_base_url(base_url)?;
    let thread_id = extract_thread_id(thread_url_or_id)
        .ok_or_else(|| anyhow::anyhow!("Invalid thread URL or ID: {}", thread_url_or_id))?;
    let headers = forum_headers(paths, &base, &domain)?;
    pace_request();

    let url = format!("{}/threads/{}/", base, thread_id);
    let resp = http::request_with_map("GET", &url, None, &headers, 25, true)
        .with_context(|| format!("Failed to fetch thread from {}", domain))?;

    if looks_like_cloudflare(resp.status, &resp.body) {
        bail!(
            "Cloudflare blocked the {} thread request. Update cf_clearance and User-Agent in Settings -> Site Auth.",
            domain
        );
    }
    if resp.status >= 400 {
        bail!("{} returned HTTP {} for thread {}", domain, resp.status, thread_id);
    }

    Ok(parse_thread_html(&domain, thread_id, &resp.body))
}

/// Resolves an ephemeral `<base>/masked/...` redirector link via AJAX POST.
pub fn resolve_masked_link(
    paths: &HubPaths,
    base_url: &str,
    masked_url: &str,
) -> Result<ForumResolvedLink> {
    let (base, domain) = normalize_base_url(base_url)?;
    let trimmed = masked_url.trim();
    let masked_marker = format!("{}/masked/", domain);
    if !trimmed.contains(&masked_marker) {
        let host = ddl::classify_host(trimmed);
        return Ok(ForumResolvedLink {
            url: trimmed.to_string(),
            in_app_supported: ddl::supports_in_app_download(&host),
            host,
            requires_browser: false,
            message: None,
        });
    }

    let mut headers = forum_headers(paths, &base, &domain)?;
    headers.insert("X-Requested-With".to_string(), "XMLHttpRequest".to_string());
    headers.insert("Referer".to_string(), trimmed.to_string());
    headers.insert("Origin".to_string(), base.clone());

    pace_request();
    let resp = http::request_with_map(
        "POST",
        trimmed,
        Some(("application/x-www-form-urlencoded", "xhr=1&download=1")),
        &headers,
        25,
        true,
    )
    .with_context(|| format!("Failed to resolve masked link on {}", domain))?;

    if looks_like_cloudflare(resp.status, &resp.body) {
        return Ok(ForumResolvedLink {
            url: trimmed.to_string(),
            host: domain,
            in_app_supported: false,
            requires_browser: true,
            message: Some("Cloudflare challenge required — open this mirror in your browser.".to_string()),
        });
    }

    if let Ok(json) = serde_json::from_str::<Value>(&resp.body) {
        let status = json.get("status").and_then(Value::as_str).unwrap_or("");
        let msg = json.get("msg").and_then(Value::as_str).unwrap_or("").trim();
        if status == "ok" && (msg.starts_with("http://") || msg.starts_with("https://")) {
            let host = ddl::classify_host(msg);
            return Ok(ForumResolvedLink {
                url: msg.to_string(),
                in_app_supported: ddl::supports_in_app_download(&host),
                host,
                requires_browser: false,
                message: None,
            });
        }
        if status == "captcha" {
            return Ok(ForumResolvedLink {
                url: trimmed.to_string(),
                host: domain,
                in_app_supported: false,
                requires_browser: true,
                message: Some("CAPTCHA required for this masked link — open in browser.".to_string()),
            });
        }
        if !msg.is_empty() {
            bail!("Masked link error: {}", msg);
        }
    }

    Ok(ForumResolvedLink {
        url: trimmed.to_string(),
        host: domain,
        in_app_supported: false,
        requires_browser: true,
        message: Some("Could not auto-resolve masked link — open in browser.".to_string()),
    })
}

// --- Clean-room HTML parser for XenForo first-post download sections ---

fn decode_html_entities(input: &str) -> String {
    input
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#039;", "'")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
}

fn strip_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    decode_html_entities(&out)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn extract_tag_inner<'a>(html: &'a str, open_needle: &str, close_tag: &str) -> Option<&'a str> {
    let start = html.find(open_needle)?;
    let after = &html[start + open_needle.len()..];
    let gt = after.find('>')?;
    let body = &after[gt + 1..];
    let end = body.find(close_tag)?;
    Some(&body[..end])
}

fn extract_attr(tag: &str, attr_name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let needle = format!("{}=", attr_name.to_ascii_lowercase());
    let idx = lower.find(&needle)?;
    let rest = tag[idx + needle.len()..].trim_start();
    let (quote, after) = if let Some(r) = rest.strip_prefix('"') {
        ('"', r)
    } else if let Some(r) = rest.strip_prefix('\'') {
        ('\'', r)
    } else {
        let end = rest
            .find(|c: char| c.is_whitespace() || c == '>')
            .unwrap_or(rest.len());
        return Some(decode_html_entities(&rest[..end]));
    };
    let end = after.find(quote)?;
    Some(decode_html_entities(&after[..end]))
}

fn classify_platform_and_kind(context: &str) -> (String, String) {
    let lower = context.to_ascii_lowercase();
    let platform = if lower.contains("linux") {
        "linux"
    } else if lower.contains("mac") || lower.contains("osx") {
        "mac"
    } else if lower.contains("android") || lower.contains("apk") {
        "android"
    } else if lower.contains("win") || lower.contains("pc") {
        "windows"
    } else {
        "unknown"
    };

    let kind = if lower.contains("patch") || lower.contains("hotfix") || lower.contains("fix") {
        "patch"
    } else if lower.contains("compress") || lower.contains("lite") {
        "compressed"
    } else if lower.contains("mod")
        || lower.contains("walkthrough")
        || lower.contains("cheat")
        || lower.contains("extra")
    {
        "extra"
    } else {
        "full"
    };

    (platform.to_string(), kind.to_string())
}

fn detect_archive_password(plain_text: &str) -> Option<String> {
    for line in plain_text.lines() {
        let lower = line.to_ascii_lowercase();
        for marker in ["password:", "pass:", "archive password:", "rar password:"] {
            if let Some(pos) = lower.find(marker) {
                let value = line[pos + marker.len()..].trim();
                let candidate = value
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .trim_matches(|c: char| matches!(c, '"' | '\'' | ',' | ';' | ')' | '('));
                if !candidate.is_empty()
                    && candidate.len() <= 64
                    && !candidate.eq_ignore_ascii_case("none")
                    && !candidate.eq_ignore_ascii_case("no")
                {
                    return Some(candidate.to_string());
                }
            }
        }
    }
    None
}

fn is_denied_domain(host: &str) -> bool {
    const DENIED: &[&str] = &[
        "patreon.com",
        "subscribestar.com",
        "subscribestar.adult",
        "boosty.to",
        "ko-fi.com",
        "itch.io",
        "steampowered.com",
        "steamcommunity.com",
        "gog.com",
        "discord.com",
        "discord.gg",
        "twitter.com",
        "x.com",
        "bsky.app",
        "youtube.com",
        "youtu.be",
        "reddit.com",
        "pixiv.net",
        "imgur.com",
        "vndb.org",
        "dlsite.com",
    ];
    DENIED
        .iter()
        .any(|d| host == *d || host.ends_with(&format!(".{}", d)))
}

pub fn parse_thread_html(base_domain: &str, thread_id: u64, html: &str) -> ForumThreadBuilds {
    let title = extract_tag_inner(html, "<h1", "</h1>")
        .map(strip_tags)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("Thread #{}", thread_id));

    let lower_html = html.to_ascii_lowercase();
    let signed_in = !lower_html.contains("data-logged-in=\"false\"")
        && !lower_html.contains("you must be logged in to see links")
        && !lower_html.contains("log in or register now");

    let post_html = html
        .find("class=\"bbWrapper\"")
        .map(|pos| {
            let slice = &html[pos..];
            let end = slice
                .find("</article>")
                .unwrap_or_else(|| slice.len().min(65536));
            &slice[..end]
        })
        .unwrap_or(html);

    let normalized_lines = post_html
        .replace("<br />", "\n")
        .replace("<br/>", "\n")
        .replace("<br>", "\n")
        .replace("</p>", "\n")
        .replace("</div>", "\n")
        .replace("</li>", "\n");

    let masked_marker = format!("{}/masked/", base_domain);
    let subdomain_suffix = format!(".{}", base_domain);

    let mut plain_lines = Vec::new();
    let mut builds: Vec<ForumBuild> = Vec::new();
    let mut current_label = "Download".to_string();

    for raw_line in normalized_lines.lines() {
        let plain = strip_tags(raw_line);
        if !plain.is_empty() {
            plain_lines.push(plain.clone());
        }

        let mut anchors: Vec<(String, String)> = Vec::new();
        let mut cursor = raw_line;
        while let Some(a_pos) = cursor.to_ascii_lowercase().find("<a ") {
            let from_a = &cursor[a_pos..];
            let Some(gt) = from_a.find('>') else { break };
            let open_tag = &from_a[..=gt];
            let after_open = &from_a[gt + 1..];
            let Some(close_pos) = after_open.to_ascii_lowercase().find("</a>") else {
                break;
            };
            let inner = strip_tags(&after_open[..close_pos]);
            if let Some(href) = extract_attr(open_tag, "href") {
                anchors.push((href, inner));
            }
            cursor = &after_open[close_pos + 4..];
        }

        if anchors.is_empty() {
            let trimmed = plain.trim().trim_end_matches(':').trim();
            if !trimmed.is_empty() && trimmed.len() <= 60 {
                let lower = trimmed.to_ascii_lowercase();
                if lower.contains("win")
                    || lower.contains("linux")
                    || lower.contains("mac")
                    || lower.contains("android")
                    || lower.contains("patch")
                    || lower.contains("compress")
                    || lower.contains("download")
                {
                    current_label = trimmed.to_string();
                }
            }
            continue;
        }

        if let Some(first_a) = raw_line.to_ascii_lowercase().find("<a ") {
            let prefix_text = strip_tags(&raw_line[..first_a])
                .trim()
                .trim_end_matches([':', '-', '–', '—'])
                .trim()
                .to_string();
            if !prefix_text.is_empty() && prefix_text.len() <= 50 {
                current_label = prefix_text;
            }
        }

        let mut line_mirrors = Vec::new();
        for (href, anchor_text) in anchors {
            let href = href.trim();
            if !href.starts_with("http://") && !href.starts_with("https://") {
                continue;
            }
            let is_masked = href.contains(&masked_marker);
            if !is_masked {
                let Some(dom) = site_auth::host_from_url(href) else {
                    continue;
                };
                if dom == base_domain || dom.ends_with(&subdomain_suffix) || is_denied_domain(&dom) {
                    continue;
                }
            }

            let host = if is_masked {
                ddl::classify_label(&anchor_text).unwrap_or_else(|| "masked".to_string())
            } else {
                ddl::classify_host(href)
            };
            let label = if anchor_text.is_empty() {
                host.clone()
            } else {
                anchor_text
            };
            let in_app_supported = if is_masked {
                host == "masked" || ddl::supports_in_app_download(&host)
            } else {
                ddl::supports_in_app_download(&host)
            };

            line_mirrors.push(ForumMirror {
                host,
                label,
                url: href.to_string(),
                is_masked,
                in_app_supported,
                part: None,
            });
        }

        if line_mirrors.is_empty() {
            continue;
        }

        let (platform, kind) = classify_platform_and_kind(&current_label);
        if let Some(existing) = builds
            .iter_mut()
            .find(|b| b.label == current_label && b.platform == platform && b.kind == kind)
        {
            existing.mirrors.extend(line_mirrors);
        } else {
            builds.push(ForumBuild {
                label: current_label.clone(),
                platform,
                kind,
                mirrors: line_mirrors,
            });
        }
    }

    let archive_password = detect_archive_password(&plain_lines.join("\n"));

    ForumThreadBuilds {
        thread_id,
        title,
        version: None,
        signed_in,
        archive_password,
        builds,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_thread_ids_from_urls_and_numbers() {
        assert_eq!(extract_thread_id("123456"), Some(123456));
        assert_eq!(
            extract_thread_id("https://forum.example.org/threads/my-game-v0-5.98765/"),
            Some(98765)
        );
        assert_eq!(
            extract_thread_id("https://forum.example.org/threads/42/"),
            Some(42)
        );
    }

    #[test]
    fn parses_first_post_builds_and_password() {
        let html = r#"
        <html><body>
        <h1 class="p-title-value">Demo Game [v0.8] [DevName]</h1>
        <article>
          <div class="bbWrapper">
            <b>Download</b><br>
            Password: secret123<br>
            Win: <a href="https://forum.example.org/masked/abc123">Pixeldrain</a> - <a href="https://mega.nz/file/123">MEGA</a><br>
            Linux: <a href="https://pixeldrain.com/u/XyZ12">Pixeldrain</a><br>
            <a href="https://patreon.com/dev">Patreon</a>
          </div>
        </article>
        </body></html>
        "#;

        let parsed = parse_thread_html("forum.example.org", 100, html);
        assert!(parsed.signed_in);
        assert_eq!(parsed.archive_password.as_deref(), Some("secret123"));
        assert_eq!(parsed.builds.len(), 2);
        assert_eq!(parsed.builds[0].platform, "windows");
        assert_eq!(parsed.builds[0].mirrors.len(), 2);
        assert!(parsed.builds[0].mirrors[0].is_masked);
        assert_eq!(parsed.builds[0].mirrors[0].host, "pixeldrain");
        assert_eq!(parsed.builds[1].platform, "linux");
        assert_eq!(parsed.builds[1].mirrors[0].host, "pixeldrain");
        assert!(parsed.builds[1].mirrors[0].in_app_supported);
    }

    #[test]
    fn parses_standard_xenforo_search_html() {
        let html = r#"
            <ol class="block-body">
              <li class="block-row block-row--separated">
                <h3 class="contentRow-title">
                  <a href="/threads/my-cool-game-v1-0.42195/"><span class="label label--primary">Ren'Py</span> My Cool Game [v1.0]</a>
                </h3>
              </li>
              <li class="block-row block-row--separated">
                <h3 class="contentRow-title">
                  <a href="/threads/42195/post-999">Duplicate thread</a>
                </h3>
              </li>
              <li class="block-row block-row--separated">
                <h3 class="contentRow-title">
                  <a href="/threads/another-title.8801/">Another &amp; Title</a>
                </h3>
              </li>
            </ol>
        "#;
        let items = parse_xenforo_search_html("https://forum.example.org", html, "My Cool Game");
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].thread_id, 42195);
        assert_eq!(items[0].title, "My Cool Game [v1.0]");
        assert_eq!(items[0].url, "https://forum.example.org/threads/42195/");
        assert_eq!(items[1].thread_id, 8801);
        assert_eq!(items[1].title, "Another & Title");
    }
}
