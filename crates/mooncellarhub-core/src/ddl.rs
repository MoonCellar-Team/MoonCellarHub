//! Direct-download (DDL) file-host classification and URL resolution.
//!
//! Resolves supported file-host landing pages (Pixeldrain, BuzzHeavier, GoFile, Catbox)
//! into direct file download URLs for `curl`, and identifies unsupported hosts that
//! should be opened in the user's browser instead.

use crate::http;
use crate::shell;
use crate::site_auth::host_from_url;
use anyhow::{bail, Context, Result};
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::Write;
use std::process::{Command, Stdio};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedDdl {
    pub url: String,
    pub headers: BTreeMap<String, String>,
    pub filename_hint: Option<String>,
}

/// Maps a URL's hostname to a canonical host identifier (e.g. `"pixeldrain"`, `"buzzheavier"`).
pub fn classify_host(url: &str) -> String {
    let Some(host) = host_from_url(url) else {
        return "unknown".to_string();
    };
    classify_domain(&host)
}

pub fn classify_domain(domain: &str) -> String {
    let d = domain.trim().to_ascii_lowercase();
    let d = d.strip_prefix("www.").unwrap_or(&d);

    let matches_any = |suffixes: &[&str]| {
        suffixes
            .iter()
            .any(|s| d == *s || d.ends_with(&format!(".{}", s)))
    };

    if matches_any(&["pixeldrain.com", "pixeldrain.net", "pixeldra.in"]) {
        return "pixeldrain".to_string();
    }
    if matches_any(&["buzzheavier.com", "bzzhr.to", "bzzhr.co"]) {
        return "buzzheavier".to_string();
    }
    if matches_any(&["gofile.io"]) {
        return "gofile".to_string();
    }
    if matches_any(&["mega.nz", "mega.co.nz"]) {
        return "mega".to_string();
    }
    if matches_any(&["catbox.moe", "litterbox.catbox.moe"]) {
        return "catbox".to_string();
    }
    if matches_any(&["mediafire.com"]) {
        return "mediafire".to_string();
    }
    if matches_any(&["workupload.com"]) {
        return "workupload".to_string();
    }
    if matches_any(&["datanodes.to"]) {
        return "datanodes".to_string();
    }
    if matches_any(&["1fichier.com", "alterupload.com", "dl4free.com"]) {
        return "1fichier".to_string();
    }
    if matches_any(&["mixdrop.ag", "mixdrop.co", "mixdrop.to", "mixdrop.sx", "mxdrop.to"]) {
        return "mixdrop".to_string();
    }
    if matches_any(&["vikingfile.com", "vik1ngfile.site"]) {
        return "vikingfile".to_string();
    }
    if matches_any(&["akirabox.com", "akirabox.to"]) {
        return "akirabox".to_string();
    }
    if matches_any(&["krakenfiles.com"]) {
        return "krakenfiles".to_string();
    }
    if matches_any(&["uploadhaven.com"]) {
        return "uploadhaven".to_string();
    }
    if matches_any(&["drive.google.com", "drive.usercontent.google.com"]) {
        return "gdrive".to_string();
    }
    if matches_any(&["dropbox.com", "dropboxusercontent.com"]) {
        return "dropbox".to_string();
    }
    if matches_any(&["onedrive.live.com", "1drv.ms"]) {
        return "onedrive".to_string();
    }
    if matches_any(&["files.fm"]) {
        return "filesfm".to_string();
    }

    if d.is_empty() {
        "unknown".to_string()
    } else {
        d.to_string()
    }
}

/// Infers a canonical host ID from human-readable link text (e.g. `"Pixeldrain"`, `"BZZHR"`).
pub fn classify_label(label: &str) -> Option<String> {
    let norm: String = label
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if norm.is_empty() {
        return None;
    }
    if norm.contains("pixeldrain") || norm == "pd" {
        return Some("pixeldrain".to_string());
    }
    if norm.contains("buzzheavier") || norm.contains("bzzhr") || norm == "bh" {
        return Some("buzzheavier".to_string());
    }
    if norm.contains("gofile") || norm == "gf" {
        return Some("gofile".to_string());
    }
    if norm.contains("mega") {
        return Some("mega".to_string());
    }
    if norm.contains("mediafire") || norm == "mf" {
        return Some("mediafire".to_string());
    }
    if norm.contains("workupload") || norm == "wu" {
        return Some("workupload".to_string());
    }
    if norm.contains("datanodes") || norm == "dn" {
        return Some("datanodes".to_string());
    }
    if norm.contains("1fichier") {
        return Some("1fichier".to_string());
    }
    if norm.contains("mixdrop") {
        return Some("mixdrop".to_string());
    }
    if norm.contains("vikingfile") {
        return Some("vikingfile".to_string());
    }
    if norm.contains("akirabox") {
        return Some("akirabox".to_string());
    }
    if norm.contains("gdrive") || norm.contains("googledrive") {
        return Some("gdrive".to_string());
    }
    if norm.contains("catbox") {
        return Some("catbox".to_string());
    }
    None
}

/// Whether MoonCellarHub can resolve and download from this host directly in-app.
pub fn supports_in_app_download(host: &str) -> bool {
    matches!(
        host,
        "pixeldrain" | "buzzheavier" | "gofile" | "catbox" | "direct"
    )
}

/// Resolves a landing-page URL for supported DDL hosts into a direct file URL.
/// Non-matching URLs are returned unchanged.
pub fn resolve_ddl_url(url: &str, base_headers: &BTreeMap<String, String>) -> Result<ResolvedDdl> {
    let trimmed = url.trim();
    let host = classify_host(trimmed);
    match host.as_str() {
        "pixeldrain" => resolve_pixeldrain(trimmed, base_headers),
        "buzzheavier" => resolve_buzzheavier(trimmed, base_headers),
        "gofile" => resolve_gofile(trimmed, base_headers),
        _ => Ok(ResolvedDdl {
            url: trimmed.to_string(),
            headers: base_headers.clone(),
            filename_hint: None,
        }),
    }
}

fn extract_pixeldrain_id(url: &str) -> Option<String> {
    // Handles https://pixeldrain.com/u/<id> and https://pixeldrain.com/api/file/<id>
    let without_query = url.split(['?', '#']).next().unwrap_or(url);
    let segments: Vec<&str> = without_query.split('/').filter(|s| !s.is_empty()).collect();
    for (idx, seg) in segments.iter().enumerate() {
        if *seg == "u" || *seg == "file" {
            if let Some(id) = segments.get(idx + 1) {
                let clean = id.trim();
                if !clean.is_empty() && clean.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
                    return Some(clean.to_string());
                }
            }
        }
    }
    None
}

fn resolve_pixeldrain(url: &str, base_headers: &BTreeMap<String, String>) -> Result<ResolvedDdl> {
    let Some(id) = extract_pixeldrain_id(url) else {
        return Ok(ResolvedDdl {
            url: url.to_string(),
            headers: base_headers.clone(),
            filename_hint: None,
        });
    };

    let mut filename_hint = None;
    let info_url = format!("https://pixeldrain.com/api/file/{}/info", id);
    if let Ok(resp) = http::request_with_map("GET", &info_url, None, base_headers, 15, true) {
        if resp.status == 200 {
            if let Ok(val) = serde_json::from_str::<Value>(&resp.body) {
                filename_hint = val
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string);
            }
        }
    }

    Ok(ResolvedDdl {
        url: format!("https://pixeldrain.com/api/file/{}?download", id),
        headers: base_headers.clone(),
        filename_hint,
    })
}

fn resolve_buzzheavier(url: &str, base_headers: &BTreeMap<String, String>) -> Result<ResolvedDdl> {
    let clean = url.split(['?', '#']).next().unwrap_or(url).trim_end_matches('/');
    let dl_endpoint = if clean.ends_with("/download") {
        clean.to_string()
    } else {
        format!("{}/download", clean)
    };

    let mut headers = base_headers.clone();
    headers.insert("HX-Request".to_string(), "true".to_string());
    headers.insert("HX-Current-URL".to_string(), clean.to_string());
    headers.insert("Referer".to_string(), clean.to_string());

    let mut cmd = Command::new("curl");
    cmd.args(["-sS", "-D", "-", "-o", "/dev/null", "--max-time", "25", "-K", "-", &dl_endpoint])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    shell::clean_host_command(&mut cmd);

    let config = http::format_curl_config(&headers);
    let mut child = cmd
        .spawn()
        .context("Failed to start curl to resolve BuzzHeavier link")?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(config.as_bytes());
    }
    let out = child
        .wait_with_output()
        .context("Failed to read BuzzHeavier response headers")?;
    if !out.status.success() {
        bail!("BuzzHeavier resolution failed for {}", url);
    }

    let raw_headers = String::from_utf8_lossy(&out.stdout);
    let mut redirect: Option<String> = None;
    for line in raw_headers.lines() {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim();
            if key.eq_ignore_ascii_case("hx-redirect") || key.eq_ignore_ascii_case("location") {
                let val = v.trim();
                if !val.is_empty() {
                    redirect = Some(val.to_string());
                }
            }
        }
    }

    let Some(target) = redirect else {
        bail!("BuzzHeavier did not return a direct download redirect (link may require browser)");
    };

    let direct_url = if target.starts_with("http://") || target.starts_with("https://") {
        target
    } else if target.starts_with('/') {
        let origin = clean
            .split('/')
            .take(3)
            .collect::<Vec<_>>()
            .join("/");
        format!("{}{}", origin, target)
    } else {
        format!("{}/{}", clean, target)
    };

    let mut dl_headers = base_headers.clone();
    dl_headers.insert("Referer".to_string(), clean.to_string());
    Ok(ResolvedDdl {
        url: direct_url,
        headers: dl_headers,
        filename_hint: None,
    })
}

fn extract_gofile_id(url: &str) -> Option<String> {
    let without_query = url.split(['?', '#']).next().unwrap_or(url);
    let segments: Vec<&str> = without_query.split('/').filter(|s| !s.is_empty()).collect();
    for (idx, seg) in segments.iter().enumerate() {
        if *seg == "d" {
            if let Some(id) = segments.get(idx + 1) {
                let clean = id.trim();
                if !clean.is_empty() {
                    return Some(clean.to_string());
                }
            }
        }
    }
    None
}

fn resolve_gofile(url: &str, base_headers: &BTreeMap<String, String>) -> Result<ResolvedDdl> {
    let Some(content_id) = extract_gofile_id(url) else {
        bail!("Unsupported GoFile URL format: {}", url);
    };

    let acct_resp = http::request_with_map(
        "POST",
        "https://api.gofile.io/accounts",
        Some(("application/json", "{}")),
        base_headers,
        20,
        true,
    )
    .context("Failed to create GoFile guest session")?;
    let acct_json: Value =
        serde_json::from_str(&acct_resp.body).context("Invalid JSON from GoFile accounts API")?;
    let token = acct_json
        .pointer("/data/token")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow::anyhow!("GoFile did not return a guest token"))?;

    let mut api_headers = base_headers.clone();
    api_headers.insert("Authorization".to_string(), format!("Bearer {}", token));
    let content_url = format!(
        "https://api.gofile.io/contents/{}?wt=4fd6sg89d7s6",
        content_id
    );
    let content_resp = http::request_with_map("GET", &content_url, None, &api_headers, 20, true)
        .context("Failed to query GoFile folder contents")?;
    let content_json: Value =
        serde_json::from_str(&content_resp.body).context("Invalid JSON from GoFile contents API")?;

    let children = content_json
        .pointer("/data/children")
        .and_then(Value::as_object)
        .ok_or_else(|| anyhow::anyhow!("GoFile link has no downloadable files"))?;

    // Pick the largest file entry in the folder.
    let mut best: Option<(u64, String, Option<String>)> = None;
    for child in children.values() {
        if child.get("type").and_then(Value::as_str) != Some("file") {
            continue;
        }
        let Some(link) = child.get("link").and_then(Value::as_str) else {
            continue;
        };
        let size = child.get("size").and_then(Value::as_u64).unwrap_or(0);
        let name = child
            .get("name")
            .and_then(Value::as_str)
            .map(str::to_string);
        if best.as_ref().map(|b| size >= b.0).unwrap_or(true) {
            best = Some((size, link.to_string(), name));
        }
    }

    let Some((_, direct_link, filename_hint)) = best else {
        bail!("No downloadable file found in GoFile folder");
    };

    let mut dl_headers = base_headers.clone();
    dl_headers.insert("Cookie".to_string(), format!("accountToken={}", token));
    Ok(ResolvedDdl {
        url: direct_link,
        headers: dl_headers,
        filename_hint,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_known_hosts_and_labels() {
        assert_eq!(classify_host("https://pixeldrain.com/u/AbCd1234"), "pixeldrain");
        assert_eq!(classify_host("https://bzzhr.to/abc123"), "buzzheavier");
        assert_eq!(classify_host("https://gofile.io/d/xyz789"), "gofile");
        assert_eq!(classify_host("https://mega.nz/file/abc#key"), "mega");
        assert!(supports_in_app_download("pixeldrain"));
        assert!(supports_in_app_download("buzzheavier"));
        assert!(!supports_in_app_download("mega"));
        assert_eq!(classify_label("Pixeldrain"), Some("pixeldrain".to_string()));
        assert_eq!(classify_label("BZZHR"), Some("buzzheavier".to_string()));
    }

    #[test]
    fn extracts_pixeldrain_and_gofile_ids() {
        assert_eq!(
            extract_pixeldrain_id("https://pixeldrain.com/u/XyZ_99?download"),
            Some("XyZ_99".to_string())
        );
        assert_eq!(
            extract_gofile_id("https://gofile.io/d/abcDEF"),
            Some("abcDEF".to_string())
        );
    }
}
