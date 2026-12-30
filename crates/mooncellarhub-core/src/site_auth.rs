//! Per-domain authentication and cookie storage (`site-auth.json`, mode 0600 on Unix).
//!
//! Used by user-configured authenticated live providers as well as
//! user-configured external JSON download sources that sit behind login or Cloudflare.

use crate::paths::HubPaths;
use crate::shell;
use crate::store;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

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

/// Bulk-imports a list of site auth entries, normalizing domains/cookies and persisting atomically.
/// Returns `(updated_store, imported_count, skipped_count)`.
pub fn import_entries(
    paths: &HubPaths,
    entries: Vec<SiteAuthEntry>,
    overwrite: bool,
) -> Result<(SiteAuthStore, usize, usize)> {
    let mut data = load_store(paths);
    let mut imported = 0usize;
    let mut skipped = 0usize;

    for mut entry in entries {
        let domain = normalize_domain(&entry.domain);
        if domain.is_empty() {
            skipped += 1;
            continue;
        }
        if !overwrite && data.sites.contains_key(&domain) {
            skipped += 1;
            continue;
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
            !kt.is_empty()
                && !vt.is_empty()
                && !kt.contains(['\r', '\n'])
                && !vt.contains(['\r', '\n'])
        });
        data.sites.insert(domain, entry);
        imported += 1;
    }

    if imported > 0 {
        save_store(paths, &data)?;
    }
    Ok((data, imported, skipped))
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserCookieImportResult {
    pub domain: String,
    pub browser: String,
    pub cookie_count: usize,
    pub store: SiteAuthStore,
}

#[derive(Debug, Clone)]
struct BrowserDbCandidate {
    browser_label: String,
    kind: &'static str, // "firefox" | "chromium"
    db_path: PathBuf,
    mtime: u64,
}

fn file_mtime_secs(path: &Path) -> u64 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn discover_firefox_dbs(root: &Path, label: &str, out: &mut Vec<BrowserDbCandidate>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let db = path.join("cookies.sqlite");
        if db.is_file() {
            let profile = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let mtime = file_mtime_secs(&db);
            out.push(BrowserDbCandidate {
                browser_label: format!("{} ({})", label, profile),
                kind: "firefox",
                db_path: db,
                mtime,
            });
        }
    }
}

fn discover_chromium_dbs(root: &Path, label: &str, out: &mut Vec<BrowserDbCandidate>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if name != "Default" && !name.starts_with("Profile ") {
            continue;
        }
        for rel in ["Network/Cookies", "Cookies"] {
            let db = path.join(rel);
            if db.is_file() {
                let mtime = file_mtime_secs(&db);
                out.push(BrowserDbCandidate {
                    browser_label: format!("{} ({})", label, name),
                    kind: "chromium",
                    db_path: db,
                    mtime,
                });
                break;
            }
        }
    }
}

fn discover_browser_cookie_dbs() -> Vec<BrowserDbCandidate> {
    let Some(home) = dirs::home_dir() else {
        return Vec::new();
    };
    let mut out = Vec::new();

    // Firefox-family (unencrypted SQLite on Linux — always reliable, including HttpOnly cookies).
    let firefox_roots: [(&str, PathBuf); 10] = [
        ("Firefox", home.join(".mozilla/firefox")),
        (
            "Firefox (Flatpak)",
            home.join(".var/app/org.mozilla.firefox/.mozilla/firefox"),
        ),
        ("Zen", home.join(".zen")),
        (
            "Zen (Flatpak)",
            home.join(".var/app/io.github.zen_browser.zen/.zen"),
        ),
        (
            "Zen (Flatpak)",
            home.join(".var/app/app.zen_browser.zen/.zen"),
        ),
        ("LibreWolf", home.join(".librewolf")),
        (
            "LibreWolf (Flatpak)",
            home.join(".var/app/io.gitlab.librewolf-community/.librewolf"),
        ),
        ("Floorp", home.join(".floorp")),
        (
            "Floorp (Flatpak)",
            home.join(".var/app/one.ablaze.floorp/.floorp"),
        ),
        ("Waterfox", home.join(".waterfox")),
    ];
    for (label, root) in firefox_roots {
        discover_firefox_dbs(&root, label, &mut out);
    }

    // Chromium-family (native & Flatpak).
    let chromium_roots: [(&str, PathBuf); 11] = [
        ("Chrome", home.join(".config/google-chrome")),
        (
            "Chrome (Flatpak)",
            home.join(".var/app/com.google.Chrome/config/google-chrome"),
        ),
        ("Chromium", home.join(".config/chromium")),
        (
            "Chromium (Flatpak)",
            home.join(".var/app/org.chromium.Chromium/config/chromium"),
        ),
        ("Brave", home.join(".config/BraveSoftware/Brave-Browser")),
        (
            "Brave (Flatpak)",
            home.join(".var/app/com.brave.Browser/config/BraveSoftware/Brave-Browser"),
        ),
        ("Vivaldi", home.join(".config/vivaldi")),
        (
            "Vivaldi (Flatpak)",
            home.join(".var/app/com.vivaldi.Vivaldi/config/vivaldi"),
        ),
        ("Edge", home.join(".config/microsoft-edge")),
        (
            "Edge (Flatpak)",
            home.join(".var/app/com.microsoft.Edge/config/microsoft-edge"),
        ),
        ("Opera", home.join(".config/opera")),
    ];
    for (label, root) in chromium_roots {
        discover_chromium_dbs(&root, label, &mut out);
    }

    out
}

const BROWSER_COOKIE_PY: &str = r#"
import hashlib, json, os, sqlite3, subprocess, sys, time

kind = sys.argv[1]
db_path = sys.argv[2]
domain = sys.argv[3].strip().lower().lstrip(".")

def host_matches(host):
    h = (host or "").strip().lower().lstrip(".")
    return h == domain or h.endswith("." + domain)

def decrypt_chromium(enc, host_key, secrets):
    if not enc:
        return ""
    if isinstance(enc, memoryview):
        enc = enc.tobytes()
    if len(enc) < 4:
        return ""
    prefix = enc[:3]
    payload = enc[3:]
    if prefix == b"v10":
        keys = [hashlib.pbkdf2_hmac("sha1", b"peanuts", b"saltysalt", 1, 16)]
    elif prefix == b"v11":
        keys = [hashlib.pbkdf2_hmac("sha1", s, b"saltysalt", 1, 16) for s in secrets]
    else:
        return ""
    host_hash = hashlib.sha256((host_key or "").encode("utf-8", "ignore")).digest()
    for key in keys:
        try:
            proc = subprocess.run(
                ["openssl", "enc", "-d", "-aes-128-cbc", "-K", key.hex(), "-iv", "20" * 16, "-nopad"],
                input=payload,
                stdout=subprocess.PIPE,
                stderr=subprocess.DEVNULL,
                timeout=3,
            )
            if proc.returncode != 0 or not proc.stdout:
                continue
            raw = proc.stdout
            pad = raw[-1]
            if 1 <= pad <= 16 and raw.endswith(bytes([pad]) * pad):
                raw = raw[:-pad]
            if len(raw) >= 32 and raw[:32] == host_hash:
                raw = raw[32:]
            val = raw.decode("utf-8")
            if val and all(ord(c) >= 32 for c in val):
                return val
        except Exception:
            continue
    return ""

def lookup_keyring_secrets():
    found = []
    for app in ("chrome", "chromium", "brave", "vivaldi", "edge"):
        try:
            proc = subprocess.run(
                ["secret-tool", "lookup", "application", app],
                stdout=subprocess.PIPE,
                stderr=subprocess.DEVNULL,
                timeout=2,
            )
            if proc.returncode == 0 and proc.stdout.strip():
                found.append(proc.stdout.strip())
        except Exception:
            break
    return found

now = time.time()
cookies = {}
conn = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True)
try:
    cur = conn.cursor()
    if kind == "firefox":
        cur.execute("SELECT name, value, host, expiry FROM moz_cookies")
        for name, value, host, expiry in cur.fetchall():
            if not name or not host_matches(host):
                continue
            if expiry and expiry > 0 and expiry < now:
                continue
            if value:
                cookies[str(name)] = str(value)
    else:
        secrets = None
        cur.execute("SELECT name, value, encrypted_value, host_key, expires_utc FROM cookies")
        for name, value, enc_val, host_key, expires_utc in cur.fetchall():
            if not name or not host_matches(host_key):
                continue
            if expires_utc and expires_utc > 0:
                unix_exp = (expires_utc / 1_000_000.0) - 11644473600.0
                if unix_exp > 0 and unix_exp < now:
                    continue
            if value:
                cookies[str(name)] = str(value)
            elif enc_val:
                if secrets is None:
                    secrets = lookup_keyring_secrets()
                dec = decrypt_chromium(enc_val, host_key, secrets)
                if dec:
                    cookies[str(name)] = dec
finally:
    conn.close()

print(json.dumps({"cookies": cookies}))
"#;

/// Extracts non-expired cookies matching `domain` from a browser SQLite DB file.
/// Copies the DB (and any `-wal`/`-shm` sidecars) to a temporary directory first so
/// a running browser is never locked or modified.
pub fn extract_cookies_from_db_file(
    kind: &str,
    db_path: &Path,
    domain: &str,
) -> Result<BTreeMap<String, String>> {
    let norm = normalize_domain(domain);
    if norm.is_empty() {
        bail!("Domain is empty");
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_dir = std::env::temp_dir().join(format!(
        "mch-browser-cookies-{}-{}",
        std::process::id(),
        stamp
    ));
    fs::create_dir_all(&tmp_dir)?;

    let file_name = db_path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "cookies.sqlite".to_string());
    let tmp_db = tmp_dir.join(&file_name);
    let copy_res = fs::copy(db_path, &tmp_db);
    if let Err(err) = copy_res {
        let _ = fs::remove_dir_all(&tmp_dir);
        return Err(err.into());
    }
    // Copy WAL/SHM sidecars if present so recent uncommitted browser logins are visible.
    for suffix in ["-wal", "-shm"] {
        let mut sidecar_os = db_path.as_os_str().to_os_string();
        sidecar_os.push(suffix);
        let src = PathBuf::from(sidecar_os);
        if src.is_file() {
            let mut dst_os = tmp_db.as_os_str().to_os_string();
            dst_os.push(suffix);
            let _ = fs::copy(&src, PathBuf::from(dst_os));
        }
    }

    let mut cmd = Command::new("python3");
    shell::clean_host_command(&mut cmd);
    let output = cmd
        .arg("-c")
        .arg(BROWSER_COOKIE_PY)
        .arg(kind)
        .arg(&tmp_db)
        .arg(&norm)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output();

    let _ = fs::remove_dir_all(&tmp_dir);

    let output = output.context("Failed to execute python3 to read browser cookies")?;
    if !output.status.success() {
        let err_txt = String::from_utf8_lossy(&output.stderr);
        bail!("Browser cookie reader failed: {}", err_txt.trim());
    }

    #[derive(Deserialize)]
    struct PyOut {
        #[serde(default)]
        cookies: BTreeMap<String, String>,
    }
    let parsed: PyOut = serde_json::from_slice(&output.stdout)
        .context("Invalid JSON from browser cookie reader")?;
    Ok(parsed.cookies)
}

fn score_cookie_set(domain: &str, cookies: &BTreeMap<String, String>) -> usize {
    let mut score = cookies.len();
    for key in cookies.keys() {
        let k = key.to_ascii_lowercase();
        if k == "xf_user" || k == "xf_session" || k == "cf_clearance" {
            score += 100;
        } else if k.contains("session") || k.contains("auth") || k.contains("token") {
            score += 25;
        }
    }
    if !domain.is_empty() && cookies.contains_key("xf_user") {
        score += 200;
    }
    score
}

/// Imports cookies for `domain` from the best matching local browser profile
/// (Firefox / Flatpak Firefox / Zen / LibreWolf / Floorp / Chrome / Chromium / Brave / Vivaldi / Edge)
/// and saves them into `site-auth.json`.
pub fn import_cookies_from_browser(
    paths: &HubPaths,
    domain: &str,
    preferred_browser: Option<&str>,
) -> Result<BrowserCookieImportResult> {
    let norm = normalize_domain(domain);
    if norm.is_empty() {
        bail!("Domain is empty");
    }

    let filter = preferred_browser
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());

    let mut candidates = discover_browser_cookie_dbs();
    if let Some(f) = &filter {
        candidates.retain(|c| c.browser_label.to_ascii_lowercase().contains(f));
    }
    if candidates.is_empty() {
        bail!(
            "No supported browser profiles found (Firefox, Zen, LibreWolf, Floorp, Chrome, Chromium, Brave, Vivaldi, Edge). Paste cookies manually instead."
        );
    }

    let mut best: Option<(usize, u64, String, BTreeMap<String, String>)> = None;
    for cand in &candidates {
        let Ok(cookies) = extract_cookies_from_db_file(cand.kind, &cand.db_path, &norm) else {
            continue;
        };
        if cookies.is_empty() {
            continue;
        }
        let score = score_cookie_set(&norm, &cookies);
        let replace = match &best {
            None => true,
            Some((best_score, best_mtime, _, _)) => {
                score > *best_score || (score == *best_score && cand.mtime > *best_mtime)
            }
        };
        if replace {
            best = Some((score, cand.mtime, cand.browser_label.clone(), cookies));
        }
    }

    let Some((_, _, browser, cookies)) = best else {
        bail!(
            "No cookies found for {} in your installed browsers. Open {} in your browser, sign in, and click Import from browser again (or paste cookies from Cookie-Editor).",
            norm,
            norm
        );
    };

    let cookie_count = cookies.len();
    let cookie_header = cookies
        .into_iter()
        .map(|(k, v)| format!("{}={}", k, v))
        .collect::<Vec<_>>()
        .join("; ");

    let existing_store = load_store(paths);
    let mut entry = existing_store
        .sites
        .get(&norm)
        .cloned()
        .unwrap_or_else(|| SiteAuthEntry {
            domain: norm.clone(),
            enabled: true,
            ..Default::default()
        });
    entry.domain = norm.clone();
    entry.enabled = true;
    entry.cookie = cookie_header;

    let updated = upsert_entry(paths, entry)?;
    Ok(BrowserCookieImportResult {
        domain: norm,
        browser,
        cookie_count,
        store: updated,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_domains_and_urls() {
        assert_eq!(normalize_domain("https://www.Example.org/threads/123/"), "example.org");
        assert_eq!(normalize_domain(".api.example.net:443"), "api.example.net");
        assert_eq!(
            host_from_url("https://www.example.org/sam/latest_alpha/latest_data.php"),
            Some("example.org".to_string())
        );
    }

    #[test]
    fn parses_raw_json_and_netscape_cookies() {
        assert_eq!(
            parse_cookie_input("Cookie: xf_user=123; xf_session=abc; cf_clearance=xyz", Some("example.org")),
            "cf_clearance=xyz; xf_session=abc; xf_user=123"
        );

        let json_input = r#"[
            {"name": "xf_user", "value": "42", "domain": ".example.org"},
            {"name": "other", "value": "99", "domain": "example.com"}
        ]"#;
        assert_eq!(parse_cookie_input(json_input, Some("example.org")), "xf_user=42");

        let netscape = "\
# Netscape HTTP Cookie File
#HttpOnly_.example.org\tTRUE\t/\tTRUE\t1900000000\txf_session\tsess123
.example.org\tTRUE\t/\tTRUE\t1900000000\txf_user\tuser99
.other.org\tTRUE\t/\tTRUE\t1900000000\tfoo\tbar
";
        assert_eq!(
            parse_cookie_input(netscape, Some("example.org")),
            "xf_session=sess123; xf_user=user99"
        );
    }

    #[test]
    fn matches_exact_and_subdomain_entries() {
        let mut store = SiteAuthStore::default();
        store.sites.insert(
            "example.org".to_string(),
            SiteAuthEntry {
                domain: "example.org".to_string(),
                enabled: true,
                cookie: "xf_user=1".to_string(),
                user_agent: "CustomUA/1.0".to_string(),
                ..Default::default()
            },
        );
        let h = headers_for_url(&store, "https://attachments.example.org/file.png");
        assert_eq!(h.get("Cookie").map(String::as_str), Some("xf_user=1"));
        assert_eq!(h.get("User-Agent").map(String::as_str), Some("CustomUA/1.0"));
    }

    #[test]
    fn extracts_firefox_sqlite_cookies_and_filters_expired() {
        let dir = std::env::temp_dir().join(format!(
            "mch-test-ff-cookies-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db = dir.join("cookies.sqlite");

        let mut cmd = Command::new("python3");
        shell::clean_host_command(&mut cmd);
        let status = cmd
            .arg("-c")
            .arg(
                r#"
import sqlite3, sys
conn = sqlite3.connect(sys.argv[1])
conn.execute("CREATE TABLE moz_cookies (name TEXT, value TEXT, host TEXT, expiry INTEGER)")
conn.execute("INSERT INTO moz_cookies VALUES ('xf_user', '12345', '.example.org', 4102444800)")
conn.execute("INSERT INTO moz_cookies VALUES ('xf_session', 'sess_ok', 'example.org', 0)")
conn.execute("INSERT INTO moz_cookies VALUES ('expired_one', 'old', '.example.org', 1000)")
conn.execute("INSERT INTO moz_cookies VALUES ('other_site', 'nope', '.example.com', 4102444800)")
conn.commit()
conn.close()
"#,
            )
            .arg(&db)
            .status()
            .unwrap();
        assert!(status.success());

        let cookies = extract_cookies_from_db_file("firefox", &db, "example.org").unwrap();
        assert_eq!(cookies.get("xf_user").map(String::as_str), Some("12345"));
        assert_eq!(cookies.get("xf_session").map(String::as_str), Some("sess_ok"));
        assert!(!cookies.contains_key("expired_one"));
        assert!(!cookies.contains_key("other_site"));

        let _ = fs::remove_dir_all(&dir);
    }
}
