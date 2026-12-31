use crate::artwork_cmd::{collect_launcher_artwork, read_icon_data_url};
use crate::{paths_or_err, LauncherArtworkDto, TauriReporter};
use mooncellarhub_core::{launcher_ops, sgdb, steam_shortcuts, store};
use serde::Serialize;
use tauri::AppHandle;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AddToSteamResponseDto {
    pub(crate) result: steam_shortcuts::AddToSteamResult,
    pub(crate) artwork: LauncherArtworkDto,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) icon_data_url: Option<String>,
}

#[tauri::command]
pub(crate) async fn steam_accounts() -> Result<Vec<steam_shortcuts::SteamAccount>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        Ok(steam_shortcuts::list_steam_accounts(&paths))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn steam_shortcut_status(
    name: String,
) -> Result<Vec<steam_shortcuts::SteamShortcutStatus>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let launchers = store::load_launchers(&paths).map_err(|e| e.to_string())?;
        let Some(launcher) = launchers.iter().find(|l| l.name == name) else {
            return Ok(Vec::new());
        };
        Ok(steam_shortcuts::check_launcher_in_steam(&paths, launcher))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn add_launcher_to_steam(
    app: AppHandle,
    name: String,
    options: steam_shortcuts::AddToSteamOptions,
) -> Result<AddToSteamResponseDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let reporter = TauriReporter { app };
        let mut launchers = store::load_launchers(&paths).map_err(|e| e.to_string())?;
        let idx = launchers
            .iter()
            .position(|l| l.name == name)
            .ok_or_else(|| format!("Launcher '{}' not found", name))?;
        let sgdb = sgdb::IconFetcher::new();
        let result = steam_shortcuts::add_launcher_to_steam(
            &paths,
            &launchers[idx],
            &options,
            &sgdb,
            &reporter,
        )
        .map_err(|e| e.to_string())?;
        if let Some(game_id) = result.sgdb_game_id {
            if launchers[idx].info.sgdb_id != Some(game_id) {
                launchers[idx].info.sgdb_id = Some(game_id);
                let _ = store::save_launchers(&paths, &launchers);
            }
        }
        let artwork = collect_launcher_artwork(&paths, &name);
        let icon_data_url =
            launcher_ops::find_icon(&paths, &name).and_then(|p| read_icon_data_url(&p));
        Ok(AddToSteamResponseDto {
            result,
            artwork,
            icon_data_url,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn remove_launcher_from_steam(
    name: String,
    account_id: Option<String>,
) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let launchers = store::load_launchers(&paths).map_err(|e| e.to_string())?;
        let launcher = launchers
            .iter()
            .find(|l| l.name == name)
            .ok_or_else(|| format!("Launcher '{}' not found", name))?;
        steam_shortcuts::remove_launcher_from_steam(&paths, launcher, account_id.as_deref())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn steam_self_status() -> Result<Vec<steam_shortcuts::SteamShortcutStatus>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        Ok(steam_shortcuts::check_self_in_steam(&paths))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn add_self_to_steam(
    app: AppHandle,
    account_id: Option<String>,
) -> Result<steam_shortcuts::AddToSteamResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let reporter = TauriReporter { app };
        steam_shortcuts::add_self_to_steam(&paths, account_id.as_deref(), &reporter)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn remove_self_from_steam(account_id: Option<String>) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        steam_shortcuts::remove_self_from_steam(&paths, account_id.as_deref())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn add_all_launchers_to_steam(
    app: AppHandle,
    options: steam_shortcuts::AddAllToSteamOptions,
) -> Result<steam_shortcuts::AddAllToSteamResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let reporter = TauriReporter { app };
        let mut launchers = store::load_launchers(&paths).map_err(|e| e.to_string())?;
        let sgdb = sgdb::IconFetcher::new();
        let result = steam_shortcuts::add_all_launchers_to_steam(
            &paths,
            &launchers,
            &options,
            &sgdb,
            &reporter,
        )
        .map_err(|e| e.to_string())?;
        if !result.updated_sgdb_ids.is_empty() {
            for (name, game_id) in &result.updated_sgdb_ids {
                if let Some(l) = launchers.iter_mut().find(|l| l.name == *name) {
                    l.info.sgdb_id = Some(*game_id);
                }
            }
            let _ = store::save_launchers(&paths, &launchers);
        }
        Ok(result)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn remove_launcher_export(name: String, kind: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let launchers = store::load_launchers(&paths).map_err(|e| e.to_string())?;
        let launcher = launchers
            .iter()
            .find(|l| l.name == name)
            .ok_or_else(|| format!("Launcher '{}' not found", name))?;
        match kind.as_str() {
            "scripts" => {
                launcher_ops::remove_generated(&paths, launcher, true, false);
                Ok(format!("Removed script for {name}"))
            }
            "desktop" => {
                launcher_ops::remove_generated(&paths, launcher, false, true);
                Ok(format!("Removed .desktop entry for {name}"))
            }
            "steam" => {
                steam_shortcuts::remove_launcher_from_all_steam(&paths, launcher)
                    .map_err(|e| e.to_string())?;
                Ok(format!("Removed {name} from Steam"))
            }
            other => Err(format!("Unknown export kind: {other}")),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}
