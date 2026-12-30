//! Jackett JSON API client (`/api/v2.0/indexers/all/results`).
//!
//! When the user configures a Jackett URL and API key in Settings, game release
//! matching queries Jackett alongside local/remote JSON download sources.

use crate::http;
use crate::mooncellar::MoonCellarGame;
use crate::sources::{MatchedRelease, SourceRelease};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct JackettTestResult {
    pub ok: bool,
    pub indexers_count: usize,
    pub message: String,
}

#[derive(Debug, Deserialize)]
struct JackettApiResponse {
    #[serde(rename = "Results", default)]
    results: Vec<JackettResultItem>,
    #[serde(rename = "Indexers", default)]
    indexers: Vec<JackettIndexerInfo>,
}

#[derive(Debug, Deserialize)]
struct JackettIndexerInfo {
    #[serde(rename = "Name", default)]
    #[allow(dead_code)]
    name: String,
    #[serde(rename = "Results", default)]
    #[allow(dead_code)]
    results: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct JackettResultItem {
    #[serde(rename = "Tracker", default)]
    tracker: Option<String>,
    #[serde(rename = "TrackerId", default)]
    tracker_id: Option<String>,
    #[serde(rename = "Title", default)]
    title: String,
    #[serde(rename = "Link", default)]
    link: Option<String>,
    #[serde(rename = "MagnetUri", default)]
    magnet_uri: Option<String>,
    #[serde(rename = "Size", default)]
    size: Option<u64>,
    #[serde(rename = "Seeders", default)]
    seeders: Option<u64>,
    #[serde(rename = "PublishDate", default)]
    publish_date: Option<String>,
    #[serde(rename = "CategoryDesc", default)]
    category_desc: Option<String>,
    #[serde(rename = "Category", default)]
    categories: Vec<u32>,
}

fn platform_from_jackett(category_desc: Option<&str>, categories: &[u32]) -> Option<String> {
    if let Some(desc) = category_desc.map(str::trim).filter(|s| !s.is_empty()) {
        let lower = desc.to_ascii_lowercase();
        if lower.starts_with("pc/games") || lower == "pc" {
            return Some("PC".to_string());
        }
        if let Some(rest) = desc.strip_prefix("Console/").or_else(|| desc.strip_prefix("console/")) {
            let sub = rest.trim();
            if !sub.is_empty() && !sub.eq_ignore_ascii_case("other") {
                return Some(sub.to_string());
            }
        }
    }
    for &cat in categories {
        let mapped = match cat {
            4050 => Some("PC"),
            1010 => Some("NDS"),
            1020 => Some("PSP"),
            1030 => Some("Wii"),
            1040 => Some("Xbox"),
            1050 => Some("Xbox 360"),
            1080 => Some("PS3"),
            1110 => Some("3DS"),
            1120 => Some("PS Vita"),
            1130 => Some("Wii U"),
            1140 => Some("Xbox One"),
            1180 => Some("PS4"),
            _ => None,
        };
        if let Some(name) = mapped {
            return Some(name.to_string());
        }
    }
    None
}

fn url_encode_query(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push_str("%20"),
            other => out.push_str(&format!("%{:02X}", other)),
        }
    }
    out
}

/// Normalizes a user-provided Jackett URL (base URL, results URL, or Torznab URL)
/// into the Jackett JSON results endpoint.
pub fn normalize_results_endpoint(raw_url: &str) -> Result<String> {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() {
        bail!("Jackett URL is empty");
    }
    if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
        bail!("Jackett URL must start with http:// or https://");
    }
    let without_query = trimmed.split(['?', '#']).next().unwrap_or(trimmed);
    let mut cleaned = without_query.trim_end_matches('/').to_string();

    if cleaned.to_ascii_lowercase().ends_with("/torznab") {
        let new_len = cleaned.len() - "/torznab".len();
        cleaned.truncate(new_len);
        cleaned = cleaned.trim_end_matches('/').to_string();
    }

    let lower = cleaned.to_ascii_lowercase();
    if lower.contains("/api/v2.0/indexers/") && lower.ends_with("/results") {
        Ok(cleaned)
    } else if lower.ends_with("/api/v2.0") {
        Ok(format!("{}/indexers/all/results", cleaned))
    } else {
        Ok(format!("{}/api/v2.0/indexers/all/results", cleaned))
    }
}

fn format_bytes_human(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{} B", bytes)
    }
}

fn normalize_title(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_space = true;
    for ch in s.chars() {
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
            prev_space = false;
        } else if !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }
    out.trim().to_string()
}

fn title_tokens(norm: &str) -> HashSet<String> {
    norm.split_whitespace()
        .filter(|tok| tok.len() >= 2)
        .map(str::to_string)
        .collect()
}

fn score_jackett_title(
    release_title: &str,
    norm_game: &str,
    game_tokens: &HashSet<String>,
    seeders: u64,
) -> Option<u32> {
    let norm_rel = normalize_title(release_title);
    if norm_rel.is_empty() {
        return None;
    }

    let base_score = if !norm_game.is_empty() && norm_rel == norm_game {
        90
    } else if !norm_game.is_empty() && norm_rel.starts_with(norm_game) && norm_game.len() >= 4 {
        82
    } else if !norm_game.is_empty() && norm_rel.contains(norm_game) && norm_game.len() >= 5 {
        75
    } else if !game_tokens.is_empty() {
        let rel_tokens = title_tokens(&norm_rel);
        let overlap = game_tokens.intersection(&rel_tokens).count();
        if overlap == 0 {
            return None;
        }
        let ratio = (overlap as f32) / (game_tokens.len() as f32);
        if ratio >= 0.85 {
            70
        } else if ratio >= 0.65 && overlap >= 2 {
            58
        } else if overlap >= 1 && seeders > 0 {
            42
        } else {
            return None;
        }
    } else {
        40
    };

    // Slight boost for healthy seed counts while staying below exact-ID matches (95-100).
    let seeder_bonus = match seeders {
        50.. => 5,
        10..=49 => 3,
        1..=9 => 1,
        0 => 0,
    };
    Some((base_score + seeder_bonus).min(92))
}

fn parse_jackett_results(raw_json: &str, game: &MoonCellarGame) -> Result<Vec<MatchedRelease>> {
    let parsed: JackettApiResponse =
        serde_json::from_str(raw_json).context("Invalid Jackett JSON response")?;

    let norm_game = normalize_title(&game.name);
    let game_tokens = title_tokens(&norm_game);

    let mut ranked: Vec<(u32, u64, MatchedRelease)> = Vec::new();
    for item in parsed.results {
        let title = item.title.trim().to_string();
        if title.is_empty() {
            continue;
        }

        let mut uris = Vec::new();
        if let Some(magnet) = item
            .magnet_uri
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            uris.push(magnet.to_string());
        }
        if let Some(link) = item.link.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            if !uris.iter().any(|u| u == link) {
                uris.push(link.to_string());
            }
        }
        if uris.is_empty() {
            continue;
        }

        let seeders = item.seeders.unwrap_or(0);
        let Some(score) = score_jackett_title(&title, &norm_game, &game_tokens, seeders) else {
            continue;
        };

        let tracker_name = item
            .tracker
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Jackett");
        let tracker_id = item
            .tracker_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("all");

        let size_str = match (item.size.filter(|&s| s > 0), item.seeders) {
            (Some(sz), Some(s)) => Some(format!("{} · S:{}", format_bytes_human(sz), s)),
            (Some(sz), None) => Some(format_bytes_human(sz)),
            (None, Some(s)) => Some(format!("S:{}", s)),
            (None, None) => None,
        };

        let upload_date = item
            .publish_date
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.get(..10).unwrap_or(s).to_string());

        let platform = platform_from_jackett(item.category_desc.as_deref(), &item.categories);

        ranked.push((
            score,
            seeders,
            MatchedRelease {
                source_id: format!("jackett:{}", tracker_id),
                source_name: format!("Jackett · {}", tracker_name),
                score,
                release: SourceRelease {
                    title,
                    uris,
                    upload_date,
                    file_size: size_str,
                    mooncellar_id: None,
                    mooncellar_slug: None,
                    steam_app_id: None,
                    version: None,
                    platform,
                    executable_hint: None,
                    headers: BTreeMap::new(),
                },
                headers: BTreeMap::new(),
            },
        ));
    }

    ranked.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| b.1.cmp(&a.1))
            .then_with(|| a.2.release.title.cmp(&b.2.release.title))
    });
    ranked.truncate(30);
    Ok(ranked.into_iter().map(|(_, _, m)| m).collect())
}

/// Queries the configured Jackett instance for releases matching `game`.
pub fn search_releases(
    jackett_url: &str,
    api_key: &str,
    game: &MoonCellarGame,
) -> Result<Vec<MatchedRelease>> {
    let key = api_key.trim();
    let query = game.name.trim();
    if key.is_empty() || query.is_empty() {
        return Ok(Vec::new());
    }

    let endpoint = normalize_results_endpoint(jackett_url)?;
    let url = format!(
        "{}?apikey={}&Query={}",
        endpoint,
        url_encode_query(key),
        url_encode_query(query)
    );

    let mut headers = BTreeMap::new();
    headers.insert("Accept".to_string(), "application/json".to_string());

    let resp = http::request_with_map("GET", &url, None, &headers, 20, true)?;
    if resp.status == 401 || resp.status == 403 {
        bail!("Jackett rejected the API key (HTTP {})", resp.status);
    }
    if resp.status >= 400 {
        bail!("Jackett returned HTTP {}", resp.status);
    }

    parse_jackett_results(&resp.body, game)
}

/// Verifies connectivity and API key validity against Jackett.
pub fn test_connection(jackett_url: &str, api_key: &str) -> Result<JackettTestResult> {
    let key = api_key.trim();
    if key.is_empty() {
        bail!("Jackett API key is empty");
    }

    let endpoint = normalize_results_endpoint(jackett_url)?;
    let url = format!("{}?apikey={}&Query=", endpoint, url_encode_query(key));

    let mut headers = BTreeMap::new();
    headers.insert("Accept".to_string(), "application/json".to_string());

    let resp = http::request_with_map("GET", &url, None, &headers, 15, true)?;
    if resp.status == 401 || resp.status == 403 {
        return Ok(JackettTestResult {
            ok: false,
            indexers_count: 0,
            message: format!("Invalid Jackett API key (HTTP {})", resp.status),
        });
    }
    if resp.status >= 400 {
        return Ok(JackettTestResult {
            ok: false,
            indexers_count: 0,
            message: format!("Jackett returned HTTP {}", resp.status),
        });
    }

    let parsed: JackettApiResponse =
        serde_json::from_str(&resp.body).context("Unexpected response from Jackett API")?;
    let count = parsed.indexers.len();
    Ok(JackettTestResult {
        ok: true,
        indexers_count: count,
        message: format!("Connected to Jackett ({} indexer(s) active)", count),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_game(name: &str) -> MoonCellarGame {
        serde_json::from_value(serde_json::json!({
            "id": "game-1",
            "slug": "hollow-knight",
            "name": name
        }))
        .unwrap()
    }

    #[test]
    fn normalizes_jackett_urls() {
        assert_eq!(
            normalize_results_endpoint("http://127.0.0.1:9117").unwrap(),
            "http://127.0.0.1:9117/api/v2.0/indexers/all/results"
        );
        assert_eq!(
            normalize_results_endpoint("http://localhost:9117/").unwrap(),
            "http://localhost:9117/api/v2.0/indexers/all/results"
        );
        assert_eq!(
            normalize_results_endpoint(
                "http://127.0.0.1:9117/api/v2.0/indexers/all/results/torznab/"
            )
            .unwrap(),
            "http://127.0.0.1:9117/api/v2.0/indexers/all/results"
        );
        assert_eq!(
            normalize_results_endpoint(
                "https://jackett.example.org/api/v2.0/indexers/custom/results?apikey=old"
            )
            .unwrap(),
            "https://jackett.example.org/api/v2.0/indexers/custom/results"
        );
    }

    #[test]
    fn parses_jackett_results_and_ranks_by_relevance_and_seeders() {
        let raw = r#"{
            "Indexers": [{"Name": "TrackerA", "Results": 2}],
            "Results": [
                {
                    "Tracker": "TrackerA",
                    "TrackerId": "trackera",
                    "Title": "Hollow Knight v1.5.78 [GOG]",
                    "Link": "http://127.0.0.1:9117/dl/trackera/1.torrent",
                    "MagnetUri": "magnet:?xt=urn:btih:abcdef",
                    "Size": 8053063680,
                    "Seeders": 55,
                    "PublishDate": "2026-02-14T10:00:00Z"
                },
                {
                    "Tracker": "TrackerB",
                    "TrackerId": "trackerb",
                    "Title": "Hollow Knight Soundtrack",
                    "Link": "http://127.0.0.1:9117/dl/trackerb/2.torrent",
                    "MagnetUri": null,
                    "Size": 209715200,
                    "Seeders": 3,
                    "PublishDate": "2025-11-01T00:00:00Z"
                },
                {
                    "Tracker": "TrackerB",
                    "TrackerId": "trackerb",
                    "Title": "Unrelated Movie 1080p",
                    "MagnetUri": "magnet:?xt=urn:btih:999999",
                    "Size": 1073741824,
                    "Seeders": 100
                }
            ]
        }"#;

        let matches = parse_jackett_results(raw, &sample_game("Hollow Knight")).unwrap();
        assert_eq!(matches.len(), 2);
        assert_eq!(matches[0].source_name, "Jackett · TrackerA");
        assert_eq!(matches[0].release.uris.len(), 2);
        assert!(matches[0].release.uris[0].starts_with("magnet:"));
        assert_eq!(matches[0].release.file_size.as_deref(), Some("7.50 GB · S:55"));
        assert_eq!(matches[0].release.upload_date.as_deref(), Some("2026-02-14"));
        assert_eq!(matches[1].source_name, "Jackett · TrackerB");
        assert_eq!(matches[1].release.uris.len(), 1);
    }
}
