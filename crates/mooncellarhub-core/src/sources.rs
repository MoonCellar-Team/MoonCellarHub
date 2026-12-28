//! User-configured external download sources (Hydra-compatible JSON + custom MoonCellar fields)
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
use std::collections::HashSet;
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
}

fn default_true() -> bool {
    true
}

/// Normalized release item parsed from a Hydra-compatible or custom MoonCellar JSON source.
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
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CachedSourceFeed {
    pub source_id: String,
    pub source_name: String,
    pub synced_at_unix: u64,
    pub releases: Vec<SourceRelease>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MatchedRelease {
    pub source_id: String,
    pub source_name: String,
    pub score: u32,
    pub release: SourceRelease,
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
    shell::run_ok("command -v aria2c").is_some()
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

/// Fetches (or reads from disk) a user-configured source JSON, parses it, and caches it locally.
pub fn sync_source(paths: &HubPaths, source: &mut DownloadSource) -> Result<usize> {
    let raw_text = match source.kind {
        SourceKind::Url => http::get_text(&source.location, None)
            .with_context(|| format!("Failed to fetch source '{}'", source.name))?,
        SourceKind::File => fs::read_to_string(&source.location)
            .with_context(|| format!("Failed to read source file '{}'", source.location))?,
    };

    let (parsed_name, releases) = parse_source_feed_json(&raw_text)
        .with_context(|| format!("Invalid JSON format in source '{}'", source.name))?;

    if source.name.trim().is_empty() {
        if let Some(name) = parsed_name {
            source.name = name;
        }
    }

    let now = unix_now();
    let count = releases.len();
    let cached = CachedSourceFeed {
        source_id: source.id.clone(),
        source_name: source.name.clone(),
        synced_at_unix: now,
        releases,
    };
    store::write_json(&cache_path(paths, &source.id), &cached)?;
    source.last_synced_unix = Some(now);
    source.item_count = count;
    Ok(count)
}

pub fn remove_source_cache(paths: &HubPaths, source_id: &str) {
    let _ = fs::remove_file(cache_path(paths, source_id));
}

/// Parses both Hydra-compatible JSON (`{ name, downloads: [...] }`) and custom MoonCellar
/// JSON (`{ name, releases: [...] }` or top-level array).
pub fn parse_source_feed_json(raw: &str) -> Result<(Option<String>, Vec<SourceRelease>)> {
    let value: Value = serde_json::from_str(raw).context("Source is not valid JSON")?;
    let feed_name = value
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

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
            platform: str_field(&["platform"]),
            executable_hint: str_field(&["executableHint", "executable_hint", "executable"]),
        });
    }

    Ok((feed_name, releases))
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
                matches.push(MatchedRelease {
                    source_id: source.id.clone(),
                    source_name: source.name.clone(),
                    score,
                    release,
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
                let mut cmd = Command::new("xdg-open");
                cmd.arg(uri)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null());
                shell::clean_host_command(&mut cmd);
                cmd.spawn().context("Failed to launch system torrent handler (xdg-open)")?;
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
                if !has_aria2c() {
                    bail!("aria2c is not installed on this system. Install aria2 or switch torrent handler to System client in Settings.");
                }
                reporter.log(&format!("Downloading via aria2c into {}", dest_dir.display()));
                reporter.progress(0.05, "starting aria2c...");
                let dir_str = dest_dir.to_string_lossy().into_owned();
                let out = shell::run_program_streaming(
                    "aria2c",
                    &[
                        "--dir",
                        &dir_str,
                        "--seed-time=0",
                        "--summary-interval=2",
                        "--console-log-level=notice",
                        uri,
                    ],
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
    http::download(uri, &archive_path, reporter)?;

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

fn parse_aria2_percent(line: &str) -> Option<f32> {
    // Matches patterns like `(42%)` in aria2c progress lines.
    let pct_idx = line.find("%)")?;
    let prefix = &line[..pct_idx];
    let open_idx = prefix.rfind('(')?;
    let num = prefix[open_idx + 1..].trim().parse::<f32>().ok()?;
    Some((num / 100.0).clamp(0.0, 1.0))
}

fn infer_filename_from_url(url: &str) -> String {
    let clean = url.split(['?', '#']).next().unwrap_or(url);
    let name = clean
        .rsplit('/')
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "." && *s != "..")
        .unwrap_or("download.bin");
    name.to_string()
}

fn is_archive_path(path: &Path) -> bool {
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

fn extract_archive(archive: &Path, dest_dir: &Path) -> Result<()> {
    let lower = archive.to_string_lossy().to_ascii_lowercase();
    let archive_str = archive.to_string_lossy().into_owned();
    let dest_str = dest_dir.to_string_lossy().into_owned();

    let (program, args): (&str, Vec<String>) = if lower.ends_with(".zip") {
        ("unzip", vec!["-o".into(), archive_str, "-d".into(), dest_str])
    } else if lower.ends_with(".tar.gz")
        || lower.ends_with(".tgz")
        || lower.ends_with(".tar.xz")
        || lower.ends_with(".tar.bz2")
        || lower.ends_with(".tar.zst")
    {
        ("tar", vec!["-xf".into(), archive_str, "-C".into(), dest_str])
    } else if lower.ends_with(".7z") {
        (
            "7z",
            vec!["x".into(), "-y".into(), format!("-o{}", dest_str), archive_str],
        )
    } else if lower.ends_with(".rar") {
        ("unrar", vec!["x".into(), "-o+".into(), archive_str, dest_str])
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

/// Scans `dir` for candidate game executables, ranking likely main executables first.
pub fn find_candidate_executables(dir: &Path, hint: Option<&str>) -> Vec<String> {
    let mut scored: Vec<(i32, String)> = Vec::new();
    let hint_lower = hint.map(|h| h.to_ascii_lowercase());

    for entry in WalkDir::new(dir)
        .max_depth(4)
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
        if !is_exe && !is_sh {
            continue;
        }

        let mut score = 50;
        if is_exe {
            score += 10;
        }
        // Prefer shallower files
        score -= (entry.depth() as i32) * 8;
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
    fn parses_hydra_and_custom_mooncellar_json() {
        let raw = r#"{
            "name": "My Custom Source",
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
                    "title": "Classic Hydra Entry",
                    "uris": ["https://example.invalid/game.zip"],
                    "fileSize": "1.2 GB"
                }
            ]
        }"#;

        let (name, releases) = parse_source_feed_json(raw).expect("valid json");
        assert_eq!(name.as_deref(), Some("My Custom Source"));
        assert_eq!(releases.len(), 2);
        assert_eq!(releases[0].mooncellar_slug.as_deref(), Some("hollow-knight"));
        assert_eq!(releases[0].steam_app_id, Some(367520));
        assert_eq!(
            releases[0].executable_hint.as_deref(),
            Some("hollow_knight.exe")
        );
        assert_eq!(releases[1].uris, vec!["https://example.invalid/game.zip"]);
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
}
