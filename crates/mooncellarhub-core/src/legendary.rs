//! Epic Games Store integration through the `legendary` CLI.

use crate::http;
use crate::paths::HubPaths;
use crate::shell;
use crate::Reporter;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const LEGENDARY_LATEST_API: &str =
    "https://api.github.com/repos/legendary-gl/legendary/releases/latest";

/// Epic Games web login URL used by `legendary auth`.
pub const AUTH_URL: &str = "https://legendary.gl/epiclogin";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegendGame {
    pub app_name: String,
    pub app_title: String,
    pub banner_url: Option<String>,
    pub poster_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LegendaryStatus {
    pub installed: bool,
    pub binary_path: Option<String>,
    pub version: Option<String>,
    pub in_path: bool,
    pub install_dir: String,
    pub install_dir_in_path: bool,
    pub path_hint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LegendaryInstallResult {
    pub version: String,
    pub binary_path: String,
    pub install_dir: String,
    pub in_path: bool,
    pub path_hint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LegendaryUpdateInfo {
    pub app_name: String,
    pub app_title: String,
    pub installed_version: String,
    pub available_version: String,
    pub update_available: bool,
    pub install_size: u64,
    pub install_path: String,
    pub platform: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct LegendaryDlUpdate {
    pub progress: Option<f32>,
    pub downloaded_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
    pub speed_bps: Option<u64>,
    pub eta_secs: Option<u64>,
    pub message: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum GamesPayload {
    List(Vec<GameEntry>),
    Wrapped(GamesResponse),
}

#[derive(Deserialize)]
struct GamesResponse {
    #[serde(default)]
    games: Vec<GameEntry>,
}

#[derive(Deserialize)]
struct GameEntry {
    #[serde(default)]
    app_name: String,
    #[serde(default, alias = "title")]
    app_title: String,
    #[serde(default)]
    metadata: Option<GameMetadata>,
}

#[derive(Deserialize)]
struct GameMetadata {
    #[serde(default, rename = "keyImages")]
    key_images: Vec<KeyImage>,
}

#[derive(Deserialize)]
struct KeyImage {
    #[serde(default, rename = "type")]
    kind: String,
    #[serde(default)]
    url: String,
}

fn pick_art_urls(images: &[KeyImage]) -> (Option<String>, Option<String>) {
    let find_by_types = |types: &[&str]| -> Option<String> {
        for wanted in types {
            if let Some(img) = images
                .iter()
                .find(|img| img.kind == *wanted && !img.url.trim().is_empty())
            {
                return Some(img.url.trim().to_string());
            }
        }
        None
    };

    let first_any = images
        .iter()
        .find(|img| !img.url.trim().is_empty())
        .map(|img| img.url.trim().to_string());

    let banner = find_by_types(&[
        "DieselGameBox",
        "OfferImageWide",
        "DieselStoreFrontWide",
        "Thumbnail",
        "FeaturedMedia",
    ])
    .or_else(|| first_any.clone());

    let poster = find_by_types(&[
        "DieselGameBoxTall",
        "OfferImageTall",
        "DieselStoreFrontTall",
        "VaultClosed",
    ])
    .or_else(|| banner.clone())
    .or(first_any);

    (banner, poster)
}

fn read_cached_art_urls(paths: &HubPaths, app_name: &str) -> (Option<String>, Option<String>) {
    let meta_path = paths
        .legendary_dir()
        .join("metadata")
        .join(format!("{app_name}.json"));
    let Ok(raw) = fs::read_to_string(meta_path) else {
        return (None, None);
    };
    let Ok(entry) = serde_json::from_str::<GameEntry>(&raw) else {
        return (None, None);
    };
    entry
        .metadata
        .as_ref()
        .map(|meta| pick_art_urls(&meta.key_images))
        .unwrap_or((None, None))
}

fn host_path_entries() -> Vec<PathBuf> {
    let appdir = std::env::var("APPDIR")
        .ok()
        .map(|s| s.trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty());
    let Some(raw) = std::env::var_os("PATH") else {
        return Vec::new();
    };
    std::env::split_paths(&raw)
        .filter(|p| {
            if p.as_os_str().is_empty() {
                return false;
            }
            if let Some(ref appdir) = appdir {
                let s = p.to_string_lossy();
                if s == appdir.as_str()
                    || s.strip_prefix(appdir.as_str())
                        .is_some_and(|rest| rest.starts_with('/'))
                {
                    return false;
                }
            }
            true
        })
        .collect()
}

fn common_user_bin_dirs(home: &Path, xdg_bin_home: Option<&Path>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(dir) = xdg_bin_home.filter(|p| !p.as_os_str().is_empty()) {
        out.push(dir.to_path_buf());
    }
    for rel in [".local/bin", "bin", ".bin"] {
        let candidate = home.join(rel);
        if !out.iter().any(|existing| paths_match(existing, &candidate)) {
            out.push(candidate);
        }
    }
    out
}

fn normalize_lexical(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    let trimmed = s.trim_end_matches('/');
    if trimmed.is_empty() {
        PathBuf::from("/")
    } else {
        PathBuf::from(trimmed)
    }
}

fn paths_match(a: &Path, b: &Path) -> bool {
    if normalize_lexical(a) == normalize_lexical(b) {
        return true;
    }
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => false,
    }
}

fn dir_is_usable(dir: &Path) -> bool {
    if dir.exists() {
        dir.is_dir()
            && !dir
                .metadata()
                .map(|m| m.permissions().readonly())
                .unwrap_or(true)
    } else {
        true
    }
}

/// Picks a common user bin directory that is already on `PATH`, or falls back
/// to `default_dir` and reports whether that directory is on `PATH`.
pub fn resolve_install_dir_with(
    home: &Path,
    path_entries: &[PathBuf],
    xdg_bin_home: Option<&Path>,
    default_dir: PathBuf,
) -> (PathBuf, bool) {
    for candidate in common_user_bin_dirs(home, xdg_bin_home) {
        if path_entries.iter().any(|p| paths_match(p, &candidate)) && dir_is_usable(&candidate) {
            return (candidate, true);
        }
    }
    let default_in_path = path_entries.iter().any(|p| paths_match(p, &default_dir));
    (default_dir, default_in_path)
}

pub fn resolve_install_dir(paths: &HubPaths) -> (PathBuf, bool) {
    if paths.is_sandboxed() {
        return (paths.root().join("bin"), false);
    }
    let path_entries = host_path_entries();
    let xdg_bin_home = std::env::var_os("XDG_BIN_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    let default_dir = paths.home().join(".local/bin");
    resolve_install_dir_with(
        paths.home(),
        &path_entries,
        xdg_bin_home.as_deref(),
        default_dir,
    )
}

pub fn path_export_hint(dir: &Path, home: &Path) -> String {
    if let Ok(rel) = dir.strip_prefix(home) {
        format!("export PATH=\"$HOME/{}:$PATH\"", rel.display())
    } else {
        format!("export PATH=\"{}:$PATH\"", dir.display())
    }
}

/// Resolves the `legendary` binary path and whether it is reachable via `PATH`.
pub(crate) fn resolve_user_binary(paths: &HubPaths, name: &str) -> Option<(PathBuf, bool)> {
    if !paths.is_sandboxed() {
        if let Some(found) = shell::which(name) {
            return Some((PathBuf::from(found), true));
        }
    }
    let fallback_dirs = if paths.is_sandboxed() {
        vec![paths.root().join("bin")]
    } else {
        let xdg_bin_home = std::env::var_os("XDG_BIN_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from);
        common_user_bin_dirs(paths.home(), xdg_bin_home.as_deref())
    };
    for dir in fallback_dirs {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some((candidate, false));
        }
    }
    None
}

/// Resolves the `legendary` binary path and whether it is reachable via `PATH`.
pub fn resolve_binary(paths: &HubPaths) -> Option<(PathBuf, bool)> {
    resolve_user_binary(paths, "legendary")
}

/// Command prefix to invoke `legendary` in shell commands.
/// Uses bare `legendary` when available in `PATH`, or the quoted absolute path
/// when installed in a user directory not yet added to `PATH`.
pub fn command_path(paths: &HubPaths) -> String {
    match resolve_binary(paths) {
        Some((_, true)) | None => "legendary".to_string(),
        Some((path, false)) => format!("\"{}\"", path.display()),
    }
}

pub fn status(paths: &HubPaths) -> LegendaryStatus {
    let (install_dir, install_dir_in_path) = resolve_install_dir(paths);
    let resolved = resolve_binary(paths);
    let version = fs::read_to_string(paths.root().join(".legendary-version"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    match resolved {
        Some((bin, in_path)) => {
            let path_hint = if !in_path {
                bin.parent().map(|dir| path_export_hint(dir, paths.home()))
            } else {
                None
            };
            LegendaryStatus {
                installed: true,
                binary_path: Some(bin.to_string_lossy().into_owned()),
                version,
                in_path,
                install_dir: install_dir.to_string_lossy().into_owned(),
                install_dir_in_path,
                path_hint,
            }
        }
        None => {
            let path_hint = if !install_dir_in_path {
                Some(path_export_hint(&install_dir, paths.home()))
            } else {
                None
            };
            LegendaryStatus {
                installed: false,
                binary_path: None,
                version: None,
                in_path: false,
                install_dir: install_dir.to_string_lossy().into_owned(),
                install_dir_in_path,
                path_hint,
            }
        }
    }
}

pub fn select_release_asset(
    assets: &[serde_json::Value],
    arch: &str,
) -> Option<(String, String)> {
    let preferred = match arch {
        "x86_64" => Some("legendary_linux_x64"),
        "aarch64" => Some("legendary_linux_arm64"),
        _ => None,
    };
    if let Some(target) = preferred {
        for asset in assets {
            let name = asset["name"].as_str().unwrap_or_default();
            let url = asset["browser_download_url"].as_str().unwrap_or_default();
            if name == target && !url.is_empty() {
                return Some((name.to_string(), url.to_string()));
            }
        }
    }
    for asset in assets {
        let name = asset["name"].as_str().unwrap_or_default();
        let url = asset["browser_download_url"].as_str().unwrap_or_default();
        if name == "legendary" && !url.is_empty() {
            return Some((name.to_string(), url.to_string()));
        }
    }
    None
}

/// Downloads the latest Linux release of `legendary` into a common user bin
/// directory from `PATH`, or falls back to the default directory (`~/.local/bin`).
pub fn install_latest(paths: &HubPaths, reporter: &dyn Reporter) -> Result<LegendaryInstallResult> {
    reporter.log("Запрос последнего релиза legendary...");
    let json = http::get_json(LEGENDARY_LATEST_API, None)
        .context("не удалось получить список релизов legendary с GitHub")?;
    let version = json["tag_name"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or("latest")
        .to_string();
    let assets = json["assets"]
        .as_array()
        .context("в релизе legendary отсутствуют файлы")?;
    let arch = std::env::consts::ARCH;
    let (asset_name, download_url) = select_release_asset(assets, arch)
        .with_context(|| format!("не найден Linux-бинарник legendary для архитектуры {arch}"))?;

    let (install_dir, in_path) = resolve_install_dir(paths);
    fs::create_dir_all(&install_dir)
        .with_context(|| format!("не удалось создать каталог {}", install_dir.display()))?;

    let tmp_path = install_dir.join(".legendary.download.tmp");
    let dest_path = install_dir.join("legendary");
    let _ = fs::remove_file(&tmp_path);

    reporter.log(&format!(
        "Скачивание {} ({}) в {}...",
        asset_name,
        version,
        install_dir.display()
    ));
    http::download(&download_url, &tmp_path, reporter)?;
    fs::set_permissions(&tmp_path, fs::Permissions::from_mode(0o755))
        .with_context(|| format!("не удалось выдать права на выполнение {}", tmp_path.display()))?;
    fs::rename(&tmp_path, &dest_path)
        .with_context(|| format!("не удалось сохранить {}", dest_path.display()))?;

    let _ = fs::create_dir_all(paths.root());
    let _ = fs::write(paths.root().join(".legendary-version"), format!("{version}\n"));

    let path_hint = if !in_path {
        let hint = path_export_hint(&install_dir, paths.home());
        reporter.log(&format!(
            "Каталог {} не найден в PATH. Добавьте его в конфиг оболочки: {}",
            install_dir.display(),
            hint
        ));
        Some(hint)
    } else {
        reporter.log(&format!(
            "legendary {} установлен в {} (каталог уже в PATH)",
            version,
            dest_path.display()
        ));
        None
    };
    reporter.progress(1.0, &format!("legendary {version} установлен"));

    Ok(LegendaryInstallResult {
        version,
        binary_path: dest_path.to_string_lossy().into_owned(),
        install_dir: install_dir.to_string_lossy().into_owned(),
        in_path,
        path_hint,
    })
}

pub fn available() -> bool {
    shell::which("legendary").is_some()
}

pub fn available_in(paths: &HubPaths) -> bool {
    resolve_binary(paths).is_some()
}

pub fn signed_in(paths: &HubPaths) -> bool {
    paths.legendary_dir().join("user.json").exists()
}

pub fn account_id(paths: &HubPaths) -> Option<String> {
    let text = std::fs::read_to_string(paths.legendary_dir().join("user.json")).ok()?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    json["account_id"].as_str().map(|s| s.to_string())
}

/// Extracts the Epic `authorizationCode` from a raw code, quoted string,
/// JSON response (`{"authorizationCode": "..."}`), or redirect URL (`?code=...`).
pub fn parse_auth_code(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        bail!("Код авторизации пуст");
    }

    let candidate = if trimmed.starts_with('{') {
        let json: serde_json::Value = serde_json::from_str(trimmed)
            .context("Не удалось разобрать JSON-ответ Epic Games")?;
        if let Some(code) = json["authorizationCode"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            code.to_string()
        } else if let Some(url) = json["redirectUrl"].as_str() {
            extract_code_from_url(url)
                .ok_or_else(|| anyhow::anyhow!("В JSON-ответе не найден authorizationCode"))?
        } else {
            bail!("В JSON-ответе не найден authorizationCode");
        }
    } else if let Some(code) = extract_code_from_url(trimmed) {
        code
    } else {
        trimmed
            .trim_matches(|c| c == '"' || c == '\'')
            .trim()
            .to_string()
    };

    if candidate.is_empty() {
        bail!("Код авторизации пуст");
    }
    if candidate.chars().any(|c| c.is_whitespace() || c.is_control()) {
        bail!("Некорректный формат кода авторизации");
    }
    Ok(candidate)
}

fn extract_code_from_url(url: &str) -> Option<String> {
    let (_, query) = url.split_once('?')?;
    for pair in query.split('&') {
        if let Some((key, value)) = pair.split_once('=') {
            if key == "code" {
                let clean = value.split('#').next().unwrap_or(value).trim();
                if !clean.is_empty() {
                    return Some(clean.to_string());
                }
            }
        }
    }
    None
}

/// Opens the Epic Games login page in the system browser without blocking.
pub fn open_auth_url() -> Result<()> {
    let mut cmd = Command::new("xdg-open");
    cmd.arg(AUTH_URL)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    shell::clean_host_command(&mut cmd);
    cmd.spawn()
        .context("Не удалось открыть браузер (xdg-open)")?;
    Ok(())
}

/// Authenticates `legendary` non-interactively using an Epic `authorizationCode`.
pub fn auth_with_code(
    paths: &HubPaths,
    raw_code: &str,
    on_line: &mut dyn FnMut(&str),
) -> Result<()> {
    let program = match resolve_binary(paths) {
        Some((_, true)) => "legendary".to_string(),
        Some((path, false)) => path.display().to_string(),
        None => bail!("legendary is not installed"),
    };
    let code = parse_auth_code(raw_code)?;
    on_line("$ legendary auth --disable-webview --code <redacted>");
    let out = shell::run_program_streaming(
        &program,
        &["auth", "--disable-webview", "--code", &code],
        on_line,
    );
    if !out.ok() {
        bail!("Ошибка входа legendary: {}", out.error_line());
    }
    if !signed_in(paths) {
        let detail = out
            .stdout
            .lines()
            .rev()
            .find(|line| line.contains("ERROR") || line.contains("failed") || line.contains("Failed"))
            .map(|line| format!(" ({})", line.trim()))
            .unwrap_or_default();
        bail!("Не удалось авторизоваться в Epic Games. Проверьте код авторизации и попробуйте снова.{detail}");
    }
    Ok(())
}

/// Installed or owned games from `legendary list[-installed] --json`.
pub fn list_games(installed: bool) -> Result<Vec<LegendGame>> {
    list_games_in(&HubPaths::detect(), installed)
}

pub fn list_games_in(paths: &HubPaths, installed: bool) -> Result<Vec<LegendGame>> {
    if !available_in(paths) {
        bail!("legendary is not installed");
    }
    let bin = command_path(paths);
    let command = if installed {
        format!("{bin} list-installed --json")
    } else {
        format!("{bin} list --json")
    };
    let out = shell::run(&command);
    if !out.ok() {
        bail!("legendary failed: {}", out.error_line());
    }
    let mut games = parse_games_json(&out.stdout)?;
    for game in &mut games {
        if game.banner_url.is_none() || game.poster_url.is_none() {
            let (cached_banner, cached_poster) = read_cached_art_urls(paths, &game.app_name);
            if game.banner_url.is_none() {
                game.banner_url = cached_banner;
            }
            if game.poster_url.is_none() {
                game.poster_url = cached_poster;
            }
        }
    }
    Ok(games)
}

fn parse_games_json(raw: &str) -> Result<Vec<LegendGame>> {
    let parsed: GamesPayload =
        serde_json::from_str(raw).context("unexpected output from legendary list")?;
    let entries = match parsed {
        GamesPayload::List(list) => list,
        GamesPayload::Wrapped(resp) => resp.games,
    };
    let mut games: Vec<LegendGame> = entries
        .into_iter()
        .filter(|game| !game.app_name.is_empty())
        .map(|game| {
            let GameEntry {
                app_name,
                app_title,
                metadata,
            } = game;
            let app_title = if app_title.is_empty() {
                app_name.clone()
            } else {
                app_title
            };
            let (banner_url, poster_url) = metadata
                .as_ref()
                .map(|meta| pick_art_urls(&meta.key_images))
                .unwrap_or((None, None));
            LegendGame {
                app_name,
                app_title,
                banner_url,
                poster_url,
            }
        })
        .collect();
    games.sort_by_key(|game| game.app_title.to_lowercase());
    Ok(games)
}

pub fn info(app_name: &str) -> Result<serde_json::Value> {
    info_in(&HubPaths::detect(), app_name)
}

pub fn info_in(paths: &HubPaths, app_name: &str) -> Result<serde_json::Value> {
    let bin = command_path(paths);
    let out = shell::run(&format!("{bin} info {} --json", app_name));
    if !out.ok() {
        bail!("legendary info failed: {}", out.error_line());
    }
    serde_json::from_str(&out.stdout).context("unexpected output from legendary info")
}

/// Checks for updates across all installed Epic Games titles via
/// `legendary list-installed --tsv --check-updates`.
pub fn check_updates_in(paths: &HubPaths) -> Result<Vec<LegendaryUpdateInfo>> {
    if !available_in(paths) {
        bail!("legendary is not installed");
    }
    if !signed_in(paths) {
        bail!("legendary is not signed in");
    }
    let bin = command_path(paths);
    let out = shell::run(&format!("{bin} list-installed --tsv --check-updates"));
    if !out.ok() {
        bail!("legendary check-updates failed: {}", out.error_line());
    }
    Ok(parse_updates_tsv(&out.stdout))
}

/// Parses TSV output from `legendary list-installed --tsv --check-updates`:
/// `App name\tApp title\tInstalled version\tAvailable version\tUpdate available\tInstall size\tInstall path\tPlatform`
pub fn parse_updates_tsv(raw: &str) -> Vec<LegendaryUpdateInfo> {
    let mut items = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim_end_matches('\r');
        if trimmed.trim().is_empty() {
            continue;
        }
        let cols: Vec<&str> = trimmed.split('\t').collect();
        if cols.len() < 5 {
            continue;
        }
        let app_name = cols[0].trim();
        if app_name.is_empty() || app_name.eq_ignore_ascii_case("App name") {
            continue;
        }
        let app_title = cols[1].trim();
        let installed_version = cols[2].trim().to_string();
        let available_version = cols[3].trim().to_string();
        let update_available = cols[4].trim().eq_ignore_ascii_case("true")
            || (!available_version.is_empty()
                && !installed_version.is_empty()
                && available_version != installed_version);
        let install_size = cols
            .get(5)
            .and_then(|s| s.trim().parse::<u64>().ok())
            .unwrap_or(0);
        let install_path = cols.get(6).map(|s| s.trim().to_string()).unwrap_or_default();
        let platform = cols.get(7).map(|s| s.trim().to_string()).unwrap_or_default();
        items.push(LegendaryUpdateInfo {
            app_name: app_name.to_string(),
            app_title: if app_title.is_empty() {
                app_name.to_string()
            } else {
                app_title.to_string()
            },
            installed_version,
            available_version,
            update_available,
            install_size,
            install_path,
            platform,
        });
    }
    items
}

/// `legendary info` reports cloud saves as a folder template with placeholders.
pub fn save_path(
    info: &serde_json::Value,
    prefix: &str,
    user_path: &str,
    account_id: &str,
) -> Option<String> {
    let game = &info["game"];
    if !game["cloud_saves_supported"].as_bool().unwrap_or(false) {
        return None;
    }
    let folder = game["cloud_save_folder"].as_str()?;
    if folder.is_empty() {
        return None;
    }
    let install_path = info["install"]["install_path"].as_str().unwrap_or_default();
    Some(
        folder
            .replace(
                "{AppData}",
                &format!("{}{}/AppData/Local", prefix, user_path),
            )
            .replace(
                "{UserSavedGames}",
                &format!("{}{}/Saved Games", prefix, user_path),
            )
            .replace(
                "{UserDir}",
                &format!("{}{}/Documents", prefix, user_path),
            )
            .replace("{InstallDir}", install_path)
            .replace("{EpicID}", account_id),
    )
}

/// Wine and Proton prefixes keep the EOS overlay next to the prefix.
pub fn eos_installed(kind: &str, prefix: &str) -> bool {
    let base = Path::new(prefix);
    let candidates = if kind == "proton" {
        vec![base.join("pfx/.overlay"), base.join(".overlay")]
    } else {
        vec![base.join(".overlay")]
    };
    candidates.iter().any(|path| path.exists())
}

/// Steam user folders inside a prefix (`steamuser` for Proton).
pub fn user_folders(kind: &str, prefix: &str) -> Vec<String> {
    let mut base = format!("{}/drive_c/users", prefix);
    if kind == "proton" {
        base = format!("{}/pfx/drive_c/users", prefix);
    }
    let mut users = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&base) {
        for entry in entries.flatten() {
            if entry.path().is_dir() {
                users.push(entry.file_name().to_string_lossy().into_owned());
            }
        }
    }
    users.sort();
    users
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    SignIn,
    SignOut,
    Import { app: String, path: String },
    Install { app: String, base_path: String },
    Verify { app: String },
    Repair { app: String },
    Update { app: String },
    Move { app: String, path: String },
    Uninstall { app: String },
    CheckUpdates,
    UploadSaves,
    FixSaves,
    Info { app: String },
    EosInstall { path: String },
    EosUpdate,
    EosRemove,
}

impl Action {
    pub fn label(&self) -> &'static str {
        match self {
            Action::SignIn => "Sign in",
            Action::SignOut => "Sign out",
            Action::Import { .. } => "Import game",
            Action::Install { .. } => "Install game",
            Action::Verify { .. } => "Verify game",
            Action::Repair { .. } => "Repair game",
            Action::Update { .. } => "Update game",
            Action::Move { .. } => "Move game",
            Action::Uninstall { .. } => "Uninstall game",
            Action::CheckUpdates => "Check for updates",
            Action::UploadSaves => "Upload cloud saves",
            Action::FixSaves => "Fix cloud saves",
            Action::Info { .. } => "Game info",
            Action::EosInstall { .. } => "Install EOS overlay",
            Action::EosUpdate => "Update EOS overlay",
            Action::EosRemove => "Remove EOS overlay",
        }
    }

    /// Builds the shell command, or `None` when required fields are missing.
    pub fn command(&self) -> Option<String> {
        self.command_for("legendary")
    }

    pub fn command_for(&self, bin: &str) -> Option<String> {
        let quote = |value: &str| format!("\"{}\"", value);
        Some(match self {
            Action::SignIn => format!("{bin} auth"),
            Action::SignOut => format!("{bin} auth --delete"),
            Action::Import { app, path } => {
                let app = app.trim();
                let path = path.trim();
                if app.is_empty() || path.is_empty() {
                    return None;
                }
                format!("{bin} -y import {} {}", app, quote(path))
            }
            Action::Install { app, base_path } => {
                let app = app.trim();
                if app.is_empty() {
                    return None;
                }
                let base_path = base_path.trim();
                if base_path.is_empty() {
                    format!("{bin} -y install --skip-sdl {}", app)
                } else {
                    format!(
                        "{bin} -y install --base-path {} --skip-sdl {}",
                        quote(base_path),
                        app
                    )
                }
            }
            Action::Verify { app } => {
                let app = app.trim();
                if app.is_empty() {
                    return None;
                }
                format!("{bin} -y verify {}", app)
            }
            Action::Repair { app } => {
                let app = app.trim();
                if app.is_empty() {
                    return None;
                }
                format!("{bin} -y repair --skip-sdl {}", app)
            }
            Action::Update { app } => {
                let app = app.trim();
                if app.is_empty() {
                    return None;
                }
                format!("{bin} -y update --skip-sdl {}", app)
            }
            Action::Move { app, path } => {
                let app = app.trim();
                let path = path.trim();
                if app.is_empty() || path.is_empty() {
                    return None;
                }
                format!("{bin} -y move {} {}", app, quote(path))
            }
            Action::Uninstall { app } => {
                let app = app.trim();
                if app.is_empty() {
                    return None;
                }
                format!("{bin} -y uninstall {}", app)
            }
            Action::CheckUpdates => format!("{bin} list-installed --check-updates"),
            Action::UploadSaves => {
                format!("{bin} -y sync-saves --skip-download --disable-filters")
            }
            Action::FixSaves => format!("{bin} clean-saves --delete-incomplete"),
            Action::Info { app } => {
                let app = app.trim();
                if app.is_empty() {
                    return None;
                }
                format!("{bin} info {}", app)
            }
            Action::EosInstall { path } => {
                let path = path.trim();
                if path.is_empty() {
                    return None;
                }
                format!(
                    "{bin} -y eos-overlay install --path {}",
                    quote(&format!("{}/.overlay", path))
                )
            }
            Action::EosUpdate => format!("{bin} -y eos-overlay update"),
            Action::EosRemove => format!("{bin} -y eos-overlay remove"),
        })
    }
}

/// Parses download progress lines emitted by `legendary`'s DLManager, e.g.:
/// `[DLManager] INFO: = Progress: 42.35% (123/456), Running for 00:00:12, ETA: 00:01:23`
pub fn parse_progress_line(line: &str) -> Option<(f32, String)> {
    let idx = line.find("Progress:")?;
    let rest = line[idx + "Progress:".len()..].trim();
    let pct_end = rest.find('%')?;
    let pct: f32 = rest[..pct_end].trim().parse().ok()?;
    let fraction = (pct / 100.0).clamp(0.0, 1.0);
    let eta = rest
        .find("ETA:")
        .map(|i| rest[i..].trim())
        .filter(|s| !s.is_empty());
    let label = match eta {
        Some(eta) => format!("{pct:.1}% · {eta}"),
        None => format!("{pct:.1}%"),
    };
    Some((fraction, label))
}

fn parse_size_to_bytes(raw: &str) -> Option<u64> {
    let mut parts = raw.trim().split_whitespace();
    let num_str = parts.next()?.trim_end_matches(',');
    let unit = parts
        .next()?
        .trim_end_matches(|c: char| !c.is_ascii_alphabetic() && c != '/');
    let val: f64 = num_str.parse().ok()?;
    if !val.is_finite() || val < 0.0 {
        return None;
    }
    let mult: f64 = match unit.to_ascii_lowercase().trim_end_matches("/s") {
        "b" => 1.0,
        "kb" => 1_000.0,
        "kib" => 1024.0,
        "mb" => 1_000_000.0,
        "mib" => 1024.0 * 1024.0,
        "gb" => 1_000_000_000.0,
        "gib" => 1024.0 * 1024.0 * 1024.0,
        "tb" => 1_000_000_000_000.0,
        "tib" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    Some((val * mult).round() as u64)
}

fn parse_hms_to_secs(raw: &str) -> Option<u64> {
    let token = raw
        .trim()
        .split(|c: char| c.is_whitespace() || c == ',' || c == ')')
        .next()?;
    let parts: Vec<&str> = token.split(':').collect();
    match parts.as_slice() {
        [h, m, s] => {
            let h: u64 = h.parse().ok()?;
            let m: u64 = m.parse().ok()?;
            let s: u64 = s.parse().ok()?;
            Some(h * 3600 + m * 60 + s)
        }
        [m, s] => {
            let m: u64 = m.parse().ok()?;
            let s: u64 = s.parse().ok()?;
            Some(m * 60 + s)
        }
        _ => None,
    }
}

/// Parses live download/verify/update output lines from `legendary` into
/// structured updates suitable for `DownloadManager`.
pub fn parse_dl_line(line: &str) -> Option<LegendaryDlUpdate> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }

    // `[DLManager] INFO: = Progress: 42.35% (123/456), Running for 00:00:12, ETA: 00:01:23`
    if let Some(idx) = trimmed.find("Progress:") {
        let rest = trimmed[idx + "Progress:".len()..].trim();
        if let Some(pct_end) = rest.find('%') {
            if let Ok(pct) = rest[..pct_end].trim().parse::<f32>() {
                let eta_secs = rest
                    .find("ETA:")
                    .and_then(|i| parse_hms_to_secs(&rest[i + "ETA:".len()..]));
                return Some(LegendaryDlUpdate {
                    progress: Some((pct / 100.0).clamp(0.0, 1.0)),
                    eta_secs,
                    ..Default::default()
                });
            }
        }
    }

    // `Verification progress: 123/456 (27.0%) [12.3 MiB/s]`
    if let Some(idx) = trimmed.find("Verification progress:") {
        let rest = &trimmed[idx + "Verification progress:".len()..];
        let progress = rest.find('(').and_then(|open| {
            let sub = &rest[open + 1..];
            let pct_end = sub.find('%')?;
            let pct: f32 = sub[..pct_end].trim().parse().ok()?;
            Some((pct / 100.0).clamp(0.0, 1.0))
        });
        let speed_bps = rest.find('[').and_then(|open| {
            let sub = &rest[open + 1..];
            let close = sub.find(']')?;
            parse_size_to_bytes(&sub[..close])
        });
        if progress.is_some() || speed_bps.is_some() {
            return Some(LegendaryDlUpdate {
                progress,
                speed_bps,
                ..Default::default()
            });
        }
    }

    // `[DLManager] INFO:  - Downloaded: 512.34 MiB, Written: 500.12 MiB`
    if let Some(idx) = trimmed.find("Downloaded:") {
        let rest = &trimmed[idx + "Downloaded:".len()..];
        if let Some(bytes) = parse_size_to_bytes(rest) {
            return Some(LegendaryDlUpdate {
                downloaded_bytes: Some(bytes),
                ..Default::default()
            });
        }
    }

    // `[DLManager] INFO:  + Download    - 12.34 MiB/s (raw) / 15.67 MiB/s (decompressed)`
    if trimmed.contains("+ Download") && trimmed.contains("/s") {
        if let Some(dash) = trimmed.find(" - ") {
            let rest = &trimmed[dash + 3..];
            if let Some(bps) = parse_size_to_bytes(rest) {
                return Some(LegendaryDlUpdate {
                    speed_bps: Some(bps),
                    ..Default::default()
                });
            }
        }
    }

    // `[cli] INFO: Download size: 1234.56 MiB (Compressed)`
    if let Some(idx) = trimmed.find("Download size:") {
        let rest = &trimmed[idx + "Download size:".len()..];
        if let Some(bytes) = parse_size_to_bytes(rest) {
            return Some(LegendaryDlUpdate {
                total_bytes: Some(bytes),
                ..Default::default()
            });
        }
    }

    // `[cli] INFO: Install size: 5.67 GiB`
    if let Some(idx) = trimmed.find("Install size:") {
        let rest = &trimmed[idx + "Install size:".len()..];
        if let Some(bytes) = parse_size_to_bytes(rest) {
            return Some(LegendaryDlUpdate {
                total_bytes: Some(bytes),
                ..Default::default()
            });
        }
    }

    None
}

pub fn run(action: &Action) -> Result<shell::Output> {
    let command = action
        .command()
        .context("the action needs more parameters")?;
    Ok(shell::run(&command))
}

/// Default install location used by legendary itself.
pub fn default_install_base(paths: &HubPaths) -> String {
    paths.home().join("Games").to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_path_expands_all_placeholders() {
        let info = serde_json::json!({
            "game": {
                "cloud_saves_supported": true,
                "cloud_save_folder": "{UserSavedGames}/MyGame/{EpicID}"
            },
            "install": { "install_path": "/games/MyGame" }
        });
        let resolved = save_path(&info, "/prefixes/p", "/drive_c/users/deck", "acc1").unwrap();
        assert_eq!(resolved, "/prefixes/p/drive_c/users/deck/Saved Games/MyGame/acc1");
    }

    #[test]
    fn resolve_install_dir_prefers_common_user_bin_in_path() {
        let home = PathBuf::from("/home/tester");
        let path_entries = vec![
            PathBuf::from("/usr/local/bin"),
            PathBuf::from("/home/tester/bin"),
            PathBuf::from("/usr/bin"),
        ];
        let (dir, in_path) =
            resolve_install_dir_with(&home, &path_entries, None, home.join(".local/bin"));
        assert_eq!(dir, PathBuf::from("/home/tester/bin"));
        assert!(in_path);
    }

    #[test]
    fn resolve_install_dir_falls_back_to_default_when_no_user_dir_in_path() {
        let home = PathBuf::from("/home/tester");
        let path_entries = vec![
            PathBuf::from("/home/tester/.npm/bin"),
            PathBuf::from("/usr/local/bin"),
            PathBuf::from("/usr/bin"),
        ];
        let (dir, in_path) =
            resolve_install_dir_with(&home, &path_entries, None, home.join(".local/bin"));
        assert_eq!(dir, PathBuf::from("/home/tester/.local/bin"));
        assert!(!in_path);
        assert_eq!(
            path_export_hint(&dir, &home),
            "export PATH=\"$HOME/.local/bin:$PATH\""
        );
    }

    #[test]
    fn select_release_asset_picks_matching_arch_or_fallback() {
        let assets = vec![
            serde_json::json!({
                "name": "legendary_linux_arm64",
                "browser_download_url": "https://example.test/arm64"
            }),
            serde_json::json!({
                "name": "legendary_linux_x64",
                "browser_download_url": "https://example.test/x64"
            }),
        ];
        assert_eq!(
            select_release_asset(&assets, "x86_64"),
            Some((
                "legendary_linux_x64".to_string(),
                "https://example.test/x64".to_string()
            ))
        );
        assert_eq!(
            select_release_asset(&assets, "aarch64"),
            Some((
                "legendary_linux_arm64".to_string(),
                "https://example.test/arm64".to_string()
            ))
        );
        let legacy = vec![serde_json::json!({
            "name": "legendary",
            "browser_download_url": "https://example.test/legendary"
        })];
        assert_eq!(
            select_release_asset(&legacy, "x86_64"),
            Some(("legendary".to_string(), "https://example.test/legendary".to_string()))
        );
    }

    #[test]
    fn parse_auth_code_supports_raw_json_and_redirect_url() {
        assert_eq!(parse_auth_code("abc123").unwrap(), "abc123");
        assert_eq!(parse_auth_code(" \"abc123\" ").unwrap(), "abc123");
        assert_eq!(
            parse_auth_code(
                r#"{"redirectUrl":"https://localhost/launcher/authorized?code=xyz789","authorizationCode":"abc123","sid":null}"#
            )
            .unwrap(),
            "abc123"
        );
        assert_eq!(
            parse_auth_code(
                r#"{"redirectUrl":"https://localhost/launcher/authorized?code=xyz789","authorizationCode":null}"#
            )
            .unwrap(),
            "xyz789"
        );
        assert_eq!(
            parse_auth_code("https://localhost/launcher/authorized?code=url456&foo=bar").unwrap(),
            "url456"
        );
        assert!(parse_auth_code("   ").is_err());
        assert!(parse_auth_code("not valid code").is_err());
    }

    #[test]
    fn parse_games_json_accepts_array_and_wrapped_object() {
        let installed = parse_games_json(r#"[{"app_name":"GameA","title":"Game A"}]"#).unwrap();
        assert_eq!(
            installed,
            vec![LegendGame {
                app_name: "GameA".into(),
                app_title: "Game A".into(),
                banner_url: None,
                poster_url: None,
            }]
        );

        let wrapped = parse_games_json(
            r#"{"games":[{"app_name":"GameB","app_title":"Game B","metadata":{"keyImages":[{"type":"DieselGameBox","url":"https://cdn.example/wide.jpg"},{"type":"DieselGameBoxTall","url":"https://cdn.example/tall.jpg"}]}}]}"#,
        )
        .unwrap();
        assert_eq!(wrapped.len(), 1);
        assert_eq!(wrapped[0].app_title, "Game B");
        assert_eq!(
            wrapped[0].banner_url.as_deref(),
            Some("https://cdn.example/wide.jpg")
        );
        assert_eq!(
            wrapped[0].poster_url.as_deref(),
            Some("https://cdn.example/tall.jpg")
        );
    }

    #[test]
    fn action_commands_are_non_interactive_and_handle_empty_base_path() {
        let cmd = Action::Install {
            app: "Sugar".into(),
            base_path: "/home/deck/Games".into(),
        }
        .command_for("legendary")
        .unwrap();
        assert_eq!(
            cmd,
            "legendary -y install --base-path \"/home/deck/Games\" --skip-sdl Sugar"
        );

        let no_base = Action::Install {
            app: "Sugar".into(),
            base_path: "   ".into(),
        }
        .command_for("legendary")
        .unwrap();
        assert_eq!(no_base, "legendary -y install --skip-sdl Sugar");

        assert!(Action::Install {
            app: "".into(),
            base_path: "/games".into(),
        }
        .command_for("legendary")
        .is_none());

        assert_eq!(
            Action::Uninstall {
                app: "Sugar".into(),
            }
            .command_for("legendary")
            .unwrap(),
            "legendary -y uninstall Sugar"
        );
    }

    #[test]
    fn parse_progress_line_extracts_percentage_and_eta() {
        let (frac, label) = parse_progress_line(
            "[DLManager] INFO: = Progress: 42.35% (123/456), Running for 00:00:12, ETA: 00:01:23",
        )
        .unwrap();
        assert!((frac - 0.4235).abs() < 0.001);
        assert_eq!(label, "42.3% · ETA: 00:01:23");
        assert!(parse_progress_line("[Core] INFO: Starting download").is_none());
    }

    #[test]
    fn parse_updates_tsv_detects_available_updates() {
        let tsv = concat!(
            "App name\tApp title\tInstalled version\tAvailable version\tUpdate available\tInstall size\tInstall path\tPlatform\n",
            "app1\tCris Tales\t1.0.7\t1.0.7\tFalse\t8955532252\t/home/deck/Games/CrisTales\tWindows\n",
            "app2\tHades\t1.38\t1.39\tTrue\t123456\t/home/deck/Games/Hades\tWindows\n"
        );
        let parsed = parse_updates_tsv(tsv);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].app_name, "app1");
        assert!(!parsed[0].update_available);
        assert_eq!(parsed[0].installed_version, "1.0.7");
        assert_eq!(parsed[1].app_name, "app2");
        assert!(parsed[1].update_available);
        assert_eq!(parsed[1].available_version, "1.39");
        assert_eq!(parsed[1].install_size, 123456);
    }

    #[test]
    fn parse_dl_line_extracts_progress_speed_bytes_and_eta() {
        let p = parse_dl_line(
            "[DLManager] INFO: = Progress: 42.35% (123/456), Running for 00:00:12, ETA: 00:01:23",
        )
        .unwrap();
        assert!((p.progress.unwrap() - 0.4235).abs() < 0.001);
        assert_eq!(p.eta_secs, Some(83));

        let d = parse_dl_line("[DLManager] INFO:  - Downloaded: 512.00 MiB, Written: 500.00 MiB")
            .unwrap();
        assert_eq!(d.downloaded_bytes, Some(512 * 1024 * 1024));

        let s = parse_dl_line(
            "[DLManager] INFO:  + Download    - 10.00 MiB/s (raw) / 12.50 MiB/s (decompressed)",
        )
        .unwrap();
        assert_eq!(s.speed_bps, Some(10 * 1024 * 1024));

        let t = parse_dl_line("[cli] INFO: Download size: 2.00 GiB (Compressed)").unwrap();
        assert_eq!(t.total_bytes, Some(2 * 1024 * 1024 * 1024));

        let v = parse_dl_line("Verification progress: 123/456 (27.0%) [12.0 MiB/s]").unwrap();
        assert!((v.progress.unwrap() - 0.27).abs() < 0.001);
        assert_eq!(v.speed_bps, Some(12 * 1024 * 1024));
    }
}
