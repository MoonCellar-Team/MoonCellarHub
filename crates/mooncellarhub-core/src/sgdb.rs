//! SteamGridDB client for icons, posters, banners, heroes, and logos.

use crate::http;
use crate::launcher_ops::{self, ArtworkKind};
use crate::paths::HubPaths;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Public API key shipped with MoonCellarHub, overridable with `MOONCELLARHUB_SGDB_TOKEN`.
const DEFAULT_TOKEN: &str = "4b651cdf8aaa440703430ad6c1a318fd";
const API: &str = "https://www.steamgriddb.com/api/v2";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SgdbGame {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub verified: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SgdbAsset {
    pub id: u64,
    pub url: String,
    pub thumb: String,
    pub width: u64,
    pub height: u64,
    #[serde(default)]
    pub mime: String,
    #[serde(default)]
    pub style: String,
}

#[derive(Debug, Clone)]
pub struct IconFetcher {
    pub token: String,
}

pub type SgdbClient = IconFetcher;

impl Default for IconFetcher {
    fn default() -> Self {
        Self::new()
    }
}

impl IconFetcher {
    pub fn new() -> Self {
        let token = std::env::var("MOONCELLARHUB_SGDB_TOKEN")
            .ok()
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_TOKEN.to_string());
        Self { token }
    }

    fn auth(&self) -> String {
        format!("Bearer {}", self.token)
    }

    pub fn search_games(&self, query: &str, limit: usize) -> Result<Vec<SgdbGame>> {
        let q = query.trim();
        if q.is_empty() {
            return Ok(Vec::new());
        }
        let url = format!("{}/search/autocomplete/{}", API, encode(q));
        let json = http::get_json(&url, Some(&self.auth()))
            .with_context(|| format!("SteamGridDB search failed for {}", q))?;
        let mut out = Vec::new();
        if let Some(arr) = json["data"].as_array() {
            for item in arr.iter().take(limit) {
                if let (Some(id), Some(name)) = (item["id"].as_u64(), item["name"].as_str()) {
                    out.push(SgdbGame {
                        id,
                        name: name.to_string(),
                        verified: item["verified"].as_bool().unwrap_or(false),
                    });
                }
            }
        }
        Ok(out)
    }

    pub fn list_assets(
        &self,
        game_id: u64,
        kind: ArtworkKind,
        limit: usize,
    ) -> Result<Vec<SgdbAsset>> {
        let url = asset_endpoint(game_id, kind);
        let json = http::get_json(&url, Some(&self.auth()))
            .with_context(|| format!("SteamGridDB {} list failed for {}", kind.as_str(), game_id))?;
        let mut out = Vec::new();
        if let Some(arr) = json["data"].as_array() {
            for item in arr.iter().take(limit) {
                let Some(id) = item["id"].as_u64() else {
                    continue;
                };
                let full = item["url"].as_str().unwrap_or_default();
                let thumb = item["thumb"].as_str().unwrap_or(full);
                if full.is_empty() && thumb.is_empty() {
                    continue;
                }
                out.push(SgdbAsset {
                    id,
                    url: if full.is_empty() {
                        thumb.to_string()
                    } else {
                        full.to_string()
                    },
                    thumb: thumb.to_string(),
                    width: item["width"].as_u64().unwrap_or(0),
                    height: item["height"].as_u64().unwrap_or(0),
                    mime: item["mime"].as_str().unwrap_or_default().to_string(),
                    style: item["style"].as_str().unwrap_or_default().to_string(),
                });
            }
        }
        Ok(out)
    }

    /// Picks the best static artwork URL for `kind`.
    pub fn best_asset_url(&self, game_id: u64, kind: ArtworkKind) -> Result<Option<String>> {
        let assets = self.list_assets(game_id, kind, 12)?;
        let best = assets
            .iter()
            .find(|a| !a.mime.eq_ignore_ascii_case("image/webp") || kind != ArtworkKind::Icon)
            .or_else(|| assets.first());
        Ok(best.map(|a| {
            if kind == ArtworkKind::Icon && !a.thumb.is_empty() {
                a.thumb.clone()
            } else {
                a.url.clone()
            }
        }))
    }

    /// Downloads all requested artwork kinds for `launcher_name` from SteamGridDB `game_id`.
    /// Returns the list of kinds that were downloaded.
    pub fn download_all_artwork(
        &self,
        paths: &HubPaths,
        launcher_name: &str,
        game_id: u64,
        overwrite: bool,
        kinds: &[ArtworkKind],
    ) -> Result<Vec<ArtworkKind>> {
        let pending: Vec<ArtworkKind> = kinds
            .iter()
            .copied()
            .filter(|&kind| {
                overwrite || launcher_ops::find_artwork(paths, launcher_name, kind).is_none()
            })
            .collect();
        if pending.is_empty() {
            return Ok(Vec::new());
        }

        let results: Vec<(ArtworkKind, Result<bool>)> = std::thread::scope(|s| {
            let handles: Vec<_> = pending
                .iter()
                .map(|&kind| {
                    s.spawn(move || {
                        let outcome = match self.best_asset_url(game_id, kind) {
                            Ok(Some(url)) => launcher_ops::save_artwork_from_url(
                                paths,
                                launcher_name,
                                kind,
                                &url,
                            )
                            .map(|_| true),
                            Ok(None) => Ok(false),
                            Err(err) => Err(err),
                        };
                        (kind, outcome)
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().unwrap_or_else(|_| (ArtworkKind::Icon, Ok(false))))
                .collect()
        });

        let mut downloaded = Vec::new();
        let mut first_err: Option<anyhow::Error> = None;
        for (kind, outcome) in results {
            match outcome {
                Ok(true) => downloaded.push(kind),
                Ok(false) => {}
                Err(err) => {
                    if first_err.is_none() {
                        first_err = Some(err);
                    }
                }
            }
        }
        if downloaded.is_empty() {
            if let Some(err) = first_err {
                return Err(err);
            }
        }
        Ok(downloaded)
    }

    pub fn search_game_id(&self, name: &str) -> Result<Option<u64>> {
        let url = format!("{}/search/autocomplete/{}", API, encode(name));
        let json = http::get_json(&url, Some(&self.auth()))
            .with_context(|| format!("SteamGridDB search failed for {}", name))?;
        Ok(json["data"].get(0).and_then(|item| item["id"].as_u64()))
    }

    pub fn game_by_steam_app_id(&self, steam_app_id: u64) -> Result<Option<SgdbGame>> {
        let url = format!("{}/games/steam/{}", API, steam_app_id);
        let Ok(json) = http::get_json(&url, Some(&self.auth())) else {
            return Ok(None);
        };
        let data = &json["data"];
        let (Some(id), Some(name)) = (data["id"].as_u64(), data["name"].as_str()) else {
            return Ok(None);
        };
        Ok(Some(SgdbGame {
            id,
            name: name.to_string(),
            verified: data["verified"].as_bool().unwrap_or(false),
        }))
    }

    pub fn icon_url(&self, game_id: u64) -> Result<Option<String>> {
        let url = format!("{}/icons/game/{}", API, game_id);
        let json = http::get_json(&url, Some(&self.auth()))
            .with_context(|| format!("SteamGridDB icon list failed for {}", game_id))?;
        let icon = &json["data"][0];
        Ok(icon["thumb"]
            .as_str()
            .or_else(|| icon["url"].as_str())
            .map(|s| s.to_string()))
    }

    /// Downloads the icon for `name` into `dest`. Returns `false` when the
    /// service has no match (the caller then falls back to the MoonCellarHub icon).
    pub fn fetch_icon(&self, name: &str, dest: &Path) -> Result<bool> {
        let Some(game_id) = self.search_game_id(name)? else {
            return Ok(false);
        };
        let Some(url) = self.icon_url(game_id)? else {
            return Ok(false);
        };
        if let Some(dir) = dest.parent() {
            std::fs::create_dir_all(dir)?;
        }
        http::download_file(&url, dest)?;
        Ok(true)
    }
}

fn asset_endpoint(game_id: u64, kind: ArtworkKind) -> String {
    match kind {
        ArtworkKind::Icon => format!("{}/icons/game/{}", API, game_id),
        ArtworkKind::Poster => format!(
            "{}/grids/game/{}?dimensions=600x900,342x482,660x930&types=static",
            API, game_id
        ),
        ArtworkKind::Banner => format!(
            "{}/grids/game/{}?dimensions=920x430,460x215&types=static",
            API, game_id
        ),
        ArtworkKind::Hero => format!("{}/heroes/game/{}?types=static", API, game_id),
        ArtworkKind::Logo => format!("{}/logos/game/{}?types=static", API, game_id),
    }
}

/// Percent-encodes a search term for the API path.
fn encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{:02X}", byte)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_spaces_and_symbols() {
        assert_eq!(encode("Half-Life 2"), "Half-Life%202");
        assert_eq!(encode("a&b"), "a%26b");
    }

    #[test]
    fn token_comes_from_environment() {
        std::env::set_var("MOONCELLARHUB_SGDB_TOKEN", "token-for-test");
        let fetcher = IconFetcher::new();
        assert_eq!(fetcher.token, "token-for-test");
        std::env::remove_var("MOONCELLARHUB_SGDB_TOKEN");
    }
}
