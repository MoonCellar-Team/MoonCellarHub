//! Tauri IPC commands for Steam library browsing, install/uninstall URIs,
//! and creating `type: "steam"` launchers with automatic MoonCellar linking.

use crate::tray;
use mooncellarhub_core::model::{Launcher, LauncherInfo};
use mooncellarhub_core::mooncellar::{
    self, MoonCellarClient, MoonCellarGame, MoonCellarSteamEntry,
};
use mooncellarhub_core::steam::{self, SteamLibraryGame, SteamLibrarySnapshot};
use mooncellarhub_core::{launcher_ops, shell, store, HubPaths};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};

const STEAM_MC_MEM_TTL_SECS: u64 = 300;
const STEAM_MC_DISK_TTL_SECS: u64 = 900;
const STEAM_MC_FETCH_WORKERS: usize = 6;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct SteamCacheKey {
    api_base_url: String,
    user_name: String,
    adult_consent: bool,
}

#[derive(Debug, Clone)]
struct CachedSteamMoonCellar {
    fetched_at: Instant,
    entries: Vec<MoonCellarSteamEntry>,
    games_by_id: HashMap<String, MoonCellarGame>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DiskSteamMoonCellarCache {
    api_base_url: String,
    user_name: String,
    adult_consent: bool,
    saved_at: u64,
    entries: Vec<MoonCellarSteamEntry>,
    games_by_id: HashMap<String, MoonCellarGame>,
}

static STEAM_MC_CACHE: OnceLock<Mutex<HashMap<SteamCacheKey, CachedSteamMoonCellar>>> =
    OnceLock::new();

static FALLBACK_MC_MATCH_CACHE: OnceLock<Mutex<HashMap<(u64, bool), Option<MoonCellarGame>>>> =
    OnceLock::new();

fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn steam_cache_file(paths: &HubPaths) -> PathBuf {
    paths.providers_cache_dir().join("steam_library_cache.json")
}

fn load_cached_steam_mc(
    paths: &HubPaths,
    key: &SteamCacheKey,
) -> Option<(Vec<MoonCellarSteamEntry>, HashMap<String, MoonCellarGame>)> {
    let cache = STEAM_MC_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(hit) = guard.get(key) {
            if hit.fetched_at.elapsed() <= Duration::from_secs(STEAM_MC_MEM_TTL_SECS) {
                return Some((hit.entries.clone(), hit.games_by_id.clone()));
            }
        }
    }

    let disk_path = steam_cache_file(paths);
    let text = std::fs::read_to_string(&disk_path).ok()?;
    let disk: DiskSteamMoonCellarCache = serde_json::from_str(&text).ok()?;
    if disk.api_base_url != key.api_base_url
        || disk.user_name != key.user_name
        || disk.adult_consent != key.adult_consent
    {
        return None;
    }
    let age = unix_now_secs().saturating_sub(disk.saved_at);
    if age > STEAM_MC_DISK_TTL_SECS {
        return None;
    }

    if let Ok(mut guard) = cache.lock() {
        guard.insert(
            key.clone(),
            CachedSteamMoonCellar {
                fetched_at: Instant::now(),
                entries: disk.entries.clone(),
                games_by_id: disk.games_by_id.clone(),
            },
        );
    }
    Some((disk.entries, disk.games_by_id))
}

fn save_cached_steam_mc(
    paths: &HubPaths,
    key: &SteamCacheKey,
    entries: &[MoonCellarSteamEntry],
    games_by_id: &HashMap<String, MoonCellarGame>,
) {
    let cache = STEAM_MC_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut guard) = cache.lock() {
        guard.insert(
            key.clone(),
            CachedSteamMoonCellar {
                fetched_at: Instant::now(),
                entries: entries.to_vec(),
                games_by_id: games_by_id.clone(),
            },
        );
    }

    let disk = DiskSteamMoonCellarCache {
        api_base_url: key.api_base_url.clone(),
        user_name: key.user_name.clone(),
        adult_consent: key.adult_consent,
        saved_at: unix_now_secs(),
        entries: entries.to_vec(),
        games_by_id: games_by_id.clone(),
    };
    let disk_path = steam_cache_file(paths);
    if let Some(parent) = disk_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(payload) = serde_json::to_string(&disk) {
        let _ = std::fs::write(&disk_path, payload);
    }
}

/// Fetches `MoonCellarGame` metadata for `game_ids` in parallel chunks of 50.
fn fetch_games_by_ids_parallel(
    mc_client: &MoonCellarClient,
    game_ids: &[String],
) -> HashMap<String, MoonCellarGame> {
    if game_ids.is_empty() {
        return HashMap::new();
    }
    let chunks: Vec<&[String]> = game_ids.chunks(50).collect();
    let worker_count = chunks.len().min(STEAM_MC_FETCH_WORKERS);
    let next_idx = AtomicUsize::new(0);
    let out: Mutex<HashMap<String, MoonCellarGame>> =
        Mutex::new(HashMap::with_capacity(game_ids.len()));

    std::thread::scope(|s| {
        for _ in 0..worker_count {
            s.spawn(|| loop {
                let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                let Some(chunk) = chunks.get(idx) else {
                    break;
                };
                if let Ok(fetched) = mc_client.get_games_by_ids(chunk, None) {
                    if let Ok(mut guard) = out.lock() {
                        for g in fetched {
                            guard.insert(g.id.clone(), g);
                        }
                    }
                }
            });
        }
    });

    out.into_inner().unwrap_or_default()
}

/// Resolves unmatched local Steam apps against MoonCellar's catalogue in parallel.
fn lookup_unmatched_local_apps_parallel(
    mc_client: &MoonCellarClient,
    adult_consent: bool,
    items: &[(u64, String)],
) -> HashMap<u64, Option<MoonCellarGame>> {
    if items.is_empty() {
        return HashMap::new();
    }
    let worker_count = items.len().min(STEAM_MC_FETCH_WORKERS);
    let next_idx = AtomicUsize::new(0);
    let out: Mutex<HashMap<u64, Option<MoonCellarGame>>> =
        Mutex::new(HashMap::with_capacity(items.len()));

    std::thread::scope(|s| {
        for _ in 0..worker_count {
            s.spawn(|| loop {
                let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                let Some((app_id, name)) = items.get(idx) else {
                    break;
                };
                let found = lookup_mooncellar_by_steam_app(mc_client, adult_consent, *app_id, name);
                if let Ok(mut guard) = out.lock() {
                    guard.insert(*app_id, found);
                }
            });
        }
    });

    out.into_inner().unwrap_or_default()
}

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
pub async fn steam_get_library(force_refresh: Option<bool>) -> Result<SteamLibrarySnapshot, String> {
    let force = force_refresh.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || load_steam_library_snapshot(force))
        .await
        .map_err(|e| e.to_string())?
}

fn load_steam_library_snapshot(force_refresh: bool) -> Result<SteamLibrarySnapshot, String> {
    let paths = paths_or_err()?;
    let is_flatpak = paths.is_flatpak_steam();
    let steam_available =
        !paths.steam_install_path().is_empty() || shell::which("steam").is_some();

    let mc_cfg = mooncellar::load_config(&paths).unwrap_or_default();
    let mc_client = MoonCellarClient::from_config(&mc_cfg);
    let account_user = mc_cfg
        .account
        .as_ref()
        .map(|a| a.user_name.trim().to_string())
        .filter(|s| !s.is_empty());

    if force_refresh {
        if let Some(cache) = FALLBACK_MC_MATCH_CACHE.get() {
            if let Ok(mut guard) = cache.lock() {
                guard.clear();
            }
        }
    }

    let cache_key = account_user.as_ref().map(|user_name| SteamCacheKey {
        api_base_url: mc_cfg.normalized_api_url(),
        user_name: user_name.clone(),
        adult_consent: mc_cfg.adult_consent,
    });

    let mut mc_steam_entries = Vec::new();
    let mut mooncellar_linked = false;
    let mut mc_games_by_id: HashMap<String, MoonCellarGame> = HashMap::new();

    let cached_hit = if !force_refresh {
        cache_key
            .as_ref()
            .and_then(|key| load_cached_steam_mc(&paths, key))
    } else {
        None
    };

    let (manifests, local_playtime) = if let Some((entries, games_by_id)) = cached_hit {
        if !entries.is_empty() {
            mooncellar_linked = true;
            mc_steam_entries = entries;
            mc_games_by_id = games_by_id;
        }
        let manifests = steam::scan_steam_manifests(&paths);
        let local_playtime = steam::read_local_playtime(&paths);
        (manifests, local_playtime)
    } else {
        // Overlap local disk scanning with MoonCellar Steam library + platforms pre-warm.
        let (manifests, local_playtime, fetched_entries) = std::thread::scope(|s| {
            let local_handle = s.spawn(|| {
                let m = steam::scan_steam_manifests(&paths);
                let p = steam::read_local_playtime(&paths);
                (m, p)
            });
            let platforms_handle = s.spawn(|| {
                let _ = mc_client.platform_names_map();
            });
            let entries = account_user
                .as_deref()
                .and_then(|user| mc_client.get_steam_library(user).ok())
                .unwrap_or_default();
            let _ = platforms_handle.join();
            let (m, p) = local_handle.join().unwrap_or_default();
            (m, p, entries)
        });

        if !fetched_entries.is_empty() {
            mooncellar_linked = true;
            let game_ids: Vec<String> = fetched_entries
                .iter()
                .map(|e| e.game_id.clone())
                .collect::<HashSet<_>>()
                .into_iter()
                .collect();
            mc_games_by_id = fetch_games_by_ids_parallel(&mc_client, &game_ids);
            mc_steam_entries = fetched_entries;
            if let Some(key) = cache_key.as_ref() {
                save_cached_steam_mc(&paths, key, &mc_steam_entries, &mc_games_by_id);
            }
        }
        (manifests, local_playtime)
    };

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
    let unmatched_queries: Vec<(u64, String)> = manifests_by_app
        .iter()
        .filter(|(app_id, _)| !seen_apps.contains(app_id))
        .map(|(app_id, manifest)| (*app_id, manifest.name.clone()))
        .collect();
    let mut fallback_matches =
        lookup_unmatched_local_apps_parallel(&mc_client, mc_cfg.adult_consent, &unmatched_queries);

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
        let mc_game = fallback_matches.remove(&app_id).flatten();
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
