//! Tauri commands for per-site authentication / cookies, F95Zone live search & downloads,
//! RPDL torrent search & downloads, and optional built-in WebView sign-in.

use crate::download_manager::{DownloadManager, DownloadTask, StartDownloadParams};
use crate::paths_or_err;
use mooncellarhub_core::f95::{self, F95ResolvedLink, F95SearchItem, F95ThreadBuilds};
use mooncellarhub_core::http;
use mooncellarhub_core::mooncellar;
use mooncellarhub_core::rpdl::{self, RpdlTorrent};
use mooncellarhub_core::site_auth::{
    self, BrowserCookieImportResult, SiteAuthEntry, SiteAuthStore, SiteAuthTestResult,
};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[tauri::command]
pub async fn site_auth_get() -> Result<SiteAuthStore, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let paths = paths_or_err()?;
        Ok(site_auth::load_store(&paths))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn site_auth_upsert(entry: SiteAuthEntry) -> Result<SiteAuthStore, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        site_auth::upsert_entry(&paths, entry).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn site_auth_remove(domain: String) -> Result<SiteAuthStore, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        site_auth::remove_entry(&paths, &domain).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn site_auth_test(domain: String) -> Result<SiteAuthTestResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let norm = site_auth::normalize_domain(&domain);
        let result = if norm == f95::F95_DOMAIN {
            f95::test_auth(&paths)
        } else if norm == rpdl::RPDL_DOMAIN {
            rpdl::test_auth(&paths)
        } else {
            let store = site_auth::load_store(&paths);
            let test_url = format!("https://{}/", norm);
            let headers = site_auth::headers_for_url(&store, &test_url);
            match http::request_with_map("GET", &test_url, None, &headers, 20, true) {
                Ok(resp) if resp.status < 400 => SiteAuthTestResult {
                    domain: norm.clone(),
                    ok: true,
                    status: "ok".to_string(),
                    message: format!("HTTP {} from {}", resp.status, norm),
                },
                Ok(resp) => SiteAuthTestResult {
                    domain: norm.clone(),
                    ok: false,
                    status: format!("http_{}", resp.status),
                    message: format!("{} returned HTTP {}", norm, resp.status),
                },
                Err(e) => SiteAuthTestResult {
                    domain: norm.clone(),
                    ok: false,
                    status: "network_error".to_string(),
                    message: e.to_string(),
                },
            }
        };

        let mut store = site_auth::load_store(&paths);
        if let Some(entry) = store.sites.get_mut(&norm) {
            entry.last_verified_unix = Some(unix_now());
            entry.last_status = Some(result.status.clone());
            let _ = site_auth::save_store(&paths, &store);
        }

        Ok(result)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Imports cookies for `domain` from a locally installed browser (Firefox/Zen/LibreWolf/Floorp/Chrome/Chromium/Brave/Vivaldi/Edge).
#[tauri::command]
pub async fn site_auth_import_from_browser(
    domain: String,
    browser: Option<String>,
) -> Result<BrowserCookieImportResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        site_auth::import_cookies_from_browser(&paths, &domain, browser.as_deref())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn f95_search(query: String, refresh: Option<bool>) -> Result<Vec<F95SearchItem>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        f95::search(&paths, &query, refresh.unwrap_or(false)).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn f95_thread_builds(thread_url_or_id: String) -> Result<F95ThreadBuilds, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        f95::fetch_thread_builds(&paths, &thread_url_or_id).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn f95_resolve_masked(masked_url: String) -> Result<F95ResolvedLink, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        f95::resolve_masked_link(&paths, &masked_url).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn f95_start_download(
    app: AppHandle,
    game_id: Option<String>,
    game_slug: String,
    game_name: String,
    game_cover: Option<String>,
    release_title: String,
    mirror_url: String,
    archive_password: Option<String>,
    dest_dir: Option<String>,
) -> Result<DownloadTask, String> {
    let resolved = tauri::async_runtime::spawn_blocking({
        let mirror_url = mirror_url.clone();
        move || {
            let paths = paths_or_err()?;
            f95::resolve_masked_link(&paths, &mirror_url).map_err(|e| e.to_string())
        }
    })
    .await
    .map_err(|e| e.to_string())??;

    if resolved.requires_browser || !resolved.in_app_supported {
        return Err(resolved.message.unwrap_or_else(|| {
            format!(
                "Host '{}' is not supported for direct in-app download. Open {} in your browser instead.",
                resolved.host, resolved.url
            )
        }));
    }

    let paths = paths_or_err()?;
    let cfg = mooncellar::load_config(&paths).unwrap_or_default();
    let target_dir = if let Some(d) = dest_dir.filter(|s| !s.trim().is_empty()) {
        PathBuf::from(d)
    } else {
        let base_dir = cfg
            .default_download_dir
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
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
        base_dir.join(if safe_slug.is_empty() {
            "f95-game".to_string()
        } else {
            safe_slug
        })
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
            uri: resolved.url,
            target_dir,
            torrent_handler: cfg.torrent_handler,
            executable_hint: None,
            headers: BTreeMap::new(),
            archive_password,
        },
    )
}

#[tauri::command]
pub async fn rpdl_search(query: String, refresh: Option<bool>) -> Result<Vec<RpdlTorrent>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        rpdl::search(&paths, &query, refresh.unwrap_or(false)).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn rpdl_start_download(
    app: AppHandle,
    game_id: Option<String>,
    game_slug: String,
    game_name: String,
    game_cover: Option<String>,
    release_title: String,
    torrent_id: u64,
    dest_dir: Option<String>,
) -> Result<DownloadTask, String> {
    let paths = paths_or_err()?;
    let cfg = mooncellar::load_config(&paths).unwrap_or_default();
    let target_dir = if let Some(d) = dest_dir.filter(|s| !s.trim().is_empty()) {
        PathBuf::from(d)
    } else {
        let base_dir = cfg
            .default_download_dir
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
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
        base_dir.join(if safe_slug.is_empty() {
            format!("rpdl-{}", torrent_id)
        } else {
            safe_slug
        })
    };

    let torrent_path = tauri::async_runtime::spawn_blocking({
        let paths = paths.clone();
        let target_dir = target_dir.clone();
        move || rpdl::fetch_torrent_file(&paths, torrent_id, &target_dir).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;

    let mgr = app.state::<DownloadManager>();
    mgr.start(
        app.clone(),
        StartDownloadParams {
            game_id,
            game_slug,
            game_name,
            game_cover,
            release_title,
            uri: torrent_path.to_string_lossy().into_owned(),
            target_dir,
            torrent_handler: cfg.torrent_handler,
            executable_hint: None,
            headers: BTreeMap::new(),
            archive_password: None,
        },
    )
}
