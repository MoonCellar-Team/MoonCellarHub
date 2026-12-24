//! Data model of MoonCellarHub.
//!
//! On-disk JSON uses camelCase keys and optional fields compatible with the
//! settings/packages catalog format.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Launcher types understood by the engine. `steam` is not a stored launcher —
/// it is used for the Steam launch-options builder only.
pub const LAUNCHER_TYPES: [&str; 5] = ["wine", "proton", "legendary", "retroarch", "linux"];

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct NamedPath {
    pub name: String,
    pub path: String,
}

/// `prefixes.json` and `runners.json` share this shape.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PrefixLists {
    #[serde(default)]
    pub wine: Vec<NamedPath>,
    #[serde(default)]
    pub proton: Vec<NamedPath>,
}

impl PrefixLists {
    pub fn list(&self, kind: &str) -> &[NamedPath] {
        if kind == "proton" {
            &self.proton
        } else {
            &self.wine
        }
    }

    pub fn list_mut(&mut self, kind: &str) -> &mut Vec<NamedPath> {
        if kind == "proton" {
            &mut self.proton
        } else {
            &mut self.wine
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct LauncherInfo {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exec: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runner: Option<String>,
    #[serde(
        default,
        rename = "runnerType",
        skip_serializing_if = "Option::is_none"
    )]
    pub runner_type: Option<String>,
    #[serde(default, rename = "userPath", skip_serializing_if = "Option::is_none")]
    pub user_path: Option<String>,
    #[serde(default, rename = "savePath", skip_serializing_if = "Option::is_none")]
    pub save_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executable: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub core: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rom: Option<String>,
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
        self.kind == "wine" || self.kind == "proton"
    }

    /// Which prefix/runner list a launcher draws from.
    pub fn prefix_kind(&self) -> &'static str {
        match self.kind.as_str() {
            "proton" => "proton",
            "legendary" if self.runner_type.as_deref() == Some("proton") => "proton",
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
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Launcher {
    pub name: String,
    pub info: LauncherInfo,
    #[serde(default)]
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
    #[serde(default)]
    pub file: Vec<String>,
    #[serde(default)]
    pub launcher: Vec<String>,
    #[serde(default)]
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
        skip_serializing_if = "Option::is_none"
    )]
    pub example_value: Option<String>,
    #[serde(
        default,
        rename = "defaultValue",
        skip_serializing_if = "Option::is_none"
    )]
    pub default_value: Option<String>,
    #[serde(default)]
    pub text: String,
    #[serde(
        default,
        rename = "additionalText",
        skip_serializing_if = "Option::is_none"
    )]
    pub additional_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limitation: Option<Limitation>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SettingGroup {
    pub name: String,
    #[serde(default)]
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
