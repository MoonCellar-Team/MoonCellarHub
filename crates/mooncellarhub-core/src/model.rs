//! Data model of MoonCellarHub.
//!
//! On-disk JSON uses camelCase keys and optional fields compatible with the
//! settings/packages catalog format.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

fn de_vec_or_null<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Ok(Option::<Vec<T>>::deserialize(deserializer)?.unwrap_or_default())
}

/// Launcher types understood by the engine.
pub const LAUNCHER_TYPES: [&str; 12] = [
    "wine",
    "proton",
    "umu",
    "legendary",
    "retroarch",
    "pcsx2",
    "dolphin",
    "eden",
    "rpcs3",
    "duckstation",
    "ppsspp",
    "linux",
];

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct NamedPath {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub path: String,
}

/// `prefixes.json` and `runners.json` share this shape.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PrefixLists {
    #[serde(default, deserialize_with = "de_vec_or_null")]
    pub wine: Vec<NamedPath>,
    #[serde(default, deserialize_with = "de_vec_or_null")]
    pub proton: Vec<NamedPath>,
    #[serde(default, deserialize_with = "de_vec_or_null")]
    pub umu: Vec<NamedPath>,
}

impl PrefixLists {
    pub fn list(&self, kind: &str) -> &[NamedPath] {
        match kind {
            "umu" => &self.umu,
            "proton" => &self.proton,
            _ => &self.wine,
        }
    }

    pub fn list_mut(&mut self, kind: &str) -> &mut Vec<NamedPath> {
        match kind {
            "umu" => &mut self.umu,
            "proton" => &mut self.proton,
            _ => &mut self.wine,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct LauncherInfo {
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exec: Option<String>,
    /// Optional working directory (`cd`) overriding the parent directory of `exec`.
    #[serde(
        default,
        rename = "workingDir",
        alias = "working_dir",
        skip_serializing_if = "Option::is_none"
    )]
    pub working_dir: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runner: Option<String>,
    #[serde(
        default,
        rename = "runnerType",
        alias = "runner_type",
        skip_serializing_if = "Option::is_none"
    )]
    pub runner_type: Option<String>,
    #[serde(
        default,
        rename = "userPath",
        alias = "user_path",
        skip_serializing_if = "Option::is_none"
    )]
    pub user_path: Option<String>,
    #[serde(
        default,
        rename = "savePath",
        alias = "save_path",
        skip_serializing_if = "Option::is_none"
    )]
    pub save_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executable: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub core: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rom: Option<String>,
    /// `GAMEID` for `umu-run` (used by protonfixes / umu database).
    #[serde(
        default,
        rename = "gameId",
        alias = "gameid",
        alias = "game_id",
        skip_serializing_if = "Option::is_none"
    )]
    pub game_id: Option<String>,
    /// `STORE` for `umu-run` (`none`, `egs`, `gog`, `ea`, `battlenet`, `ubisoft`, ...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store: Option<String>,
    /// Optional Steam Runtime container for native Linux apps launched via `umu-run`
    /// (`umu-steamrt4`, `umu-sniper`, `umu-soldier`, `umu-scout`, `umu-host`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime: Option<String>,
    /// Shell command executed before the game launches.
    #[serde(
        default,
        rename = "preLaunch",
        alias = "pre_launch",
        skip_serializing_if = "Option::is_none"
    )]
    pub pre_launch: Option<String>,
    /// Shell command executed after the game exits.
    #[serde(
        default,
        rename = "postLaunch",
        alias = "post_launch",
        skip_serializing_if = "Option::is_none"
    )]
    pub post_launch: Option<String>,
    /// Optional SteamGridDB game ID remembered for artwork downloads and Steam export.
    #[serde(
        default,
        rename = "sgdbId",
        alias = "sgdb_id",
        skip_serializing_if = "Option::is_none"
    )]
    pub sgdb_id: Option<u64>,
    /// Optional MoonCellar game MongoDB ID linked to this launcher.
    #[serde(
        default,
        rename = "mooncellarId",
        alias = "mooncellar_id",
        skip_serializing_if = "Option::is_none"
    )]
    pub mooncellar_id: Option<String>,
    /// Optional MoonCellar game slug linked to this launcher.
    #[serde(
        default,
        rename = "mooncellarSlug",
        alias = "mooncellar_slug",
        skip_serializing_if = "Option::is_none"
    )]
    pub mooncellar_slug: Option<String>,
    /// Cached display name of the linked MoonCellar game.
    #[serde(
        default,
        rename = "mooncellarName",
        alias = "mooncellar_name",
        skip_serializing_if = "Option::is_none"
    )]
    pub mooncellar_name: Option<String>,
    /// When true, launching this game never reports playing status to MoonCellar.
    #[serde(
        default,
        rename = "mooncellarPrivate",
        alias = "mooncellar_private",
        skip_serializing_if = "is_false"
    )]
    pub mooncellar_private: bool,
    /// Whether this launcher is marked as a favorite by the user.
    #[serde(default, skip_serializing_if = "is_false")]
    pub favorite: bool,
}

impl LauncherInfo {
    pub fn new(kind: &str) -> Self {
        Self {
            kind: kind.to_string(),
            ..Default::default()
        }
    }

    /// Wine and Proton launchers both run Windows executables inside a prefix.
    pub fn is_wine_like(&self) -> bool {
        matches!(self.kind.as_str(), "wine" | "proton" | "umu")
    }

    /// Which prefix/runner list a launcher draws from.
    pub fn prefix_kind(&self) -> &'static str {
        match self.kind.as_str() {
            "umu" => "umu",
            "proton" => "proton",
            "legendary" => match self.runner_type.as_deref() {
                Some("umu") => "umu",
                Some("proton") => "proton",
                _ => "wine",
            },
            _ => "wine",
        }
    }

    pub fn exec_dir(&self) -> Option<std::path::PathBuf> {
        self.exec
            .as_deref()
            .filter(|s| !s.is_empty())
            .and_then(|s| std::path::Path::new(s).parent().map(|p| p.to_path_buf()))
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct LauncherSetting {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub value: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Launcher {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub info: LauncherInfo,
    #[serde(default, deserialize_with = "de_vec_or_null")]
    pub settings: Vec<LauncherSetting>,
}

impl Launcher {
    pub fn setting(&self, name: &str) -> Option<&str> {
        self.settings
            .iter()
            .find(|s| s.name == name)
            .map(|s| s.value.as_str())
            .filter(|v| !v.is_empty())
    }

    pub fn enabled(&self, name: &str) -> bool {
        self.setting(name).is_some()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Limitation {
    #[serde(default, deserialize_with = "de_vec_or_null")]
    pub file: Vec<String>,
    #[serde(default, deserialize_with = "de_vec_or_null")]
    pub launcher: Vec<String>,
    #[serde(default, deserialize_with = "de_vec_or_null")]
    pub video: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SettingDef {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(
        default,
        rename = "exampleValue",
        alias = "example_value",
        skip_serializing_if = "Option::is_none"
    )]
    pub example_value: Option<String>,
    #[serde(
        default,
        rename = "defaultValue",
        alias = "default_value",
        skip_serializing_if = "Option::is_none"
    )]
    pub default_value: Option<String>,
    #[serde(default)]
    pub text: String,
    #[serde(
        default,
        rename = "additionalText",
        alias = "additional_text",
        skip_serializing_if = "Option::is_none"
    )]
    pub additional_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limitation: Option<Limitation>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SettingGroup {
    #[serde(default)]
    pub name: String,
    #[serde(default, deserialize_with = "de_vec_or_null")]
    pub settings: Vec<SettingDef>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GitPackage {
    pub url: String,
    #[serde(default)]
    pub url_args: Option<String>,
    #[serde(default)]
    pub delete_folders: Option<Vec<String>>,
    #[serde(default)]
    pub build_command: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ReleasePackage {
    pub author: String,
    #[serde(rename = "git_name")]
    pub git_name: String,
    pub extension: String,
    #[serde(default)]
    pub flags: Vec<String>,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub folders: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PackagesFile {
    #[serde(default)]
    pub git: BTreeMap<String, GitPackage>,
    #[serde(default)]
    pub release: BTreeMap<String, ReleasePackage>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseAsset {
    pub name: String,
    pub url: String,
}

fn default_true() -> bool {
    true
}

fn default_language() -> String {
    "en".to_string()
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// Normalizes a language tag to a supported UI locale (`"en"` or `"ru"`).
pub fn normalize_language(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "ru" | "ru-ru" | "russian" => "ru",
        _ => "en",
    }
}

/// Maximum number of recently launched entries shown in the system tray menu.
pub const MAX_RECENT_LAUNCHERS: usize = 5;

/// Minimum logical dimensions of the main desktop window (matches `tauri.conf.json`).
pub const MIN_WINDOW_WIDTH: u32 = 720;
pub const MIN_WINDOW_HEIGHT: u32 = 520;

/// Default logical dimensions of the main desktop window (matches `tauri.conf.json`).
pub const DEFAULT_WINDOW_WIDTH: u32 = 1120;
pub const DEFAULT_WINDOW_HEIGHT: u32 = 760;

/// Persisted main window dimensions (in logical pixels) and maximized state.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WindowSize {
    pub width: u32,
    pub height: u32,
    #[serde(default, skip_serializing_if = "is_false")]
    pub maximized: bool,
}

impl WindowSize {
    /// Returns a valid size clamped to minimum dimensions and optional monitor bounds.
    /// Returns `None` if either stored dimension is zero.
    pub fn sanitized(self, max_bounds: Option<(u32, u32)>) -> Option<Self> {
        if self.width == 0 || self.height == 0 {
            return None;
        }
        let mut width = self.width.max(MIN_WINDOW_WIDTH);
        let mut height = self.height.max(MIN_WINDOW_HEIGHT);
        if let Some((max_w, max_h)) = max_bounds {
            if max_w > 0 {
                width = width.min(max_w.max(MIN_WINDOW_WIDTH));
            }
            if max_h > 0 {
                height = height.min(max_h.max(MIN_WINDOW_HEIGHT));
            }
        }
        Some(Self {
            width,
            height,
            maximized: self.maximized,
        })
    }
}

/// Persisted desktop application preferences (`app_config.json`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    /// When `true` (default), closing the main window hides it to the system tray.
    /// When `false`, closing the window exits the application completely.
    #[serde(default = "default_true", alias = "close_to_tray")]
    pub close_to_tray: bool,
    /// UI language code (`"en"` by default, or `"ru"`).
    #[serde(default = "default_language")]
    pub language: String,
    /// Most recently launched launcher names (most recent first, max `MAX_RECENT_LAUNCHERS`).
    #[serde(default)]
    pub recent_launchers: Vec<String>,
    /// Last known main window size (logical pixels) and maximized state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_size: Option<WindowSize>,
    /// Accumulated runtime in seconds per launcher name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub launcher_playtime: BTreeMap<String, u64>,
    /// User-configured default executable / runner path per launcher type
    /// (e.g. `"pcsx2"`, `"retroarch"`, `"dolphin"`, `"eden"`, `"rpcs3"`, `"duckstation"`, `"ppsspp"`, `"wine"`, `"proton"`, `"umu"`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub default_launcher_executables: BTreeMap<String, String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            close_to_tray: true,
            language: default_language(),
            recent_launchers: Vec::new(),
            window_size: None,
            launcher_playtime: BTreeMap::new(),
            default_launcher_executables: BTreeMap::new(),
        }
    }
}

impl AppConfig {
    pub fn record_recent_launcher(&mut self, name: &str) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return;
        }
        self.recent_launchers.retain(|item| item != trimmed);
        self.recent_launchers.insert(0, trimmed.to_string());
        self.recent_launchers.truncate(MAX_RECENT_LAUNCHERS);
    }

    pub fn rename_recent_launcher(&mut self, previous: &str, current: &str) {
        if previous == current {
            return;
        }
        let mut updated = false;
        for item in &mut self.recent_launchers {
            if item == previous {
                *item = current.to_string();
                updated = true;
            }
        }
        if updated {
            let mut deduped = Vec::with_capacity(self.recent_launchers.len());
            for item in self.recent_launchers.drain(..) {
                if !deduped.contains(&item) {
                    deduped.push(item);
                }
            }
            deduped.truncate(MAX_RECENT_LAUNCHERS);
            self.recent_launchers = deduped;
        }
    }

    pub fn recent_existing_launchers(&self, existing_names: &[String]) -> Vec<String> {
        self.recent_launchers
            .iter()
            .filter(|name| existing_names.iter().any(|existing| existing == *name))
            .take(MAX_RECENT_LAUNCHERS)
            .cloned()
            .collect()
    }

    pub fn playtime_for(&self, name: &str) -> u64 {
        self.launcher_playtime.get(name.trim()).copied().unwrap_or(0)
    }

    pub fn add_playtime(&mut self, name: &str, seconds: u64) {
        let trimmed = name.trim();
        if trimmed.is_empty() || seconds == 0 {
            return;
        }
        let entry = self.launcher_playtime.entry(trimmed.to_string()).or_insert(0);
        *entry = entry.saturating_add(seconds);
    }

    pub fn rename_launcher_playtime(&mut self, previous: &str, current: &str) {
        let prev = previous.trim();
        let curr = current.trim();
        if prev.is_empty() || curr.is_empty() || prev == curr {
            return;
        }
        if let Some(seconds) = self.launcher_playtime.remove(prev) {
            if seconds > 0 {
                let entry = self.launcher_playtime.entry(curr.to_string()).or_insert(0);
                *entry = entry.saturating_add(seconds);
            }
        }
    }

    pub fn remove_launcher_playtime(&mut self, name: &str) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return;
        }
        self.launcher_playtime.remove(trimmed);
    }

    pub fn default_executable_for(&self, launcher_type: &str) -> Option<&str> {
        self.default_launcher_executables
            .get(launcher_type.trim())
            .map(String::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }

    pub fn set_default_launcher_executables(&mut self, map: BTreeMap<String, String>) {
        self.default_launcher_executables = map
            .into_iter()
            .filter_map(|(k, v)| {
                let key = k.trim().to_ascii_lowercase();
                let val = v.trim().to_string();
                if key.is_empty() || val.is_empty() {
                    None
                } else {
                    Some((key, val))
                }
            })
            .collect();
    }
}
