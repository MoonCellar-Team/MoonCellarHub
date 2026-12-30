//! MoonCellar platform integration: game catalog lookup, device-code auth,
//! artwork synchronization (with SteamGridDB fallback), and playing-status presence.

use crate::http;
use crate::launcher_ops::{self, ArtworkKind};
use crate::paths::HubPaths;
use crate::sgdb::IconFetcher;
use crate::sources::{DownloadSource, TorrentHandler};
use crate::store;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

pub const DEFAULT_API_BASE_URL: &str = "https://api.mooncellar.space";
pub const DEFAULT_WEB_BASE_URL: &str = "https://mooncellar.space";
const ADULT_CONSENT_HEADER: &str = "x-adult-consent";
const PRESENCE_TIMEOUT_SECS: u64 = 5;
const API_TIMEOUT_SECS: u64 = 25;

static PLATFORMS_CACHE: OnceLock<Mutex<HashMap<String, HashMap<String, String>>>> = OnceLock::new();

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MoonCellarAccount {
    pub id: String,
    pub user_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MoonCellarConfig {
    #[serde(default = "default_api_base_url")]
    pub api_base_url: String,
    #[serde(default = "default_web_base_url")]
    pub web_base_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<MoonCellarAccount>,
    #[serde(default = "default_true")]
    pub scrobbling_enabled: bool,
    #[serde(default)]
    pub adult_consent: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_download_dir: Option<String>,
    #[serde(default)]
    pub torrent_handler: TorrentHandler,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jackett_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jackett_api_key: Option<String>,
    #[serde(default)]
    pub sources: Vec<DownloadSource>,
}

fn default_api_base_url() -> String {
    DEFAULT_API_BASE_URL.to_string()
}

fn default_web_base_url() -> String {
    DEFAULT_WEB_BASE_URL.to_string()
}

fn default_true() -> bool {
    true
}

impl Default for MoonCellarConfig {
    fn default() -> Self {
        Self {
            api_base_url: default_api_base_url(),
            web_base_url: default_web_base_url(),
            auth_token: None,
            account: None,
            scrobbling_enabled: true,
            adult_consent: false,
            default_download_dir: None,
            torrent_handler: TorrentHandler::System,
            jackett_url: None,
            jackett_api_key: None,
            sources: Vec::new(),
        }
    }
}

impl MoonCellarConfig {
    pub fn normalized_api_url(&self) -> String {
        let trimmed = self.api_base_url.trim().trim_end_matches('/');
        if trimmed.is_empty() {
            DEFAULT_API_BASE_URL.to_string()
        } else {
            trimmed.to_string()
        }
    }

    pub fn normalized_web_url(&self) -> String {
        let trimmed = self.web_base_url.trim().trim_end_matches('/');
        if trimmed.is_empty() {
            DEFAULT_WEB_BASE_URL.to_string()
        } else {
            trimmed.to_string()
        }
    }

    pub fn game_url(&self, slug: &str) -> String {
        format!("{}/games/{}", self.normalized_web_url(), slug.trim())
    }
}

pub fn load_config(paths: &HubPaths) -> Result<MoonCellarConfig> {
    store::read_json(&paths.mooncellar_config_file())
}

pub fn save_config(paths: &HubPaths, cfg: &MoonCellarConfig) -> Result<()> {
    store::write_json(&paths.mooncellar_config_file(), cfg)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MoonCellarGame {
    pub id: String,
    pub slug: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub banner_image: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_image: Option<String>,
    #[serde(default)]
    pub artworks: Vec<String>,
    #[serde(default)]
    pub screenshots: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steam_app_id: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_year: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rating: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub average_rating: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ratings_count: Option<u64>,
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(default)]
    pub platforms: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MoonCellarSearchResult {
    pub results: Vec<MoonCellarGame>,
    pub total: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MoonCellarPlaythrough {
    pub id: String,
    pub user_id: String,
    pub game_id: String,
    pub category: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platform_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
    #[serde(default)]
    pub is_mastered: bool,
    #[serde(default)]
    pub is_public: bool,
    #[serde(default)]
    pub is_spoiler: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MoonCellarUserRating {
    pub id: String,
    pub game_id: String,
    pub user_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rating: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct MoonCellarUserLibrary {
    pub playthroughs: Vec<MoonCellarPlaythrough>,
    pub ratings: Vec<MoonCellarUserRating>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MoonCellarSteamEntry {
    pub game_id: String,
    pub app_id: u64,
    pub playtime: u64,
    pub last_played: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unlocked: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mastered_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeviceCodeResponse {
    pub device_code: String,
    pub user_code: String,
    pub verification_url: String,
    pub verification_url_complete: String,
    pub expires_in: u64,
    pub interval: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeviceTokenPoll {
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<MoonCellarAccount>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ArtworkSyncResult {
    pub from_mooncellar: Vec<String>,
    pub from_sgdb: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sgdb_id: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameLookup {
    Id(String),
    Slug(String),
}

/// Parses a MoonCellar game URL (`https://mooncellar.space/games/<slug>`),
/// 24-character MongoDB ObjectId, or raw slug.
pub fn parse_game_identifier(input: &str) -> Result<GameLookup> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        bail!("Enter a MoonCellar game slug, ID, or URL");
    }

    // Handle full URL or path containing `/games/<slug>`
    if let Some(idx) = trimmed.find("/games/") {
        let after = &trimmed[idx + "/games/".len()..];
        let slug = after
            .split(['?', '#', '/'])
            .next()
            .unwrap_or_default()
            .trim();
        if slug.is_empty() {
            bail!("Could not extract game slug from URL: {}", trimmed);
        }
        return Ok(GameLookup::Slug(slug.to_string()));
    }

    if is_object_id(trimmed) {
        return Ok(GameLookup::Id(trimmed.to_string()));
    }

    Ok(GameLookup::Slug(trimmed.to_string()))
}

pub fn is_object_id(value: &str) -> bool {
    value.len() == 24 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

#[derive(Debug, Clone)]
pub struct MoonCellarClient {
    api_base_url: String,
    adult_consent: bool,
}

impl MoonCellarClient {
    pub fn from_config(cfg: &MoonCellarConfig) -> Self {
        Self {
            api_base_url: cfg.normalized_api_url(),
            adult_consent: cfg.adult_consent,
        }
    }

    fn extra_headers(&self) -> Vec<(&'static str, &'static str)> {
        if self.adult_consent {
            vec![(ADULT_CONSENT_HEADER, "true")]
        } else {
            Vec::new()
        }
    }

    pub fn search_games(
        &self,
        query: &str,
        page: u32,
        take: u32,
    ) -> Result<MoonCellarSearchResult> {
        let url = format!("{}/games", self.api_base_url);
        let mut body = json!({
            "page": page.max(1),
            "take": take.clamp(1, 100),
        });
        let q = query.trim();
        if !q.is_empty() {
            body["search"] = Value::String(q.to_string());
        } else {
            body["sortBy"] = Value::String("total_rating_count".to_string());
            body["sortOrder"] = Value::String("desc".to_string());
        }

        let headers = self.extra_headers();
        let json = http::post_json(&url, &body, None, &headers, API_TIMEOUT_SECS)
            .with_context(|| format!("MoonCellar game search failed for '{}'", q))?;

        let platform_map = self.platform_names_map();
        let results = if let Some(arr) = json.get("results").and_then(Value::as_array) {
            arr.iter()
                .filter_map(|v| parse_game_json_with_platforms(v, Some(&platform_map)))
                .collect()
        } else if let Some(arr) = json.as_array() {
            arr.iter()
                .filter_map(|v| parse_game_json_with_platforms(v, Some(&platform_map)))
                .collect()
        } else {
            Vec::new()
        };
        let total = json
            .get("total")
            .and_then(Value::as_u64)
            .unwrap_or(results.len() as u64);

        Ok(MoonCellarSearchResult { results, total })
    }

    pub fn platform_names_map(&self) -> HashMap<String, String> {
        let cache = PLATFORMS_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
        if let Ok(guard) = cache.lock() {
            if let Some(existing) = guard.get(&self.api_base_url) {
                if !existing.is_empty() {
                    return existing.clone();
                }
            }
        }
        let url = format!("{}/platforms", self.api_base_url);
        let mut map = HashMap::new();
        if let Ok(json) = http::get_json_with_headers(&url, None, &[], API_TIMEOUT_SECS) {
            let arr = json
                .as_array()
                .or_else(|| json.get("results").and_then(Value::as_array));
            if let Some(items) = arr {
                for item in items {
                    let id = item
                        .get("_id")
                        .or_else(|| item.get("id"))
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty());
                    let name = item
                        .get("name")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty());
                    if let (Some(id), Some(name)) = (id, name) {
                        map.insert(id.to_string(), name.to_string());
                    }
                }
            }
        }
        if !map.is_empty() {
            if let Ok(mut guard) = cache.lock() {
                guard.insert(self.api_base_url.clone(), map.clone());
            }
        }
        map
    }

    pub fn get_game_by_slug(&self, slug: &str) -> Result<MoonCellarGame> {
        let encoded = encode_uri_component(slug.trim());
        // Pass slug in both path and query for compatibility with older and newer MoonCellar API builds.
        let url = format!(
            "{}/games/by-slug/{}?slug={}",
            self.api_base_url, encoded, encoded
        );
        let headers = self.extra_headers();
        let json = http::get_json_with_headers(&url, None, &headers, API_TIMEOUT_SECS)
            .with_context(|| format!("MoonCellar game lookup failed for slug '{}'", slug))?;
        let platform_map = self.platform_names_map();
        parse_game_json_with_platforms(&json, Some(&platform_map))
            .ok_or_else(|| anyhow::anyhow!("Unexpected game response for slug '{}'", slug))
    }

    pub fn get_game_by_id(&self, id: &str) -> Result<MoonCellarGame> {
        let encoded = encode_uri_component(id.trim());
        let url = format!(
            "{}/games/by-id/{}?_id={}",
            self.api_base_url, encoded, encoded
        );
        let headers = self.extra_headers();
        let json = http::get_json_with_headers(&url, None, &headers, API_TIMEOUT_SECS)
            .with_context(|| format!("MoonCellar game lookup failed for ID '{}'", id))?;
        let platform_map = self.platform_names_map();
        parse_game_json_with_platforms(&json, Some(&platform_map))
            .ok_or_else(|| anyhow::anyhow!("Unexpected game response for ID '{}'", id))
    }

    pub fn resolve_game(&self, input: &str) -> Result<MoonCellarGame> {
        match parse_game_identifier(input)? {
            GameLookup::Id(id) => self.get_game_by_id(&id),
            GameLookup::Slug(slug) => self.get_game_by_slug(&slug),
        }
    }

    pub fn start_device_auth(&self, device_name: &str) -> Result<DeviceCodeResponse> {
        let url = format!("{}/auth/game/device", self.api_base_url);
        let body = json!({ "deviceName": device_name });
        let json = http::post_json(&url, &body, None, &[], API_TIMEOUT_SECS)
            .context("Failed to start MoonCellar device sign-in")?;
        Ok(DeviceCodeResponse {
            device_code: json["deviceCode"]
                .as_str()
                .context("Missing deviceCode in MoonCellar response")?
                .to_string(),
            user_code: json["userCode"]
                .as_str()
                .context("Missing userCode in MoonCellar response")?
                .to_string(),
            verification_url: json["verificationUrl"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
            verification_url_complete: json["verificationUrlComplete"]
                .as_str()
                .or_else(|| json["verificationUrl"].as_str())
                .unwrap_or_default()
                .to_string(),
            expires_in: json["expiresIn"].as_u64().unwrap_or(600),
            interval: json["interval"].as_u64().unwrap_or(5),
        })
    }

    pub fn poll_device_token(&self, device_code: &str) -> Result<DeviceTokenPoll> {
        let url = format!("{}/auth/game/device/token", self.api_base_url);
        let body = json!({ "deviceCode": device_code });
        let json = http::post_json(&url, &body, None, &[], API_TIMEOUT_SECS)
            .context("Failed to poll MoonCellar sign-in status")?;
        let status = json["status"].as_str().unwrap_or("pending").to_string();
        let token = json["token"].as_str().map(str::to_string);
        let account = parse_account_json(&json["account"]);
        Ok(DeviceTokenPoll {
            status,
            token,
            account,
        })
    }

    pub fn introspect_token(&self, token: &str) -> Result<Option<MoonCellarAccount>> {
        let url = format!("{}/auth/game/token/introspect", self.api_base_url);
        let body = json!({ "token": token });
        let json = http::post_json(&url, &body, None, &[], API_TIMEOUT_SECS)
            .context("Failed to verify MoonCellar session")?;
        if !json["active"].as_bool().unwrap_or(false) {
            return Ok(None);
        }
        Ok(parse_account_json(&json["account"]))
    }

    pub fn revoke_token(&self, token: &str) -> Result<()> {
        let url = format!("{}/auth/game/token/revoke", self.api_base_url);
        let body = json!({ "token": token });
        let _ = http::post_json(&url, &body, None, &[], API_TIMEOUT_SECS)
            .context("Failed to revoke MoonCellar session")?;
        Ok(())
    }

    pub fn send_presence_heartbeat(
        &self,
        token: &str,
        game_id: Option<&str>,
        slug: Option<&str>,
    ) -> Result<()> {
        let url = format!("{}/presence/heartbeat", self.api_base_url);
        let mut body = json!({ "client": "MoonCellarHub" });
        if let Some(id) = game_id.filter(|s| !s.trim().is_empty()) {
            body["gameId"] = Value::String(id.trim().to_string());
        }
        if let Some(s) = slug.filter(|s| !s.trim().is_empty()) {
            body["slug"] = Value::String(s.trim().to_string());
        }
        let auth = format!("Bearer {}", token);
        let _ = http::post_json(&url, &body, Some(&auth), &[], PRESENCE_TIMEOUT_SECS)?;
        Ok(())
    }

    pub fn clear_presence(&self, token: &str) -> Result<()> {
        let url = format!("{}/presence", self.api_base_url);
        let auth = format!("Bearer {}", token);
        http::delete(&url, Some(&auth), PRESENCE_TIMEOUT_SECS)
    }

    pub fn get_games_by_ids(
        &self,
        ids: &[String],
        search: Option<&str>,
    ) -> Result<Vec<MoonCellarGame>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let url = format!("{}/games/by-ids", self.api_base_url);
        let mut body = json!({ "_ids": ids });
        if let Some(q) = search.map(str::trim).filter(|s| !s.is_empty()) {
            body["search"] = Value::String(q.to_string());
        }
        let headers = self.extra_headers();
        let json = http::post_json(&url, &body, None, &headers, API_TIMEOUT_SECS)
            .context("MoonCellar games-by-ids lookup failed")?;
        let platform_map = self.platform_names_map();
        let results = if let Some(arr) = json.get("results").and_then(Value::as_array) {
            arr.iter()
                .filter_map(|v| parse_game_json_with_platforms(v, Some(&platform_map)))
                .collect()
        } else if let Some(arr) = json.as_array() {
            arr.iter()
                .filter_map(|v| parse_game_json_with_platforms(v, Some(&platform_map)))
                .collect()
        } else {
            Vec::new()
        };
        Ok(results)
    }

    pub fn get_user_playthroughs(&self, user_id: &str) -> Result<Vec<MoonCellarPlaythrough>> {
        let encoded = encode_uri_component(user_id.trim());
        let url = format!("{}/playthroughs?userId={}", self.api_base_url, encoded);
        let json = http::get_json_with_headers(&url, None, &[], API_TIMEOUT_SECS)
            .context("Failed to load MoonCellar playthroughs")?;
        let arr = json.as_array().cloned().unwrap_or_default();
        Ok(arr.iter().filter_map(parse_playthrough_json).collect())
    }

    pub fn get_user_ratings(&self, user_id: &str) -> Result<Vec<MoonCellarUserRating>> {
        let encoded = encode_uri_component(user_id.trim());
        let url = format!("{}/ratings?userId={}", self.api_base_url, encoded);
        let json = http::get_json_with_headers(&url, None, &[], API_TIMEOUT_SECS)
            .context("Failed to load MoonCellar ratings")?;
        let arr = json.as_array().cloned().unwrap_or_default();
        Ok(arr.iter().filter_map(parse_user_rating_json).collect())
    }

    pub fn get_user_library(&self, user_id: &str) -> Result<MoonCellarUserLibrary> {
        let playthroughs = self.get_user_playthroughs(user_id)?;
        let ratings = self.get_user_ratings(user_id)?;
        Ok(MoonCellarUserLibrary {
            playthroughs,
            ratings,
        })
    }

    /// Fetches the linked Steam library synced to a MoonCellar user profile via `POST /steam/library`.
    pub fn get_steam_library(&self, user_name: &str) -> Result<Vec<MoonCellarSteamEntry>> {
        let trimmed = user_name.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }
        let url = format!("{}/steam/library", self.api_base_url);
        let body = json!({
            "userName": trimmed,
            "sortBy": "lastPlayed",
            "sortOrder": "desc",
        });
        let headers = self.extra_headers();
        let json = http::post_json(&url, &body, None, &headers, API_TIMEOUT_SECS)
            .context("Failed to load MoonCellar Steam library")?;
        let arr = json["games"].as_array().cloned().unwrap_or_default();
        Ok(arr.iter().filter_map(parse_steam_library_entry_json).collect())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn save_playthrough(
        &self,
        token: &str,
        user_id: &str,
        game_id: &str,
        category: &str,
        is_mastered: bool,
        time: Option<f64>,
        date: Option<&str>,
        comment: Option<&str>,
    ) -> Result<MoonCellarPlaythrough> {
        let url = format!("{}/playthroughs/save", self.api_base_url);
        let mut body = json!({
            "userId": user_id.trim(),
            "gameId": game_id.trim(),
            "category": category.trim(),
            "isMastered": is_mastered,
        });
        if let Some(hours) = time.filter(|v| v.is_finite() && *v >= 0.0) {
            body["time"] = json!(hours);
        }
        if let Some(d) = date.map(str::trim).filter(|s| !s.is_empty()) {
            body["date"] = Value::String(d.to_string());
        }
        if let Some(c) = comment.map(str::trim).filter(|s| !s.is_empty()) {
            body["comment"] = Value::String(c.to_string());
        }
        let auth = format!("Bearer {}", token);
        let headers = [("x-user-id", user_id.trim())];
        let json = http::post_json(&url, &body, Some(&auth), &headers, API_TIMEOUT_SECS)
            .context("Failed to save MoonCellar playthrough")?;
        parse_playthrough_json(&json)
            .ok_or_else(|| anyhow::anyhow!("Unexpected playthrough response from MoonCellar"))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_playthrough(
        &self,
        token: &str,
        user_id: &str,
        playthrough_id: &str,
        category: &str,
        is_mastered: bool,
        time: Option<f64>,
        date: Option<&str>,
        comment: Option<&str>,
    ) -> Result<MoonCellarPlaythrough> {
        let url = format!(
            "{}/playthroughs/update/{}/{}",
            self.api_base_url,
            encode_uri_component(user_id.trim()),
            encode_uri_component(playthrough_id.trim())
        );
        let mut body = json!({
            "category": category.trim(),
            "isMastered": is_mastered,
        });
        if let Some(hours) = time.filter(|v| v.is_finite() && *v >= 0.0) {
            body["time"] = json!(hours);
        }
        if let Some(d) = date.map(str::trim) {
            body["date"] = Value::String(d.to_string());
        }
        if let Some(c) = comment {
            body["comment"] = Value::String(c.trim().to_string());
        }
        let auth = format!("Bearer {}", token);
        let headers = [("x-user-id", user_id.trim())];
        let json = http::put_json(&url, &body, Some(&auth), &headers, API_TIMEOUT_SECS)
            .context("Failed to update MoonCellar playthrough")?;
        parse_playthrough_json(&json)
            .ok_or_else(|| anyhow::anyhow!("Unexpected playthrough response from MoonCellar"))
    }

    pub fn delete_playthrough(
        &self,
        token: &str,
        user_id: &str,
        playthrough_id: &str,
    ) -> Result<()> {
        let url = format!(
            "{}/playthroughs/delete/{}/{}",
            self.api_base_url,
            encode_uri_component(user_id.trim()),
            encode_uri_component(playthrough_id.trim())
        );
        let auth = format!("Bearer {}", token);
        let headers = [("x-user-id", user_id.trim())];
        http::delete_with_headers(&url, Some(&auth), &headers, API_TIMEOUT_SECS)
            .context("Failed to delete MoonCellar playthrough")
    }

    pub fn add_rating(
        &self,
        token: &str,
        user_id: &str,
        game_id: &str,
        rating: f64,
    ) -> Result<MoonCellarUserRating> {
        let url = format!("{}/ratings", self.api_base_url);
        let body = json!({
            "userId": user_id.trim(),
            "gameId": game_id.trim(),
            "rating": rating,
        });
        let auth = format!("Bearer {}", token);
        let headers = [("x-user-id", user_id.trim())];
        let json = http::post_json(&url, &body, Some(&auth), &headers, API_TIMEOUT_SECS)
            .context("Failed to add MoonCellar rating")?;
        parse_user_rating_json(&json)
            .ok_or_else(|| anyhow::anyhow!("Unexpected rating response from MoonCellar"))
    }

    pub fn update_rating(
        &self,
        token: &str,
        user_id: &str,
        rating_id: &str,
        rating: f64,
    ) -> Result<MoonCellarUserRating> {
        let url = format!("{}/ratings", self.api_base_url);
        let body = json!({
            "_id": rating_id.trim(),
            "userId": user_id.trim(),
            "rating": rating,
        });
        let auth = format!("Bearer {}", token);
        let headers = [("x-user-id", user_id.trim())];
        let json = http::put_json(&url, &body, Some(&auth), &headers, API_TIMEOUT_SECS)
            .context("Failed to update MoonCellar rating")?;
        parse_user_rating_json(&json)
            .ok_or_else(|| anyhow::anyhow!("Unexpected rating response from MoonCellar"))
    }

    pub fn remove_rating(&self, token: &str, user_id: &str, rating_id: &str) -> Result<()> {
        let url = format!(
            "{}/ratings?_id={}&userId={}",
            self.api_base_url,
            encode_uri_component(rating_id.trim()),
            encode_uri_component(user_id.trim())
        );
        let auth = format!("Bearer {}", token);
        let headers = [("x-user-id", user_id.trim())];
        http::delete_with_headers(&url, Some(&auth), &headers, API_TIMEOUT_SECS)
            .context("Failed to remove MoonCellar rating")
    }
}

/// Downloads artwork from MoonCellar first (`Poster`, `Banner`, `Hero`) and then
/// falls back to SteamGridDB for any missing slots (`Icon`, `Logo`, or missing MoonCellar images).
pub fn sync_artwork_from_mooncellar(
    paths: &HubPaths,
    launcher_name: &str,
    game: &MoonCellarGame,
    existing_sgdb_id: Option<u64>,
    overwrite: bool,
    fallback_sgdb: bool,
) -> Result<ArtworkSyncResult> {
    let mut from_mooncellar = Vec::new();
    let first_artwork = game.artworks.first().map(String::as_str);

    let mc_slots: [(ArtworkKind, Option<&str>); 3] = [
        (ArtworkKind::Poster, game.cover.as_deref()),
        (
            ArtworkKind::Banner,
            game.banner_image
                .as_deref()
                .or(game.background_image.as_deref())
                .or(first_artwork),
        ),
        (
            ArtworkKind::Hero,
            game.background_image
                .as_deref()
                .or(game.banner_image.as_deref())
                .or(first_artwork),
        ),
    ];

    for (kind, url_opt) in mc_slots {
        let Some(url) = url_opt.filter(|u| !u.trim().is_empty()) else {
            continue;
        };
        if !overwrite && launcher_ops::find_artwork(paths, launcher_name, kind).is_some() {
            continue;
        }
        if launcher_ops::save_artwork_from_url(paths, launcher_name, kind, url).is_ok() {
            from_mooncellar.push(kind.as_str().to_string());
        }
    }

    let mut from_sgdb = Vec::new();
    let mut resolved_sgdb_id = existing_sgdb_id;

    if fallback_sgdb {
        let missing: Vec<ArtworkKind> = ArtworkKind::ALL
            .iter()
            .copied()
            .filter(|&kind| {
                if from_mooncellar.iter().any(|k| k == kind.as_str()) {
                    return false;
                }
                overwrite || launcher_ops::find_artwork(paths, launcher_name, kind).is_none()
            })
            .collect();

        if !missing.is_empty() {
            let sgdb = IconFetcher::new();
            if resolved_sgdb_id.is_none() {
                if let Some(steam_id) = game.steam_app_id {
                    if let Ok(Some(found)) = sgdb.game_by_steam_app_id(steam_id) {
                        resolved_sgdb_id = Some(found.id);
                    }
                }
            }
            if resolved_sgdb_id.is_none() {
                if let Ok(Some(found_id)) = sgdb.search_game_id(&game.name) {
                    resolved_sgdb_id = Some(found_id);
                }
            }

            if let Some(sgdb_id) = resolved_sgdb_id {
                // `missing` already excludes slots filled by MoonCellar, so forwarding `overwrite`
                // refreshes remaining slots without clobbering MoonCellar artwork.
                if let Ok(downloaded) = sgdb.download_all_artwork(
                    paths,
                    launcher_name,
                    sgdb_id,
                    overwrite,
                    &missing,
                ) {
                    from_sgdb = downloaded
                        .into_iter()
                        .map(|k| k.as_str().to_string())
                        .collect();
                }
            }
        }
    }

    Ok(ArtworkSyncResult {
        from_mooncellar,
        from_sgdb,
        sgdb_id: resolved_sgdb_id,
    })
}

fn parse_account_json(val: &Value) -> Option<MoonCellarAccount> {
    let id = val.get("id").and_then(Value::as_str)?.to_string();
    let user_name = val.get("userName").and_then(Value::as_str)?.to_string();
    let avatar = val
        .get("avatar")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    Some(MoonCellarAccount {
        id,
        user_name,
        avatar,
    })
}

pub fn parse_game_json(val: &Value) -> Option<MoonCellarGame> {
    parse_game_json_with_platforms(val, None)
}

pub fn parse_game_json_with_platforms(
    val: &Value,
    platform_map: Option<&HashMap<String, String>>,
) -> Option<MoonCellarGame> {
    let id = val
        .get("_id")
        .or_else(|| val.get("id"))
        .and_then(Value::as_str)?
        .to_string();
    let slug = val.get("slug").and_then(Value::as_str)?.to_string();
    let name = val.get("name").and_then(Value::as_str)?.to_string();

    let cover = non_empty_str(val.get("cover"));
    let banner_image = non_empty_str(val.get("bannerImage"));
    let background_image = non_empty_str(val.get("backgroundImage"));
    let summary = non_empty_str(val.get("summary")).or_else(|| non_empty_str(val.get("storyline")));

    let artworks = string_vec(val.get("artworks"));
    let screenshots = string_vec(val.get("screenshots"));

    let steam_app_id = val
        .get("steam")
        .and_then(|s| s.get("appId"))
        .and_then(Value::as_u64)
        .or_else(|| {
            val.get("steamAchievements")
                .and_then(|s| s.get("appId"))
                .and_then(Value::as_u64)
        })
        .or_else(|| {
            val.get("externalPages")
                .and_then(Value::as_array)
                .and_then(|pages| {
                    pages.iter().find_map(|p| {
                        let is_steam = p
                            .get("name")
                            .and_then(Value::as_str)
                            .map(|s| s.eq_ignore_ascii_case("steam"))
                            .unwrap_or(false);
                        if !is_steam {
                            return None;
                        }
                        p.get("uid")
                            .and_then(|u| {
                                u.as_u64().or_else(|| u.as_str().and_then(|s| s.trim().parse().ok()))
                            })
                            .or_else(|| {
                                let url = p.get("url").and_then(Value::as_str)?;
                                let after = url.split("/app/").nth(1)?;
                                let digits: String =
                                    after.chars().take_while(|c| c.is_ascii_digit()).collect();
                                digits.parse::<u64>().ok()
                            })
                    })
                })
        });

    let release_year = val
        .get("first_release")
        .and_then(Value::as_i64)
        .and_then(unix_or_ms_to_year)
        .or_else(|| {
            val.get("releaseDate")
                .and_then(Value::as_str)
                .and_then(|s| s.get(..4))
                .and_then(|y| y.parse::<i32>().ok())
                .filter(|y| (1950..=2100).contains(y))
        })
        .or_else(|| {
            val.get("release_dates")
                .and_then(Value::as_array)
                .and_then(|arr| {
                    arr.iter()
                        .filter_map(|rd| {
                            rd.get("year")
                                .and_then(Value::as_i64)
                                .and_then(|y| i32::try_from(y).ok())
                                .filter(|y| (1950..=2100).contains(y))
                                .or_else(|| {
                                    rd.get("date")
                                        .and_then(Value::as_i64)
                                        .and_then(unix_or_ms_to_year)
                                })
                        })
                        .min()
                })
        });

    let average_rating = val.get("averageRating").and_then(Value::as_f64);
    let ratings_count = val.get("ratingsCount").and_then(Value::as_u64);
    let igdb_rating = val
        .get("igdb")
        .and_then(|v| v.get("total_rating"))
        .and_then(Value::as_f64);
    let hltb_rating = val
        .get("hltb")
        .and_then(|v| v.get("reviewScore"))
        .and_then(Value::as_f64);
    let rating = compute_combined_rating(average_rating, igdb_rating, hltb_rating);
    let genres = string_vec(val.get("genres"));
    let platforms = extract_platforms(val, platform_map);

    Some(MoonCellarGame {
        id,
        slug,
        name,
        cover,
        banner_image,
        background_image,
        artworks,
        screenshots,
        summary,
        steam_app_id,
        release_year,
        rating,
        average_rating,
        ratings_count,
        genres,
        platforms,
    })
}

fn extract_platforms(
    val: &Value,
    platform_map: Option<&HashMap<String, String>>,
) -> Vec<String> {
    fn push_unique(out: &mut Vec<String>, seen: &mut HashSet<String>, name: &str) {
        let trimmed = name.trim();
        if !trimmed.is_empty() && seen.insert(trimmed.to_string()) {
            out.push(trimmed.to_string());
        }
    }

    let mut out = Vec::new();
    let mut seen = HashSet::new();

    if let Some(arr) = val.get("platforms").and_then(Value::as_array) {
        for item in arr {
            if let Some(s) = item.as_str() {
                push_unique(&mut out, &mut seen, s);
            } else if let Some(s) = item.get("name").and_then(Value::as_str) {
                push_unique(&mut out, &mut seen, s);
            }
        }
    }

    if out.is_empty() {
        if let Some(map) = platform_map {
            if let Some(arr) = val.get("platformIds").and_then(Value::as_array) {
                for id in arr.iter().filter_map(Value::as_str) {
                    if let Some(name) = map.get(id.trim()) {
                        push_unique(&mut out, &mut seen, name);
                    }
                }
            }
            if out.is_empty() {
                if let Some(arr) = val.get("release_dates").and_then(Value::as_array) {
                    for rd in arr {
                        if let Some(id) = rd.get("platformId").and_then(Value::as_str) {
                            if let Some(name) = map.get(id.trim()) {
                                push_unique(&mut out, &mut seen, name);
                            }
                        }
                    }
                }
            }
        }
    }

    out
}

fn normalize_rating(value: Option<f64>, max_scale: f64) -> Option<f64> {
    let v = value.filter(|n| n.is_finite() && *n > 0.0)?;
    Some(((v / max_scale) * 100.0).round() / 10.0)
}

fn compute_combined_rating(
    average_rating: Option<f64>,
    igdb_rating: Option<f64>,
    hltb_rating: Option<f64>,
) -> Option<f64> {
    let mut parts = Vec::with_capacity(3);
    if let Some(v) = normalize_rating(average_rating, 10.0) {
        parts.push(v);
    }
    if let Some(v) = normalize_rating(igdb_rating, 100.0) {
        parts.push(v);
    }
    if let Some(v) = normalize_rating(hltb_rating, 100.0) {
        parts.push(v);
    }
    if parts.is_empty() {
        return None;
    }
    let avg = parts.iter().sum::<f64>() / (parts.len() as f64);
    Some((avg * 10.0).round() / 10.0)
}

pub fn parse_playthrough_json(val: &Value) -> Option<MoonCellarPlaythrough> {
    let id = val
        .get("_id")
        .or_else(|| val.get("id"))
        .and_then(Value::as_str)?
        .to_string();
    let user_id = val.get("userId").and_then(Value::as_str)?.to_string();
    let game_id = val.get("gameId").and_then(Value::as_str)?.to_string();
    let category = val.get("category").and_then(Value::as_str)?.to_string();
    Some(MoonCellarPlaythrough {
        id,
        user_id,
        game_id,
        category,
        platform_id: non_empty_str(val.get("platformId")),
        date: non_empty_str(val.get("date")),
        time: val.get("time").and_then(Value::as_f64),
        comment: non_empty_str(val.get("comment")),
        is_mastered: val
            .get("isMastered")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        is_public: val
            .get("isPublic")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        is_spoiler: val
            .get("isSpoiler")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        created_at: non_empty_str(val.get("createdAt")),
        updated_at: non_empty_str(val.get("updatedAt")),
    })
}

pub fn parse_user_rating_json(val: &Value) -> Option<MoonCellarUserRating> {
    let id = val
        .get("_id")
        .or_else(|| val.get("id"))
        .and_then(Value::as_str)?
        .to_string();
    let game_id = val.get("gameId").and_then(Value::as_str)?.to_string();
    let user_id = val.get("userId").and_then(Value::as_str)?.to_string();
    let rating = val.get("rating").and_then(Value::as_f64);
    Some(MoonCellarUserRating {
        id,
        game_id,
        user_id,
        rating,
    })
}

pub fn parse_steam_library_entry_json(val: &Value) -> Option<MoonCellarSteamEntry> {
    let game_id = val.get("gameId").and_then(Value::as_str)?.to_string();
    let app_id = val.get("appId").and_then(Value::as_u64)?;
    if app_id == 0 {
        return None;
    }
    Some(MoonCellarSteamEntry {
        game_id,
        app_id,
        playtime: val.get("playtime").and_then(Value::as_u64).unwrap_or(0),
        last_played: val.get("lastPlayed").and_then(Value::as_u64).unwrap_or(0),
        unlocked: val.get("unlocked").and_then(Value::as_u64).map(|n| n as u32),
        total: val.get("total").and_then(Value::as_u64).map(|n| n as u32),
        mastered_at: non_empty_str(val.get("masteredAt")),
    })
}

fn non_empty_str(val: Option<&Value>) -> Option<String> {
    val.and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn string_vec(val: Option<&Value>) -> Vec<String> {
    val.and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn unix_or_ms_to_year(ts: i64) -> Option<i32> {
    if ts == 0 {
        return None;
    }
    let secs = if ts.abs() > 10_000_000_000 {
        ts / 1000
    } else {
        ts
    };
    // Exact Gregorian year from Unix timestamp (Howard Hinnant's civil-from-days algorithm).
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mut y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    if m <= 2 {
        y += 1;
    }
    let year = i32::try_from(y).ok()?;
    if (1950..=2100).contains(&year) {
        Some(year)
    } else {
        None
    }
}

fn encode_uri_component(text: &str) -> String {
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
    fn parses_url_id_and_slug() {
        assert_eq!(
            parse_game_identifier("https://mooncellar.space/games/tsukihime-remake?tab=info")
                .unwrap(),
            GameLookup::Slug("tsukihime-remake".to_string())
        );
        assert_eq!(
            parse_game_identifier("65f100000000000000000001").unwrap(),
            GameLookup::Id("65f100000000000000000001".to_string())
        );
        assert_eq!(
            parse_game_identifier("mahoyo").unwrap(),
            GameLookup::Slug("mahoyo".to_string())
        );
        assert!(parse_game_identifier("   ").is_err());
    }

    #[test]
    fn parses_mooncellar_game_json() {
        let raw = json!({
            "_id": "65f100000000000000000001",
            "slug": "hollow-knight",
            "name": "Hollow Knight",
            "cover": "https://cdn.example/cover.png",
            "bannerImage": "https://cdn.example/banner.png",
            "backgroundImage": "https://cdn.example/bg.png",
            "artworks": ["https://cdn.example/art1.png"],
            "averageRating": 9.0,
            "ratingsCount": 42,
            "igdb": { "total_rating": 88.0 },
            "genres": ["Metroidvania", "Action"],
            "steam": { "appId": 367520, "name": "Hollow Knight" }
        });
        let game = parse_game_json(&raw).expect("should parse");
        assert_eq!(game.id, "65f100000000000000000001");
        assert_eq!(game.slug, "hollow-knight");
        assert_eq!(game.steam_app_id, Some(367520));
        assert_eq!(game.cover.as_deref(), Some("https://cdn.example/cover.png"));
        assert_eq!(game.rating, Some(8.9));
        assert_eq!(game.ratings_count, Some(42));
        assert_eq!(game.genres, vec!["Metroidvania", "Action"]);
    }

    #[test]
    fn resolves_platform_ids_and_release_dates_fallback() {
        let mut pmap = HashMap::new();
        pmap.insert("p1".to_string(), "PC (Microsoft Windows)".to_string());
        pmap.insert("p2".to_string(), "Nintendo Switch".to_string());
        let raw = json!({
            "_id": "65f100000000000000000002",
            "slug": "hollow-knight",
            "name": "Hollow Knight",
            "release_dates": [
                { "year": 2018, "platformId": "p2" },
                { "year": 2017, "platformId": "p1" }
            ],
            "platformIds": ["p1", "p2", "p1"]
        });
        let game = parse_game_json_with_platforms(&raw, Some(&pmap)).expect("should parse");
        assert_eq!(game.release_year, Some(2017));
        assert_eq!(
            game.platforms,
            vec!["PC (Microsoft Windows)", "Nintendo Switch"]
        );
    }

    #[test]
    fn parses_playthrough_and_rating_json() {
        let pt = parse_playthrough_json(&json!({
            "_id": "pt1",
            "userId": "u1",
            "gameId": "g1",
            "category": "playing",
            "time": 12.5,
            "isMastered": true,
            "comment": "Great game"
        }))
        .expect("should parse playthrough");
        assert_eq!(pt.id, "pt1");
        assert_eq!(pt.category, "playing");
        assert_eq!(pt.time, Some(12.5));
        assert!(pt.is_mastered);

        let rt = parse_user_rating_json(&json!({
            "_id": "r1",
            "userId": "u1",
            "gameId": "g1",
            "rating": 9
        }))
        .expect("should parse rating");
        assert_eq!(rt.id, "r1");
        assert_eq!(rt.rating, Some(9.0));
    }

    #[test]
    fn config_defaults_enable_scrobbling() {
        let cfg = MoonCellarConfig::default();
        assert!(cfg.scrobbling_enabled);
        assert_eq!(cfg.normalized_api_url(), DEFAULT_API_BASE_URL);
        assert_eq!(
            cfg.game_url("mahoyo"),
            "https://mooncellar.space/games/mahoyo"
        );
    }
}
