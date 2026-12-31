use crate::{paths_or_err, tr, LauncherArtworkDto};
use mooncellarhub_core::launcher_ops::ArtworkKind;
use mooncellarhub_core::{launcher_ops, sgdb, HubPaths};
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ArtworkUpdateDto {
    pub(crate) artwork: LauncherArtworkDto,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) icon_data_url: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SgdbDownloadAllResultDto {
    pub(crate) artwork: LauncherArtworkDto,
    pub(crate) downloaded: Vec<ArtworkKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) icon_data_url: Option<String>,
}

fn require_launcher_name(name: &str) -> Result<&str, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(tr(
            "Enter a launcher name first",
            "Сначала укажите название лаунчера",
        )
        .to_string());
    }
    Ok(trimmed)
}

fn b64_encode(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub(crate) fn read_icon_data_url(path: &std::path::Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.is_empty() {
        return None;
    }
    let mime = if bytes.starts_with(b"\x89PNG") {
        "image/png"
    } else if bytes.starts_with(b"\xff\xd8") {
        "image/jpeg"
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else if bytes.starts_with(b"<svg") || bytes.starts_with(b"<?xml") {
        "image/svg+xml"
    } else {
        "image/x-icon"
    };
    Some(format!("data:{mime};base64,{}", b64_encode(&bytes)))
}

pub(crate) fn collect_launcher_artwork(paths: &HubPaths, name: &str) -> LauncherArtworkDto {
    let path_str = |kind| {
        launcher_ops::find_artwork(paths, name, kind).map(|p| p.to_string_lossy().into_owned())
    };
    LauncherArtworkDto {
        icon: path_str(ArtworkKind::Icon),
        poster: path_str(ArtworkKind::Poster),
        banner: path_str(ArtworkKind::Banner),
        hero: path_str(ArtworkKind::Hero),
        logo: path_str(ArtworkKind::Logo),
    }
}

#[tauri::command]
pub(crate) async fn sgdb_search(query: String) -> Result<Vec<sgdb::SgdbGame>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let fetcher = sgdb::IconFetcher::new();
        fetcher.search_games(&query, 12).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn sgdb_icons(game_id: u64) -> Result<Vec<sgdb::SgdbAsset>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let fetcher = sgdb::IconFetcher::new();
        fetcher
            .list_assets(game_id, ArtworkKind::Icon, 16)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn sgdb_assets(
    game_id: u64,
    kind: ArtworkKind,
) -> Result<Vec<sgdb::SgdbAsset>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let fetcher = sgdb::IconFetcher::new();
        fetcher
            .list_assets(game_id, kind, 24)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn sgdb_download_all_artwork(
    name: String,
    game_id: u64,
    overwrite: bool,
) -> Result<SgdbDownloadAllResultDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let name = require_launcher_name(&name)?;
        let paths = paths_or_err()?;
        let fetcher = sgdb::IconFetcher::new();
        let downloaded = fetcher
            .download_all_artwork(&paths, name, game_id, overwrite, &ArtworkKind::ALL)
            .map_err(|e| e.to_string())?;
        let artwork = collect_launcher_artwork(&paths, name);
        let icon_data_url =
            launcher_ops::find_icon(&paths, name).and_then(|p| read_icon_data_url(&p));
        Ok(SgdbDownloadAllResultDto {
            artwork,
            downloaded,
            icon_data_url,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn set_launcher_icon_url(name: String, url: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let name = require_launcher_name(&name)?;
        let paths = paths_or_err()?;
        let dest = launcher_ops::save_artwork_from_url(&paths, name, ArtworkKind::Icon, &url)
            .map_err(|e| e.to_string())?;
        read_icon_data_url(&dest).ok_or_else(|| {
            tr(
                "Icon was downloaded, but could not be read",
                "Иконка скачана, но не читается",
            )
            .to_string()
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn set_launcher_icon_file(
    name: String,
    file_path: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let name = require_launcher_name(&name)?;
        let src = std::path::Path::new(file_path.trim());
        let paths = paths_or_err()?;
        let dest = launcher_ops::save_artwork_from_file(&paths, name, ArtworkKind::Icon, src)
            .map_err(|e| e.to_string())?;
        read_icon_data_url(&dest).ok_or_else(|| {
            tr(
                "File was copied, but could not be read",
                "Файл скопирован, но не читается",
            )
            .to_string()
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn set_launcher_artwork_url(
    name: String,
    kind: ArtworkKind,
    url: String,
) -> Result<ArtworkUpdateDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let name = require_launcher_name(&name)?;
        let paths = paths_or_err()?;
        let dest = launcher_ops::save_artwork_from_url(&paths, name, kind, &url)
            .map_err(|e| e.to_string())?;
        let icon_data_url = if kind == ArtworkKind::Icon {
            read_icon_data_url(&dest)
        } else {
            None
        };
        Ok(ArtworkUpdateDto {
            artwork: collect_launcher_artwork(&paths, name),
            icon_data_url,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn set_launcher_artwork_file(
    name: String,
    kind: ArtworkKind,
    file_path: String,
) -> Result<ArtworkUpdateDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let name = require_launcher_name(&name)?;
        let paths = paths_or_err()?;
        let src = std::path::Path::new(file_path.trim());
        let dest = launcher_ops::save_artwork_from_file(&paths, name, kind, src)
            .map_err(|e| e.to_string())?;
        let icon_data_url = if kind == ArtworkKind::Icon {
            read_icon_data_url(&dest)
        } else {
            None
        };
        Ok(ArtworkUpdateDto {
            artwork: collect_launcher_artwork(&paths, name),
            icon_data_url,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn remove_launcher_artwork(
    name: String,
    kind: ArtworkKind,
) -> Result<LauncherArtworkDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let name = require_launcher_name(&name)?;
        let paths = paths_or_err()?;
        launcher_ops::remove_artwork_for(&paths, name, kind);
        Ok(collect_launcher_artwork(&paths, name))
    })
    .await
    .map_err(|e| e.to_string())?
}

fn percent_decode_path(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (
                (bytes[i + 1] as char).to_digit(16),
                (bytes[i + 2] as char).to_digit(16),
            ) {
                out.push(((h << 4) | l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub(crate) fn serve_artwork_protocol(
    uri_path: &str,
    if_none_match: Option<&str>,
) -> tauri::http::Response<Vec<u8>> {
    let error_response = |status: u16, msg: &str| {
        tauri::http::Response::builder()
            .status(status)
            .header("Content-Type", "text/plain; charset=utf-8")
            .body(msg.as_bytes().to_vec())
            .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()))
    };

    let trimmed = uri_path.strip_prefix('/').unwrap_or(uri_path);
    let mut decoded = percent_decode_path(trimmed);
    if !decoded.starts_with('/') {
        decoded.insert(0, '/');
    }

    let Ok(paths) = paths_or_err() else {
        return error_response(500, "Failed to resolve hub paths");
    };
    let Ok(canon_root) = std::fs::canonicalize(paths.root()) else {
        return error_response(404, "Hub root not found");
    };
    let Ok(canon_file) = std::fs::canonicalize(&decoded) else {
        return error_response(404, "Artwork not found");
    };
    if !canon_file.starts_with(&canon_root) || !canon_file.is_file() {
        return error_response(403, "Access denied");
    }

    let etag = std::fs::metadata(&canon_file).ok().and_then(|meta| {
        let len = meta.len();
        let mtime = meta
            .modified()
            .ok()?
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_nanos();
        Some(format!("\"{len:x}-{mtime:x}\""))
    });
    if let (Some(etag_val), Some(inm)) = (etag.as_deref(), if_none_match) {
        if inm.trim() == etag_val {
            return tauri::http::Response::builder()
                .status(304)
                .header("ETag", etag_val)
                .header("Cache-Control", "no-cache")
                .header("Access-Control-Allow-Origin", "*")
                .body(Vec::new())
                .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()));
        }
    }

    let Ok(bytes) = std::fs::read(&canon_file) else {
        return error_response(500, "Failed to read artwork");
    };
    let mime = match canon_file
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("ico") => "image/x-icon",
        Some("svg") => "image/svg+xml",
        Some("gif") => "image/gif",
        _ => "application/octet-stream",
    };

    let mut builder = tauri::http::Response::builder()
        .status(200)
        .header("Content-Type", mime)
        .header("Cache-Control", "no-cache")
        .header("Access-Control-Allow-Origin", "*");
    if let Some(etag_val) = etag {
        builder = builder.header("ETag", etag_val);
    }
    builder
        .body(bytes)
        .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()))
}
