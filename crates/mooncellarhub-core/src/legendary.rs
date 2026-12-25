//! Epic Games Store integration through the `legendary` CLI.

use crate::paths::HubPaths;
use crate::shell;
use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegendGame {
    pub app_name: String,
    pub app_title: String,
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
    #[serde(default)]
    app_title: String,
}

pub fn available() -> bool {
    shell::which("legendary").is_some()
}

pub fn signed_in(paths: &HubPaths) -> bool {
    paths.legendary_dir().join("user.json").exists()
}

pub fn account_id(paths: &HubPaths) -> Option<String> {
    let text = std::fs::read_to_string(paths.legendary_dir().join("user.json")).ok()?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    json["account_id"].as_str().map(|s| s.to_string())
}

/// Installed or owned games from `legendary list[-installed] --json`.
pub fn list_games(installed: bool) -> Result<Vec<LegendGame>> {
    if !available() {
        bail!("legendary is not installed");
    }
    let command = if installed {
        "legendary list-installed --json"
    } else {
        "legendary list --json"
    };
    let out = shell::run(command);
    if !out.ok() {
        bail!("legendary failed: {}", out.error_line());
    }
    let parsed: GamesResponse =
        serde_json::from_str(&out.stdout).context("unexpected output from legendary list")?;
    let mut games: Vec<LegendGame> = parsed
        .games
        .into_iter()
        .filter(|game| !game.app_name.is_empty())
        .map(|game| {
            let GameEntry {
                app_name,
                app_title,
            } = game;
            let app_title = if app_title.is_empty() {
                app_name.clone()
            } else {
                app_title
            };
            LegendGame {
                app_name,
                app_title,
            }
        })
        .collect();
    games.sort_by_key(|game| game.app_title.to_lowercase());
    Ok(games)
}

pub fn info(app_name: &str) -> Result<serde_json::Value> {
    let out = shell::run(&format!("legendary info {} --json", app_name));
    if !out.ok() {
        bail!("legendary info failed: {}", out.error_line());
    }
    serde_json::from_str(&out.stdout).context("unexpected output from legendary info")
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
        let quote = |value: &str| format!("\"{}\"", value);
        Some(match self {
            Action::SignIn => "legendary auth".to_string(),
            Action::SignOut => "legendary auth --delete".to_string(),
            Action::Import { app, path } => {
                format!("legendary import {} {}", app, quote(path))
            }
            Action::Install { app, base_path } => {
                format!("legendary install --base-path {} {}", quote(base_path), app)
            }
            Action::Verify { app } => format!("legendary verify {}", app),
            Action::Repair { app } => format!("legendary repair {}", app),
            Action::Update { app } => format!("legendary update {}", app),
            Action::Move { app, path } => format!("legendary move {} {}", app, quote(path)),
            Action::Uninstall { app } => format!("legendary uninstall {}", app),
            Action::CheckUpdates => "legendary list-installed --check-updates".to_string(),
            Action::UploadSaves => {
                "legendary sync-saves --skip-download --disable-filters".to_string()
            }
            Action::FixSaves => "legendary clean-saves --delete-incomplete".to_string(),
            Action::Info { app } => format!("legendary info {}", app),
            Action::EosInstall { path } => format!(
                "legendary eos-overlay install --path {}",
                quote(&format!("{}/.overlay", path))
            ),
            Action::EosUpdate => "legendary eos-overlay update".to_string(),
            Action::EosRemove => "legendary eos-overlay remove".to_string(),
        })
    }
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
}
