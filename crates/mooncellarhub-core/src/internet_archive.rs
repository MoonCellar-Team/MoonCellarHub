//! Internet Archive (archive.org) download source provider.
//!
//! Supports:
//! - Single items (`https://archive.org/details/<id>`, `/download/<id>`, or bare identifier),
//!   synced via the official Metadata API (`GET https://archive.org/metadata/<id>`) into cached
//!   [`SourceRelease`] entries.
//! - Collections (`mediatype == "collection"`) and search queries, searched live via
//!   `GET https://archive.org/advancedsearch.php?output=json` with lazy `/metadata/<id>` file
//!   listing, a 1 req/s rate limiter, and local disk caching.
//! - Unauthenticated access by default; optional `archive.org` cookies from `site-auth.json` for
//!   login-locked items (never sent to non-`archive.org` hosts).

use crate::http;
use crate::paths::HubPaths;
use crate::site_auth::{self, SiteAuthTestResult};
use crate::sources::SourceRelease;
use crate::store;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::time::Duration;

const IA_HOST: &str = "archive.org";
const IA_BASE: &str = "https://archive.org";
const MIN_REQUEST_INTERVAL: Duration = Duration::from_millis(1050);
const CACHE_TTL_SECS: u64 = 24 * 3600;
const SEARCH_ROWS: usize = 30;

static IA_RATE_LIMITER: crate::util::RateLimiter =
    crate::util::RateLimiter::new(MIN_REQUEST_INTERVAL);

fn pace_request() {
    IA_RATE_LIMITER.wait();
}

fn unix_now() -> u64 {
    crate::util::unix_now()
}

/// Normalized target extracted from a user-configured Internet Archive location.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IaTarget {
    /// A single item or collection identifier (e.g. `msdos_DOOM_1993` or `softwarelibrary_msdos_games`).
    Identifier(String),
    /// A raw search query (e.g. from `https://archive.org/search?query=...` or `search:...`).
    SearchQuery(String),
}

/// Single downloadable file inside an Internet Archive item.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IaFile {
    pub name: String,
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mtime: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub md5: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha1: Option<String>,
}

/// Parsed response from `GET https://archive.org/metadata/<id>`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IaItemMetadata {
    pub identifier: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mediatype: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    pub files: Vec<IaFile>,
}

/// Single search hit from `GET https://archive.org/advancedsearch.php?output=json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IaSearchItem {
    pub identifier: String,
    pub title: String,
    pub details_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mediatype: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub downloads: Option<u64>,
}

/// Outcome of syncing an Internet Archive source in `sources::sync_source`.
#[derive(Debug, Clone)]
pub enum IaSyncOutcome {
    /// Single item with downloadable files ready for `CachedSourceFeed`.
    SingleItem {
        title: Option<String>,
        releases: Vec<SourceRelease>,
    },
    /// Collection or search query — handled as a live search provider.
    LiveCollection { title: Option<String> },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct CachedSearchEntry {
    at: u64,
    results: Vec<IaSearchItem>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct CachedMetadataEntry {
    at: u64,
    metadata: Option<IaItemMetadata>,
}

/// Returns `true` only when `url` targets `archive.org` or a subdomain (`*.archive.org`).
pub fn is_archive_org_url(url: &str) -> bool {
    let Some(host) = site_auth::host_from_url(url) else {
        return false;
    };
    host == IA_HOST || host.ends_with(".archive.org")
}

/// Builds HTTP headers for an Internet Archive request, attaching optional `archive.org`
/// cookies from `site-auth.json` ONLY when the URL host is `archive.org` or `*.archive.org`.
pub fn headers_for_ia_url(paths: &HubPaths, url: &str) -> BTreeMap<String, String> {
    let mut headers = BTreeMap::new();
    headers.insert("Accept".to_string(), "application/json".to_string());
    if !is_archive_org_url(url) {
        return headers;
    }
    let auth = site_auth::load_store(paths);
    for (k, v) in site_auth::headers_for_url(&auth, url) {
        headers.insert(k, v);
    }
    headers
}

/// Normalizes a user-supplied Internet Archive URL or bare identifier.
///
/// Accepted inputs:
/// - `https://archive.org/details/<id>` (and optional trailing path/query/fragment)
/// - `https://archive.org/download/<id>` (and optional trailing path)
/// - `https://archive.org/metadata/<id>`
/// - `https://archive.org/search?query=<expr>`
/// - `search:<expr>`
/// - `collection:<id>`
/// - Bare identifier such as `msdos_DOOM_1993` or `softwarelibrary_msdos_games`
pub fn normalize_location(raw: &str) -> Result<(IaTarget, String)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        bail!("Internet Archive identifier or URL cannot be empty");
    }

    if let Some(rest) = trimmed
        .strip_prefix("search:")
        .or_else(|| trimmed.strip_prefix("SEARCH:"))
    {
        let q = rest.trim();
        if q.is_empty() {
            bail!("Internet Archive search query cannot be empty");
        }
        return Ok((
            IaTarget::SearchQuery(q.to_string()),
            format!("{}/search?query={}", IA_BASE, url_encode_query(q)),
        ));
    }

    if let Some(rest) = trimmed
        .strip_prefix("collection:")
        .or_else(|| trimmed.strip_prefix("COLLECTION:"))
    {
        let id = validate_identifier(rest.trim())?;
        return Ok((
            IaTarget::Identifier(id.clone()),
            format!("{}/details/{}", IA_BASE, id),
        ));
    }

    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        if !is_archive_org_url(trimmed) {
            bail!("Internet Archive source URL must point to archive.org");
        }
        let after_scheme = trimmed
            .strip_prefix("https://")
            .or_else(|| trimmed.strip_prefix("http://"))
            .unwrap_or("");
        let path_and_query = after_scheme
            .split_once('/')
            .map(|(_, p)| p)
            .unwrap_or("");
        let (path_only, query_part) = path_and_query
            .split_once('?')
            .map(|(p, q)| (p, Some(q.split('#').next().unwrap_or(q))))
            .unwrap_or((path_and_query.split('#').next().unwrap_or(path_and_query), None));

        let segments: Vec<&str> = path_only.split('/').filter(|s| !s.is_empty()).collect();
        if segments.first().copied() == Some("search") {
            if let Some(qs) = query_part {
                if let Some(q) = extract_query_param(qs, "query")
                    .or_else(|| extract_query_param(qs, "q"))
                {
                    let decoded = percent_decode(&q);
                    let cleaned = decoded.trim();
                    if !cleaned.is_empty() {
                        return Ok((
                            IaTarget::SearchQuery(cleaned.to_string()),
                            format!("{}/search?query={}", IA_BASE, url_encode_query(cleaned)),
                        ));
                    }
                }
            }
            bail!("Internet Archive search URL must contain a non-empty ?query= parameter");
        }

        if let Some(&prefix) = segments.first() {
            if matches!(prefix, "details" | "download" | "metadata" | "compress") {
                if let Some(&raw_id) = segments.get(1) {
                    let decoded_id = percent_decode(raw_id);
                    let id = validate_identifier(&decoded_id)?;
                    return Ok((
                        IaTarget::Identifier(id.clone()),
                        format!("{}/details/{}", IA_BASE, id),
                    ));
                }
            }
        }
        bail!(
            "Unsupported archive.org URL '{}'. Use https://archive.org/details/<id>, /download/<id>, /search?query=..., or a bare identifier.",
            trimmed
        );
    }

    // Bare identifier (must not contain scheme or path separators).
    let id = validate_identifier(trimmed)?;
    Ok((
        IaTarget::Identifier(id.clone()),
        format!("{}/details/{}", IA_BASE, id),
    ))
}

fn validate_identifier(raw: &str) -> Result<String> {
    let trimmed = raw.trim().trim_matches('/');
    if trimmed.is_empty() {
        bail!("Internet Archive identifier cannot be empty");
    }
    if trimmed.len() > 200 {
        bail!("Internet Archive identifier is too long");
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        bail!(
            "Invalid Internet Archive identifier '{}': only ASCII letters, digits, '.', '-', and '_' are allowed",
            trimmed
        );
    }
    if trimmed == "." || trimmed == ".." || trimmed.contains("..") {
        bail!("Invalid Internet Archive identifier '{}'", trimmed);
    }
    Ok(trimmed.to_string())
}

fn extract_query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        if k.eq_ignore_ascii_case(key) {
            return Some(v.replace('+', " "));
        }
    }
    None
}

pub(crate) fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub(crate) fn url_encode_query(input: &str) -> String {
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

/// Percent-encodes each path segment of a relative file path while preserving `/`.
pub fn encode_download_path(rel_path: &str) -> String {
    rel_path
        .trim_start_matches('/')
        .split('/')
        .filter(|seg| !seg.is_empty())
        .map(|seg| {
            let mut enc = String::with_capacity(seg.len() * 2);
            for b in seg.bytes() {
                match b {
                    b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                        enc.push(b as char);
                    }
                    _ => enc.push_str(&format!("%{:02X}", b)),
                }
            }
            enc
        })
        .collect::<Vec<_>>()
        .join("/")
}

pub fn build_download_url(identifier: &str, file_name: &str) -> String {
    format!(
        "{}/download/{}/{}",
        IA_BASE,
        encode_download_path(identifier),
        encode_download_path(file_name)
    )
}

/// Returns `true` when an Internet Archive file should be skipped (metadata, derivatives,
/// torrents, sqlite databases, thumbnails, etc.).
pub fn should_skip_ia_file(name: &str, source: Option<&str>) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.ends_with('/') {
        return true;
    }
    // Keep only original files when the `source` field is present.
    if let Some(src) = source.map(str::trim).filter(|s| !s.is_empty()) {
        if !src.eq_ignore_ascii_case("original") {
            return true;
        }
    }
    let lower = trimmed.to_ascii_lowercase();
    let basename = lower.rsplit('/').next().unwrap_or(&lower);
    if basename.starts_with("__ia_") || basename.starts_with('.') {
        return true;
    }
    if lower.ends_with("_meta.xml")
        || lower.ends_with("_files.xml")
        || lower.ends_with("_reviews.xml")
        || lower.ends_with("_marc.xml")
        || lower.ends_with("_dc.xml")
        || lower.ends_with("_meta.sqlite")
        || lower.ends_with(".sqlite")
        || lower.ends_with(".torrent")
        || lower.ends_with("_thumbs.zip")
    {
        return true;
    }
    false
}

fn parse_u64_flexible(val: Option<&Value>) -> Option<u64> {
    let v = val?;
    v.as_u64()
        .or_else(|| v.as_f64().filter(|f| *f >= 0.0).map(|f| f as u64))
        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
}

fn parse_string_or_first(val: Option<&Value>) -> Option<String> {
    let v = val?;
    if let Some(s) = v.as_str().map(str::trim).filter(|s| !s.is_empty()) {
        return Some(s.to_string());
    }
    if let Some(arr) = v.as_array() {
        for item in arr {
            if let Some(s) = item.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                return Some(s.to_string());
            }
        }
    }
    None
}

pub fn format_size_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{} B", bytes)
    }
}

fn format_unix_date(secs: u64) -> Option<String> {
    if secs == 0 {
        return None;
    }
    // Howard Hinnant's civil-from-days algorithm (UTC YYYY-MM-DD, no extra crates needed).
    let days = (secs / 86_400) as i64;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    Some(format!("{:04}-{:02}-{:02}", year, m, d))
}

/// Parses a `GET https://archive.org/metadata/<id>` JSON payload.
///
/// Handles Archive.org's quirk of returning HTTP 200 with an empty `{}` object for missing items.
pub fn parse_metadata_json(identifier: &str, raw: &str) -> Result<IaItemMetadata> {
    let value: Value = serde_json::from_str(raw)
        .with_context(|| format!("Invalid JSON from Internet Archive metadata for '{}'", identifier))?;
    let Some(obj) = value.as_object() else {
        bail!("Unexpected metadata payload for Internet Archive item '{}'", identifier);
    };
    if obj.is_empty() || (obj.get("metadata").is_none() && obj.get("files").is_none()) {
        bail!(
            "Internet Archive item '{}' was not found (empty metadata response)",
            identifier
        );
    }

    let meta = obj.get("metadata").and_then(Value::as_object);
    let resolved_id = meta
        .and_then(|m| parse_string_or_first(m.get("identifier")))
        .unwrap_or_else(|| identifier.to_string());
    let title = meta
        .and_then(|m| parse_string_or_first(m.get("title")))
        .unwrap_or_else(|| resolved_id.clone());
    let mediatype = meta.and_then(|m| parse_string_or_first(m.get("mediatype")));
    let date = meta
        .and_then(|m| {
            parse_string_or_first(m.get("date"))
                .or_else(|| parse_string_or_first(m.get("publicdate")))
        })
        .map(|d| d.chars().take(10).collect());

    let mut files = Vec::new();
    if let Some(arr) = obj.get("files").and_then(Value::as_array) {
        for entry in arr {
            let Some(fobj) = entry.as_object() else {
                continue;
            };
            let Some(name) = fobj.get("name").and_then(Value::as_str).map(str::trim) else {
                continue;
            };
            let source = fobj.get("source").and_then(Value::as_str);
            if should_skip_ia_file(name, source) {
                continue;
            }
            let size_bytes = parse_u64_flexible(fobj.get("size"));
            let mtime = parse_u64_flexible(fobj.get("mtime"))
                .and_then(format_unix_date)
                .or_else(|| parse_string_or_first(fobj.get("mtime")));
            let format = parse_string_or_first(fobj.get("format"));
            let md5 = parse_string_or_first(fobj.get("md5"));
            let sha1 = parse_string_or_first(fobj.get("sha1"));

            files.push(IaFile {
                name: name.to_string(),
                url: build_download_url(&resolved_id, name),
                size_bytes,
                size_label: size_bytes.map(format_size_bytes),
                mtime,
                format,
                md5,
                sha1,
            });
        }
    }

    Ok(IaItemMetadata {
        identifier: resolved_id,
        title,
        mediatype,
        date,
        files,
    })
}

/// Converts a single Internet Archive item's metadata into [`SourceRelease`] entries.
pub fn metadata_to_releases(meta: &IaItemMetadata) -> Vec<SourceRelease> {
    let single_file = meta.files.len() == 1;
    meta.files
        .iter()
        .map(|f| {
            let file_label = f.name.rsplit('/').next().unwrap_or(&f.name);
            let title = if single_file {
                meta.title.clone()
            } else {
                format!("{} — {}", meta.title, file_label)
            };
            SourceRelease {
                title,
                uris: vec![f.url.clone()],
                upload_date: f.mtime.clone().or_else(|| meta.date.clone()),
                file_size: f.size_label.clone(),
                mooncellar_slug: None,
                mooncellar_id: None,
                steam_app_id: None,
                version: None,
                platform: None,
                executable_hint: None,
                headers: BTreeMap::new(),
            }
        })
        .collect()
}

/// Parses `GET https://archive.org/advancedsearch.php?output=json`.
pub fn parse_advanced_search_json(raw: &str) -> Result<Vec<IaSearchItem>> {
    let value: Value =
        serde_json::from_str(raw).context("Invalid JSON from Internet Archive advancedsearch")?;
    let docs = value
        .get("response")
        .and_then(|r| r.get("docs"))
        .and_then(Value::as_array)
        .ok_or_else(|| {
            anyhow::anyhow!("Missing response.docs array in Internet Archive search response")
        })?;

    let mut out = Vec::with_capacity(docs.len());
    for doc in docs {
        let Some(identifier) = parse_string_or_first(doc.get("identifier")) else {
            continue;
        };
        let title =
            parse_string_or_first(doc.get("title")).unwrap_or_else(|| identifier.clone());
        let mediatype = parse_string_or_first(doc.get("mediatype"));
        let date = parse_string_or_first(doc.get("date"))
            .or_else(|| parse_string_or_first(doc.get("publicdate")))
            .map(|d| d.chars().take(10).collect());
        let size_bytes = parse_u64_flexible(doc.get("item_size"));
        let downloads = parse_u64_flexible(doc.get("downloads"));

        out.push(IaSearchItem {
            details_url: format!("{}/details/{}", IA_BASE, identifier),
            identifier,
            title,
            mediatype,
            date,
            size_bytes,
            downloads,
        });
    }
    Ok(out)
}

fn cache_dir(paths: &HubPaths) -> PathBuf {
    paths.providers_cache_dir().join("internet_archive")
}

fn search_cache_path(paths: &HubPaths) -> PathBuf {
    cache_dir(paths).join("search_cache.json")
}

fn metadata_cache_path(paths: &HubPaths) -> PathBuf {
    cache_dir(paths).join("metadata_cache.json")
}

/// Fetches item metadata via `GET https://archive.org/metadata/<id>` with local disk cache
/// and a 1 req/s rate limiter.
pub fn fetch_item_metadata(
    paths: &HubPaths,
    identifier: &str,
    refresh: bool,
) -> Result<IaItemMetadata> {
    let id = validate_identifier(identifier)?;
    let now = unix_now();
    let cache_file = metadata_cache_path(paths);
    let mut cache: HashMap<String, CachedMetadataEntry> = if cache_file.is_file() {
        store::read_json(&cache_file).unwrap_or_default()
    } else {
        HashMap::new()
    };

    if !refresh {
        if let Some(entry) = cache.get(&id) {
            if now.saturating_sub(entry.at) < CACHE_TTL_SECS {
                if let Some(meta) = &entry.metadata {
                    return Ok(meta.clone());
                }
            }
        }
    }

    let url = format!("{}/metadata/{}", IA_BASE, id);
    let headers = headers_for_ia_url(paths, &url);
    pace_request();
    let resp = http::request_with_map("GET", &url, None, &headers, 30, true)
        .with_context(|| format!("Failed to fetch Internet Archive metadata for '{}'", id))?;
    if resp.status >= 400 || resp.status == 0 {
        bail!("Internet Archive metadata returned HTTP {} for '{}'", resp.status, id);
    }

    let meta = parse_metadata_json(&id, &resp.body)?;
    cache.insert(
        id,
        CachedMetadataEntry {
            at: now,
            metadata: Some(meta.clone()),
        },
    );
    // Keep cache bounded.
    if cache.len() > 256 {
        cache.retain(|_, v| now.saturating_sub(v.at) < CACHE_TTL_SECS);
    }
    let _ = store::write_json(&cache_file, &cache);
    Ok(meta)
}

/// Syncs an Internet Archive source location.
///
/// - Search queries return [`IaSyncOutcome::LiveCollection`] with zero network requests.
/// - Single identifiers fetch `/metadata/<id>`: if `mediatype == "collection"`, returns
///   [`IaSyncOutcome::LiveCollection`]; otherwise returns [`IaSyncOutcome::SingleItem`].
pub fn sync_location(paths: &HubPaths, raw_location: &str) -> Result<(String, IaSyncOutcome)> {
    let (target, canonical_location) = normalize_location(raw_location)?;
    match target {
        IaTarget::SearchQuery(q) => Ok((
            canonical_location,
            IaSyncOutcome::LiveCollection {
                title: Some(format!("Internet Archive: {}", q)),
            },
        )),
        IaTarget::Identifier(id) => {
            let meta = fetch_item_metadata(paths, &id, true)?;
            if meta
                .mediatype
                .as_deref()
                .map(|m| m.eq_ignore_ascii_case("collection"))
                .unwrap_or(false)
            {
                Ok((
                    canonical_location,
                    IaSyncOutcome::LiveCollection {
                        title: Some(meta.title),
                    },
                ))
            } else {
                let releases = metadata_to_releases(&meta);
                Ok((
                    canonical_location,
                    IaSyncOutcome::SingleItem {
                        title: Some(meta.title),
                        releases,
                    },
                ))
            }
        }
    }
}

/// Escapes Lucene special operators in a free-text user query so titles like
/// `"The Witcher 3: Wild Hunt (GOTY)"` don't trigger Solr field-syntax errors.
fn escape_lucene_query(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.trim().chars() {
        match ch {
            '"' => {}
            '\\' | '+' | '-' | '!' | '(' | ')' | '{' | '}' | '[' | ']' | '^' | '~' | '*'
            | '?' | ':' | '/' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

/// Builds the Lucene `q` parameter for `advancedsearch.php` from a source location and user query.
pub fn build_search_query(raw_location: &str, user_query: &str) -> Result<String> {
    let (target, _) = normalize_location(raw_location)?;
    let escaped = escape_lucene_query(user_query);
    let base = match target {
        IaTarget::Identifier(id) => format!("collection:({})", id),
        IaTarget::SearchQuery(expr) => format!("({})", expr),
    };
    if escaped.is_empty() {
        Ok(base)
    } else {
        Ok(format!("{} AND ({})", base, escaped))
    }
}

/// Runs a live search against `https://archive.org/advancedsearch.php?output=json`
/// with 1 req/s pacing and 24h local disk cache.
pub fn search_collection(
    paths: &HubPaths,
    raw_location: &str,
    query: &str,
    refresh: bool,
) -> Result<Vec<IaSearchItem>> {
    let lucene_q = build_search_query(raw_location, query)?;
    let cache_key = lucene_q.to_ascii_lowercase();
    let now = unix_now();
    let cache_file = search_cache_path(paths);
    let mut cache: HashMap<String, CachedSearchEntry> = if cache_file.is_file() {
        store::read_json(&cache_file).unwrap_or_default()
    } else {
        HashMap::new()
    };

    if !refresh {
        if let Some(entry) = cache.get(&cache_key) {
            if now.saturating_sub(entry.at) < CACHE_TTL_SECS {
                return Ok(entry.results.clone());
            }
        }
    }

    let url = format!(
        "{}/advancedsearch.php?q={}&fl[]=identifier&fl[]=title&fl[]=mediatype&fl[]=date&fl[]=item_size&fl[]=downloads&rows={}&page=1&output=json",
        IA_BASE,
        url_encode_query(&lucene_q),
        SEARCH_ROWS
    );
    let headers = headers_for_ia_url(paths, &url);
    pace_request();
    let resp = http::request_with_map("GET", &url, None, &headers, 30, true)
        .context("Failed to query Internet Archive advancedsearch")?;
    if resp.status >= 400 || resp.status == 0 {
        bail!("Internet Archive search returned HTTP {}", resp.status);
    }

    let items = parse_advanced_search_json(&resp.body)?;
    cache.insert(
        cache_key,
        CachedSearchEntry {
            at: now,
            results: items.clone(),
        },
    );
    if cache.len() > 256 {
        cache.retain(|_, v| now.saturating_sub(v.at) < CACHE_TTL_SECS);
    }
    let _ = store::write_json(&cache_file, &cache);
    Ok(items)
}

/// Tests connectivity (and optional `archive.org` cookie auth) for `site_auth_test`.
pub fn test_auth(paths: &HubPaths) -> SiteAuthTestResult {
    let url = format!("{}/metadata/softwarelibrary_msdos_games", IA_BASE);
    let headers = headers_for_ia_url(paths, &url);
    let has_cookie = headers.contains_key("Cookie");
    pace_request();
    match http::request_with_map("GET", &url, None, &headers, 25, true) {
        Ok(resp) if resp.status == 200 => SiteAuthTestResult {
            domain: IA_HOST.to_string(),
            ok: true,
            status: "ok".to_string(),
            message: if has_cookie {
                "archive.org reachable (cookies configured)".to_string()
            } else {
                "archive.org reachable (unauthenticated)".to_string()
            },
        },
        Ok(resp) => SiteAuthTestResult {
            domain: IA_HOST.to_string(),
            ok: false,
            status: format!("http_{}", resp.status),
            message: format!("archive.org returned HTTP {}", resp.status),
        },
        Err(e) => SiteAuthTestResult {
            domain: IA_HOST.to_string(),
            ok: false,
            status: "network_error".to_string(),
            message: e.to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_urls_and_bare_identifiers() {
        assert_eq!(
            normalize_location("msdos_DOOM_1993").unwrap(),
            (
                IaTarget::Identifier("msdos_DOOM_1993".to_string()),
                "https://archive.org/details/msdos_DOOM_1993".to_string()
            )
        );
        assert_eq!(
            normalize_location("https://archive.org/details/softwarelibrary_msdos_games/").unwrap(),
            (
                IaTarget::Identifier("softwarelibrary_msdos_games".to_string()),
                "https://archive.org/details/softwarelibrary_msdos_games".to_string()
            )
        );
        assert_eq!(
            normalize_location("https://archive.org/download/my-item-01/game.zip").unwrap(),
            (
                IaTarget::Identifier("my-item-01".to_string()),
                "https://archive.org/details/my-item-01".to_string()
            )
        );
        assert_eq!(
            normalize_location("https://archive.org/search?query=mediatype%3Asoftware").unwrap(),
            (
                IaTarget::SearchQuery("mediatype:software".to_string()),
                "https://archive.org/search?query=mediatype%3Asoftware".to_string()
            )
        );
        assert!(normalize_location("https://evil.example.com/details/foo").is_err());
        assert!(normalize_location("../escape").is_err());
        assert!(normalize_location("").is_err());
    }

    #[test]
    fn cookie_host_guard_blocks_non_archive_hosts() {
        assert!(is_archive_org_url("https://archive.org/download/foo/bar.zip"));
        assert!(is_archive_org_url("https://ia800100.us.archive.org/1/items/foo/bar.zip"));
        assert!(!is_archive_org_url("https://notarchive.org/foo"));
        assert!(!is_archive_org_url("https://archive.org.evil.com/foo"));
        assert!(!is_archive_org_url("https://example.com/archive.org"));
    }

    #[test]
    fn parses_mdapi_json_and_filters_derivative_metadata_files() {
        let raw = r#"{
            "metadata": {
                "identifier": "msdos_DOOM_1993",
                "title": "DOOM (1993)",
                "mediatype": "software",
                "date": "1993-12-10"
            },
            "files": [
                {
                    "name": "doom_1993.zip",
                    "source": "original",
                    "size": "2457600",
                    "mtime": "1700000000",
                    "format": "ZIP",
                    "md5": "abc123"
                },
                {
                    "name": "sub dir/Patch #1.exe",
                    "source": "original",
                    "size": 524288,
                    "mtime": 1700000000
                },
                {
                    "name": "msdos_DOOM_1993_meta.xml",
                    "source": "original",
                    "size": "1234"
                },
                {
                    "name": "msdos_DOOM_1993_files.xml",
                    "source": "metadata",
                    "size": "5678"
                },
                {
                    "name": "msdos_DOOM_1993_meta.sqlite",
                    "source": "original",
                    "size": "9999"
                },
                {
                    "name": "msdos_DOOM_1993_archive.torrent",
                    "source": "original",
                    "size": "4096"
                },
                {
                    "name": "derived_preview.mp4",
                    "source": "derivative",
                    "size": "100000"
                }
            ]
        }"#;

        let meta = parse_metadata_json("msdos_DOOM_1993", raw).unwrap();
        assert_eq!(meta.title, "DOOM (1993)");
        assert_eq!(meta.mediatype.as_deref(), Some("software"));
        assert_eq!(meta.files.len(), 2);

        assert_eq!(meta.files[0].name, "doom_1993.zip");
        assert_eq!(
            meta.files[0].url,
            "https://archive.org/download/msdos_DOOM_1993/doom_1993.zip"
        );
        assert_eq!(meta.files[0].size_bytes, Some(2_457_600));
        assert_eq!(meta.files[0].md5.as_deref(), Some("abc123"));
        assert_eq!(meta.files[0].mtime.as_deref(), Some("2023-11-14"));

        assert_eq!(
            meta.files[1].url,
            "https://archive.org/download/msdos_DOOM_1993/sub%20dir/Patch%20%231.exe"
        );
        assert_eq!(meta.files[1].size_bytes, Some(524_288));

        let releases = metadata_to_releases(&meta);
        assert_eq!(releases.len(), 2);
        assert!(releases[0].title.contains("DOOM (1993)"));
    }

    #[test]
    fn rejects_empty_mdapi_object() {
        assert!(parse_metadata_json("nonexistent_item", "{}").is_err());
    }

    #[test]
    fn parses_advanced_search_response() {
        let raw = r#"{
            "response": {
                "numFound": 2,
                "docs": [
                    {
                        "identifier": "msdos_DOOM_1993",
                        "title": "DOOM",
                        "mediatype": "software",
                        "date": "1993-12-10T00:00:00Z",
                        "item_size": 10485760,
                        "downloads": 50000
                    },
                    {
                        "identifier": "doom_ii_1994",
                        "title": ["DOOM II", "Alt Title"],
                        "item_size": "20971520"
                    }
                ]
            }
        }"#;

        let items = parse_advanced_search_json(raw).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].identifier, "msdos_DOOM_1993");
        assert_eq!(items[0].date.as_deref(), Some("1993-12-10"));
        assert_eq!(items[0].size_bytes, Some(10_485_760));
        assert_eq!(items[0].downloads, Some(50_000));
        assert_eq!(items[1].title, "DOOM II");
        assert_eq!(items[1].size_bytes, Some(20_971_520));
    }

    #[test]
    fn builds_collection_and_search_queries() {
        assert_eq!(
            build_search_query("softwarelibrary_msdos_games", "DOOM").unwrap(),
            "collection:(softwarelibrary_msdos_games) AND (DOOM)"
        );
        assert_eq!(
            build_search_query("https://archive.org/search?query=mediatype:software", "Quake")
                .unwrap(),
            "(mediatype:software) AND (Quake)"
        );
        assert_eq!(
            build_search_query(
                "softwarelibrary_msdos_games",
                "The Witcher 3: Wild Hunt (GOTY)"
            )
            .unwrap(),
            r"collection:(softwarelibrary_msdos_games) AND (The Witcher 3\: Wild Hunt \(GOTY\))"
        );
    }
}
