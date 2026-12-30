//! Generic JSON torrent search and authenticated `.torrent` fetcher.
//!
//! Uses user-configured base URLs (from `DownloadSource` with `kind: "torrentApi"`)
//! and optional Bearer tokens stored in `site-auth.json` under the source's domain.

use crate::http;
use crate::paths::HubPaths;
use crate::site_auth::{self, SiteAuthTestResult};
use crate::store;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const MIN_REQUEST_INTERVAL: Duration = Duration::from_millis(1100);
const SEARCH_CACHE_TTL_SECS: u64 = 24 * 3600;
const MAX_TORRENT_BYTES: usize = 14 * 1024 * 1024;

static LAST_API_REQUEST: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();

fn pace_request() {
    let lock = LAST_API_REQUEST.get_or_init(|| Mutex::new(None));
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
        bail!("Torrent API source URL is empty");
    }
    let url = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("https://{}", trimmed)
    };
    let domain = site_auth::normalize_domain(&url);
    if domain.is_empty() {
        bail!("Invalid torrent API source URL: {}", base_url);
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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TorrentApiItem {
    pub id: u64,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seeders: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leechers: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uploaded_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct CachedTorrentSearch {
    at: u64,
    results: Vec<TorrentApiItem>,
}

fn api_headers(
    paths: &HubPaths,
    base_url: &str,
    domain: &str,
    require_auth: bool,
) -> Result<BTreeMap<String, String>> {
    let auth = site_auth::load_store(paths);
    let mut headers = site_auth::headers_for_url(&auth, base_url);
    headers
        .entry("Accept".to_string())
        .or_insert_with(|| "application/json".to_string());

    if let Some(raw_auth) = headers.get("Authorization").cloned() {
        let trimmed = raw_auth.trim();
        if !trimmed.is_empty() && !trimmed.to_ascii_lowercase().starts_with("bearer ") {
            headers.insert("Authorization".to_string(), format!("Bearer {}", trimmed));
        }
    }

    if require_auth && !headers.contains_key("Authorization") {
        bail!(
            "Bearer token is not configured for {}. Add it in Settings -> Site Auth.",
            domain
        );
    }
    Ok(headers)
}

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

    let headers = match api_headers(paths, &base, &domain, false) {
        Ok(h) => h,
        Err(e) => {
            return SiteAuthTestResult {
                domain,
                ok: false,
                status: "error".to_string(),
                message: e.to_string(),
            };
        }
    };

    pace_request();
    let url = format!(
        "{}/api/torrents?page_size=1&page=0&sort=uploaded_DESC&categories=&search=game",
        base
    );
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

    if resp.status == 200 {
        let has_token = headers.contains_key("Authorization");
        return SiteAuthTestResult {
            domain: domain.clone(),
            ok: true,
            status: if has_token { "ok" } else { "search_only" }.to_string(),
            message: if has_token {
                format!("{} reachable (Bearer token configured)", domain)
            } else {
                format!(
                    "{} search reachable (add Bearer token to download .torrent files)",
                    domain
                )
            },
        };
    }

    SiteAuthTestResult {
        domain: domain.clone(),
        ok: false,
        status: format!("http_{}", resp.status),
        message: format!("{} returned HTTP {}", domain, resp.status),
    }
}

fn cache_path(paths: &HubPaths, domain: &str) -> PathBuf {
    paths
        .providers_cache_dir()
        .join(format!("torrent-api-{}.json", cache_slug(domain)))
}

/// Searches a torrent API endpoint by title (24-hour disk cache).
pub fn search(
    paths: &HubPaths,
    base_url: &str,
    query: &str,
    refresh: bool,
) -> Result<Vec<TorrentApiItem>> {
    let (base, domain) = normalize_base_url(base_url)?;
    let trimmed = query.trim();
    if trimmed.len() < 2 {
        return Ok(Vec::new());
    }

    let key = trimmed.to_ascii_lowercase();
    let now = unix_now();
    let path = cache_path(paths, &domain);
    let mut cache: HashMap<String, CachedTorrentSearch> =
        store::read_json(&path).unwrap_or_default();

    if !refresh {
        if let Some(entry) = cache.get(&key) {
            if now.saturating_sub(entry.at) < SEARCH_CACHE_TTL_SECS {
                return Ok(entry.results.clone());
            }
        }
    }

    let headers = api_headers(paths, &base, &domain, false)?;
    pace_request();
    let url = format!(
        "{}/api/torrents?page_size=30&page=0&sort=uploaded_DESC&categories=&search={}",
        base,
        url_encode_query(trimmed)
    );
    let resp = http::request_with_map("GET", &url, None, &headers, 25, true)
        .with_context(|| format!("Failed to query {} search", domain))?;
    if resp.status == 429 {
        bail!("{} rate limit reached. Try again shortly.", domain);
    }
    if resp.status >= 400 {
        bail!("{} search returned HTTP {}", domain, resp.status);
    }

    let payload: Value = serde_json::from_str(&resp.body)
        .with_context(|| format!("Invalid JSON returned by {}", domain))?;
    let rows = payload
        .pointer("/data/results")
        .or_else(|| payload.get("results"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let mut results = Vec::with_capacity(rows.len());
    for row in rows {
        let Some(id) = row
            .get("torrent_id")
            .or_else(|| row.get("id"))
            .and_then(Value::as_u64)
        else {
            continue;
        };
        let title = row
            .get("title")
            .or_else(|| row.get("name"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if title.is_empty() {
            continue;
        }
        results.push(TorrentApiItem {
            id,
            title,
            size_bytes: row
                .get("file_size")
                .or_else(|| row.get("size"))
                .and_then(Value::as_u64),
            seeders: row.get("seeders").and_then(Value::as_u64),
            leechers: row.get("leechers").and_then(Value::as_u64),
            uploaded_at: row
                .get("upload_date")
                .or_else(|| row.get("created_at"))
                .and_then(Value::as_str)
                .map(str::to_string),
            category: row
                .get("category_name")
                .or_else(|| row.get("category"))
                .and_then(Value::as_str)
                .map(str::to_string),
        });
    }

    cache.retain(|_, v| now.saturating_sub(v.at) < SEARCH_CACHE_TTL_SECS);
    cache.insert(
        key,
        CachedTorrentSearch {
            at: now,
            results: results.clone(),
        },
    );
    let _ = store::write_json(&path, &cache);
    Ok(results)
}

/// Downloads a `.torrent` file using the saved Bearer token and writes it to `dest_dir`.
pub fn fetch_torrent_file(
    paths: &HubPaths,
    base_url: &str,
    torrent_id: u64,
    dest_dir: &Path,
) -> Result<PathBuf> {
    let (base, domain) = normalize_base_url(base_url)?;
    let headers = api_headers(paths, &base, &domain, true)?;
    pace_request();

    let url = format!("{}/api/torrent/download/{}", base, torrent_id);
    let (status, bytes) = http::request_bytes_with_map(&url, &headers, 30, true)
        .with_context(|| format!("Failed to download .torrent from {}", domain))?;

    if status == 401 || status == 403 {
        bail!(
            "{} rejected your Bearer token (HTTP {}). Update it in Settings -> Site Auth.",
            domain,
            status
        );
    }
    if status == 404 {
        bail!("Torrent #{} not found on {}.", torrent_id, domain);
    }
    if status == 429 {
        bail!("{} rate limit reached. Try again shortly.", domain);
    }
    if status >= 400 || bytes.is_empty() || bytes.len() > MAX_TORRENT_BYTES {
        bail!("{} returned an invalid .torrent response (HTTP {})", domain, status);
    }
    if bytes.first() != Some(&b'd') || bytes.last() != Some(&b'e') {
        bail!("{} response is not a valid bencoded .torrent file", domain);
    }

    fs::create_dir_all(dest_dir)?;
    let out_path = dest_dir.join(format!("torrent-{}.torrent", torrent_id));
    fs::write(&out_path, &bytes)?;
    Ok(out_path)
}
