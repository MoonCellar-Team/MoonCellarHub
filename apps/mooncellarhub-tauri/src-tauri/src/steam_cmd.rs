//! Tauri IPC commands for Steam library browsing, install/uninstall URIs,
//! and creating `type: "steam"` launchers with automatic MoonCellar linking.

use crate::tray;
use mooncellarhub_core::model::{Launcher, LauncherInfo};
use mooncellarhub_core::mooncellar::{self, MoonCellarClient, MoonCellarGame};
use mooncellarhub_core::steam::{self, SteamLibraryGame, SteamLibrarySnapshot};
use mooncellarhub_core::{detect, launcher_ops, store, HubPaths};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use tauri::{AppHandle, Emitter};

static FALLBACK_MC_MATCH_CACHE: OnceLock<Mutex<HashMap<(u64, bool), Option<MoonCellarGame>>>> =
    OnceLock::new();

/// Looks up a locally installed Steam game in MoonCellar's catalogue when it isn't
/// present in `POST /steam/library` (e.g. Steam Family Sharing, newly purchased before
/// nightly sync, or unlinked Steam account). Only accepts candidates whose Steam AppID
/// matches `app_id` exactly.
fn lookup_mooncellar_by_steam_app(
    client: &MoonCellarClient,
    adult_consent: bool,
    app_id: u64,
    name: &str,
) -> Option<MoonCellarGame> {
    let cache = FALLBACK_MC_MATCH_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let key = (app_id, adult_consent);
    if let Ok(guard) = cache.lock() {
        if let Some(hit) = guard.get(&key) {
            return hit.clone();
        }
    }

    let query = name.trim();
    if query.is_empty() {
        return None;
    }

    let found = client
        .search_games(query, 1, 8)
        .ok()
        .and_then(|res| {
            let lower_name = query.to_lowercase();
            let matching: Vec<MoonCellarGame> = res
                .results
                .into_iter()
                .filter(|g| g.steam_app_id == Some(app_id))
                .collect();
            matching
                .iter()
                .find(|g| g.name.trim().to_lowercase() == lower_name)
                .cloned()
                .or_else(|| matching.into_iter().next())
        });

    if let Ok(mut guard) = cache.lock() {
        guard.insert(key, found.clone());
    }
    found
}

fn paths_or_err() -> Result<HubPaths, String> {
    let paths = HubPaths::detect();
    mooncellarhub_core::init::ensure_layout(&paths).map_err(|e| e.to_string())?;
    Ok(paths)
}

#[tauri::command]
pub async fn steam_get_library() -> Result<SteamLibrarySnapshot, String> {
    tauri::async_runtime::spawn_blocking(load_steam_library_snapshot)
        .await
        .map_err(|e| e.to_string())?
}

fn load_steam_library_snapshot() -> Result<SteamLibrarySnapshot, String> {
    let paths = paths_or_err()?;
    let tools = detect::scan_tools();
    let is_flatpak = paths.is_flatpak_steam();
    let steam_available = tools.steam || !paths.steam_install_path().is_empty();

    let manifests = steam::scan_steam_manifests(&paths);
    let local_playtime = steam::read_local_playtime(&paths);

    let mc_cfg = mooncellar::load_config(&paths).unwrap_or_default();
    let mc_client = MoonCellarClient::from_config(&mc_cfg);
    let mut mc_steam_entries = Vec::new();
    let mut mooncellar_linked = false;
    let mut mc_games_by_id: HashMap<String, MoonCellarGame> = HashMap::new();

    if let Some(account) = mc_cfg.account.as_ref().filter(|a| !a.user_name.trim().is_empty()) {
        if let Ok(entries) = mc_client.get_steam_library(&account.user_name) {
            if !entries.is_empty() {
                mooncellar_linked = true;
                let game_ids: Vec<String> = entries
                    .iter()
                    .map(|e| e.game_id.clone())
                    .collect::<HashSet<_>>()
                    .into_iter()
                    .collect();
                for chunk in game_ids.chunks(50) {
                    if let Ok(fetched) = mc_client.get_games_by_ids(chunk, None) {
                        for g in fetched {
                            mc_games_by_id.insert(g.id.clone(), g);
                        }
                    }
                }
                mc_steam_entries = entries;
            }
        }
    }

    let mut manifests_by_app: HashMap<u64, steam::SteamManifestInfo> = manifests
        .into_iter()
        .map(|m| (m.app_id, m))
        .collect();

    let mut games: Vec<SteamLibraryGame> = Vec::new();
    let mut seen_apps: HashSet<u64> = HashSet::new();

    // 1. Add all games from the MoonCellar-linked Steam library, merged with local manifest data.
    for entry in mc_steam_entries {
        if !seen_apps.insert(entry.app_id) {
            continue;
        }
        let manifest = manifests_by_app.remove(&entry.app_id);
        let local_pt = local_playtime.get(&entry.app_id);
        let mc_game = mc_games_by_id.get(&entry.game_id);

        let name = mc_game
            .map(|g| g.name.clone())
            .or_else(|| manifest.as_ref().map(|m| m.name.clone()))
            .unwrap_or_else(|| format!("Steam App {}", entry.app_id));

        let installed = manifest.as_ref().map(|m| m.is_installed()).unwrap_or(false);
        let install_path = manifest
            .as_ref()
            .filter(|m| !m.install_path.is_empty())
            .map(|m| m.install_path.clone());
        let size_on_disk = manifest.as_ref().map(|m| m.size_on_disk).unwrap_or(0);
        let is_proton = manifest.as_ref().map(|m| m.is_proton).unwrap_or(false);
        let state_flags = manifest.as_ref().map(|m| m.state_flags).unwrap_or(0);
        let playtime_minutes = entry
            .playtime
            .max(local_pt.map(|p| p.playtime_minutes).unwrap_or(0));
        let last_played = entry
            .last_played
            .max(local_pt.map(|p| p.last_played).unwrap_or(0))
            .max(manifest.as_ref().map(|m| m.last_played).unwrap_or(0));

        let cover = mc_game
            .and_then(|g| g.cover.clone())
            .or_else(|| Some(steam::steam_cover_url(entry.app_id)));
        let banner_image = mc_game
            .and_then(|g| g.banner_image.clone().or_else(|| g.background_image.clone()))
            .or_else(|| Some(steam::steam_hero_url(entry.app_id)));

        games.push(SteamLibraryGame {
            app_id: entry.app_id,
            name,
            installed,
            install_path,
            size_on_disk,
            is_proton,
            state_flags,
            playtime_minutes,
            last_played,
            unlocked_achievements: entry.unlocked,
            total_achievements: entry.total,
            mastered_at: entry.mastered_at,
            mooncellar_id: Some(entry.game_id.clone()),
            mooncellar_slug: mc_game.map(|g| g.slug.clone()),
            mooncellar_name: mc_game.map(|g| g.name.clone()),
            cover,
            banner_image,
            summary: mc_game.and_then(|g| g.summary.clone()),
            release_year: mc_game.and_then(|g| g.release_year),
            genres: mc_game.map(|g| g.genres.clone()).unwrap_or_default(),
            rating: mc_game.and_then(|g| g.rating.or(g.average_rating)),
        });
    }

    // 2. Add any remaining locally installed/downloading Steam apps not in MoonCellar's Steam library.
    for (app_id, manifest) in manifests_by_app {
        if !seen_apps.insert(app_id) {
            continue;
        }
        let local_pt = local_playtime.get(&app_id);
        let playtime_minutes = local_pt.map(|p| p.playtime_minutes).unwrap_or(0);
        let last_played = local_pt
            .map(|p| p.last_played)
            .unwrap_or(0)
            .max(manifest.last_played);
        let mc_game = lookup_mooncellar_by_steam_app(
            &mc_client,
            mc_cfg.adult_consent,
            app_id,
            &manifest.name,
        );
        let cover = mc_game
            .as_ref()
            .and_then(|g| g.cover.clone())
            .or_else(|| Some(steam::steam_cover_url(app_id)));
        let banner_image = mc_game
            .as_ref()
            .and_then(|g| g.banner_image.clone().or_else(|| g.background_image.clone()))
            .or_else(|| Some(steam::steam_hero_url(app_id)));

        games.push(SteamLibraryGame {
            app_id,
            name: mc_game
                .as_ref()
                .map(|g| g.name.clone())
                .unwrap_or_else(|| manifest.name.clone()),
            installed: manifest.is_installed(),
            install_path: if manifest.install_path.is_empty() {
                None
            } else {
                Some(manifest.install_path.clone())
            },
            size_on_disk: manifest.size_on_disk,
            is_proton: manifest.is_proton,
            state_flags: manifest.state_flags,
            playtime_minutes,
            last_played,
            unlocked_achievements: None,
            total_achievements: None,
            mastered_at: None,
            mooncellar_id: mc_game.as_ref().map(|g| g.id.clone()),
            mooncellar_slug: mc_game.as_ref().map(|g| g.slug.clone()),
            mooncellar_name: mc_game.as_ref().map(|g| g.name.clone()),
            cover,
            banner_image,
            summary: mc_game.as_ref().and_then(|g| g.summary.clone()),
            release_year: mc_game.as_ref().and_then(|g| g.release_year),
            genres: mc_game
                .as_ref()
                .map(|g| g.genres.clone())
                .unwrap_or_default(),
            rating: mc_game
                .as_ref()
                .and_then(|g| g.rating.or(g.average_rating)),
        });
    }

    games.sort_by(|a, b| {
        b.installed
            .cmp(&a.installed)
            .then_with(|| b.last_played.cmp(&a.last_played))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    Ok(SteamLibrarySnapshot {
        steam_available,
        is_flatpak,
        mooncellar_linked,
        games,
    })
}

#[tauri::command]
pub async fn steam_install_game(app_id: u64) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        steam::open_steam_uri(&paths, &format!("steam://install/{app_id}"))
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn steam_uninstall_game(app_id: u64) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        steam::open_steam_uri(&paths, &format!("steam://uninstall/{app_id}"))
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn steam_validate_game(app_id: u64) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        steam::open_steam_uri(&paths, &format!("steam://validate/{app_id}"))
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn steam_open_downloads() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        steam::open_steam_uri(&paths, "steam://open/downloads").map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn steam_open_client() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        steam::open_steam_uri(&paths, "steam://open/games").map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn steam_create_launcher(
    app: AppHandle,
    app_id: u64,
    name: String,
    mooncellar_id: Option<String>,
    mooncellar_slug: Option<String>,
    mooncellar_name: Option<String>,
    playtime_minutes: Option<u64>,
) -> Result<String, String> {
    let app_for_task = app.clone();
    let created_name = tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let clean_name = name.trim().to_string();
        if clean_name.is_empty() {
            return Err("Launcher name is empty".to_string());
        }

        let mut launchers = store::load_launchers(&paths).map_err(|e| e.to_string())?;
        let app_id_str = app_id.to_string();

        // Check if a steam launcher for this appId already exists.
        if let Some(existing) = launchers
            .iter()
            .find(|l| l.info.kind == "steam" && l.info.id.as_deref() == Some(app_id_str.as_str()))
        {
            return Ok(existing.name.clone());
        }

        // Resolve unique launcher name if another launcher already uses this name.
        let mut final_name = clean_name.clone();
        if launchers.iter().any(|l| l.name == final_name) {
            final_name = format!("{clean_name} (Steam)");
        }

        let mut info = LauncherInfo::new("steam");
        info.id = Some(app_id_str);
        info.category = Some("Games".to_string());
        info.mooncellar_id = mooncellar_id.filter(|s| !s.trim().is_empty());
        info.mooncellar_slug = mooncellar_slug.filter(|s| !s.trim().is_empty());
        info.mooncellar_name = mooncellar_name.filter(|s| !s.trim().is_empty());

        let launcher = Launcher {
            name: final_name.clone(),
            info: info.clone(),
            settings: Vec::new(),
        };
        launchers.push(launcher);
        store::sort_launchers(&mut launchers);
        store::save_launchers(&paths, &launchers).map_err(|e| e.to_string())?;

        // Seed launcher playtime from Steam if available and launcher has 0 recorded playtime.
        let local_mins = steam::read_local_playtime(&paths)
            .get(&app_id)
            .map(|p| p.playtime_minutes)
            .unwrap_or(0);
        let seed_mins = playtime_minutes.unwrap_or(0).max(local_mins);
        if seed_mins > 0 {
            let mut cfg = store::load_app_config(&paths).unwrap_or_default();
            if cfg.playtime_for(&final_name) == 0 {
                cfg.add_playtime(&final_name, seed_mins.saturating_mul(60));
                let _ = store::save_app_config(&paths, &cfg);
            }
        }

        // Sync artwork in the background so launcher creation feels instant.
        let paths_art = paths.clone();
        let art_name = final_name.clone();
        let mc_slug_or_id = info
            .mooncellar_slug
            .clone()
            .or_else(|| info.mooncellar_id.clone());
        let app_art = app_for_task.clone();
        std::thread::spawn(move || {
            let mut synced = false;
            if let Some(lookup) = mc_slug_or_id {
                let mc_cfg = mooncellar::load_config(&paths_art).unwrap_or_default();
                let client = MoonCellarClient::from_config(&mc_cfg);
                if let Ok(game) = client.resolve_game(&lookup) {
                    if mooncellar::sync_artwork_from_mooncellar(
                        &paths_art,
                        &art_name,
                        &game,
                        None,
                        false,
                        true,
                    )
                    .is_ok()
                    {
                        synced = true;
                    }
                }
            }
            if !synced {
                // Fallback: download Steam library poster directly.
                let poster_url = steam::steam_cover_url(app_id);
                let _ = launcher_ops::save_artwork_from_url(
                    &paths_art,
                    &art_name,
                    launcher_ops::ArtworkKind::Poster,
                    &poster_url,
                );
                let hero_url = steam::steam_hero_url(app_id);
                let _ = launcher_ops::save_artwork_from_url(
                    &paths_art,
                    &art_name,
                    launcher_ops::ArtworkKind::Hero,
                    &hero_url,
                );
            }
            let _ = app_art.emit("mooncellarhub-state-changed", "launchers");
        });

        Ok(final_name)
    })
    .await
    .map_err(|e| e.to_string())??;

    tray::refresh_menu(&app, crate::load_launcher_names());
    let _ = app.emit("mooncellarhub-state-changed", "launchers");
    Ok(created_name)
}
