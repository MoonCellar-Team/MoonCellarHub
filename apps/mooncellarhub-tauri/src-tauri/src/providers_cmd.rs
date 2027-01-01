//! Tauri commands for per-site authentication / cookies and user-configured
//! live download providers (XenForo forums and JSON torrent APIs).

use crate::download_manager::{DownloadManager, DownloadTask, StartDownloadParams};
use crate::paths_or_err;
use mooncellarhub_core::http;
use mooncellarhub_core::http_index;
use mooncellarhub_core::internet_archive::{self, IaItemMetadata, IaSearchItem};
use mooncellarhub_core::mooncellar;
use mooncellarhub_core::site_auth::{
    self, BrowserCookieImportResult, SiteAuthEntry, SiteAuthStore, SiteAuthTestResult,
};
use mooncellarhub_core::sources::SourceKind;
use mooncellarhub_core::torrent_api::{self, TorrentApiItem};
use mooncellarhub_core::xenforo::{self, ForumResolvedLink, ForumSearchItem, ForumThreadBuilds};
use serde::Serialize;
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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteAuthImportResult {
    pub store: SiteAuthStore,
    pub imported: usize,
    pub skipped: usize,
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
pub async fn site_auth_import_entries(
    entries: Vec<SiteAuthEntry>,
    overwrite: Option<bool>,
) -> Result<SiteAuthImportResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let (store, imported, skipped) =
            site_auth::import_entries(&paths, entries, overwrite.unwrap_or(true))
                .map_err(|e| e.to_string())?;
        Ok(SiteAuthImportResult {
            store,
            imported,
            skipped,
        })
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
        let cfg = mooncellar::load_config(&paths).unwrap_or_default();

        let matched_source = cfg
            .sources
            .iter()
            .find(|s| site_auth::normalize_domain(&s.location) == norm);

        let result = match matched_source.map(|s| (s.kind, s.location.as_str())) {
            Some((SourceKind::Xenforo, base_url)) => xenforo::test_auth(&paths, base_url),
            Some((SourceKind::TorrentApi, base_url)) => torrent_api::test_auth(&paths, base_url),
            Some((SourceKind::InternetArchive, _)) => internet_archive::test_auth(&paths),
            Some((SourceKind::HttpIndex, base_url)) => http_index::test_auth(&paths, base_url),
            _ => {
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
pub async fn xenforo_search(
    base_url: String,
    query: String,
    refresh: Option<bool>,
) -> Result<Vec<ForumSearchItem>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        xenforo::search(&paths, &base_url, &query, refresh.unwrap_or(false))
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn xenforo_thread_builds(
    base_url: String,
    thread_url_or_id: String,
) -> Result<ForumThreadBuilds, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        xenforo::fetch_thread_builds(&paths, &base_url, &thread_url_or_id)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn xenforo_resolve_masked(
    base_url: String,
    masked_url: String,
) -> Result<ForumResolvedLink, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        xenforo::resolve_masked_link(&paths, &base_url, &masked_url).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn xenforo_start_download(
    app: AppHandle,
    base_url: String,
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
        let base_url = base_url.clone();
        let mirror_url = mirror_url.clone();
        move || {
            let paths = paths_or_err()?;
            xenforo::resolve_masked_link(&paths, &base_url, &mirror_url)
                .map_err(|e| e.to_string())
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
            "forum-game".to_string()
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
            speed_limit_kbps: cfg.effective_download_speed_limit_kbps(),
            executable_hint: None,
            headers: BTreeMap::new(),
            archive_password,
        },
    )
}

#[tauri::command]
pub async fn torrent_api_search(
    base_url: String,
    query: String,
    refresh: Option<bool>,
) -> Result<Vec<TorrentApiItem>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        torrent_api::search(&paths, &base_url, &query, refresh.unwrap_or(false))
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn torrent_api_start_download(
    app: AppHandle,
    base_url: String,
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
            format!("torrent-{}", torrent_id)
        } else {
            safe_slug
        })
    };

    let torrent_path = tauri::async_runtime::spawn_blocking({
        let paths = paths.clone();
        let target_dir = target_dir.clone();
        move || {
            torrent_api::fetch_torrent_file(&paths, &base_url, torrent_id, &target_dir)
                .map_err(|e| e.to_string())
        }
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
            speed_limit_kbps: cfg.effective_download_speed_limit_kbps(),
            executable_hint: None,
            headers: BTreeMap::new(),
            archive_password: None,
        },
    )
}

#[tauri::command]
pub async fn internet_archive_search(
    location: String,
    query: String,
    refresh: Option<bool>,
) -> Result<Vec<IaSearchItem>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        internet_archive::search_collection(&paths, &location, &query, refresh.unwrap_or(false))
            .map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn internet_archive_item_files(
    identifier: String,
    refresh: Option<bool>,
) -> Result<IaItemMetadata, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        internet_archive::fetch_item_metadata(&paths, &identifier, refresh.unwrap_or(false))
            .map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn internet_archive_start_download(
    app: AppHandle,
    game_id: Option<String>,
    game_slug: String,
    game_name: String,
    game_cover: Option<String>,
    release_title: String,
    file_url: String,
    dest_dir: Option<String>,
) -> Result<DownloadTask, String> {
    if !internet_archive::is_archive_org_url(&file_url) {
        return Err("Internet Archive download URL must point to archive.org".to_string());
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
            "archive-game".to_string()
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
            uri: file_url,
            target_dir,
            torrent_handler: cfg.torrent_handler,
            speed_limit_kbps: cfg.effective_download_speed_limit_kbps(),
            executable_hint: None,
            headers: BTreeMap::new(),
            archive_password: None,
        },
    )
}
