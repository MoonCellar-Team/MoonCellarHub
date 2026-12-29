//! Clean-room RPDL (`dl.rpdl.net`) torrent search and authenticated `.torrent` fetcher.
//!
//! Search is public; downloading `.torrent` files requires a Bearer token stored in
//! `site-auth.json` under `dl.rpdl.net` (either as `Authorization: Bearer <token>` or raw token).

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

pub const RPDL_DOMAIN: &str = "dl.rpdl.net";
const RPDL_BASE_URL: &str = "https://dl.rpdl.net";
const MIN_REQUEST_INTERVAL: Duration = Duration::from_millis(1100);
const SEARCH_CACHE_TTL_SECS: u64 = 24 * 3600;
const MAX_TORRENT_BYTES: usize = 14 * 1024 * 1024;

static LAST_RPDL_REQUEST: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();

fn pace_request() {
    let lock = LAST_RPDL_REQUEST.get_or_init(|| Mutex::new(None));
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
pub struct RpdlTorrent {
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
struct CachedRpdlSearch {
    at: u64,
    results: Vec<RpdlTorrent>,
}

fn rpdl_headers(paths: &HubPaths, require_auth: bool) -> Result<BTreeMap<String, String>> {
    let auth = site_auth::load_store(paths);
    let mut headers = site_auth::headers_for_url(&auth, RPDL_BASE_URL);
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
        bail!("RPDL Bearer token is not configured. Add your token for dl.rpdl.net in Settings -> Site Auth.");
    }
    Ok(headers)
}

pub fn test_auth(paths: &HubPaths) -> SiteAuthTestResult {
    let headers = match rpdl_headers(paths, false) {
        Ok(h) => h,
        Err(e) => {
            return SiteAuthTestResult {
                domain: RPDL_DOMAIN.to_string(),
                ok: false,
                status: "error".to_string(),
                message: e.to_string(),
            };
        }
    };

    pace_request();
    let url = format!(
        "{}/api/torrents?page_size=1&page=0&sort=uploaded_DESC&categories=&search=game",
        RPDL_BASE_URL
    );
    let resp = match http::request_with_map("GET", &url, None, &headers, 25, true) {
        Ok(r) => r,
        Err(e) => {
            return SiteAuthTestResult {
                domain: RPDL_DOMAIN.to_string(),
                ok: false,
                status: "network_error".to_string(),
                message: e.to_string(),
            };
        }
    };

    if resp.status == 200 {
        let has_token = headers.contains_key("Authorization");
        return SiteAuthTestResult {
            domain: RPDL_DOMAIN.to_string(),
            ok: true,
            status: if has_token { "ok" } else { "search_only" }.to_string(),
            message: if has_token {
                "RPDL reachable (Bearer token configured)".to_string()
            } else {
                "RPDL search reachable (add Bearer token to download .torrent files)".to_string()
            },
        };
    }

    SiteAuthTestResult {
        domain: RPDL_DOMAIN.to_string(),
        ok: false,
        status: format!("http_{}", resp.status),
        message: format!("RPDL returned HTTP {}", resp.status),
    }
}

fn cache_path(paths: &HubPaths) -> PathBuf {
    paths.providers_cache_dir().join("rpdl-search.json")
}

/// Searches public RPDL torrents by title (24-hour disk cache).
pub fn search(paths: &HubPaths, query: &str, refresh: bool) -> Result<Vec<RpdlTorrent>> {
    let trimmed = query.trim();
    if trimmed.len() < 2 {
        return Ok(Vec::new());
    }

    let key = trimmed.to_ascii_lowercase();
    let now = unix_now();
    let path = cache_path(paths);
    let mut cache: HashMap<String, CachedRpdlSearch> = store::read_json(&path).unwrap_or_default();

    if !refresh {
        if let Some(entry) = cache.get(&key) {
            if now.saturating_sub(entry.at) < SEARCH_CACHE_TTL_SECS {
                return Ok(entry.results.clone());
            }
        }
    }

    let headers = rpdl_headers(paths, false)?;
    pace_request();
    let url = format!(
        "{}/api/torrents?page_size=30&page=0&sort=uploaded_DESC&categories=&search={}",
        RPDL_BASE_URL,
        url_encode_query(trimmed)
    );
    let resp = http::request_with_map("GET", &url, None, &headers, 25, true)
        .context("Failed to query RPDL search")?;
    if resp.status == 429 {
        bail!("RPDL rate limit reached. Try again shortly.");
    }
    if resp.status >= 400 {
        bail!("RPDL search returned HTTP {}", resp.status);
    }

    let payload: Value =
        serde_json::from_str(&resp.body).context("Invalid JSON returned by RPDL")?;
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
        results.push(RpdlTorrent {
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
        CachedRpdlSearch {
            at: now,
            results: results.clone(),
        },
    );
    let _ = store::write_json(&path, &cache);
    Ok(results)
}

/// Downloads a `.torrent` file from RPDL using the saved Bearer token and writes it to `dest_dir`.
pub fn fetch_torrent_file(paths: &HubPaths, torrent_id: u64, dest_dir: &Path) -> Result<PathBuf> {
    let headers = rpdl_headers(paths, true)?;
    pace_request();

    let url = format!("{}/api/torrent/download/{}", RPDL_BASE_URL, torrent_id);
    let (status, bytes) = http::request_bytes_with_map(&url, &headers, 30, true)
        .context("Failed to download .torrent from RPDL")?;

    if status == 401 || status == 403 {
        bail!("RPDL rejected your Bearer token (HTTP {}). Update it in Settings -> Site Auth.", status);
    }
    if status == 404 {
        bail!("RPDL torrent #{} not found.", torrent_id);
    }
    if status == 429 {
        bail!("RPDL rate limit reached. Try again shortly.");
    }
    if status >= 400 || bytes.is_empty() || bytes.len() > MAX_TORRENT_BYTES {
        bail!("RPDL returned an invalid .torrent response (HTTP {})", status);
    }
    if bytes.first() != Some(&b'd') || bytes.last() != Some(&b'e') {
        bail!("RPDL response is not a valid bencoded .torrent file");
    }

    fs::create_dir_all(dest_dir)?;
    let out_path = dest_dir.join(format!("rpdl-{}.torrent", torrent_id));
    fs::write(&out_path, &bytes)?;
    Ok(out_path)
}
