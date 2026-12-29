//! Per-domain authentication and cookie storage (`site-auth.json`, mode 0600 on Unix).
//!
//! Used by authenticated live providers (such as F95Zone and RPDL) as well as
//! user-configured external JSON download sources that sit behind login or Cloudflare.

use crate::paths::HubPaths;
use crate::store;
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SiteAuthEntry {
    pub domain: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub cookie: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub user_agent: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub authorization: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_verified_unix: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_status: Option<String>,
}

impl Default for SiteAuthEntry {
    fn default() -> Self {
        Self {
            domain: String::new(),
            enabled: true,
            cookie: String::new(),
            user_agent: String::new(),
            authorization: String::new(),
            headers: BTreeMap::new(),
            last_verified_unix: None,
            last_status: None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SiteAuthStore {
    #[serde(default)]
    pub sites: BTreeMap<String, SiteAuthEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SiteAuthTestResult {
    pub domain: String,
    pub ok: bool,
    pub status: String,
    pub message: String,
}

/// Normalizes a domain or URL to a lowercase bare hostname without `www.` or port.
pub fn normalize_domain(raw: &str) -> String {
    let mut s = raw.trim().to_ascii_lowercase();
    if let Some((_, rest)) = s.split_once("://") {
        s = rest.to_string();
    }
    if let Some((host, _)) = s.split_once('/') {
        s = host.to_string();
    }
    if let Some((host, _)) = s.split_once('?') {
        s = host.to_string();
    }
    if let Some((host, _)) = s.split_once('#') {
        s = host.to_string();
    }
    if let Some((host, _)) = s.split_once(':') {
        s = host.to_string();
    }
    let trimmed = s.trim().trim_start_matches('.');
    trimmed.strip_prefix("www.").unwrap_or(trimmed).to_string()
}

/// Extracts the normalized hostname from an HTTP(S) URL.
pub fn host_from_url(url: &str) -> Option<String> {
    let trimmed = url.trim();
    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_part = authority.rsplit('@').next().unwrap_or(authority);
    let host = host_part.split(':').next().unwrap_or("").trim();
    if host.is_empty() {
        return None;
    }
    Some(normalize_domain(host))
}

fn domain_matches(cookie_domain: &str, target_domain: &str) -> bool {
    let cd = normalize_domain(cookie_domain);
    let td = normalize_domain(target_domain);
    if cd.is_empty() || td.is_empty() {
        return true;
    }
    td == cd || td.ends_with(&format!(".{}", cd)) || cd.ends_with(&format!(".{}", td))
}

/// Parses cookies from any of:
/// 1. Cookie-Editor JSON array (`[{"name": "...", "value": "...", "domain": "..."}]`)
/// 2. Netscape `cookies.txt` format (7 tab-separated columns, supporting `#HttpOnly_`)
/// 3. Raw `Cookie` header (`Cookie: a=1; b=2` or `a=1; b=2`)
pub fn parse_cookie_input(raw: &str, domain_filter: Option<&str>) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    // 1. JSON array (Cookie-Editor / browser export)
    if trimmed.starts_with('[') {
        if let Ok(Value::Array(items)) = serde_json::from_str::<Value>(trimmed) {
            let mut pairs: BTreeMap<String, String> = BTreeMap::new();
            for item in items {
                let Some(obj) = item.as_object() else {
                    continue;
                };
                if let Some(target) = domain_filter {
                    if let Some(cd) = obj.get("domain").and_then(Value::as_str) {
                        if !domain_matches(cd, target) {
                            continue;
                        }
                    }
                }
                let Some(name) = obj
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty() && !s.contains(['\r', '\n', ';', '=']))
                else {
                    continue;
                };
                let value = obj
                    .get("value")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if value.contains(['\r', '\n', ';']) {
                    continue;
                }
                pairs.insert(name.to_string(), value.to_string());
            }
            if !pairs.is_empty() {
                return pairs
                    .into_iter()
                    .map(|(k, v)| format!("{}={}", k, v))
                    .collect::<Vec<_>>()
                    .join("; ");
            }
        }
    }

    // 2. Netscape cookies.txt
    let mut netscape_pairs: BTreeMap<String, String> = BTreeMap::new();
    let mut saw_netscape = false;
    for line in trimmed.lines() {
        let l = line.trim();
        if l.is_empty() {
            continue;
        }
        let effective = if let Some(rest) = l.strip_prefix("#HttpOnly_") {
            rest
        } else if l.starts_with('#') {
            continue;
        } else {
            l
        };
        let cols: Vec<&str> = effective.split('\t').collect();
        if cols.len() >= 7 {
            saw_netscape = true;
            let cookie_domain = cols[0].trim();
            if let Some(target) = domain_filter {
                if !domain_matches(cookie_domain, target) {
                    continue;
                }
            }
            let name = cols[5].trim();
            let value = cols[6].trim();
            if !name.is_empty()
                && !name.contains(['\r', '\n', ';', '='])
                && !value.contains(['\r', '\n', ';'])
            {
                netscape_pairs.insert(name.to_string(), value.to_string());
            }
        }
    }
    if saw_netscape {
        return netscape_pairs
            .into_iter()
            .map(|(k, v)| format!("{}={}", k, v))
            .collect::<Vec<_>>()
            .join("; ");
    }

    // 3. Raw Cookie header (possibly multiline or prefixed with "Cookie:")
    let cleaned = trimmed
        .strip_prefix("Cookie:")
        .or_else(|| trimmed.strip_prefix("cookie:"))
        .unwrap_or(trimmed);
    let mut pairs: BTreeMap<String, String> = BTreeMap::new();
    for segment in cleaned.split([';', '\n', '\r']) {
        let part = segment.trim();
        if part.is_empty() {
            continue;
        }
        if let Some((k, v)) = part.split_once('=') {
            let name = k.trim();
            let value = v.trim();
            if !name.is_empty()
                && !name.contains(['\r', '\n', ';'])
                && !value.contains(['\r', '\n', ';'])
            {
                pairs.insert(name.to_string(), value.to_string());
            }
        }
    }
    pairs
        .into_iter()
        .map(|(k, v)| format!("{}={}", k, v))
        .collect::<Vec<_>>()
        .join("; ")
}

pub fn load_store(paths: &HubPaths) -> SiteAuthStore {
    let path = paths.site_auth_file();
    if !path.is_file() {
        return SiteAuthStore::default();
    }
    store::read_json(&path).unwrap_or_default()
}

pub fn save_store(paths: &HubPaths, data: &SiteAuthStore) -> Result<()> {
    let path = paths.site_auth_file();
    store::write_json(&path, data)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

pub fn upsert_entry(paths: &HubPaths, mut entry: SiteAuthEntry) -> Result<SiteAuthStore> {
    let domain = normalize_domain(&entry.domain);
    if domain.is_empty() {
        bail!("Site domain cannot be empty");
    }
    entry.domain = domain.clone();
    entry.cookie = parse_cookie_input(&entry.cookie, Some(&domain));
    entry.user_agent = entry
        .user_agent
        .replace(['\r', '\n'], " ")
        .trim()
        .to_string();
    entry.authorization = entry
        .authorization
        .replace(['\r', '\n'], " ")
        .trim()
        .to_string();
    entry.headers.retain(|k, v| {
        let kt = k.trim();
        let vt = v.trim();
        !kt.is_empty() && !vt.is_empty() && !kt.contains(['\r', '\n']) && !vt.contains(['\r', '\n'])
    });

    let mut data = load_store(paths);
    data.sites.insert(domain, entry);
    save_store(paths, &data)?;
    Ok(data)
}

pub fn remove_entry(paths: &HubPaths, domain: &str) -> Result<SiteAuthStore> {
    let key = normalize_domain(domain);
    let mut data = load_store(paths);
    data.sites.remove(&key);
    save_store(paths, &data)?;
    Ok(data)
}

/// Finds the best matching enabled [`SiteAuthEntry`] for `url` (exact domain or parent domain).
pub fn find_entry_for_url<'a>(
    data: &'a SiteAuthStore,
    url: &str,
) -> Option<&'a SiteAuthEntry> {
    let host = host_from_url(url)?;
    if let Some(exact) = data.sites.get(&host).filter(|e| e.enabled) {
        return Some(exact);
    }
    // Check parent domains (longest match wins).
    let mut best: Option<&SiteAuthEntry> = None;
    for (domain, entry) in &data.sites {
        if !entry.enabled || domain.is_empty() {
            continue;
        }
        if host.ends_with(&format!(".{}", domain)) {
            if best.map(|b| domain.len() > b.domain.len()).unwrap_or(true) {
                best = Some(entry);
            }
        }
    }
    best
}

/// Builds HTTP headers from an enabled [`SiteAuthEntry`] matching `url`.
pub fn headers_for_url(data: &SiteAuthStore, url: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Some(entry) = find_entry_for_url(data, url) else {
        return out;
    };
    for (k, v) in &entry.headers {
        out.insert(k.clone(), v.clone());
    }
    if !entry.cookie.trim().is_empty() {
        out.insert("Cookie".to_string(), entry.cookie.trim().to_string());
    }
    if !entry.user_agent.trim().is_empty() {
        out.insert("User-Agent".to_string(), entry.user_agent.trim().to_string());
    }
    if !entry.authorization.trim().is_empty() {
        out.insert(
            "Authorization".to_string(),
            entry.authorization.trim().to_string(),
        );
    }
    out
}

/// Merges site-auth headers for `url` with explicit `base` headers (`base` wins on conflict).
pub fn merge_headers_for_url(
    paths: &HubPaths,
    url: &str,
    base: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let data = load_store(paths);
    let mut merged = headers_for_url(&data, url);
    for (k, v) in base {
        // Remove any case-insensitive duplicate before inserting explicit override.
        let existing_key = merged
            .keys()
            .find(|mk| mk.eq_ignore_ascii_case(k))
            .cloned();
        if let Some(old) = existing_key {
            merged.remove(&old);
        }
        merged.insert(k.clone(), v.clone());
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_domains_and_urls() {
        assert_eq!(normalize_domain("https://www.F95Zone.to/threads/123/"), "f95zone.to");
        assert_eq!(normalize_domain(".dl.rpdl.net:443"), "dl.rpdl.net");
        assert_eq!(
            host_from_url("https://www.f95zone.to/sam/latest_alpha/latest_data.php"),
            Some("f95zone.to".to_string())
        );
    }

    #[test]
    fn parses_raw_json_and_netscape_cookies() {
        assert_eq!(
            parse_cookie_input("Cookie: xf_user=123; xf_session=abc; cf_clearance=xyz", Some("f95zone.to")),
            "cf_clearance=xyz; xf_session=abc; xf_user=123"
        );

        let json_input = r#"[
            {"name": "xf_user", "value": "42", "domain": ".f95zone.to"},
            {"name": "other", "value": "99", "domain": "example.com"}
        ]"#;
        assert_eq!(parse_cookie_input(json_input, Some("f95zone.to")), "xf_user=42");

        let netscape = "\
# Netscape HTTP Cookie File
#HttpOnly_.f95zone.to\tTRUE\t/\tTRUE\t1900000000\txf_session\tsess123
.f95zone.to\tTRUE\t/\tTRUE\t1900000000\txf_user\tuser99
.other.org\tTRUE\t/\tTRUE\t1900000000\tfoo\tbar
";
        assert_eq!(
            parse_cookie_input(netscape, Some("f95zone.to")),
            "xf_session=sess123; xf_user=user99"
        );
    }

    #[test]
    fn matches_exact_and_subdomain_entries() {
        let mut store = SiteAuthStore::default();
        store.sites.insert(
            "f95zone.to".to_string(),
            SiteAuthEntry {
                domain: "f95zone.to".to_string(),
                enabled: true,
                cookie: "xf_user=1".to_string(),
                user_agent: "CustomUA/1.0".to_string(),
                ..Default::default()
            },
        );
        let h = headers_for_url(&store, "https://attachments.f95zone.to/file.png");
        assert_eq!(h.get("Cookie").map(String::as_str), Some("xf_user=1"));
        assert_eq!(h.get("User-Agent").map(String::as_str), Some("CustomUA/1.0"));
    }
}
