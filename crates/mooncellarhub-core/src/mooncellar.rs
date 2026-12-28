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

pub const DEFAULT_API_BASE_URL: &str = "https://api.mooncellar.space";
pub const DEFAULT_WEB_BASE_URL: &str = "https://mooncellar.space";
const ADULT_CONSENT_HEADER: &str = "x-adult-consent";
const PRESENCE_TIMEOUT_SECS: u64 = 5;
const API_TIMEOUT_SECS: u64 = 25;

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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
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
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MoonCellarSearchResult {
    pub results: Vec<MoonCellarGame>,
    pub total: u64,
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

        let results = if let Some(arr) = json.get("results").and_then(Value::as_array) {
            arr.iter().filter_map(parse_game_json).collect()
        } else if let Some(arr) = json.as_array() {
            arr.iter().filter_map(parse_game_json).collect()
        } else {
            Vec::new()
        };
        let total = json
            .get("total")
            .and_then(Value::as_u64)
            .unwrap_or(results.len() as u64);

        Ok(MoonCellarSearchResult { results, total })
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
        parse_game_json(&json)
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
        parse_game_json(&json)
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
                // Always overwrite=false here so slots already filled by MoonCellar are never clobbered.
                if let Ok(downloaded) = sgdb.download_all_artwork(
                    paths,
                    launcher_name,
                    sgdb_id,
                    false,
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
        });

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
    if ts <= 0 {
        return None;
    }
    let secs = if ts > 10_000_000_000 { ts / 1000 } else { ts };
    // Approximate Gregorian year from Unix timestamp (accurate for display year).
    let days = secs.div_euclid(86_400);
    let year = 1970 + ((days as f64) / 365.2425).floor() as i32;
    if (1970..=2100).contains(&year) {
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
            "steam": { "appId": 367520, "name": "Hollow Knight" }
        });
        let game = parse_game_json(&raw).expect("should parse");
        assert_eq!(game.id, "65f100000000000000000001");
        assert_eq!(game.slug, "hollow-knight");
        assert_eq!(game.steam_app_id, Some(367520));
        assert_eq!(game.cover.as_deref(), Some("https://cdn.example/cover.png"));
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
