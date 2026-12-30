//! Steam library scanning, `appmanifest_*.acf` download progress parsing,
//! `localconfig.vdf` playtime reading, and `steam://` URI actions.

use crate::paths::HubPaths;
use crate::shell;
use crate::steam_shortcuts;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Steam runtime/tool AppIDs that should never appear as user games.
const STEAM_IGNORED_APP_IDS: &[u64] = &[
    228980,  // Steamworks Common Redistributables
    1070560, // Steam Linux Runtime - Soldier
    1391110, // Steam Linux Runtime 2.0 (Soldier)
    1628350, // Steam Linux Runtime 3.0 (Sniper)
    2440510, // Steam Linux Runtime 4.0
    858280,  // Proton 3.7
    930400,  // Proton 3.7 Beta
    961940,  // Proton 3.16
    996510,  // Proton 3.16 Beta
    1054830, // Proton 4.2
    1113280, // Proton 4.11
    1245040, // Proton 5.0
    1420170, // Proton 5.13
    1580130, // Proton 6.3
    1887720, // Proton 7.0
    2348590, // Proton 8.0
    2805730, // Proton 9.0
    1493710, // Proton Experimental
    2180100, // Proton Hotfix
    1826330, // Proton EasyAntiCheat Runtime
    1161040, // Proton BattlEye Runtime
];

// Steam appmanifest StateFlags bitmask constants.
pub const STATE_FLAG_UPDATE_REQUIRED: u32 = 2;
pub const STATE_FLAG_FULLY_INSTALLED: u32 = 4;
pub const STATE_FLAG_UPDATE_STARTED: u32 = 512;
pub const STATE_FLAG_UPDATE_RUNNING: u32 = 1024;
pub const STATE_FLAG_UPDATE_PAUSED: u32 = 2048;
pub const STATE_FLAG_PREALLOCATING: u32 = 4096;
pub const STATE_FLAG_STAGING: u32 = 65536;
pub const STATE_FLAG_COMMITTING: u32 = 131072;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SteamManifestInfo {
    pub app_id: u64,
    pub name: String,
    pub install_dir: String,
    pub install_path: String,
    pub library_path: String,
    pub size_on_disk: u64,
    pub state_flags: u32,
    pub bytes_to_download: u64,
    pub bytes_downloaded: u64,
    pub bytes_to_stage: u64,
    pub bytes_staged: u64,
    pub last_played: u64,
    pub is_proton: bool,
}

impl SteamManifestInfo {
    /// True when the app is fully installed and not mid-installation.
    pub fn is_installed(&self) -> bool {
        (self.state_flags & STATE_FLAG_FULLY_INSTALLED) != 0 && !self.is_active_download()
    }

    /// True when Steam is currently downloading, preallocating, staging, or committing this app.
    pub fn is_active_download(&self) -> bool {
        let active_mask = STATE_FLAG_UPDATE_STARTED
            | STATE_FLAG_UPDATE_RUNNING
            | STATE_FLAG_PREALLOCATING
            | STATE_FLAG_STAGING
            | STATE_FLAG_COMMITTING;
        if (self.state_flags & active_mask) != 0 {
            return true;
        }
        if self.bytes_to_download > 0 && self.bytes_downloaded < self.bytes_to_download {
            return true;
        }
        if self.bytes_to_stage > 0 && self.bytes_staged < self.bytes_to_stage {
            return true;
        }
        false
    }

    pub fn is_paused(&self) -> bool {
        (self.state_flags & STATE_FLAG_UPDATE_PAUSED) != 0
    }

    /// True when Steam is patching/staging/committing files to disk rather than downloading.
    pub fn is_staging(&self) -> bool {
        if (self.state_flags & (STATE_FLAG_STAGING | STATE_FLAG_COMMITTING)) != 0 {
            return true;
        }
        self.bytes_to_download > 0
            && self.bytes_downloaded >= self.bytes_to_download
            && self.bytes_to_stage > 0
            && self.bytes_staged < self.bytes_to_stage
    }

    /// Normalized progress in `0.0..=1.0`.
    pub fn progress(&self) -> f32 {
        if self.is_staging() && self.bytes_to_stage > 0 {
            return (self.bytes_staged as f64 / self.bytes_to_stage as f64)
                .clamp(0.0, 1.0) as f32;
        }
        if self.bytes_to_download > 0 {
            return (self.bytes_downloaded as f64 / self.bytes_to_download as f64)
                .clamp(0.0, 1.0) as f32;
        }
        if self.bytes_to_stage > 0 {
            return (self.bytes_staged as f64 / self.bytes_to_stage as f64)
                .clamp(0.0, 1.0) as f32;
        }
        if self.is_installed() {
            1.0
        } else {
            0.0
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LocalSteamPlaytime {
    pub playtime_minutes: u64,
    pub last_played: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SteamLibraryGame {
    pub app_id: u64,
    pub name: String,
    pub installed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub install_path: Option<String>,
    pub size_on_disk: u64,
    pub is_proton: bool,
    pub state_flags: u32,
    pub playtime_minutes: u64,
    pub last_played: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unlocked_achievements: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_achievements: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mastered_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mooncellar_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mooncellar_slug: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mooncellar_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub banner_image: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_year: Option<i32>,
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rating: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SteamLibrarySnapshot {
    pub steam_available: bool,
    pub is_flatpak: bool,
    pub mooncellar_linked: bool,
    pub games: Vec<SteamLibraryGame>,
}

/// Standard 2:3 vertical Steam library poster URL.
pub fn steam_cover_url(app_id: u64) -> String {
    format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{app_id}/library_600x900.jpg")
}

/// Standard Steam library hero banner URL.
pub fn steam_hero_url(app_id: u64) -> String {
    format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{app_id}/library_hero.jpg")
}

fn steam_base_dirs(paths: &HubPaths) -> Vec<PathBuf> {
    let mut bases = Vec::new();
    let native = paths.home().join(".steam");
    if native.exists() {
        bases.push(native);
    }
    let flatpak = paths
        .home()
        .join(".var/app/com.valvesoftware.Steam/.steam");
    if flatpak.exists() {
        bases.push(flatpak);
    }
    bases
}

fn read_vdf_library_paths(path: &Path) -> Vec<String> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in text.lines() {
        let tokens = extract_quoted_tokens(line);
        if tokens.len() >= 2 && tokens[0].eq_ignore_ascii_case("path") && !tokens[1].is_empty() {
            out.push(tokens[1].clone());
        }
    }
    out
}

/// Discovers all Steam library root directories (`libraryfolders.vdf` + default `steamapps`).
pub fn discover_library_dirs(paths: &HubPaths) -> Vec<PathBuf> {
    let mut raw = Vec::new();
    for base in steam_base_dirs(paths) {
        let vdf = base.join("root/steamapps/libraryfolders.vdf");
        if vdf.exists() {
            raw.extend(read_vdf_library_paths(&vdf).into_iter().map(PathBuf::from));
        }
        let direct_vdf = base.join("steam/steamapps/libraryfolders.vdf");
        if direct_vdf.exists() {
            raw.extend(
                read_vdf_library_paths(&direct_vdf)
                    .into_iter()
                    .map(PathBuf::from),
            );
        }
        if base.join("steamapps").exists() {
            raw.push(base.clone());
        }
        if base.join("steam/steamapps").exists() {
            raw.push(base.join("steam"));
        }
    }

    let mut seen = HashSet::new();
    let mut deduped = Vec::new();
    for lib in raw {
        let key = fs::canonicalize(&lib).unwrap_or_else(|_| lib.clone());
        if seen.insert(key) {
            deduped.push(lib);
        }
    }
    deduped
}

/// Scans all discovered Steam libraries for `appmanifest_<appid>.acf` files.
pub fn scan_steam_manifests(paths: &HubPaths) -> Vec<SteamManifestInfo> {
    let mut out = Vec::new();
    let mut seen_apps = HashSet::new();

    for library in discover_library_dirs(paths) {
        let steamapps = library.join("steamapps");
        let Ok(entries) = fs::read_dir(&steamapps) else {
            continue;
        };
        let library_str = library.to_string_lossy().trim_end_matches('/').to_string();

        for entry in entries.flatten() {
            let file_name = entry.file_name().to_string_lossy().into_owned();
            if !file_name.starts_with("appmanifest_") || !file_name.ends_with(".acf") {
                continue;
            }
            let Ok(text) = fs::read_to_string(entry.path()) else {
                continue;
            };
            let Some(info) = parse_appmanifest(&text, &library_str, &steamapps) else {
                continue;
            };
            if is_ignored_steam_app(info.app_id, &info.name) {
                continue;
            }
            if seen_apps.insert(info.app_id) {
                out.push(info);
            }
        }
    }

    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

fn is_ignored_steam_app(app_id: u64, name: &str) -> bool {
    if STEAM_IGNORED_APP_IDS.contains(&app_id) {
        return true;
    }
    let lower = name.to_ascii_lowercase();
    lower.starts_with("proton ")
        || lower.starts_with("steam linux runtime")
        || lower == "steamworks common redistributables"
}

pub fn parse_appmanifest(
    text: &str,
    library_path: &str,
    steamapps_dir: &Path,
) -> Option<SteamManifestInfo> {
    let mut fields: HashMap<String, String> = HashMap::new();
    let mut depth = 0usize;

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line == "{" {
            depth += 1;
            continue;
        }
        if line == "}" {
            depth = depth.saturating_sub(1);
            continue;
        }
        if depth == 1 {
            let tokens = extract_quoted_tokens(line);
            if tokens.len() >= 2 {
                fields.insert(tokens[0].to_ascii_lowercase(), tokens[1].clone());
            }
        }
    }

    let app_id = fields.get("appid")?.parse::<u64>().ok()?;
    let name = fields.get("name")?.trim().to_string();
    if name.is_empty() {
        return None;
    }
    let install_dir = fields.get("installdir").cloned().unwrap_or_default();
    let install_path = if install_dir.is_empty() {
        String::new()
    } else {
        steamapps_dir
            .join("common")
            .join(&install_dir)
            .to_string_lossy()
            .into_owned()
    };
    let is_proton = steamapps_dir
        .join("compatdata")
        .join(app_id.to_string())
        .join("pfx")
        .exists();

    Some(SteamManifestInfo {
        app_id,
        name,
        install_dir,
        install_path,
        library_path: library_path.to_string(),
        size_on_disk: parse_u64_field(&fields, "sizeondisk"),
        state_flags: parse_u64_field(&fields, "stateflags") as u32,
        bytes_to_download: parse_u64_field(&fields, "bytestodownload"),
        bytes_downloaded: parse_u64_field(&fields, "bytesdownloaded"),
        bytes_to_stage: parse_u64_field(&fields, "bytestostage"),
        bytes_staged: parse_u64_field(&fields, "bytesstaged"),
        last_played: parse_u64_field(&fields, "lastplayed"),
        is_proton,
    })
}

fn parse_u64_field(fields: &HashMap<String, String>, key: &str) -> u64 {
    fields
        .get(key)
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(0)
}

/// Reads per-app `Playtime` (minutes) and `LastPlayed` from the most recent Steam account's
/// `userdata/<id>/config/localconfig.vdf`.
pub fn read_local_playtime(paths: &HubPaths) -> HashMap<u64, LocalSteamPlaytime> {
    let mut merged: HashMap<u64, LocalSteamPlaytime> = HashMap::new();
    let accounts = steam_shortcuts::list_steam_accounts(paths);
    // Accounts are sorted most-recent first; merge so most-recent wins on conflict.
    for account in accounts.into_iter().rev() {
        let localconfig = PathBuf::from(&account.userdata_dir).join("config/localconfig.vdf");
        let Ok(text) = fs::read_to_string(&localconfig) else {
            continue;
        };
        for (app_id, entry) in parse_localconfig_playtime(&text) {
            merged
                .entry(app_id)
                .and_modify(|cur| {
                    cur.playtime_minutes = cur.playtime_minutes.max(entry.playtime_minutes);
                    cur.last_played = cur.last_played.max(entry.last_played);
                })
                .or_insert(entry);
        }
    }
    merged
}

/// Parses `Software -> Valve -> Steam -> apps -> <appid> -> { Playtime, LastPlayed }`.
pub fn parse_localconfig_playtime(text: &str) -> HashMap<u64, LocalSteamPlaytime> {
    let mut out = HashMap::new();
    let mut stack: Vec<String> = Vec::new();
    let mut pending_key: Option<String> = None;
    let mut current_app: Option<u64> = None;
    let mut current_entry = LocalSteamPlaytime::default();

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        if line == "{" {
            let section = pending_key.take().unwrap_or_default();
            let inside_apps = stack.last().map(|s| s.eq_ignore_ascii_case("apps")).unwrap_or(false)
                && stack.iter().any(|s| s.eq_ignore_ascii_case("steam"));
            if inside_apps {
                if let Ok(app_id) = section.parse::<u64>() {
                    current_app = Some(app_id);
                    current_entry = LocalSteamPlaytime::default();
                }
            }
            stack.push(section);
            continue;
        }
        if line == "}" {
            let popped = stack.pop();
            if let (Some(app_id), Some(sec)) = (current_app, popped.as_deref()) {
                if sec.parse::<u64>().ok() == Some(app_id) {
                    if current_entry.playtime_minutes > 0 || current_entry.last_played > 0 {
                        out.insert(app_id, std::mem::take(&mut current_entry));
                    }
                    current_app = None;
                }
            }
            continue;
        }

        let tokens = extract_quoted_tokens(line);
        if tokens.len() == 1 {
            pending_key = Some(tokens[0].clone());
        } else if tokens.len() >= 2 {
            pending_key = None;
            if current_app.is_some() {
                let key = tokens[0].as_str();
                let val = tokens[1].trim();
                if key.eq_ignore_ascii_case("Playtime") {
                    if let Ok(mins) = val.parse::<u64>() {
                        current_entry.playtime_minutes = mins;
                    }
                } else if key.eq_ignore_ascii_case("LastPlayed") {
                    if let Ok(ts) = val.parse::<u64>() {
                        current_entry.last_played = ts;
                    }
                }
            }
        }
    }

    out
}

/// Reads the most recent download rate (in bytes/sec) from Steam's `logs/content_log.txt`,
/// if updated recently.
pub fn read_content_log_speed_bps(paths: &HubPaths) -> Option<u64> {
    let mut candidates = Vec::new();
    for base in steam_base_dirs(paths) {
        candidates.push(base.join("steam/logs/content_log.txt"));
        candidates.push(base.join("root/logs/content_log.txt"));
    }

    for path in candidates {
        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        if let Ok(modified) = meta.modified() {
            if modified.elapsed().map(|d| d.as_secs() > 30).unwrap_or(true) {
                continue;
            }
        }
        let Ok(mut file) = fs::File::open(&path) else {
            continue;
        };
        let len = meta.len();
        let start = len.saturating_sub(8192);
        if file.seek(SeekFrom::Start(start)).is_err() {
            continue;
        }
        let mut buf = String::new();
        if file.read_to_string(&mut buf).is_err() {
            continue;
        }
        if let Some(bps) = parse_content_log_rate_bps(&buf) {
            return Some(bps);
        }
    }
    None
}

pub fn parse_content_log_rate_bps(log_tail: &str) -> Option<u64> {
    for line in log_tail.lines().rev() {
        let Some(idx) = line.find("Current download rate:") else {
            continue;
        };
        let rest = line[idx + "Current download rate:".len()..].trim();
        let mut parts = rest.split_whitespace();
        let num_str = parts.next()?;
        let unit = parts.next().unwrap_or("Mbps");
        let val: f64 = num_str.parse().ok()?;
        if !val.is_finite() || val < 0.0 {
            continue;
        }
        let bps = match unit {
            "Mbps" => val * 1_000_000.0 / 8.0,
            "Kbps" => val * 1_000.0 / 8.0,
            "MB/s" => val * 1_048_576.0,
            "KB/s" => val * 1_024.0,
            _ => val * 1_000_000.0 / 8.0,
        };
        return Some(bps.round() as u64);
    }
    None
}

/// Opens a `steam://...` URI using the native Steam binary, Flatpak Steam, or `xdg-open`.
pub fn open_steam_uri(paths: &HubPaths, uri: &str) -> Result<()> {
    let uri = uri.trim();
    if !uri.starts_with("steam://") {
        anyhow::bail!("Invalid Steam URI: {uri}");
    }

    let mut cmd = if paths.is_flatpak_steam() && shell::which("flatpak").is_some() {
        let mut c = Command::new("flatpak");
        c.args(["run", "com.valvesoftware.Steam", uri]);
        c
    } else if shell::which("steam").is_some() {
        let mut c = Command::new("steam");
        c.arg(uri);
        c
    } else {
        let mut c = Command::new("xdg-open");
        c.arg(uri);
        c
    };

    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    shell::clean_host_command(&mut cmd);
    cmd.spawn()
        .with_context(|| format!("Failed to launch Steam URI {uri}"))?;
    Ok(())
}

fn extract_quoted_tokens(line: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' {
            let mut buf = String::new();
            while let Some(ch) = chars.next() {
                if ch == '\\' {
                    if let Some(escaped) = chars.next() {
                        buf.push(escaped);
                    }
                } else if ch == '"' {
                    break;
                } else {
                    buf.push(ch);
                }
            }
            tokens.push(buf);
        }
    }
    tokens
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_downloading_appmanifest() {
        let acf = r#"
"AppState"
{
	"appid"		"1245620"
	"name"		"ELDEN RING"
	"StateFlags"		"1026"
	"installdir"		"ELDEN RING"
	"SizeOnDisk"		"65100000000"
	"BytesToDownload"		"65100000000"
	"BytesDownloaded"		"32550000000"
	"BytesToStage"		"65100000000"
	"BytesStaged"		"16275000000"
	"LastPlayed"		"1735000000"
}
"#;
        let info = parse_appmanifest(acf, "/steam", Path::new("/steam/steamapps")).unwrap();
        assert_eq!(info.app_id, 1245620);
        assert_eq!(info.name, "ELDEN RING");
        assert!(info.is_active_download());
        assert!(!info.is_installed());
        assert!(!info.is_staging());
        assert!((info.progress() - 0.5).abs() < 0.01);
    }

    #[test]
    fn parses_installed_appmanifest() {
        let acf = r#"
"AppState"
{
	"appid"		"367520"
	"name"		"Hollow Knight"
	"StateFlags"		"4"
	"installdir"		"Hollow Knight"
	"SizeOnDisk"		"7420000000"
	"BytesToDownload"		"0"
	"BytesDownloaded"		"0"
}
"#;
        let info = parse_appmanifest(acf, "/steam", Path::new("/steam/steamapps")).unwrap();
        assert!(info.is_installed());
        assert!(!info.is_active_download());
        assert_eq!(info.progress(), 1.0);
    }

    #[test]
    fn parses_localconfig_playtime() {
        let vdf = r#"
"UserLocalConfigStore"
{
	"Software"
	{
		"Valve"
		{
			"Steam"
			{
				"apps"
				{
					"367520"
					{
						"LastPlayed"		"1735123456"
						"Playtime"		"2550"
					}
					"1245620"
					{
						"Playtime"		"6744"
					}
				}
			}
		}
	}
}
"#;
        let map = parse_localconfig_playtime(vdf);
        assert_eq!(map.get(&367520).unwrap().playtime_minutes, 2550);
        assert_eq!(map.get(&367520).unwrap().last_played, 1735123456);
        assert_eq!(map.get(&1245620).unwrap().playtime_minutes, 6744);
    }

    #[test]
    fn parses_content_log_rate() {
        let log = "[2026-12-30 14:00:00] Current download rate: 160.000 Mbps\n";
        assert_eq!(parse_content_log_rate_bps(log), Some(20_000_000));
    }
}
