//! Tauri commands for MoonCellar integration: settings, device-code auth,
//! game search/resolve, artwork sync (MoonCellar -> SteamGridDB fallback),
//! user-configured download sources, and downloads.

use crate::download_manager::{DownloadManager, DownloadTask, StartDownloadParams};
use crate::process_manager::ProcessManager;
use crate::{
    collect_launcher_artwork, paths_or_err, read_icon_data_url, LauncherArtworkDto, TauriReporter,
};
use mooncellarhub_core::jackett::{self, JackettTestResult};
use mooncellarhub_core::mooncellar::{
    self, ArtworkSyncResult, DeviceCodeResponse, DeviceTokenPoll, MoonCellarClient,
    MoonCellarConfig, MoonCellarGame, MoonCellarPlaythrough, MoonCellarSearchResult,
    MoonCellarUserLibrary, MoonCellarUserRating,
};
use mooncellarhub_core::sources::{
    self, DownloadOutcome, DownloadSource, MatchedRelease, SourceKind,
};
use mooncellarhub_core::{detect, launcher_ops, store, HubPaths};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameFileEntry {
    pub path: String,
    pub relative_path: String,
    pub name: String,
    pub ext: String,
    pub size_bytes: u64,
    pub launchable: bool,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MoonCellarArtworkSyncDto {
    pub from_mooncellar: Vec<String>,
    pub from_sgdb: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sgdb_id: Option<u64>,
    pub artwork: LauncherArtworkDto,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_data_url: Option<String>,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSourceEntry {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub kind: SourceKind,
    pub location: String,
    #[serde(default = "default_import_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub update_command: Option<String>,
}

fn default_import_enabled() -> bool {
    true
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSourcesResult {
    pub config: MoonCellarConfig,
    pub added: usize,
    pub skipped: usize,
}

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
) -> Result<MoonCellarArtworkSyncDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let name = launcher_name.trim();
        if name.is_empty() {
            return Err("Launcher name is empty".to_string());
        }
        let paths = paths_or_err()?;
        let cfg = mooncellar::load_config(&paths).unwrap_or_default();
        let client = MoonCellarClient::from_config(&cfg);
        let game = client
            .resolve_game(&game_input)
            .map_err(|e| e.to_string())?;
        let res: ArtworkSyncResult = mooncellar::sync_artwork_from_mooncellar(
            &paths,
            name,
            &game,
            existing_sgdb_id,
            overwrite,
            fallback_sgdb,
        )
        .map_err(|e| e.to_string())?;
        let artwork = collect_launcher_artwork(&paths, name);
        let icon_data_url =
            launcher_ops::find_icon(&paths, name).and_then(|p| read_icon_data_url(&p));
        Ok(MoonCellarArtworkSyncDto {
            from_mooncellar: res.from_mooncellar,
            from_sgdb: res.from_sgdb,
            sgdb_id: res.sgdb_id,
            artwork,
            icon_data_url,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn mooncellar_add_source(
    name: String,
    kind: SourceKind,
    location: String,
    update_command: Option<String>,
) -> Result<MoonCellarConfig, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let mut cfg = mooncellar::load_config(&paths).unwrap_or_default();
        let location = location.trim().to_string();
        if location.is_empty() {
            return Err("Source URL or file path cannot be empty".to_string());
        }
        let update_command = update_command
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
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
            update_command,
        };
        sources::sync_source_with_updater(&paths, &mut source, false)
            .map_err(|e| format!("{e:#}"))?;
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

/// Bulk-imports sources directly into `mooncellar.json` without blocking on network fetches
/// or update scripts. Users can click Sync / Sync all afterwards to populate caches.
#[tauri::command]
pub async fn mooncellar_import_sources(
    entries: Vec<ImportSourceEntry>,
) -> Result<ImportSourcesResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let mut cfg = mooncellar::load_config(&paths).unwrap_or_default();
        let mut existing_locations: std::collections::HashSet<String> = cfg
            .sources
            .iter()
            .map(|s| s.location.trim().trim_end_matches('/').to_string())
            .collect();

        let base_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);

        let mut added = 0usize;
        let mut skipped = 0usize;

        for (idx, item) in entries.into_iter().enumerate() {
            let mut location = item.location.trim().to_string();
            if location.is_empty() {
                skipped += 1;
                continue;
            }
            if matches!(item.kind, SourceKind::Xenforo | SourceKind::TorrentApi) {
                location = location.trim_end_matches('/').to_string();
                if !location.starts_with("http://") && !location.starts_with("https://") {
                    skipped += 1;
                    continue;
                }
            } else if item.kind == SourceKind::InternetArchive {
                match mooncellarhub_core::internet_archive::normalize_location(&location) {
                    Ok((_, canonical)) => location = canonical,
                    Err(_) => {
                        skipped += 1;
                        continue;
                    }
                }
            } else if item.kind == SourceKind::HttpIndex {
                match mooncellarhub_core::http_index::parse_scoped_url(&location) {
                    Ok(mut scoped) => {
                        if !scoped.path.ends_with('/') {
                            scoped.path.push('/');
                        }
                        location = scoped.to_url_string();
                    }
                    Err(_) => {
                        skipped += 1;
                        continue;
                    }
                }
            } else if item.kind == SourceKind::BrowserSearch {
                match sources::validate_browser_search_template(&location) {
                    Ok(valid) => location = valid,
                    Err(_) => {
                        skipped += 1;
                        continue;
                    }
                }
            }
            let dedup_key = location.trim_end_matches('/').to_string();
            if existing_locations.contains(&dedup_key) {
                skipped += 1;
                continue;
            }

            let name = {
                let t = item.name.trim();
                if t.is_empty() {
                    location.clone()
                } else {
                    t.to_string()
                }
            };
            let update_command = item
                .update_command
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());

            cfg.sources.push(DownloadSource {
                id: format!("src-{}-{}", base_ms, idx),
                name,
                kind: item.kind,
                location,
                enabled: item.enabled,
                last_synced_unix: None,
                item_count: 0,
                update_command,
            });
            existing_locations.insert(dedup_key);
            added += 1;
        }

        if added > 0 {
            mooncellar::save_config(&paths, &cfg).map_err(|e| e.to_string())?;
        }

        Ok(ImportSourcesResult {
            config: cfg,
            added,
            skipped,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn mooncellar_update_source_command(
    id: String,
    update_command: Option<String>,
) -> Result<MoonCellarConfig, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let mut cfg = mooncellar::load_config(&paths).unwrap_or_default();
        let Some(src) = cfg.sources.iter_mut().find(|s| s.id == id) else {
            return Err("Source not found".to_string());
        };
        src.update_command = update_command
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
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
        sources::sync_source(&paths, src).map_err(|e| format!("{e:#}"))?;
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
        let first_err = std::sync::Mutex::new(None::<String>);
        std::thread::scope(|s| {
            for src in cfg.sources.iter_mut().filter(|s| s.enabled) {
                let paths_ref = &paths;
                let err_ref = &first_err;
                s.spawn(move || {
                    if let Err(err) = sources::sync_source(paths_ref, src) {
                        let mut guard = err_ref.lock().unwrap_or_else(|e| e.into_inner());
                        if guard.is_none() {
                            *guard = Some(format!("{err:#}"));
                        }
                    }
                });
            }
        });
        mooncellar::save_config(&paths, &cfg).map_err(|e| e.to_string())?;
        if let Some(err) = first_err.into_inner().unwrap_or(None) {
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
        let mut matches = sources::match_releases_for_game(&paths, &cfg.sources, &game);

        if let (Some(j_url), Some(j_key)) = (
            cfg.jackett_url
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty()),
            cfg.jackett_api_key
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty()),
        ) {
            if let Ok(mut jackett_matches) = jackett::search_releases(j_url, j_key, &game) {
                matches.append(&mut jackett_matches);
                matches.sort_by(|a, b| {
                    b.score
                        .cmp(&a.score)
                        .then_with(|| a.release.title.cmp(&b.release.title))
                });
                matches.truncate(80);
            }
        }

        Ok(matches)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn jackett_test(url: String, api_key: String) -> Result<JackettTestResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        jackett::test_connection(&url, &api_key).map_err(|e| e.to_string())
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
    headers: Option<BTreeMap<String, String>>,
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
        let hdrs = headers.unwrap_or_default();
        sources::download_release_with_options(
            &uri,
            &target_dir,
            cfg.torrent_handler,
            executable_hint.as_deref(),
            &hdrs,
            cfg.effective_download_speed_limit_kbps(),
            &reporter,
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn mooncellar_has_aria2c() -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let paths = paths_or_err()?;
        Ok(sources::has_aria2c_in(&paths))
    })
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
pub async fn detect_emulators() -> Result<BTreeMap<String, String>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let paths = paths_or_err()?;
        Ok(detect::detect_emulators(&paths))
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
    headers: Option<BTreeMap<String, String>>,
) -> Result<DownloadTask, String> {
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
                speed_limit_kbps: cfg.effective_download_speed_limit_kbps(),
                executable_hint,
                headers: headers.unwrap_or_default(),
                archive_password: None,
            },
        )
    })
    .await
    .map_err(|e| e.to_string())?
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

fn is_deletable_download_kind(kind: &str) -> bool {
    matches!(kind, "http" | "aria2c" | "system")
}

fn canonical_or_self(path: &std::path::Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Validates that `raw_path` is a safe downloaded game folder/file to delete from disk.
/// Refuses filesystem roots, `$HOME`, top-level `$HOME/*` folders, MoonCellarHub root,
/// download root folders themselves, and Steam/compatibility directories.
fn validate_deletable_download_path(
    paths: &HubPaths,
    cfg: &MoonCellarConfig,
    raw_path: &str,
    require_under_download_root: bool,
) -> Result<PathBuf, String> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return Err("Download path is empty".to_string());
    }
    let raw = PathBuf::from(trimmed);
    if !raw.exists() {
        return Err("Downloaded path does not exist on disk".to_string());
    }
    let target = std::fs::canonicalize(&raw)
        .map_err(|e| format!("Failed to resolve download path: {e}"))?;

    if target.components().count() <= 2 {
        return Err("Refusing to delete a top-level system directory".to_string());
    }

    let home = canonical_or_self(paths.home());
    if target == home || home.starts_with(&target) || target.parent() == Some(home.as_path()) {
        return Err("Refusing to delete home or top-level user directory".to_string());
    }

    let hub_root = canonical_or_self(paths.root());
    if target == hub_root || hub_root.starts_with(&target) {
        return Err("Refusing to delete MoonCellarHub data directory".to_string());
    }

    let mut download_roots: Vec<PathBuf> = vec![canonical_or_self(&paths.downloads_dir())];
    if let Some(custom) = cfg
        .default_download_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let custom_canon = canonical_or_self(std::path::Path::new(custom));
        if !download_roots.iter().any(|r| r == &custom_canon) {
            download_roots.push(custom_canon);
        }
    }
    for root in &download_roots {
        if target == *root || root.starts_with(&target) {
            return Err("Refusing to delete the downloads root directory itself".to_string());
        }
    }

    let steam_install = paths.steam_install_path();
    if !steam_install.is_empty() {
        let steam_canon = canonical_or_self(std::path::Path::new(&steam_install));
        if target == steam_canon
            || steam_canon.starts_with(&target)
            || target.starts_with(&steam_canon)
        {
            return Err("Refusing to delete files inside the Steam directory".to_string());
        }
    }
    for compat in paths.steam_compatibility_dirs() {
        let compat_canon = canonical_or_self(&compat);
        if target == compat_canon
            || compat_canon.starts_with(&target)
            || target.starts_with(&compat_canon)
        {
            return Err("Refusing to delete Steam compatibility tools directory".to_string());
        }
    }

    if require_under_download_root {
        let inside_download_root = download_roots
            .iter()
            .any(|root| target.starts_with(root) && target != *root);
        if !inside_download_root {
            return Err("Path is outside configured download directories".to_string());
        }
    }

    Ok(target)
}

fn remove_path_on_disk(target: &std::path::Path) -> Result<(), String> {
    if !target.exists() {
        return Ok(());
    }
    if target.is_dir() {
        std::fs::remove_dir_all(target)
            .map_err(|e| format!("Failed to delete directory {}: {e}", target.display()))
    } else {
        std::fs::remove_file(target)
            .map_err(|e| format!("Failed to delete file {}: {e}", target.display()))
    }
}

#[tauri::command]
pub async fn mooncellar_delete_download_files(
    app: AppHandle,
    id: String,
) -> Result<Vec<DownloadTask>, String> {
    let task = app
        .state::<DownloadManager>()
        .get(&id)
        .ok_or_else(|| "Download task not found".to_string())?;
    if matches!(task.status.as_str(), "queued" | "downloading" | "extracting") {
        return Err("Cannot delete files while download is active".to_string());
    }
    if !is_deletable_download_kind(&task.kind) {
        return Err("Deleting files on disk is not supported for this download type".to_string());
    }

    let install_dir = task.install_dir.clone();
    if !install_dir.trim().is_empty() && std::path::Path::new(install_dir.trim()).exists() {
        tauri::async_runtime::spawn_blocking(move || {
            let paths = paths_or_err()?;
            let cfg = mooncellar::load_config(&paths).unwrap_or_default();
            let target = validate_deletable_download_path(&paths, &cfg, &install_dir, false)?;
            remove_path_on_disk(&target)
        })
        .await
        .map_err(|e| e.to_string())??;
    }

    let next = app.state::<DownloadManager>().remove(&app, &id);
    let _ = app.emit("mooncellarhub-state-changed", "downloads");
    Ok(next)
}

#[tauri::command]
pub async fn mooncellar_delete_downloaded_dir(
    app: AppHandle,
    path: String,
) -> Result<Vec<DownloadTask>, String> {
    let trimmed = path.trim().to_string();
    if trimmed.is_empty() {
        return Err("Download path is empty".to_string());
    }
    let target_probe = canonical_or_self(std::path::Path::new(&trimmed));
    let tasks = app.state::<DownloadManager>().list();
    for t in &tasks {
        if matches!(t.status.as_str(), "queued" | "downloading" | "extracting")
            && !t.install_dir.trim().is_empty()
            && canonical_or_self(std::path::Path::new(t.install_dir.trim())) == target_probe
        {
            return Err("Cannot delete files while download is active".to_string());
        }
    }
    let matches_finished_game_task = tasks.iter().any(|t| {
        !matches!(t.status.as_str(), "queued" | "downloading" | "extracting")
            && is_deletable_download_kind(&t.kind)
            && !t.install_dir.trim().is_empty()
            && canonical_or_self(std::path::Path::new(t.install_dir.trim())) == target_probe
    });

    let deleted_target = tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let cfg = mooncellar::load_config(&paths).unwrap_or_default();
        let target = validate_deletable_download_path(
            &paths,
            &cfg,
            &trimmed,
            !matches_finished_game_task,
        )?;
        remove_path_on_disk(&target)?;
        Ok::<PathBuf, String>(target)
    })
    .await
    .map_err(|e| e.to_string())??;

    let next = app
        .state::<DownloadManager>()
        .remove_by_install_dir(&app, &deleted_target);
    let _ = app.emit("mooncellarhub-state-changed", "downloads");
    Ok(next)
}

#[tauri::command]
pub async fn mooncellar_rescan_download(
    app: AppHandle,
    id: String,
) -> Result<DownloadTask, String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<DownloadManager>().rescan_task(&app, &id)
    })
    .await
    .map_err(|e| e.to_string())?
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

#[tauri::command]
pub async fn mooncellar_get_user_library() -> Result<MoonCellarUserLibrary, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let paths = paths_or_err()?;
        let cfg = mooncellar::load_config(&paths).unwrap_or_default();
        let Some(account) = cfg.account.as_ref() else {
            return Ok(MoonCellarUserLibrary::default());
        };
        let client = MoonCellarClient::from_config(&cfg);
        client
            .get_user_library(&account.id)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn mooncellar_get_games_by_ids(
    ids: Vec<String>,
    search: Option<String>,
) -> Result<Vec<MoonCellarGame>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let cfg = mooncellar::load_config(&paths).unwrap_or_default();
        let client = MoonCellarClient::from_config(&cfg);
        client
            .get_games_by_ids(&ids, search.as_deref())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

fn require_mooncellar_auth(cfg: &MoonCellarConfig) -> Result<(String, String), String> {
    let token = cfg
        .auth_token
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Sign in to MoonCellar first".to_string())?;
    let user_id = cfg
        .account
        .as_ref()
        .map(|a| a.id.trim())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "MoonCellar account is not connected".to_string())?;
    Ok((token.to_string(), user_id.to_string()))
}

#[tauri::command]
pub async fn mooncellar_save_playthrough(
    game_id: String,
    category: String,
    is_mastered: Option<bool>,
    time: Option<f64>,
    date: Option<String>,
    comment: Option<String>,
) -> Result<MoonCellarPlaythrough, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let cfg = mooncellar::load_config(&paths).unwrap_or_default();
        let (token, user_id) = require_mooncellar_auth(&cfg)?;
        let client = MoonCellarClient::from_config(&cfg);
        client
            .save_playthrough(
                &token,
                &user_id,
                &game_id,
                &category,
                is_mastered.unwrap_or(false),
                time,
                date.as_deref(),
                comment.as_deref(),
            )
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn mooncellar_update_playthrough(
    playthrough_id: String,
    category: String,
    is_mastered: Option<bool>,
    time: Option<f64>,
    date: Option<String>,
    comment: Option<String>,
) -> Result<MoonCellarPlaythrough, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let cfg = mooncellar::load_config(&paths).unwrap_or_default();
        let (token, user_id) = require_mooncellar_auth(&cfg)?;
        let client = MoonCellarClient::from_config(&cfg);
        client
            .update_playthrough(
                &token,
                &user_id,
                &playthrough_id,
                &category,
                is_mastered.unwrap_or(false),
                time,
                date.as_deref(),
                comment.as_deref(),
            )
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn mooncellar_delete_playthrough(playthrough_id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let cfg = mooncellar::load_config(&paths).unwrap_or_default();
        let (token, user_id) = require_mooncellar_auth(&cfg)?;
        let client = MoonCellarClient::from_config(&cfg);
        client
            .delete_playthrough(&token, &user_id, &playthrough_id)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn mooncellar_set_rating(
    game_id: String,
    rating_id: Option<String>,
    rating: f64,
) -> Result<MoonCellarUserRating, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let cfg = mooncellar::load_config(&paths).unwrap_or_default();
        let (token, user_id) = require_mooncellar_auth(&cfg)?;
        let client = MoonCellarClient::from_config(&cfg);
        if let Some(id) = rating_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            client
                .update_rating(&token, &user_id, id, rating)
                .map_err(|e| e.to_string())
        } else {
            client
                .add_rating(&token, &user_id, &game_id, rating)
                .map_err(|e| e.to_string())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn mooncellar_remove_rating(rating_id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let cfg = mooncellar::load_config(&paths).unwrap_or_default();
        let (token, user_id) = require_mooncellar_auth(&cfg)?;
        let client = MoonCellarClient::from_config(&cfg);
        client
            .remove_rating(&token, &user_id, &rating_id)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

fn open_url_in_browser(url: &str) {
    let _ = mooncellarhub_core::util::open_external_detached(url);
}

const LAUNCHABLE_EXTS: &[&str] = &[
    "exe", "sh", "appimage", "iso", "rvz", "pkg", "nsp", "xci", "chd", "cue", "bin", "cso",
    "wbfs", "gcm", "gcz", "3ds", "cia", "nds", "gba", "gbc", "gb", "nes", "sfc", "smc", "n64",
    "z64", "v64", "pce", "md", "gen", "sms", "gg", "pbp", "bat", "msi",
];

const NON_LAUNCHABLE_EXTS: &[&str] = &[
    "dll", "so", "dylib", "txt", "md", "json", "xml", "ini", "cfg", "yaml", "yml", "log", "png",
    "jpg", "jpeg", "webp", "bmp", "gif", "ico", "svg", "mp3", "ogg", "wav", "flac", "mp4", "mkv",
    "webm", "zip", "rar", "7z", "tar", "gz", "xz", "pdf", "html", "css", "js", "dat", "pak",
];

fn is_launchable_file(path: &std::path::Path, ext: &str) -> bool {
    if LAUNCHABLE_EXTS.contains(&ext) {
        return true;
    }
    if !ext.is_empty() && NON_LAUNCHABLE_EXTS.contains(&ext) {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = std::fs::metadata(path) {
            if meta.is_file() && (meta.permissions().mode() & 0o111) != 0 && ext.is_empty() {
                return true;
            }
        }
    }
    false
}

fn dir_has_any_entry(dir: &std::path::Path) -> bool {
    std::fs::read_dir(dir)
        .ok()
        .and_then(|mut rd| rd.next())
        .is_some()
}

#[tauri::command]
pub async fn mooncellar_list_downloaded_dirs() -> Result<BTreeMap<String, String>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let paths = paths_or_err()?;
        let cfg = mooncellar::load_config(&paths).unwrap_or_default();
        let mut roots: Vec<PathBuf> = Vec::new();
        if let Some(custom) = cfg
            .default_download_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            roots.push(PathBuf::from(custom));
        }
        let default_root = paths.downloads_dir();
        if !roots.iter().any(|r| r == &default_root) {
            roots.push(default_root);
        }
        let mut map = BTreeMap::new();
        for root in roots {
            let Ok(rd) = std::fs::read_dir(&root) else {
                continue;
            };
            for entry in rd.flatten() {
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }
                let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if name.starts_with('.') {
                    continue;
                }
                if dir_has_any_entry(&path) {
                    map.entry(name.to_string())
                        .or_insert_with(|| path.to_string_lossy().into_owned());
                }
            }
        }
        Ok(map)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn collect_game_files_recursive(
    root: &std::path::Path,
    dir: &std::path::Path,
    depth: usize,
    out: &mut Vec<GameFileEntry>,
) {
    const MAX_DEPTH: usize = 6;
    const MAX_FILES: usize = 600;
    if depth > MAX_DEPTH || out.len() >= MAX_FILES {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut subdirs: Vec<PathBuf> = Vec::new();
    for entry in rd.flatten() {
        if out.len() >= MAX_FILES {
            break;
        }
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name == ".git" || name == "__MACOSX" {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_dir() {
            subdirs.push(path);
            continue;
        }
        if !meta.is_file() {
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .into_owned();
        let launchable = is_launchable_file(&path, &ext);
        out.push(GameFileEntry {
            path: path.to_string_lossy().into_owned(),
            relative_path: rel,
            name: name.to_string(),
            ext,
            size_bytes: meta.len(),
            launchable,
        });
    }
    for sub in subdirs {
        if out.len() >= MAX_FILES {
            break;
        }
        collect_game_files_recursive(root, &sub, depth + 1, out);
    }
}

#[tauri::command]
pub async fn mooncellar_list_game_files(dir: String) -> Result<Vec<GameFileEntry>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let root = PathBuf::from(dir.trim());
        if !root.is_dir() {
            return Ok(Vec::new());
        }
        let mut files = Vec::new();
        collect_game_files_recursive(&root, &root, 0, &mut files);
        files.sort_by(|a, b| {
            b.launchable
                .cmp(&a.launchable)
                .then_with(|| {
                    let da = a.relative_path.matches('/').count();
                    let db = b.relative_path.matches('/').count();
                    da.cmp(&db)
                })
                .then_with(|| b.size_bytes.cmp(&a.size_bytes))
                .then_with(|| a.relative_path.to_lowercase().cmp(&b.relative_path.to_lowercase()))
        });
        Ok(files)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_hub() -> (PathBuf, HubPaths) {
        let base = std::env::temp_dir().join(format!(
            "mch-delete-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let home = base.join("home");
        let root = base.join("root");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&root).unwrap();
        let paths = HubPaths::detect_with(home, Some(root));
        std::fs::create_dir_all(paths.downloads_dir()).unwrap();
        (base, paths)
    }

    #[test]
    fn validate_deletable_allows_game_subdir_under_downloads() {
        let (base, paths) = temp_hub();
        let game_dir = paths.downloads_dir().join("celeste");
        std::fs::create_dir_all(&game_dir).unwrap();
        let cfg = MoonCellarConfig::default();

        let res = validate_deletable_download_path(
            &paths,
            &cfg,
            game_dir.to_str().unwrap(),
            true,
        );
        assert!(res.is_ok(), "expected ok, got: {res:?}");
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn validate_deletable_rejects_roots_and_outside_dirs() {
        let (base, paths) = temp_hub();
        let cfg = MoonCellarConfig::default();

        // Reject downloads_dir itself
        assert!(validate_deletable_download_path(
            &paths,
            &cfg,
            paths.downloads_dir().to_str().unwrap(),
            false,
        )
        .is_err());

        // Reject home dir and direct child of home dir
        let top_user = paths.home().join("Downloads");
        std::fs::create_dir_all(&top_user).unwrap();
        assert!(validate_deletable_download_path(
            &paths,
            &cfg,
            paths.home().to_str().unwrap(),
            false,
        )
        .is_err());
        assert!(validate_deletable_download_path(
            &paths,
            &cfg,
            top_user.to_str().unwrap(),
            false,
        )
        .is_err());

        // Reject arbitrary dir outside downloads root when require_under_download_root = true
        let outside = base.join("other/game");
        std::fs::create_dir_all(&outside).unwrap();
        assert!(validate_deletable_download_path(
            &paths,
            &cfg,
            outside.to_str().unwrap(),
            true,
        )
        .is_err());

        let _ = std::fs::remove_dir_all(base);
    }
}
