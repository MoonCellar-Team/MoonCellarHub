//! Self-update support for MoonCellarHub via GitHub Releases (Linux AppImage).
//!
//! Checks `MoonCellar-Team/MoonCellarHub` releases, downloads the matching
//! AppImage into `<data_dir>/Cache/app-update/`, verifies SHA-256 checksums
//! when published, and atomically replaces `$APPIMAGE` before relaunch.

use crate::http;
use crate::paths::HubPaths;
use crate::shell;
use crate::Reporter;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const DEFAULT_UPDATE_REPO: &str = "MoonCellar-Team/MoonCellarHub";
const CONFIG_FILE_NAME: &str = "app_update.json";
const STAGED_MANIFEST_NAME: &str = "staged.json";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateConfig {
    #[serde(default = "default_true")]
    pub auto_check: bool,
    #[serde(default = "default_true")]
    pub auto_download: bool,
    #[serde(default)]
    pub include_prereleases: bool,
}

fn default_true() -> bool {
    true
}

impl Default for AppUpdateConfig {
    fn default() -> Self {
        Self {
            auto_check: true,
            auto_download: true,
            include_prereleases: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppReleaseInfo {
    pub version: String,
    pub tag: String,
    pub name: String,
    pub body: String,
    pub html_url: String,
    pub published_at: Option<String>,
    pub prerelease: bool,
    pub asset_name: String,
    pub asset_url: String,
    pub asset_size: u64,
    pub sha256_expected: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StagedAppUpdate {
    pub version: String,
    pub tag: String,
    pub asset_name: String,
    pub file_path: String,
    pub size: u64,
    pub sha256: String,
    pub sha256_verified: bool,
    pub release_url: String,
    pub release_notes: String,
    pub published_at: Option<String>,
    pub downloaded_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateStatus {
    pub current_version: String,
    pub can_self_update: bool,
    pub appimage_path: Option<String>,
    pub config: AppUpdateConfig,
    pub update_available: bool,
    pub latest_release: Option<AppReleaseInfo>,
    pub staged: Option<StagedAppUpdate>,
    pub checked_at: Option<u64>,
    pub error: Option<String>,
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn update_repo() -> String {
    std::env::var("MOONCELLARHUB_UPDATE_REPO")
        .ok()
        .map(|v| v.trim().trim_matches('/').to_string())
        .filter(|v| v.contains('/'))
        .unwrap_or_else(|| DEFAULT_UPDATE_REPO.to_string())
}

pub fn config_path(paths: &HubPaths) -> PathBuf {
    paths.root().join(CONFIG_FILE_NAME)
}

pub fn staging_dir(paths: &HubPaths) -> PathBuf {
    paths.root().join("Cache").join("app-update")
}

pub fn staged_manifest_path(paths: &HubPaths) -> PathBuf {
    staging_dir(paths).join(STAGED_MANIFEST_NAME)
}

pub fn load_config(paths: &HubPaths) -> AppUpdateConfig {
    let path = config_path(paths);
    fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<AppUpdateConfig>(&raw).ok())
        .unwrap_or_default()
}

pub fn save_config(paths: &HubPaths, config: &AppUpdateConfig) -> Result<()> {
    let path = config_path(paths);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let body = serde_json::to_string_pretty(config)?;
    fs::write(&path, body).with_context(|| format!("cannot write {}", path.display()))
}

pub fn load_staged(paths: &HubPaths) -> Option<StagedAppUpdate> {
    let path = staged_manifest_path(paths);
    let raw = fs::read_to_string(&path).ok()?;
    let staged: StagedAppUpdate = serde_json::from_str(&raw).ok()?;
    let file = Path::new(&staged.file_path);
    if !file.is_file() {
        return None;
    }
    Some(staged)
}

pub fn save_staged(paths: &HubPaths, staged: &StagedAppUpdate) -> Result<()> {
    let dir = staging_dir(paths);
    fs::create_dir_all(&dir)?;
    let body = serde_json::to_string_pretty(staged)?;
    fs::write(staged_manifest_path(paths), body).context("cannot write staged update manifest")
}

pub fn clear_staged(paths: &HubPaths) {
    let _ = fs::remove_file(staged_manifest_path(paths));
}

/// Detects the running `$APPIMAGE` path and checks whether the parent directory is writable.
pub fn detect_self_update_target() -> (Option<PathBuf>, bool) {
    let Some(raw) = std::env::var_os("APPIMAGE") else {
        return (None, false);
    };
    let path = PathBuf::from(raw);
    if !path.is_file() {
        return (None, false);
    }
    let writable = path
        .parent()
        .map(is_dir_writable)
        .unwrap_or(false);
    (Some(path), writable)
}

fn is_dir_writable(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    let probe = dir.join(format!(
        ".mooncellarhub-write-test-{}",
        std::process::id()
    ));
    match File::create(&probe) {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// Builds a local-only status snapshot (no network requests).
pub fn local_status(paths: &HubPaths, current_version: &str) -> AppUpdateStatus {
    let config = load_config(paths);
    let (appimage, can_self_update) = detect_self_update_target();
    let staged = load_staged(paths).filter(|s| is_newer_version(current_version, &s.version));
    let update_available = staged.is_some();
    AppUpdateStatus {
        current_version: normalize_version_str(current_version),
        can_self_update,
        appimage_path: appimage.map(|p| p.to_string_lossy().into_owned()),
        config,
        update_available,
        latest_release: None,
        staged,
        checked_at: None,
        error: None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SemVer {
    major: u64,
    minor: u64,
    patch: u64,
    prerelease: Vec<PreIdent>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PreIdent {
    Num(u64),
    Text(String),
}

impl Ord for PreIdent {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Num(a), Self::Num(b)) => a.cmp(b),
            (Self::Num(_), Self::Text(_)) => Ordering::Less,
            (Self::Text(_), Self::Num(_)) => Ordering::Greater,
            (Self::Text(a), Self::Text(b)) => a.cmp(b),
        }
    }
}

impl PartialOrd for PreIdent {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        self.major
            .cmp(&other.major)
            .then_with(|| self.minor.cmp(&other.minor))
            .then_with(|| self.patch.cmp(&other.patch))
            .then_with(|| match (self.prerelease.is_empty(), other.prerelease.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => self.prerelease.cmp(&other.prerelease),
            })
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

pub fn normalize_version_str(raw: &str) -> String {
    raw.trim().trim_start_matches(['v', 'V']).to_string()
}

fn parse_semver(raw: &str) -> Option<SemVer> {
    let cleaned = normalize_version_str(raw);
    let without_build = cleaned.split('+').next().unwrap_or("");
    let (core, pre) = match without_build.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (without_build, None),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let prerelease = pre
        .map(|p| {
            p.split('.')
                .filter(|s| !s.is_empty())
                .map(|ident| match ident.parse::<u64>() {
                    Ok(n) => PreIdent::Num(n),
                    Err(_) => PreIdent::Text(ident.to_ascii_lowercase()),
                })
                .collect()
        })
        .unwrap_or_default();
    Some(SemVer {
        major,
        minor,
        patch,
        prerelease,
    })
}

/// Returns `true` if `candidate` is strictly newer than `current`.
pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    match (parse_semver(current), parse_semver(candidate)) {
        (Some(cur), Some(cand)) => cand > cur,
        _ => {
            let a = normalize_version_str(current);
            let b = normalize_version_str(candidate);
            !b.is_empty() && a != b
        }
    }
}

fn arch_keywords() -> &'static [&'static str] {
    match std::env::consts::ARCH {
        "aarch64" => &["aarch64", "arm64"],
        _ => &["x86_64", "amd64", "x64"],
    }
}

fn select_appimage_asset(assets: &[Value]) -> Option<(String, String, u64)> {
    let keywords = arch_keywords();
    let mut best: Option<(i32, String, String, u64)> = None;

    for asset in assets {
        let name = asset.get("name").and_then(Value::as_str).unwrap_or("");
        let url = asset
            .get("browser_download_url")
            .and_then(Value::as_str)
            .unwrap_or("");
        if name.is_empty() || url.is_empty() {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        if !lower.ends_with(".appimage") {
            continue;
        }
        let size = asset.get("size").and_then(Value::as_u64).unwrap_or(0);
        let mut score = 10;
        if keywords.iter().any(|k| lower.contains(k)) {
            score += 20;
        }
        if lower.contains("mooncellarhub") {
            score += 5;
        }
        if best.as_ref().map(|b| score > b.0).unwrap_or(true) {
            best = Some((score, name.to_string(), url.to_string(), size));
        }
    }

    best.map(|(_, name, url, size)| (name, url, size))
}

fn find_checksum_asset_url(assets: &[Value], asset_name: &str) -> Option<String> {
    let exact_sha = format!("{}.sha256", asset_name).to_ascii_lowercase();
    let exact_sha_txt = format!("{}.sha256.txt", asset_name).to_ascii_lowercase();
    let mut fallback: Option<String> = None;

    for asset in assets {
        let name = asset.get("name").and_then(Value::as_str).unwrap_or("");
        let url = asset
            .get("browser_download_url")
            .and_then(Value::as_str)
            .unwrap_or("");
        if name.is_empty() || url.is_empty() {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        if lower == exact_sha || lower == exact_sha_txt {
            return Some(url.to_string());
        }
        if lower.contains("sha256") || lower.contains("checksum") {
            fallback = Some(url.to_string());
        }
    }
    fallback
}

fn is_hex_sha256(token: &str) -> bool {
    token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Parses a SHA-256 digest for `asset_name` from a checksums file or release body.
pub fn parse_sha256_for_asset(text: &str, asset_name: &str) -> Option<String> {
    let target_lower = asset_name.to_ascii_lowercase();
    let mut single_bare_hash: Option<String> = None;
    let mut hash_count = 0usize;

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let tokens: Vec<&str> = trimmed
            .split(|c: char| c.is_whitespace() || c == ':' || c == '`' || c == '(' || c == ')')
            .filter(|t| !t.is_empty())
            .collect();
        if let Some(hash) = tokens.iter().find(|t| is_hex_sha256(t)) {
            hash_count += 1;
            if trimmed.to_ascii_lowercase().contains(&target_lower) {
                return Some(hash.to_ascii_lowercase());
            }
            if single_bare_hash.is_none() {
                single_bare_hash = Some(hash.to_ascii_lowercase());
            }
        }
    }

    if hash_count == 1 {
        return single_bare_hash;
    }
    None
}

fn parse_release_entry(entry: &Value, allow_prerelease: bool) -> Option<AppReleaseInfo> {
    if entry.get("draft").and_then(Value::as_bool).unwrap_or(false) {
        return None;
    }
    let prerelease = entry
        .get("prerelease")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if prerelease && !allow_prerelease {
        return None;
    }
    let tag = entry.get("tag_name").and_then(Value::as_str)?.trim();
    if tag.is_empty() {
        return None;
    }
    let assets = entry.get("assets").and_then(Value::as_array)?;
    let (asset_name, asset_url, asset_size) = select_appimage_asset(assets)?;

    let body = entry
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let mut sha256_expected = parse_sha256_for_asset(&body, &asset_name);
    if sha256_expected.is_none() {
        if let Some(checksum_url) = find_checksum_asset_url(assets, &asset_name) {
            if let Ok(text) = http::get_text(&checksum_url, None) {
                sha256_expected = parse_sha256_for_asset(&text, &asset_name);
            }
        }
    }

    let name = entry
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(tag)
        .to_string();
    let html_url = entry
        .get("html_url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let published_at = entry
        .get("published_at")
        .and_then(Value::as_str)
        .map(str::to_string);

    Some(AppReleaseInfo {
        version: normalize_version_str(tag),
        tag: tag.to_string(),
        name,
        body,
        html_url,
        published_at,
        prerelease,
        asset_name,
        asset_url,
        asset_size,
        sha256_expected,
    })
}

/// Queries GitHub Releases for the latest applicable MoonCellarHub release.
pub fn check_for_update(
    paths: &HubPaths,
    current_version: &str,
    include_prereleases_override: Option<bool>,
) -> AppUpdateStatus {
    let mut status = local_status(paths, current_version);
    let allow_prerelease =
        include_prereleases_override.unwrap_or(status.config.include_prereleases);
    let repo = update_repo();
    let url = format!("https://api.github.com/repos/{repo}/releases?per_page=15");
    status.checked_at = Some(unix_now());

    let mut headers = BTreeMap::new();
    headers.insert(
        "Accept".to_string(),
        "application/vnd.github+json".to_string(),
    );

    let json = match http::get_text_with_headers(&url, &headers, 20)
        .and_then(|txt| serde_json::from_str::<Value>(&txt).context("invalid GitHub releases JSON"))
    {
        Ok(v) => v,
        Err(err) => {
            status.error = Some(err.to_string());
            return status;
        }
    };

    let Some(list) = json.as_array() else {
        status.error = Some("Unexpected GitHub releases response format".to_string());
        return status;
    };

    let latest = list
        .iter()
        .filter_map(|entry| parse_release_entry(entry, allow_prerelease))
        .max_by(|a, b| match (parse_semver(&a.version), parse_semver(&b.version)) {
            (Some(sa), Some(sb)) => sa.cmp(&sb),
            _ => a.version.cmp(&b.version),
        });

    if let Some(release) = latest {
        let newer = is_newer_version(current_version, &release.version);
        status.update_available = newer;
        if let Some(ref staged) = status.staged {
            if !newer || staged.version != release.version {
                status.staged = None;
            }
        }
        status.latest_release = Some(release);
    } else {
        status.update_available = false;
        status.staged = None;
    }

    status
}

/// Downloads a release AppImage into the staging directory with cancellation support
/// and optional SHA-256 verification.
pub fn download_release_update(
    paths: &HubPaths,
    release: &AppReleaseInfo,
    reporter: &dyn Reporter,
    cancelled: &AtomicBool,
) -> Result<StagedAppUpdate> {
    let dir = staging_dir(paths);
    fs::create_dir_all(&dir)?;

    let safe_name = Path::new(&release.asset_name)
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("MoonCellarHub.AppImage");
    let final_path = dir.join(safe_name);
    let part_path = dir.join(format!("{safe_name}.part"));
    let _ = fs::remove_file(&part_path);

    reporter.log(&format!(
        "Downloading MoonCellarHub {} ({})",
        release.tag, release.asset_url
    ));

    let mut headers = BTreeMap::new();
    headers.insert("User-Agent".to_string(), http::DEFAULT_UA.to_string());
    let config = http::format_curl_config(&headers);

    let mut cmd = Command::new("curl");
    cmd.args([
        "-sSL",
        "--fail",
        "-K",
        "-",
        "-o",
        &part_path.to_string_lossy(),
        &release.asset_url,
    ])
    .stdin(Stdio::piped())
    .stdout(Stdio::null())
    .stderr(Stdio::piped());
    shell::clean_host_command(&mut cmd);

    let mut child = cmd
        .spawn()
        .context("cannot start curl for MoonCellarHub update")?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(config.as_bytes());
    }

    let stderr_handle = child.stderr.take().map(|mut stderr| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = stderr.by_ref().take(64 * 1024).read_to_end(&mut buf);
            let _ = std::io::copy(&mut stderr, &mut std::io::sink());
            String::from_utf8_lossy(&buf).into_owned()
        })
    });

    let total = release.asset_size;
    loop {
        if cancelled.load(AtomicOrdering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            if let Some(h) = stderr_handle {
                let _ = h.join();
            }
            let _ = fs::remove_file(&part_path);
            bail!("Download cancelled");
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                let stderr_text = stderr_handle
                    .and_then(|h| h.join().ok())
                    .unwrap_or_default();
                if !status.success() {
                    let _ = fs::remove_file(&part_path);
                    bail!(
                        "Update download failed: {}",
                        stderr_text.trim()
                    );
                }
                break;
            }
            Ok(None) => {
                let size = fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0);
                let frac = if total > 0 {
                    (size as f32 / total as f32).min(0.95)
                } else {
                    0.0
                };
                reporter.progress(
                    frac,
                    &format!(
                        "Downloading {} ({:.1} / {:.1} MB)",
                        release.tag,
                        size as f64 / (1024.0 * 1024.0),
                        total as f64 / (1024.0 * 1024.0)
                    ),
                );
                std::thread::sleep(Duration::from_millis(150));
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                if let Some(h) = stderr_handle {
                    let _ = h.join();
                }
                let _ = fs::remove_file(&part_path);
                bail!("curl wait failed: {}", err);
            }
        }
    }

    let size = fs::metadata(&part_path)
        .map(|m| m.len())
        .unwrap_or(0);
    if size == 0 {
        let _ = fs::remove_file(&part_path);
        bail!("Downloaded update file is empty");
    }

    reporter.progress(0.96, "Verifying SHA-256 checksum...");
    let actual_sha = sha256_file(&part_path)?;
    let mut sha_verified = false;
    if let Some(expected) = release.sha256_expected.as_deref() {
        if !actual_sha.eq_ignore_ascii_case(expected) {
            let _ = fs::remove_file(&part_path);
            bail!(
                "SHA-256 checksum mismatch for {} (expected {}, got {})",
                release.asset_name,
                expected,
                actual_sha
            );
        }
        sha_verified = true;
        reporter.log(&format!("SHA-256 verified: {}", actual_sha));
    } else {
        reporter.log(&format!(
            "SHA-256 computed (no upstream checksum published): {}",
            actual_sha
        ));
    }

    set_executable(&part_path)?;
    fs::rename(&part_path, &final_path)
        .with_context(|| format!("cannot finalize staged update {}", final_path.display()))?;

    let staged = StagedAppUpdate {
        version: release.version.clone(),
        tag: release.tag.clone(),
        asset_name: safe_name.to_string(),
        file_path: final_path.to_string_lossy().into_owned(),
        size,
        sha256: actual_sha,
        sha256_verified: sha_verified,
        release_url: release.html_url.clone(),
        release_notes: release.body.clone(),
        published_at: release.published_at.clone(),
        downloaded_at: unix_now(),
    };
    save_staged(paths, &staged)?;
    reporter.progress(1.0, &format!("MoonCellarHub {} ready to install", release.tag));
    Ok(staged)
}

#[cfg(unix)]
fn set_executable(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mut perms = fs::metadata(path)?.permissions();
    perms.set_mode(0o755);
    fs::set_permissions(path, perms)?;
    Ok(())
}

#[cfg(not(unix))]
fn set_executable(_path: &Path) -> Result<()> {
    Ok(())
}

/// Atomically replaces `target_appimage` with `staged_file`, keeping a `.bak` copy of the old one.
pub fn replace_appimage_file(staged_file: &Path, target_appimage: &Path) -> Result<()> {
    if !staged_file.is_file() {
        bail!("Staged update file not found: {}", staged_file.display());
    }
    let parent = target_appimage
        .parent()
        .ok_or_else(|| anyhow::anyhow!("Invalid AppImage path: {}", target_appimage.display()))?;
    let file_name = target_appimage
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| anyhow::anyhow!("Invalid AppImage filename"))?;

    // Copy to the same filesystem as the target so `fs::rename` is atomic even while running.
    let temp_next = parent.join(format!(".{file_name}.new.{}", std::process::id()));
    let backup = parent.join(format!("{file_name}.bak"));

    fs::copy(staged_file, &temp_next).with_context(|| {
        format!(
            "cannot copy staged update into {}",
            parent.display()
        )
    })?;
    set_executable(&temp_next)?;

    if target_appimage.is_file() {
        let _ = fs::copy(target_appimage, &backup);
    }

    if let Err(err) = fs::rename(&temp_next, target_appimage) {
        let _ = fs::remove_file(&temp_next);
        return Err(err).with_context(|| {
            format!("cannot replace AppImage at {}", target_appimage.display())
        });
    }

    Ok(())
}

/// Validates and applies the staged update to the running `$APPIMAGE`, returning the path to relaunch.
pub fn apply_staged_update(paths: &HubPaths) -> Result<PathBuf> {
    let (Some(target), writable) = detect_self_update_target() else {
        bail!("Self-update is only available when running MoonCellarHub as an AppImage");
    };
    if !writable {
        bail!(
            "Cannot write to AppImage directory: {}",
            target.parent().unwrap_or(&target).display()
        );
    }
    let staged = load_staged(paths)
        .ok_or_else(|| anyhow::anyhow!("No downloaded update is ready to install"))?;
    let staged_path = PathBuf::from(&staged.file_path);

    let actual_sha = sha256_file(&staged_path)?;
    if !actual_sha.eq_ignore_ascii_case(&staged.sha256) {
        clear_staged(paths);
        bail!("Staged update integrity check failed; please re-download");
    }

    replace_appimage_file(&staged_path, &target)?;
    let _ = fs::remove_file(&staged_path);
    clear_staged(paths);
    Ok(target)
}

/// Computes lowercase hex SHA-256 of a file using a pure-Rust FIPS 180-4 implementation.
pub fn sha256_file(path: &Path) -> Result<String> {
    let mut file =
        File::open(path).with_context(|| format!("cannot open {} for SHA-256", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize_hex())
}

struct Sha256 {
    state: [u32; 8],
    buffer: [u8; 64],
    buf_len: usize,
    total_len: u64,
}

impl Sha256 {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c,
                0x1f83d9ab, 0x5be0cd19,
            ],
            buffer: [0u8; 64],
            buf_len: 0,
            total_len: 0,
        }
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(Self::K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
        self.state[5] = self.state[5].wrapping_add(f);
        self.state[6] = self.state[6].wrapping_add(g);
        self.state[7] = self.state[7].wrapping_add(h);
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_len += data.len() as u64;
        if self.buf_len > 0 {
            let need = 64 - self.buf_len;
            let take = data.len().min(need);
            self.buffer[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buffer;
                self.compress(&block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            self.compress(&block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buffer[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn finalize_hex(mut self) -> String {
        let bit_len = self.total_len * 8;
        self.buffer[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            self.buffer[self.buf_len..64].fill(0);
            let block = self.buffer;
            self.compress(&block);
            self.buf_len = 0;
        }
        self.buffer[self.buf_len..56].fill(0);
        self.buffer[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let block = self.buffer;
        self.compress(&block);

        let mut out = String::with_capacity(64);
        for word in self.state {
            use std::fmt::Write;
            let _ = write!(&mut out, "{:08x}", word);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_stable_and_prerelease() {
        assert!(is_newer_version("0.9.1", "0.10.0"));
        assert!(is_newer_version("v0.9.1", "v0.9.2"));
        assert!(!is_newer_version("0.10.0", "0.9.9"));
        assert!(!is_newer_version("0.9.1", "v0.9.1"));
        assert!(is_newer_version("0.10.0-beta.1", "0.10.0-beta.2"));
        assert!(is_newer_version("0.10.0-beta.2", "0.10.0"));
        assert!(!is_newer_version("0.10.0", "0.10.0-rc.1"));
    }

    #[test]
    fn sha256_matches_nist_vectors() {
        let h_empty = {
            let h = Sha256::new();
            h.finalize_hex()
        };
        assert_eq!(
            h_empty,
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );

        let h_abc = {
            let mut h = Sha256::new();
            h.update(b"abc");
            h.finalize_hex()
        };
        assert_eq!(
            h_abc,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn parses_sha256_from_checksums_and_release_body() {
        let hash = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let sums = format!(
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa  other.tar.gz\n{hash}  MoonCellarHub_0.10.0_amd64.AppImage\n"
        );
        assert_eq!(
            parse_sha256_for_asset(&sums, "MoonCellarHub_0.10.0_amd64.AppImage").as_deref(),
            Some(hash)
        );
        assert_eq!(
            parse_sha256_for_asset(&format!("SHA256: `{hash}`"), "MoonCellarHub.AppImage")
                .as_deref(),
            Some(hash)
        );
    }

    #[test]
    fn selects_matching_appimage_asset() {
        let assets = vec![
            serde_json::json!({
                "name": "MoonCellarHub_0.10.0_amd64.AppImage.zsync",
                "browser_download_url": "https://example.com/a.zsync",
                "size": 100
            }),
            serde_json::json!({
                "name": "MoonCellarHub_0.10.0_amd64.AppImage",
                "browser_download_url": "https://example.com/a.AppImage",
                "size": 48000000
            }),
        ];
        let picked = select_appimage_asset(&assets).expect("should pick AppImage");
        assert_eq!(picked.0, "MoonCellarHub_0.10.0_amd64.AppImage");
        assert_eq!(picked.2, 48000000);
    }

    #[test]
    fn atomic_replace_creates_backup_and_sets_executable() {
        let tmp = std::env::temp_dir().join(format!(
            "mch-app-update-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let target = tmp.join("MoonCellarHub.AppImage");
        let staged = tmp.join("staged.AppImage");
        fs::write(&target, b"old-binary").unwrap();
        fs::write(&staged, b"new-binary").unwrap();

        replace_appimage_file(&staged, &target).unwrap();

        assert_eq!(fs::read(&target).unwrap(), b"new-binary");
        assert_eq!(
            fs::read(tmp.join("MoonCellarHub.AppImage.bak")).unwrap(),
            b"old-binary"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&target).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o755);
        }

        let _ = fs::remove_dir_all(&tmp);
    }
}
