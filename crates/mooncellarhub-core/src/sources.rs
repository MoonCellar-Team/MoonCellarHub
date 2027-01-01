//! User-configured external download sources (external JSON feeds + custom MoonCellar fields)
//! and download/extraction helpers.
//!
//! No download sources are shipped with MoonCellarHub; users add their own JSON URLs or files
//! in Settings.

use crate::http;
use crate::mooncellar::MoonCellarGame;
use crate::paths::HubPaths;
use crate::shell;
use crate::store;
use crate::Reporter;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};
use walkdir::WalkDir;

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SourceKind {
    #[default]
    Url,
    File,
    /// Live XenForo-style forum search + first-post download mirror parser (`location` = base URL).
    Xenforo,
    /// Live JSON torrent search & `.torrent` API (`location` = base URL).
    TorrentApi,
    /// Internet Archive (`archive.org`) single item (MDAPI sync) or collection/search (live).
    InternetArchive,
    /// Open HTTP/HTTPS directory index (Nginx JSON / HTML autoindex) or WebDAV (`PROPFIND`).
    HttpIndex,
    /// URL template with `{query}` opened in the system browser (zero HTTP requests).
    BrowserSearch,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum TorrentHandler {
    #[default]
    System,
    Aria2c,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DownloadSource {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub kind: SourceKind,
    pub location: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_synced_unix: Option<u64>,
    #[serde(default)]
    pub item_count: usize,
    /// Optional script path or shell command executed before reading a `File` source on Sync.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update_command: Option<String>,
}

fn default_true() -> bool {
    true
}

/// Normalized release item parsed from an external or custom MoonCellar JSON source.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SourceRelease {
    pub title: String,
    pub uris: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upload_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_size: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mooncellar_slug: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mooncellar_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steam_app_id: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executable_hint: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CachedSourceFeed {
    pub source_id: String,
    pub source_name: String,
    pub synced_at_unix: u64,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
    pub releases: Vec<SourceRelease>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MatchedRelease {
    pub source_id: String,
    pub source_name: String,
    pub score: u32,
    pub release: SourceRelease,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default)]
pub struct ParsedSourceFeed {
    pub name: Option<String>,
    pub headers: BTreeMap<String, String>,
    pub releases: Vec<SourceRelease>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DownloadOutcome {
    pub status: String,
    pub install_dir: String,
    pub executables: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

pub fn has_aria2c() -> bool {
    crate::packages::aria2c_available(&HubPaths::detect())
}

pub fn has_aria2c_in(paths: &HubPaths) -> bool {
    crate::packages::aria2c_available(paths)
}

pub fn cache_path(paths: &HubPaths, source_id: &str) -> PathBuf {
    let safe_id: String = source_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    paths.sources_cache_dir().join(format!("{}.json", safe_id))
}

/// Validates a `SourceKind::BrowserSearch` URL template.
///
/// Requires an `http://` or `https://` URL with a non-empty host and no whitespace or
/// control characters. The `{query}` placeholder is recommended but optional (when omitted,
/// the UI appends `?q=<encoded>` or `&q=<encoded>`).
pub fn validate_browser_search_template(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        bail!("Browser search URL template cannot be empty");
    }
    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .ok_or_else(|| {
            anyhow::anyhow!("Browser search URL template must start with http:// or https://")
        })?;
    if trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        bail!("Browser search URL template must not contain spaces or control characters");
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.starts_with('.') || authority.contains('{') {
        bail!("Browser search URL template must have a valid host");
    }
    Ok(trimmed.to_string())
}

/// Expands a validated `BrowserSearch` URL template by substituting URL-encoded `query`
/// into `{query}`, or appending `?q=` / `&q=` when `{query}` is omitted.
pub fn expand_browser_search_url(template: &str, query: &str) -> String {
    let encoded = crate::internet_archive::url_encode_query(query.trim());
    if template.contains("{query}") {
        template.replace("{query}", &encoded)
    } else if template.contains('?') {
        format!("{}&q={}", template, encoded)
    } else {
        format!("{}?q={}", template, encoded)
    }
}

/// Executes a user-configured update script or shell command for a local file source.
/// If `raw` points directly to an existing `.py` or `.sh` file, invokes `python3` or `bash`.
pub fn run_source_update_command(raw: &str) -> Result<()> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    let expanded = if let Some(rest) = trimmed.strip_prefix("~/") {
        dirs::home_dir()
            .map(|h| h.join(rest).to_string_lossy().into_owned())
            .unwrap_or_else(|| trimmed.to_string())
    } else {
        trimmed.to_string()
    };
    let p = Path::new(&expanded);
    let cmd = if p.is_file() {
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase());
        let quoted = format!("\"{}\"", expanded.replace('"', "\\\""));
        match ext.as_deref() {
            Some("py") => format!("python3 {quoted}"),
            Some("sh") => format!("bash {quoted}"),
            _ => quoted,
        }
    } else {
        expanded
    };

    let out = shell::run(&cmd);
    if !out.ok() {
        let detail = if !out.stderr.trim().is_empty() {
            out.stderr.trim().to_string()
        } else {
            out.stdout.trim().to_string()
        };
        let tail: String = detail
            .lines()
            .rev()
            .take(5)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join("\n");
        bail!(
            "Update script failed (exit {}): {}",
            out.code.unwrap_or(-1),
            if tail.is_empty() {
                "no output".to_string()
            } else {
                tail
            }
        );
    }
    Ok(())
}

/// Fetches (or reads from disk) a user-configured source JSON, parses it, and caches it locally.
pub fn sync_source(paths: &HubPaths, source: &mut DownloadSource) -> Result<usize> {
    sync_source_with_updater(paths, source, true)
}

/// Like [`sync_source`], with control over whether `source.update_command` is executed first.
/// When `run_updater` is `false`, `update_command` still runs if the local file does not exist yet.
pub fn sync_source_with_updater(
    paths: &HubPaths,
    source: &mut DownloadSource,
    run_updater: bool,
) -> Result<usize> {
    let raw_text = match source.kind {
        SourceKind::Url => {
            let headers = crate::site_auth::merge_headers_for_url(
                paths,
                &source.location,
                &BTreeMap::new(),
            );
            if headers.is_empty() {
                http::get_text(&source.location, None)
            } else {
                http::get_text_with_headers(&source.location, &headers, 60)
            }
            .with_context(|| format!("Failed to fetch source '{}'", source.name))?
        }
        SourceKind::File => {
            let file_exists = Path::new(&source.location).is_file();
            if let Some(cmd) = source
                .update_command
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                if run_updater || !file_exists {
                    run_source_update_command(cmd).with_context(|| {
                        format!("Failed to update source '{}' via script", source.name)
                    })?;
                }
            }
            fs::read_to_string(&source.location)
                .with_context(|| format!("Failed to read source file '{}'", source.location))?
        }
        SourceKind::Xenforo | SourceKind::TorrentApi => {
            let trimmed = source.location.trim().trim_end_matches('/').to_string();
            if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
                bail!("Live source location must start with http:// or https://");
            }
            source.location = trimmed;
            source.last_synced_unix = Some(unix_now());
            source.item_count = 0;
            return Ok(0);
        }
        SourceKind::InternetArchive => {
            let (canonical, outcome) =
                crate::internet_archive::sync_location(paths, &source.location)
                    .with_context(|| format!("Failed to sync Internet Archive source '{}'", source.name))?;
            source.location = canonical;
            let now = unix_now();
            match outcome {
                crate::internet_archive::IaSyncOutcome::SingleItem { title, releases } => {
                    if source.name.trim().is_empty() {
                        if let Some(t) = title {
                            source.name = t;
                        }
                    }
                    let count = releases.len();
                    let cached = CachedSourceFeed {
                        source_id: source.id.clone(),
                        source_name: source.name.clone(),
                        synced_at_unix: now,
                        headers: BTreeMap::new(),
                        releases,
                    };
                    store::write_json(&cache_path(paths, &source.id), &cached)?;
                    source.last_synced_unix = Some(now);
                    source.item_count = count;
                    return Ok(count);
                }
                crate::internet_archive::IaSyncOutcome::LiveCollection { title } => {
                    if source.name.trim().is_empty() {
                        if let Some(t) = title {
                            source.name = t;
                        }
                    }
                    remove_source_cache(paths, &source.id);
                    source.last_synced_unix = Some(now);
                    source.item_count = 0;
                    return Ok(0);
                }
            }
        }
        SourceKind::HttpIndex => {
            let (canonical, releases) = crate::http_index::sync_http_index(
                paths,
                &source.location,
                crate::http_index::DEFAULT_MAX_DEPTH,
                crate::http_index::MAX_CRAWL_PAGES,
            )
            .with_context(|| format!("Failed to index HTTP/WebDAV source '{}'", source.name))?;
            source.location = canonical;
            let now = unix_now();
            let count = releases.len();
            let cached = CachedSourceFeed {
                source_id: source.id.clone(),
                source_name: source.name.clone(),
                synced_at_unix: now,
                headers: BTreeMap::new(),
                releases,
            };
            store::write_json(&cache_path(paths, &source.id), &cached)?;
            source.last_synced_unix = Some(now);
            source.item_count = count;
            return Ok(count);
        }
        SourceKind::BrowserSearch => {
            let validated = validate_browser_search_template(&source.location)?;
            source.location = validated;
            source.last_synced_unix = Some(unix_now());
            source.item_count = 0;
            return Ok(0);
        }
    };

    let parsed = parse_source_feed_json(&raw_text)
        .with_context(|| format!("Invalid JSON format in source '{}'", source.name))?;

    if source.name.trim().is_empty() {
        if let Some(name) = parsed.name {
            source.name = name;
        }
    }

    let now = unix_now();
    let count = parsed.releases.len();
    let cached = CachedSourceFeed {
        source_id: source.id.clone(),
        source_name: source.name.clone(),
        synced_at_unix: now,
        headers: parsed.headers,
        releases: parsed.releases,
    };
    store::write_json(&cache_path(paths, &source.id), &cached)?;
    source.last_synced_unix = Some(now);
    source.item_count = count;
    Ok(count)
}

pub fn remove_source_cache(paths: &HubPaths, source_id: &str) {
    let _ = fs::remove_file(cache_path(paths, source_id));
}

fn parse_headers_map(value: Option<&Value>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Some(obj) = value.and_then(Value::as_object) else {
        return out;
    };
    for (k, v) in obj {
        let key = k.trim();
        if let Some(val) = v.as_str().map(str::trim).filter(|s| !s.is_empty()) {
            if !key.is_empty() {
                out.insert(key.to_string(), val.to_string());
            }
        }
    }
    out
}

/// Parses standard external JSON feeds (`{ name, downloads: [...] }`) and custom MoonCellar
/// JSON (`{ name, releases: [...] }` or top-level array).
pub fn parse_source_feed_json(raw: &str) -> Result<ParsedSourceFeed> {
    let value: Value = serde_json::from_str(raw).context("Source is not valid JSON")?;
    let feed_name = value
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let feed_headers = parse_headers_map(value.get("headers"));

    let items = value
        .get("downloads")
        .or_else(|| value.get("releases"))
        .or_else(|| value.get("games"))
        .and_then(Value::as_array)
        .or_else(|| value.as_array())
        .ok_or_else(|| {
            anyhow::anyhow!("Expected a 'downloads' or 'releases' array in source JSON")
        })?;

    let mut releases = Vec::with_capacity(items.len());
    for item in items {
        let Some(title) = item
            .get("title")
            .or_else(|| item.get("name"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };

        let mut uris: Vec<String> = item
            .get("uris")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();

        if uris.is_empty() {
            if let Some(single) = item
                .get("uri")
                .or_else(|| item.get("url"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                uris.push(single.to_string());
            }
        }

        if uris.is_empty() {
            continue;
        }

        let str_field = |keys: &[&str]| -> Option<String> {
            for k in keys {
                if let Some(v) = item
                    .get(*k)
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    return Some(v.to_string());
                }
            }
            None
        };

        let steam_app_id = item
            .get("steamAppId")
            .or_else(|| item.get("steam_app_id"))
            .or_else(|| item.get("appId"))
            .and_then(|v| {
                v.as_u64()
                    .or_else(|| v.as_str().and_then(|s| s.parse::<u64>().ok()))
            });

        releases.push(SourceRelease {
            title: title.to_string(),
            uris,
            upload_date: str_field(&["uploadDate", "upload_date", "date"]),
            file_size: str_field(&["fileSize", "file_size", "size"]),
            mooncellar_slug: str_field(&["mooncellarSlug", "mooncellar_slug", "slug"]),
            mooncellar_id: str_field(&["mooncellarId", "mooncellar_id"]),
            steam_app_id,
            version: str_field(&["version"]),
            platform: str_field(&["platform", "system", "console"]),
            executable_hint: str_field(&["executableHint", "executable_hint", "executable"]),
            headers: parse_headers_map(item.get("headers")),
        });
    }

    Ok(ParsedSourceFeed {
        name: feed_name,
        headers: feed_headers,
        releases,
    })
}

/// Finds matching releases for `game` across all enabled cached sources.
pub fn match_releases_for_game(
    paths: &HubPaths,
    sources: &[DownloadSource],
    game: &MoonCellarGame,
) -> Vec<MatchedRelease> {
    let mut matches = Vec::new();
    let norm_name = normalize_title(&game.name);
    let name_tokens = title_tokens(&norm_name);

    for source in sources.iter().filter(|s| s.enabled) {
        let path = cache_path(paths, &source.id);
        let Ok(feed) = store::read_json::<CachedSourceFeed>(&path) else {
            continue;
        };
        for release in feed.releases {
            if let Some(score) = score_release(&release, game, &norm_name, &name_tokens) {
                let mut headers = feed.headers.clone();
                for (k, v) in &release.headers {
                    headers.insert(k.clone(), v.clone());
                }
                matches.push(MatchedRelease {
                    source_id: source.id.clone(),
                    source_name: source.name.clone(),
                    score,
                    release,
                    headers,
                });
            }
        }
    }

    matches.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| a.release.title.cmp(&b.release.title))
    });
    matches.truncate(60);
    matches
}

fn score_release(
    release: &SourceRelease,
    game: &MoonCellarGame,
    norm_game_name: &str,
    game_tokens: &HashSet<String>,
) -> Option<u32> {
    if let Some(id) = release.mooncellar_id.as_deref() {
        if id.eq_ignore_ascii_case(&game.id) {
            return Some(100);
        }
    }
    if let Some(slug) = release.mooncellar_slug.as_deref() {
        if slug.eq_ignore_ascii_case(&game.slug) {
            return Some(100);
        }
    }
    if let (Some(rel_steam), Some(game_steam)) = (release.steam_app_id, game.steam_app_id) {
        if rel_steam == game_steam {
            return Some(95);
        }
    }

    if norm_game_name.is_empty() {
        return None;
    }

    let norm_rel = normalize_title(&release.title);
    if norm_rel.is_empty() {
        return None;
    }
    if norm_rel == norm_game_name {
        return Some(90);
    }
    if norm_rel.starts_with(norm_game_name) && norm_game_name.len() >= 4 {
        return Some(82);
    }
    if norm_rel.contains(norm_game_name) && norm_game_name.len() >= 5 {
        return Some(75);
    }

    if game_tokens.is_empty() {
        return None;
    }
    let rel_tokens = title_tokens(&norm_rel);
    let overlap = game_tokens.intersection(&rel_tokens).count();
    if overlap == game_tokens.len() && game_tokens.len() >= 2 {
        return Some(70);
    }
    if game_tokens.len() >= 3 && overlap * 100 >= game_tokens.len() * 75 {
        return Some(55);
    }

    None
}

pub fn normalize_title(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_space = true;
    for ch in input.chars() {
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
            prev_space = false;
        } else if !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }
    out.trim().to_string()
}

fn title_tokens(normalized: &str) -> HashSet<String> {
    normalized
        .split_whitespace()
        .filter(|tok| tok.len() >= 2)
        .map(str::to_string)
        .collect()
}

pub fn is_torrent_uri(uri: &str) -> bool {
    let lower = uri.trim().to_ascii_lowercase();
    lower.starts_with("magnet:")
        || lower.ends_with(".torrent")
        || lower.contains(".torrent?")
}

/// Downloads a release URI into `dest_dir` using HTTP, `aria2c`, or system torrent handler.
pub fn download_release(
    uri: &str,
    dest_dir: &Path,
    torrent_handler: TorrentHandler,
    executable_hint: Option<&str>,
    reporter: &dyn Reporter,
) -> Result<DownloadOutcome> {
    download_release_with_headers(
        uri,
        dest_dir,
        torrent_handler,
        executable_hint,
        &BTreeMap::new(),
        reporter,
    )
}

/// Downloads a release URI into `dest_dir` with optional custom HTTP headers.
pub fn download_release_with_headers(
    uri: &str,
    dest_dir: &Path,
    torrent_handler: TorrentHandler,
    executable_hint: Option<&str>,
    headers: &BTreeMap<String, String>,
    reporter: &dyn Reporter,
) -> Result<DownloadOutcome> {
    download_release_with_options(
        uri,
        dest_dir,
        torrent_handler,
        executable_hint,
        headers,
        None,
        reporter,
    )
}

/// Downloads a release URI into `dest_dir` with optional custom HTTP headers and speed limit (KiB/s).
pub fn download_release_with_options(
    uri: &str,
    dest_dir: &Path,
    torrent_handler: TorrentHandler,
    executable_hint: Option<&str>,
    headers: &BTreeMap<String, String>,
    speed_limit_kbps: Option<u64>,
    reporter: &dyn Reporter,
) -> Result<DownloadOutcome> {
    let uri = uri.trim();
    if uri.is_empty() {
        bail!("Download URI is empty");
    }

    fs::create_dir_all(dest_dir)
        .with_context(|| format!("Cannot create download directory {}", dest_dir.display()))?;

    if is_torrent_uri(uri) {
        return match torrent_handler {
            TorrentHandler::System => {
                reporter.log(&format!("Opening torrent/magnet URI with system handler: {}", uri));
                crate::util::open_external_detached(uri)
                    .context("Failed to launch system torrent handler (xdg-open)")?;
                Ok(DownloadOutcome {
                    status: "handedOff".to_string(),
                    install_dir: dest_dir.to_string_lossy().into_owned(),
                    executables: Vec::new(),
                    message: Some(
                        "Opened in your system torrent client. Once finished, select the downloaded executable to create the launcher.".to_string(),
                    ),
                })
            }
            TorrentHandler::Aria2c => {
                let Some((aria2c_bin, _)) = crate::packages::resolve_aria2c(&HubPaths::detect()) else {
                    bail!("aria2c is not installed. Install aria2c in Packages -> Tools or switch torrent handler to System client in Settings.");
                };
                let aria2c_str = aria2c_bin.to_string_lossy().into_owned();
                reporter.log(&format!("Downloading via aria2c into {}", dest_dir.display()));
                reporter.progress(0.05, "starting aria2c...");
                let dir_str = dest_dir.to_string_lossy().into_owned();
                let limit_arg = speed_limit_kbps
                    .filter(|&v| v > 0)
                    .map(|kbps| format!("--max-overall-download-limit={kbps}K"));
                let mut args: Vec<&str> = vec![
                    "--dir",
                    &dir_str,
                    "--seed-time=0",
                    "--summary-interval=2",
                    "--console-log-level=notice",
                ];
                if let Some(ref limit) = limit_arg {
                    args.push(limit);
                }
                args.push(uri);
                let out = shell::run_program_streaming(
                    &aria2c_str,
                    &args,
                    &mut |line| {
                        reporter.log(line);
                        if let Some(pct) = parse_aria2_percent(line) {
                            reporter.progress(pct, &format!("aria2c {}%", (pct * 100.0) as u32));
                        }
                    },
                );
                if !out.ok() {
                    bail!("aria2c download failed: {}", out.error_line());
                }
                reporter.progress(1.0, "download completed");
                let executables = find_candidate_executables(dest_dir, executable_hint);
                Ok(DownloadOutcome {
                    status: "completed".to_string(),
                    install_dir: dir_str,
                    executables,
                    message: None,
                })
            }
        };
    }

    // Direct HTTP / HTTPS download
    let filename = infer_filename_from_url(uri);
    let archive_path = dest_dir.join(&filename);
    reporter.log(&format!("Downloading {} -> {}", uri, archive_path.display()));
    http::download_with_headers_and_limit(uri, &archive_path, headers, speed_limit_kbps, reporter)?;

    if is_archive_path(&archive_path) {
        reporter.progress(0.95, "extracting archive...");
        reporter.log(&format!("Extracting {}", archive_path.display()));
        extract_archive(&archive_path, dest_dir)?;
    }

    reporter.progress(1.0, "ready");
    let executables = find_candidate_executables(dest_dir, executable_hint);
    Ok(DownloadOutcome {
        status: "completed".to_string(),
        install_dir: dest_dir.to_string_lossy().into_owned(),
        executables,
        message: None,
    })
}

/// Parsed live transfer metrics from `aria2c` or `curl` progress lines.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TransferProgress {
    pub fraction: Option<f32>,
    pub downloaded_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
    pub speed_bps: Option<u64>,
    pub eta_secs: Option<u64>,
    pub connections: Option<u32>,
}

/// Parses human-readable sizes like `400.0MiB`, `1.9GiB`, `512k`, `18.5M`, `0B`.
pub fn parse_human_size(raw: &str) -> Option<u64> {
    let s = raw.trim();
    if s.is_empty() || s == "--" {
        return None;
    }
    let split_idx = s
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(s.len());
    let num_part = &s[..split_idx];
    let unit_part = s[split_idx..].trim();
    let value = num_part.parse::<f64>().ok()?;
    if !value.is_finite() || value < 0.0 {
        return None;
    }
    let mult: f64 = match unit_part.to_ascii_lowercase().as_str() {
        "" | "b" => 1.0,
        "k" | "kb" | "kib" => 1024.0,
        "m" | "mb" | "mib" => 1024.0 * 1024.0,
        "g" | "gb" | "gib" => 1024.0 * 1024.0 * 1024.0,
        "t" | "tb" | "tib" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    Some((value * mult).round() as u64)
}

/// Parses durations in `aria2c` format (`2m15s`, `1h5m3s`, `45s`) or `curl` format (`0:01:38`, `12:34`).
pub fn parse_duration_secs(raw: &str) -> Option<u64> {
    let s = raw.trim();
    if s.is_empty() || s.contains("--") {
        return None;
    }
    if s.contains(':') {
        let parts: Vec<u64> = s
            .split(':')
            .map(|p| p.trim().parse::<u64>().ok())
            .collect::<Option<Vec<_>>>()?;
        return match parts.as_slice() {
            [m, sec] => Some(m * 60 + sec),
            [h, m, sec] => Some(h * 3600 + m * 60 + sec),
            _ => None,
        };
    }

    let mut total: u64 = 0;
    let mut num_buf = String::new();
    let mut matched = false;
    for ch in s.chars() {
        if ch.is_ascii_digit() {
            num_buf.push(ch);
        } else {
            if num_buf.is_empty() {
                return None;
            }
            let n = num_buf.parse::<u64>().ok()?;
            num_buf.clear();
            match ch {
                'd' | 'D' => total += n * 86_400,
                'h' | 'H' => total += n * 3_600,
                'm' | 'M' => total += n * 60,
                's' | 'S' => total += n,
                _ => return None,
            }
            matched = true;
        }
    }
    if matched && num_buf.is_empty() {
        Some(total)
    } else {
        None
    }
}

/// Parses `aria2c` progress lines like:
/// `[#2089b0 400.0MiB/1.9GiB(20%) CN:16 DL:12.4MiB ETA:2m15s]`
pub fn parse_aria2_progress(line: &str) -> Option<TransferProgress> {
    let start = line.find("[#")?;
    let rest = &line[start + 2..];
    let end = rest.find(']').unwrap_or(rest.len());
    let inner = rest[..end].trim();
    let mut out = TransferProgress::default();
    let mut any = false;

    for token in inner.split_whitespace().skip(1) {
        if let Some(val) = token.strip_prefix("DL:") {
            if let Some(bps) = parse_human_size(val) {
                out.speed_bps = Some(bps);
                any = true;
            }
        } else if let Some(val) = token.strip_prefix("CN:") {
            if let Ok(cn) = val.parse::<u32>() {
                out.connections = Some(cn);
                any = true;
            }
        } else if let Some(val) = token.strip_prefix("ETA:") {
            if let Some(secs) = parse_duration_secs(val) {
                out.eta_secs = Some(secs);
                any = true;
            }
        } else if token.contains('/') {
            // e.g. `400.0MiB/1.9GiB(20%)` or `0B/0B`
            let (sizes_part, pct_part) = match token.find('(') {
                Some(idx) => (&token[..idx], Some(&token[idx + 1..])),
                None => (token, None),
            };
            if let Some((dl_str, total_str)) = sizes_part.split_once('/') {
                if let Some(dl) = parse_human_size(dl_str) {
                    out.downloaded_bytes = Some(dl);
                    any = true;
                }
                if let Some(tot) = parse_human_size(total_str) {
                    out.total_bytes = Some(tot);
                    any = true;
                }
            }
            if let Some(pct_raw) = pct_part {
                if let Ok(pct_num) = pct_raw
                    .trim_end_matches(')')
                    .trim_end_matches('%')
                    .parse::<f32>()
                {
                    out.fraction = Some((pct_num / 100.0).clamp(0.0, 1.0));
                    any = true;
                }
            }
        }
    }

    if out.fraction.is_none() {
        if let (Some(dl), Some(tot)) = (out.downloaded_bytes, out.total_bytes) {
            if tot > 0 {
                out.fraction = Some(((dl as f64 / tot as f64) as f32).clamp(0.0, 1.0));
            }
        }
    }

    if any { Some(out) } else { None }
}

/// Parses `curl` default progress meter lines, e.g.:
/// `42 1234M   42  518M    0     0  18.5M      0  0:01:06  0:00:28  0:00:38 22.1M`
pub fn parse_curl_progress(line: &str) -> Option<TransferProgress> {
    let cols: Vec<&str> = line.split_whitespace().collect();
    if cols.len() != 12 {
        return None;
    }
    let pct_total = cols[0].parse::<f32>().ok()?;
    if !(0.0..=100.0).contains(&pct_total) {
        return None;
    }
    let total_bytes = parse_human_size(cols[1]);
    let downloaded_bytes = parse_human_size(cols[3]);
    let avg_speed = parse_human_size(cols[6]);
    let cur_speed = parse_human_size(cols[11]);
    let speed_bps = match (cur_speed, avg_speed) {
        (Some(c), _) if c > 0 => Some(c),
        (_, Some(a)) => Some(a),
        _ => cur_speed,
    };
    let eta_secs = parse_duration_secs(cols[10]);

    let fraction = if total_bytes.unwrap_or(0) > 0 {
        Some((pct_total / 100.0).clamp(0.0, 1.0))
    } else {
        None
    };

    Some(TransferProgress {
        fraction,
        downloaded_bytes,
        total_bytes,
        speed_bps,
        eta_secs,
        connections: None,
    })
}

fn parse_aria2_percent(line: &str) -> Option<f32> {
    parse_aria2_progress(line).and_then(|p| p.fraction)
}

pub fn infer_filename_from_url(url: &str) -> String {
    let clean = url.split(['?', '#']).next().unwrap_or(url);
    let name = clean
        .rsplit('/')
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "." && *s != "..")
        .unwrap_or("download.bin");
    name.to_string()
}

pub fn is_archive_path(path: &Path) -> bool {
    let lower = path.to_string_lossy().to_ascii_lowercase();
    lower.ends_with(".zip")
        || lower.ends_with(".tar.gz")
        || lower.ends_with(".tgz")
        || lower.ends_with(".tar.xz")
        || lower.ends_with(".tar.bz2")
        || lower.ends_with(".tar.zst")
        || lower.ends_with(".7z")
        || lower.ends_with(".rar")
}

pub fn extract_archive(archive: &Path, dest_dir: &Path) -> Result<()> {
    extract_archive_with_password(archive, dest_dir, None)
}

pub fn extract_archive_with_password(
    archive: &Path,
    dest_dir: &Path,
    password: Option<&str>,
) -> Result<()> {
    let lower = archive.to_string_lossy().to_ascii_lowercase();
    let archive_str = archive.to_string_lossy().into_owned();
    let dest_str = dest_dir.to_string_lossy().into_owned();
    let pw = password.map(str::trim).filter(|s| !s.is_empty());

    let (program, args): (&str, Vec<String>) = if lower.ends_with(".zip") {
        let mut a = vec!["-o".into()];
        if let Some(p) = pw {
            a.push("-P".into());
            a.push(p.to_string());
        }
        a.push(archive_str);
        a.push("-d".into());
        a.push(dest_str);
        ("unzip", a)
    } else if lower.ends_with(".tar.gz")
        || lower.ends_with(".tgz")
        || lower.ends_with(".tar.xz")
        || lower.ends_with(".tar.bz2")
        || lower.ends_with(".tar.zst")
    {
        ("tar", vec!["-xf".into(), archive_str, "-C".into(), dest_str])
    } else if lower.ends_with(".7z") {
        let mut a = vec!["x".into(), "-y".into()];
        if let Some(p) = pw {
            a.push(format!("-p{}", p));
        }
        a.push(format!("-o{}", dest_str));
        a.push(archive_str);
        ("7z", a)
    } else if lower.ends_with(".rar") {
        let mut a = vec!["x".into(), "-o+".into()];
        if let Some(p) = pw {
            a.push(format!("-p{}", p));
        }
        a.push(archive_str);
        a.push(dest_str);
        ("unrar", a)
    } else {
        return Ok(());
    };

    let mut cmd = Command::new(program);
    cmd.args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    shell::clean_host_command(&mut cmd);
    let out = cmd
        .output()
        .with_context(|| format!("Failed to run '{}' to extract archive", program))?;
    if !out.status.success() {
        bail!(
            "Extraction failed with {}: {}",
            program,
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}

/// Scans `dir` for candidate game executables and ROM / disc images, ranking likely main files first.
pub fn find_candidate_executables(dir: &Path, hint: Option<&str>) -> Vec<String> {
    const ROM_EXTS: &[&str] = &[
        ".iso", ".chd", ".cso", ".cue", ".rvz", ".wbfs", ".gcm", ".gcz",
        ".nsp", ".xci", ".gba", ".gbc", ".gb", ".nds", ".3ds", ".cia",
        ".sfc", ".smc", ".nes", ".n64", ".z64", ".v64", ".md", ".gen",
        ".sms", ".gg", ".pce", ".pbp", ".pkg",
    ];

    let mut scored: Vec<(i32, String)> = Vec::new();
    let hint_lower = hint.map(|h| h.to_ascii_lowercase());

    for entry in WalkDir::new(dir)
        .max_depth(5)
        .into_iter()
        .filter_map(Result::ok)
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let name = entry.file_name().to_string_lossy();
        let lower = name.to_ascii_lowercase();

        let is_exe = lower.ends_with(".exe");
        let is_sh = lower.ends_with(".sh") || lower.ends_with(".x86_64");
        let is_eboot = lower == "eboot.bin";
        let is_rom = is_eboot || ROM_EXTS.iter().any(|ext| lower.ends_with(ext));
        if !is_exe && !is_sh && !is_rom {
            continue;
        }

        let mut score = 50;
        if is_exe || is_eboot {
            score += 10;
        } else if is_rom {
            score += 8;
        }
        // Prefer shallower files
        score -= (entry.depth() as i32) * 8;
        // Penalize Crack/NoCD executables so real installed/main executables rank higher.
        let rel_path = path.strip_prefix(dir).unwrap_or(path);
        if crate::disc_image::is_inside_crack_dir(rel_path) {
            score -= 45;
        }
        // Penalize installers/redistributables/crash handlers
        for noise in [
            "unins",
            "uninstall",
            "crash",
            "redist",
            "vcredist",
            "dxsetup",
            "dotnet",
            "unitycrashhandler",
            "ueprereq",
        ] {
            if lower.contains(noise) {
                score -= 40;
            }
        }
        if let Some(ref h) = hint_lower {
            if lower == *h || path.to_string_lossy().to_ascii_lowercase().ends_with(h) {
                score += 100;
            }
        }

        scored.push((score, path.to_string_lossy().into_owned()));
    }

    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    scored.into_iter().take(20).map(|(_, p)| p).collect()
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_external_and_custom_mooncellar_json() {
        let raw = r#"{
            "name": "My Custom Source",
            "headers": {
                "User-Agent": "CustomDownloader/1.0",
                "X-Test-Token": "abc"
            },
            "downloads": [
                {
                    "title": "Hollow Knight v1.5.78",
                    "uris": ["magnet:?xt=urn:btih:123456"],
                    "uploadDate": "2026-01-01",
                    "fileSize": "7.5 GB",
                    "mooncellarSlug": "hollow-knight",
                    "steamAppId": 367520,
                    "executableHint": "hollow_knight.exe"
                },
                {
                    "title": "Classic External Feed Entry",
                    "uris": ["https://example.invalid/game.zip"],
                    "fileSize": "1.2 GB"
                }
            ]
        }"#;

        let parsed = parse_source_feed_json(raw).expect("valid json");
        assert_eq!(parsed.name.as_deref(), Some("My Custom Source"));
        assert_eq!(
            parsed.headers.get("X-Test-Token").map(String::as_str),
            Some("abc")
        );
        assert_eq!(parsed.releases.len(), 2);
        assert_eq!(parsed.releases[0].mooncellar_slug.as_deref(), Some("hollow-knight"));
        assert_eq!(parsed.releases[0].steam_app_id, Some(367520));
        assert_eq!(
            parsed.releases[0].executable_hint.as_deref(),
            Some("hollow_knight.exe")
        );
        assert_eq!(parsed.releases[1].uris, vec!["https://example.invalid/game.zip"]);
    }

    #[test]
    fn scores_exact_slug_steam_and_title_matches() {
        let game = MoonCellarGame {
            id: "65f100000000000000000001".to_string(),
            slug: "hollow-knight".to_string(),
            name: "Hollow Knight".to_string(),
            cover: None,
            banner_image: None,
            background_image: None,
            artworks: vec![],
            screenshots: vec![],
            summary: None,
            steam_app_id: Some(367520),
            release_year: Some(2017),
            rating: None,
            average_rating: None,
            ratings_count: None,
            genres: vec![],
            platforms: vec![],
        };
        let norm = normalize_title(&game.name);
        let tokens = title_tokens(&norm);

        let by_slug = SourceRelease {
            title: "Unrelated Pack Name".into(),
            uris: vec!["https://example.invalid/a.zip".into()],
            upload_date: None,
            file_size: None,
            mooncellar_slug: Some("hollow-knight".into()),
            mooncellar_id: None,
            steam_app_id: None,
            version: None,
            platform: None,
            executable_hint: None,
            headers: BTreeMap::new(),
        };
        assert_eq!(score_release(&by_slug, &game, &norm, &tokens), Some(100));

        let by_title = SourceRelease {
            title: "Hollow Knight: Voidheart Edition [v1.5]".into(),
            uris: vec!["magnet:?xt=urn:btih:abc".into()],
            upload_date: None,
            file_size: None,
            mooncellar_slug: None,
            mooncellar_id: None,
            steam_app_id: None,
            version: None,
            platform: None,
            executable_hint: None,
            headers: BTreeMap::new(),
        };
        assert_eq!(score_release(&by_title, &game, &norm, &tokens), Some(82));
    }

    #[test]
    fn parses_aria2_progress_percentage() {
        assert_eq!(
            parse_aria2_percent("[#1abc23 12MiB/100MiB(42%) CN:4 DL:5MiB]"),
            Some(0.42)
        );
        assert_eq!(parse_aria2_percent("no percent here"), None);
    }

    #[test]
    fn parses_full_aria2_and_curl_progress() {
        let a = parse_aria2_progress("[#2089b0 400.0MiB/1.9GiB(20%) CN:16 DL:12.5MiB ETA:2m15s]")
            .expect("aria2 progress");
        assert_eq!(a.fraction, Some(0.20));
        assert_eq!(a.connections, Some(16));
        assert_eq!(a.eta_secs, Some(135));
        assert_eq!(a.downloaded_bytes, Some(400 * 1024 * 1024));
        assert_eq!(a.speed_bps, Some((12.5 * 1024.0 * 1024.0) as u64));

        let c = parse_curl_progress(
            " 42 1000M   42  420M    0     0  18.5M      0  0:01:06  0:00:28  0:00:38 22.0M",
        )
        .expect("curl progress");
        assert_eq!(c.fraction, Some(0.42));
        assert_eq!(c.total_bytes, Some(1000 * 1024 * 1024));
        assert_eq!(c.downloaded_bytes, Some(420 * 1024 * 1024));
        assert_eq!(c.speed_bps, Some(22 * 1024 * 1024));
        assert_eq!(c.eta_secs, Some(38));

        assert_eq!(parse_duration_secs("1h05m10s"), Some(3910));
        assert_eq!(parse_duration_secs("--:--:--"), None);
    }

    #[test]
    fn finds_rom_and_disc_candidates() {
        let dir = std::env::temp_dir().join("mooncellarhub-test-rom-scan");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("PS3_GAME/USRDIR")).unwrap();
        fs::write(dir.join("Naruto.iso"), b"iso").unwrap();
        fs::write(dir.join("PS3_GAME/USRDIR/EBOOT.BIN"), b"elf").unwrap();

        let found = find_candidate_executables(&dir, None);
        assert!(found.iter().any(|p| p.ends_with("Naruto.iso")));
        assert!(found.iter().any(|p| p.ends_with("EBOOT.BIN")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn validates_and_expands_browser_search_templates() {
        assert_eq!(
            validate_browser_search_template("https://example.com/search?q={query}").unwrap(),
            "https://example.com/search?q={query}"
        );
        assert_eq!(
            validate_browser_search_template("http://nas.local:8080/find").unwrap(),
            "http://nas.local:8080/find"
        );
        assert!(validate_browser_search_template("").is_err());
        assert!(validate_browser_search_template("ftp://example.com/?q={query}").is_err());
        assert!(validate_browser_search_template("javascript:alert(1)").is_err());
        assert!(validate_browser_search_template("https://example.com/a b").is_err());
        assert!(validate_browser_search_template("https://{query}/search").is_err());

        assert_eq!(
            expand_browser_search_url("https://example.com/search?q={query}", "Elden Ring"),
            "https://example.com/search?q=Elden+Ring"
        );
        assert_eq!(
            expand_browser_search_url("https://example.com/search", "Hollow Knight"),
            "https://example.com/search?q=Hollow+Knight"
        );
        assert_eq!(
            expand_browser_search_url("https://example.com/search?cat=games", "DOOM"),
            "https://example.com/search?cat=games&q=DOOM"
        );

        let paths = HubPaths::with_root(std::env::temp_dir().join("mooncellarhub-test-browser-src"));
        let mut src = DownloadSource {
            id: "bs-1".into(),
            name: "Example".into(),
            kind: SourceKind::BrowserSearch,
            location: "https://example.com/?s={query}".into(),
            enabled: true,
            last_synced_unix: None,
            item_count: 5,
            update_command: None,
        };
        assert_eq!(sync_source(&paths, &mut src).unwrap(), 0);
        assert_eq!(src.item_count, 0);
        assert!(src.last_synced_unix.is_some());
    }
}
