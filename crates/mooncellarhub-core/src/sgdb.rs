//! SteamGridDB icon lookup used when generating `.desktop` files.

use crate::http;
use anyhow::{Context, Result};
use std::path::Path;

/// Public API key shipped with MoonCellarHub, overridable with `MOONCELLARHUB_SGDB_TOKEN`.
const DEFAULT_TOKEN: &str = "4b651cdf8aaa440703430ad6c1a318fd";
const API: &str = "https://www.steamgriddb.com/api/v2";

#[derive(Debug, Clone)]
pub struct IconFetcher {
    pub token: String,
}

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

    pub fn search_game_id(&self, name: &str) -> Result<Option<u64>> {
        let url = format!("{}/search/autocomplete/{}", API, encode(name));
        let json = http::get_json(&url, Some(&self.auth()))
            .with_context(|| format!("SteamGridDB search failed for {}", name))?;
        Ok(json["data"].get(0).and_then(|item| item["id"].as_u64()))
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
        curl_into(&url, dest)?;
        Ok(true)
    }
}

/// Icon downloads are small; a plain curl with `--output` is enough.
fn curl_into(url: &str, dest: &Path) -> Result<()> {
    let out = crate::shell::run(&format!(
        "curl -sSL --fail --max-time 60 -A \"MoonCellarHub/0.1\" -o \"{}\" \"{}\"",
        dest.display(),
        url
    ));
    if out.ok() {
        Ok(())
    } else {
        anyhow::bail!("icon download failed: {}", out.error_line())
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
