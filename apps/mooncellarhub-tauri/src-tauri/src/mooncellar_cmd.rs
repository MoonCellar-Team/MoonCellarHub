//! Tauri commands for MoonCellar integration: settings, device-code auth,
//! game search/resolve, artwork sync (MoonCellar -> SteamGridDB fallback),
//! user-configured download sources, and downloads.

use crate::download_manager::{DownloadManager, DownloadTask, StartDownloadParams};
use crate::process_manager::ProcessManager;
use crate::{paths_or_err, TauriReporter};
use mooncellarhub_core::mooncellar::{
    self, ArtworkSyncResult, DeviceCodeResponse, DeviceTokenPoll, MoonCellarClient,
    MoonCellarConfig, MoonCellarGame, MoonCellarSearchResult,
};
use mooncellarhub_core::sources::{
    self, DownloadOutcome, DownloadSource, MatchedRelease, SourceKind,
};
use mooncellarhub_core::{shell, store};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};

#[tauri::command]
pub async fn get_mooncellar_config() -> Result<MoonCellarConfig, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let paths = paths_or_err()?;
        mooncellar::load_config(&paths).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn save_mooncellar_config(
    app: AppHandle,
    config: MoonCellarConfig,
) -> Result<MoonCellarConfig, String> {
    let saved = tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        mooncellar::save_config(&paths, &config).map_err(|e| e.to_string())?;
        Ok::<_, String>(config)
    })
    .await
    .map_err(|e| e.to_string())??;

    if let Ok(paths) = paths_or_err() {
        app.state::<ProcessManager>().refresh_presence(paths);
    }
    Ok(saved)
}

#[tauri::command]
pub async fn mooncellar_search_games(
    query: String,
    page: Option<u32>,
    take: Option<u32>,
) -> Result<MoonCellarSearchResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let cfg = mooncellar::load_config(&paths).unwrap_or_default();
        let client = MoonCellarClient::from_config(&cfg);
        client
            .search_games(&query, page.unwrap_or(1), take.unwrap_or(24))
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn mooncellar_resolve_game(input: String) -> Result<MoonCellarGame, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let cfg = mooncellar::load_config(&paths).unwrap_or_default();
        let client = MoonCellarClient::from_config(&cfg);
        client.resolve_game(&input).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn mooncellar_start_device_auth() -> Result<DeviceCodeResponse, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let paths = paths_or_err()?;
        let cfg = mooncellar::load_config(&paths).unwrap_or_default();
        let client = MoonCellarClient::from_config(&cfg);
        let host = std::env::var("HOSTNAME")
            .ok()
            .filter(|h| !h.trim().is_empty())
            .unwrap_or_else(|| "Desktop".to_string());
        let device_name = format!("MoonCellarHub ({})", host);
        let resp = client
            .start_device_auth(&device_name)
            .map_err(|e| e.to_string())?;
        if !resp.verification_url_complete.is_empty() {
            open_url_in_browser(&resp.verification_url_complete);
        }
        Ok(resp)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn mooncellar_poll_device_token(
    app: AppHandle,
    device_code: String,
) -> Result<DeviceTokenPoll, String> {
    let poll = tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let mut cfg = mooncellar::load_config(&paths).unwrap_or_default();
        let client = MoonCellarClient::from_config(&cfg);
        let poll = client
            .poll_device_token(&device_code)
            .map_err(|e| e.to_string())?;
        if poll.status == "approved" {
            if let Some(ref token) = poll.token {
                cfg.auth_token = Some(token.clone());
                cfg.account = poll.account.clone();
                mooncellar::save_config(&paths, &cfg).map_err(|e| e.to_string())?;
            }
        }
        Ok::<_, String>(poll)
    })
    .await
    .map_err(|e| e.to_string())??;

    if poll.status == "approved" {
        if let Ok(paths) = paths_or_err() {
            app.state::<ProcessManager>().refresh_presence(paths);
        }
    }
    Ok(poll)
}

#[tauri::command]
pub async fn mooncellar_sign_out(app: AppHandle) -> Result<MoonCellarConfig, String> {
    let cfg = tauri::async_runtime::spawn_blocking(|| {
        let paths = paths_or_err()?;
        let mut cfg = mooncellar::load_config(&paths).unwrap_or_default();
        if let Some(token) = cfg.auth_token.take() {
            let client = MoonCellarClient::from_config(&cfg);
            let _ = client.clear_presence(&token);
            let _ = client.revoke_token(&token);
        }
        cfg.account = None;
        mooncellar::save_config(&paths, &cfg).map_err(|e| e.to_string())?;
        Ok::<_, String>(cfg)
    })
    .await
    .map_err(|e| e.to_string())??;

    if let Ok(paths) = paths_or_err() {
        app.state::<ProcessManager>().refresh_presence(paths);
    }
    Ok(cfg)
}

#[tauri::command]
pub async fn mooncellar_sync_artwork(
    launcher_name: String,
    game_input: String,
    existing_sgdb_id: Option<u64>,
    overwrite: bool,
    fallback_sgdb: bool,
) -> Result<ArtworkSyncResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let cfg = mooncellar::load_config(&paths).unwrap_or_default();
        let client = MoonCellarClient::from_config(&cfg);
        let game = client
            .resolve_game(&game_input)
            .map_err(|e| e.to_string())?;
        mooncellar::sync_artwork_from_mooncellar(
            &paths,
            &launcher_name,
            &game,
            existing_sgdb_id,
            overwrite,
            fallback_sgdb,
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn mooncellar_add_source(
    name: String,
    kind: SourceKind,
    location: String,
) -> Result<MoonCellarConfig, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let mut cfg = mooncellar::load_config(&paths).unwrap_or_default();
        let location = location.trim().to_string();
        if location.is_empty() {
            return Err("Source URL or file path cannot be empty".to_string());
        }
        let id = format!(
            "src-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        );
        let mut source = DownloadSource {
            id,
            name: name.trim().to_string(),
            kind,
            location,
            enabled: true,
            last_synced_unix: None,
            item_count: 0,
        };
        sources::sync_source(&paths, &mut source).map_err(|e| e.to_string())?;
        if source.name.is_empty() {
            source.name = source.location.clone();
        }
        cfg.sources.push(source);
        mooncellar::save_config(&paths, &cfg).map_err(|e| e.to_string())?;
        Ok(cfg)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn mooncellar_remove_source(id: String) -> Result<MoonCellarConfig, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let mut cfg = mooncellar::load_config(&paths).unwrap_or_default();
        cfg.sources.retain(|s| s.id != id);
        sources::remove_source_cache(&paths, &id);
        mooncellar::save_config(&paths, &cfg).map_err(|e| e.to_string())?;
        Ok(cfg)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn mooncellar_toggle_source(
    id: String,
    enabled: bool,
) -> Result<MoonCellarConfig, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let mut cfg = mooncellar::load_config(&paths).unwrap_or_default();
        if let Some(src) = cfg.sources.iter_mut().find(|s| s.id == id) {
            src.enabled = enabled;
        }
        mooncellar::save_config(&paths, &cfg).map_err(|e| e.to_string())?;
        Ok(cfg)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn mooncellar_sync_source(id: String) -> Result<MoonCellarConfig, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let mut cfg = mooncellar::load_config(&paths).unwrap_or_default();
        let Some(src) = cfg.sources.iter_mut().find(|s| s.id == id) else {
            return Err("Source not found".to_string());
        };
        sources::sync_source(&paths, src).map_err(|e| e.to_string())?;
        mooncellar::save_config(&paths, &cfg).map_err(|e| e.to_string())?;
        Ok(cfg)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn mooncellar_sync_all_sources() -> Result<MoonCellarConfig, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let paths = paths_or_err()?;
        let mut cfg = mooncellar::load_config(&paths).unwrap_or_default();
        let mut first_err: Option<String> = None;
        for src in cfg.sources.iter_mut().filter(|s| s.enabled) {
            if let Err(err) = sources::sync_source(&paths, src) {
                if first_err.is_none() {
                    first_err = Some(err.to_string());
                }
            }
        }
        mooncellar::save_config(&paths, &cfg).map_err(|e| e.to_string())?;
        if let Some(err) = first_err {
            return Err(err);
        }
        Ok(cfg)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn mooncellar_match_releases(
    game: MoonCellarGame,
) -> Result<Vec<MatchedRelease>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let cfg = mooncellar::load_config(&paths).unwrap_or_default();
        Ok(sources::match_releases_for_game(&paths, &cfg.sources, &game))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn mooncellar_download_release(
    app: AppHandle,
    uri: String,
    dest_dir: Option<String>,
    game_slug: String,
    executable_hint: Option<String>,
) -> Result<DownloadOutcome, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let cfg = mooncellar::load_config(&paths).unwrap_or_default();
        let base_dir = dest_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                cfg.default_download_dir
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from)
            })
            .unwrap_or_else(|| paths.downloads_dir());
        let safe_slug: String = game_slug
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let target_dir = if safe_slug.is_empty() {
            base_dir
        } else {
            base_dir.join(safe_slug)
        };
        let reporter = TauriReporter { app };
        sources::download_release(
            &uri,
            &target_dir,
            cfg.torrent_handler,
            executable_hint.as_deref(),
            &reporter,
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn mooncellar_has_aria2c() -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(|| Ok(sources::has_aria2c()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn mooncellar_scan_executables(
    dir: String,
    hint: Option<String>,
) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        Ok(sources::find_candidate_executables(
            &PathBuf::from(dir),
            hint.as_deref(),
        ))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn mooncellar_toggle_launcher_private(
    app: AppHandle,
    launcher_name: String,
    private: bool,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let mut launchers = store::load_launchers(&paths).map_err(|e| e.to_string())?;
        if let Some(l) = launchers.iter_mut().find(|l| l.name == launcher_name) {
            l.info.mooncellar_private = private;
            store::save_launchers(&paths, &launchers).map_err(|e| e.to_string())?;
        }
        Ok::<_, String>(())
    })
    .await
    .map_err(|e| e.to_string())??;

    if let Ok(paths) = paths_or_err() {
        app.state::<ProcessManager>().refresh_presence(paths);
    }
    Ok(())
}

#[tauri::command]
pub async fn mooncellar_start_download(
    app: AppHandle,
    game_id: Option<String>,
    game_slug: String,
    game_name: String,
    game_cover: Option<String>,
    release_title: String,
    uri: String,
    dest_dir: Option<String>,
    executable_hint: Option<String>,
) -> Result<DownloadTask, String> {
    let paths = paths_or_err()?;
    let cfg = mooncellar::load_config(&paths).unwrap_or_default();
    let base_dir = dest_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            cfg.default_download_dir
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
        })
        .unwrap_or_else(|| paths.downloads_dir());
    let safe_slug: String = game_slug
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let target_dir = if safe_slug.is_empty() {
        base_dir
    } else {
        base_dir.join(safe_slug)
    };
    let mgr = app.state::<DownloadManager>();
    mgr.start(
        app.clone(),
        StartDownloadParams {
            game_id,
            game_slug,
            game_name,
            game_cover,
            release_title,
            uri,
            target_dir,
            torrent_handler: cfg.torrent_handler,
            executable_hint,
        },
    )
}

#[tauri::command]
pub fn mooncellar_list_downloads(app: AppHandle) -> Vec<DownloadTask> {
    app.state::<DownloadManager>().list()
}

#[tauri::command]
pub fn mooncellar_cancel_download(app: AppHandle, id: String) -> Result<(), String> {
    app.state::<DownloadManager>().cancel(&app, &id)
}

#[tauri::command]
pub fn mooncellar_remove_download(app: AppHandle, id: String) -> Vec<DownloadTask> {
    app.state::<DownloadManager>().remove(&app, &id)
}

#[tauri::command]
pub fn mooncellar_clear_finished_downloads(app: AppHandle) -> Vec<DownloadTask> {
    app.state::<DownloadManager>().clear_finished(&app)
}

#[tauri::command]
pub fn mooncellar_rescan_download(app: AppHandle, id: String) -> Result<DownloadTask, String> {
    app.state::<DownloadManager>().rescan_task(&app, &id)
}

#[tauri::command]
pub async fn open_external_url(url: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        open_url_in_browser(&url);
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn open_folder_path(path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        open_url_in_browser(&path);
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

fn open_url_in_browser(url: &str) {
    let mut cmd = Command::new("xdg-open");
    cmd.arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    shell::clean_host_command(&mut cmd);
    let _ = cmd.spawn();
}
