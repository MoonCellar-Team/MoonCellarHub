//! HTTP Directory Index (Nginx JSON / HTML autoindex) and WebDAV (`PROPFIND`) download source.
//!
//! Indexes open HTTP/HTTPS directory listings and WebDAV folders (e.g. NAS, Nextcloud, Nginx,
//! Apache, Caddy, Python `http.server`) into cached [`SourceRelease`] entries with bounded
//! recursion, strict same-origin + base-path prefix guards, and optional per-domain headers
//! from `site-auth.json`.

use crate::http;
use crate::internet_archive::{encode_download_path, format_size_bytes, percent_decode};
use crate::paths::HubPaths;
use crate::site_auth::{self, SiteAuthTestResult};
use crate::sources::SourceRelease;
use anyhow::{bail, Context, Result};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::time::Duration;

pub const DEFAULT_MAX_DEPTH: usize = 2;
pub const MAX_CRAWL_PAGES: usize = 64;
const MIN_REQUEST_INTERVAL: Duration = Duration::from_millis(200);

const PROPFIND_BODY: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<d:propfind xmlns:d="DAV:">
  <d:prop>
    <d:resourcetype/>
    <d:getcontentlength/>
    <d:getlastmodified/>
    <d:displayname/>
  </d:prop>
</d:propfind>"#;

static CRAWL_RATE_LIMITER: crate::util::RateLimiter =
    crate::util::RateLimiter::new(MIN_REQUEST_INTERVAL);

fn pace_request() {
    CRAWL_RATE_LIMITER.wait();
}

/// Parsed HTTP(S) URL split into `origin` (`scheme://authority`) and normalized `path` (starts with `/`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopedUrl {
    pub origin: String,
    pub path: String,
}

impl ScopedUrl {
    pub fn to_url_string(&self) -> String {
        format!("{}{}", self.origin, self.path)
    }
}

/// Single entry parsed from a directory listing or WebDAV `PROPFIND` response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexEntry {
    /// Raw or relative href/name as reported by the server.
    pub href: String,
    pub is_dir: bool,
    pub size_label: Option<String>,
    pub mtime: Option<String>,
    pub display_name: Option<String>,
}

/// Parses and validates an HTTP/HTTPS URL into `(origin, normalized_path)`.
pub fn parse_scoped_url(raw: &str) -> Result<ScopedUrl> {
    let trimmed = raw.trim();
    let (scheme, rest) = if let Some(r) = trimmed.strip_prefix("https://") {
        ("https", r)
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        ("http", r)
    } else {
        bail!("HTTP Index / WebDAV URL must start with http:// or https://");
    };

    let without_frag = rest.split('#').next().unwrap_or(rest);
    let without_query = without_frag.split('?').next().unwrap_or(without_frag);
    let (authority, raw_path) = match without_query.split_once('/') {
        Some((a, p)) => (a, format!("/{}", p)),
        None => (without_query, "/".to_string()),
    };

    if authority.is_empty() || authority.contains(char::is_whitespace) {
        bail!("Invalid host in URL '{}'", raw);
    }

    let origin = format!("{}://{}", scheme, authority.to_ascii_lowercase());
    let norm_path = normalize_url_path(&raw_path)?;
    Ok(ScopedUrl {
        origin,
        path: norm_path,
    })
}

/// Normalizes a URL path by resolving `.` and `..` segments and rejecting escapes above `/`.
/// Preserves a trailing `/` when present.
pub fn normalize_url_path(raw_path: &str) -> Result<String> {
    let trailing_slash = raw_path.ends_with('/') || raw_path.is_empty();
    let mut stack: Vec<String> = Vec::new();
    for seg in raw_path.split('/') {
        if seg.is_empty() {
            continue;
        }
        let decoded = percent_decode(seg);
        if decoded == "." {
            continue;
        }
        if decoded == ".." {
            if stack.pop().is_none() {
                bail!("Path escapes root directory: {}", raw_path);
            }
            continue;
        }
        if decoded.contains('/') || decoded.contains('\\') || decoded.contains('\0') {
            bail!("Invalid path segment in '{}'", raw_path);
        }
        stack.push(encode_download_path(&decoded));
    }

    if stack.is_empty() {
        return Ok("/".to_string());
    }
    let mut out = format!("/{}", stack.join("/"));
    if trailing_slash {
        out.push('/');
    }
    Ok(out)
}

/// Resolves a link `href` against `current_dir` and enforces that the resolved URL stays
/// strictly within `base_root.origin` and under `base_root.path` prefix.
pub fn resolve_in_scope(
    base_root: &ScopedUrl,
    current_dir: &ScopedUrl,
    raw_href: &str,
    force_dir: bool,
) -> Option<ScopedUrl> {
    let href = raw_href.trim();
    if href.is_empty()
        || href.starts_with('#')
        || href.starts_with('?')
        || href.eq_ignore_ascii_case("javascript:void(0)")
    {
        return None;
    }
    let lower = href.to_ascii_lowercase();
    if lower.starts_with("javascript:") || lower.starts_with("mailto:") || lower.starts_with("data:")
    {
        return None;
    }

    // Strip fragment and query for path scoping; reject pure query sort links.
    let without_frag = href.split('#').next().unwrap_or(href);
    let path_part = without_frag.split('?').next().unwrap_or(without_frag);
    if path_part.is_empty() {
        return None;
    }

    // Reject protocol-relative cross-origin URLs (`//other.host/...`).
    let candidate = if path_part.starts_with("http://") || path_part.starts_with("https://") {
        parse_scoped_url(path_part).ok()?
    } else if path_part.starts_with("//") {
        let scheme = base_root.origin.split("://").next()?;
        parse_scoped_url(&format!("{}:{}", scheme, path_part)).ok()?
    } else if path_part.starts_with('/') {
        let norm = normalize_url_path(path_part).ok()?;
        ScopedUrl {
            origin: current_dir.origin.clone(),
            path: norm,
        }
    } else {
        let dir_prefix = if current_dir.path.ends_with('/') {
            current_dir.path.as_str()
        } else {
            match current_dir.path.rfind('/') {
                Some(idx) => &current_dir.path[..=idx],
                None => "/",
            }
        };
        let combined = format!("{}{}", dir_prefix, path_part);
        let norm = normalize_url_path(&combined).ok()?;
        ScopedUrl {
            origin: current_dir.origin.clone(),
            path: norm,
        }
    };

    // Strict same-origin check.
    if !candidate.origin.eq_ignore_ascii_case(&base_root.origin) {
        return None;
    }

    // Strict base path prefix check.
    let base_prefix = if base_root.path.ends_with('/') {
        base_root.path.clone()
    } else {
        format!("{}/", base_root.path)
    };
    let mut final_path = candidate.path;
    if force_dir && !final_path.ends_with('/') {
        final_path.push('/');
    }

    if !final_path.starts_with(&base_prefix) {
        return None;
    }

    // Skip self-link to current directory.
    let cur_dir_norm = if current_dir.path.ends_with('/') {
        current_dir.path.clone()
    } else {
        format!("{}/", current_dir.path)
    };
    if final_path == cur_dir_norm || final_path == base_prefix {
        return None;
    }

    Some(ScopedUrl {
        origin: candidate.origin,
        path: final_path,
    })
}

/// Parses an Nginx JSON autoindex payload (`[{ "name", "type", "mtime", "size" }, ...]`).
pub fn parse_nginx_json(raw: &str) -> Option<Vec<IndexEntry>> {
    let trimmed = raw.trim();
    if !trimmed.starts_with('[') {
        return None;
    }
    let Value::Array(items) = serde_json::from_str::<Value>(trimmed).ok()? else {
        return None;
    };

    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let obj = item.as_object()?;
        let name = obj.get("name")?.as_str()?.trim();
        let entry_type = obj.get("type")?.as_str()?.trim();
        if name.is_empty() || name == "." || name == ".." {
            continue;
        }
        let is_dir = entry_type.eq_ignore_ascii_case("directory");
        let size_label = obj
            .get("size")
            .and_then(|v| {
                v.as_u64()
                    .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
            })
            .map(format_size_bytes);
        let mtime = obj
            .get("mtime")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let href = if is_dir && !name.ends_with('/') {
            format!("{}/", name)
        } else {
            name.to_string()
        };
        out.push(IndexEntry {
            href,
            is_dir,
            size_label,
            mtime,
            display_name: Some(name.trim_end_matches('/').to_string()),
        });
    }
    Some(out)
}

/// Parses HTML directory listings from Nginx, Apache, Caddy, and Python `http.server`.
pub fn parse_html_autoindex(html: &str) -> Vec<IndexEntry> {
    let mut out = Vec::new();
    let lower = html.to_ascii_lowercase();
    let bytes = html.as_bytes();
    let mut pos = 0usize;

    while let Some(rel_a) = lower[pos..].find("<a ") {
        let tag_start = pos + rel_a;
        let Some(rel_end) = html[tag_start..].find('>') else {
            break;
        };
        let tag_end = tag_start + rel_end;
        let tag_slice = &html[tag_start..=tag_end];
        let close_start = lower[tag_end + 1..]
            .find("</a>")
            .map(|r| tag_end + 1 + r)
            .unwrap_or(bytes.len());
        let label_raw = &html[tag_end + 1..close_start];
        let after_link_end = (close_start + 4).min(bytes.len());
        // Inspect the rest of the same line / table row for optional date & size metadata.
        let line_tail = extract_row_tail(&html[after_link_end..]);

        pos = after_link_end;

        let Some(href_raw) = extract_href_attr(tag_slice) else {
            continue;
        };
        let href = decode_html_entities(href_raw.trim());
        if href.is_empty()
            || href == "./"
            || href == "../"
            || href == ".."
            || href.starts_with('?')
            || href.starts_with('#')
        {
            continue;
        }
        let label = strip_html_tags(&decode_html_entities(label_raw))
            .trim()
            .to_string();
        let label_lower = label.to_ascii_lowercase();
        if label_lower == "parent directory"
            || label_lower == ".."
            || label_lower == "../"
            || label_lower == "name"
            || label_lower == "last modified"
            || label_lower == "size"
            || label_lower == "description"
        {
            continue;
        }

        let is_dir = href.ends_with('/');
        let (mtime, size_label) = if is_dir {
            (extract_date_hint(&line_tail), None)
        } else {
            (extract_date_hint(&line_tail), extract_size_hint(&line_tail))
        };

        out.push(IndexEntry {
            href,
            is_dir,
            size_label,
            mtime,
            display_name: if label.is_empty() { None } else { Some(label) },
        });
    }

    out
}

fn extract_href_attr(tag: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let idx = lower.find("href=")?;
    let rest = tag[idx + 5..].trim_start();
    if let Some(after_q) = rest.strip_prefix('"') {
        let end = after_q.find('"')?;
        Some(after_q[..end].to_string())
    } else if let Some(after_q) = rest.strip_prefix('\'') {
        let end = after_q.find('\'')?;
        Some(after_q[..end].to_string())
    } else {
        let end = rest
            .find(|c: char| c.is_whitespace() || c == '>')
            .unwrap_or(rest.len());
        Some(rest[..end].to_string())
    }
}

fn extract_row_tail(rest: &str) -> String {
    let mut limit = rest.len().min(320);
    while limit > 0 && !rest.is_char_boundary(limit) {
        limit -= 1;
    }
    let slice = &rest[..limit];
    let slice_lower = slice.to_ascii_lowercase();
    let end = slice_lower
        .find("</tr>")
        .or_else(|| slice_lower.find("</li>"))
        .or_else(|| slice.find('\n'))
        .unwrap_or(slice.len());
    strip_html_tags(&decode_html_entities(&slice[..end]))
}

fn strip_html_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => {
                in_tag = true;
                out.push(' ');
            }
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

fn decode_html_entities(input: &str) -> String {
    input
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
}

fn extract_date_hint(tail: &str) -> Option<String> {
    let tokens: Vec<&str> = tail.split_whitespace().collect();
    for tok in &tokens {
        // YYYY-MM-DD
        if tok.len() == 10
            && tok.as_bytes()[4] == b'-'
            && tok.as_bytes()[7] == b'-'
            && tok[..4].chars().all(|c| c.is_ascii_digit())
            && tok[5..7].chars().all(|c| c.is_ascii_digit())
            && tok[8..10].chars().all(|c| c.is_ascii_digit())
        {
            return Some((*tok).to_string());
        }
        // DD-Mon-YYYY (Nginx / Apache)
        if tok.len() == 11
            && tok.as_bytes()[2] == b'-'
            && tok.as_bytes()[6] == b'-'
            && tok[..2].chars().all(|c| c.is_ascii_digit())
            && tok[3..6].chars().all(|c| c.is_ascii_alphabetic())
            && tok[7..11].chars().all(|c| c.is_ascii_digit())
        {
            return Some((*tok).to_string());
        }
    }
    None
}

fn extract_size_hint(tail: &str) -> Option<String> {
    let tokens: Vec<&str> = tail.split_whitespace().collect();
    // Walk from the end: sizes usually appear last on an autoindex line.
    for i in (0..tokens.len()).rev() {
        let tok = tokens[i].trim_matches(|c: char| matches!(c, ',' | ';' | '|'));
        if tok.is_empty() || tok == "-" {
            continue;
        }
        // Combined form like `1.4G`, `512M`, `200K`, `4.2GB`, `12.5MiB`
        if let Some(formatted) = parse_human_size_token(tok) {
            return Some(formatted);
        }
        // Split form like `1.4 GB` or `512 MB`
        if i > 0 && is_size_unit(tok) {
            let prev = tokens[i - 1];
            if prev.chars().all(|c| c.is_ascii_digit() || c == '.') && prev.chars().any(|c| c.is_ascii_digit()) {
                return Some(format!("{} {}", prev, tok));
            }
        }
        // Pure integer bytes (Nginx default autoindex) — ignore 4-digit years like 2024
        if tok.len() >= 5 && tok.chars().all(|c| c.is_ascii_digit()) {
            if let Ok(bytes) = tok.parse::<u64>() {
                return Some(format_size_bytes(bytes));
            }
        }
    }
    None
}

fn is_size_unit(tok: &str) -> bool {
    matches!(
        tok.to_ascii_uppercase().as_str(),
        "B" | "K" | "KB" | "KIB" | "M" | "MB" | "MIB" | "G" | "GB" | "GIB" | "T" | "TB" | "TIB"
    )
}

fn parse_human_size_token(tok: &str) -> Option<String> {
    let split_idx = tok.find(|c: char| !c.is_ascii_digit() && c != '.')?;
    if split_idx == 0 {
        return None;
    }
    let num = &tok[..split_idx];
    let unit = &tok[split_idx..];
    if !num.chars().any(|c| c.is_ascii_digit()) || !is_size_unit(unit) {
        return None;
    }
    Some(format!("{} {}", num, unit.to_ascii_uppercase()))
}

/// Parses a WebDAV `PROPFIND` `DAV:multistatus` XML response (namespace-agnostic).
pub fn parse_webdav_multistatus(xml: &str) -> Result<Vec<IndexEntry>> {
    let responses = extract_xml_blocks(xml, "response");
    if responses.is_empty() {
        bail!("WebDAV multistatus response contains no <response> elements");
    }

    let mut out = Vec::with_capacity(responses.len());
    for block in responses {
        let Some(href_raw) = extract_xml_text(&block, "href") else {
            continue;
        };
        let href = decode_html_entities(href_raw.trim());
        if href.is_empty() {
            continue;
        }
        let is_collection = contains_xml_tag(&block, "collection") || href.ends_with('/');
        let size_label = extract_xml_text(&block, "getcontentlength")
            .and_then(|s| s.trim().parse::<u64>().ok())
            .filter(|&n| !is_collection && n > 0)
            .map(format_size_bytes);
        let mtime = extract_xml_text(&block, "getlastmodified")
            .map(|s| decode_html_entities(s.trim()))
            .filter(|s| !s.is_empty());
        let display_name = extract_xml_text(&block, "displayname")
            .map(|s| decode_html_entities(s.trim()))
            .filter(|s| !s.is_empty());

        out.push(IndexEntry {
            href,
            is_dir: is_collection,
            size_label,
            mtime,
            display_name,
        });
    }
    Ok(out)
}

/// Extracts all inner blocks of `<[ns:]local_name ...>...</[ns:]local_name>`.
fn extract_xml_blocks(xml: &str, local_name: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let lower = xml.to_ascii_lowercase();
    let target = local_name.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut pos = 0usize;

    while pos < bytes.len() {
        let Some(rel_lt) = lower[pos..].find('<') else {
            break;
        };
        let open_start = pos + rel_lt;
        let Some(rel_gt) = lower[open_start..].find('>') else {
            break;
        };
        let open_end = open_start + rel_gt;
        let tag_inner = lower[open_start + 1..open_end].trim();

        if tag_inner.starts_with('/') || tag_inner.starts_with('?') || tag_inner.starts_with('!') {
            pos = open_end + 1;
            continue;
        }
        let self_closing = tag_inner.ends_with('/');
        let tag_name = tag_inner
            .trim_end_matches('/')
            .split_whitespace()
            .next()
            .unwrap_or("");
        let tag_local = tag_name.rsplit(':').next().unwrap_or(tag_name);

        if tag_local != target {
            pos = open_end + 1;
            continue;
        }
        if self_closing {
            pos = open_end + 1;
            continue;
        }

        // Find matching closing tag `</[ns:]local_name>`.
        let content_start = open_end + 1;
        let mut search_pos = content_start;
        let mut found_end = None;
        while let Some(rel_close) = lower[search_pos..].find("</") {
            let close_start = search_pos + rel_close;
            let Some(rel_cgt) = lower[close_start..].find('>') else {
                break;
            };
            let close_end = close_start + rel_cgt;
            let close_name = lower[close_start + 2..close_end].trim();
            let close_local = close_name.rsplit(':').next().unwrap_or(close_name);
            if close_local == target {
                blocks.push(xml[content_start..close_start].to_string());
                found_end = Some(close_end + 1);
                break;
            }
            search_pos = close_end + 1;
        }

        pos = found_end.unwrap_or(open_end + 1);
    }

    blocks
}

fn extract_xml_text(xml: &str, local_name: &str) -> Option<String> {
    extract_xml_blocks(xml, local_name)
        .into_iter()
        .next()
        .map(|s| strip_html_tags(&s).trim().to_string())
        .filter(|s| !s.is_empty())
}

fn contains_xml_tag(xml: &str, local_name: &str) -> bool {
    let lower = xml.to_ascii_lowercase();
    let target = local_name.to_ascii_lowercase();
    let mut pos = 0usize;
    while let Some(rel_lt) = lower[pos..].find('<') {
        let start = pos + rel_lt;
        let Some(rel_gt) = lower[start..].find('>') else {
            break;
        };
        let end = start + rel_gt;
        let inner = lower[start + 1..end].trim();
        if !inner.starts_with('/') && !inner.starts_with('?') && !inner.starts_with('!') {
            let tag_name = inner
                .trim_end_matches('/')
                .split_whitespace()
                .next()
                .unwrap_or("");
            let tag_local = tag_name.rsplit(':').next().unwrap_or(tag_name);
            if tag_local == target {
                return true;
            }
        }
        pos = end + 1;
    }
    false
}

/// Returns `true` if a file path should be ignored as a non-game / directory index / sidecar file.
pub fn should_skip_file(path: &str) -> bool {
    let filename = path.rsplit('/').next().unwrap_or(path);
    let decoded = percent_decode(filename);
    let trimmed = decoded.trim();
    if trimmed.is_empty() || trimmed.starts_with('.') {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "index.html"
            | "index.htm"
            | "default.html"
            | "thumbs.db"
            | "desktop.ini"
            | "robots.txt"
            | "favicon.ico"
            | "readme"
            | "readme.txt"
            | "readme.md"
            | "license"
            | "license.txt"
    ) {
        return true;
    }

    let ext = lower
        .rsplit_once('.')
        .map(|(_, e)| e)
        .unwrap_or("");
    matches!(
        ext,
        "html"
            | "htm"
            | "css"
            | "js"
            | "mjs"
            | "map"
            | "jpg"
            | "jpeg"
            | "png"
            | "gif"
            | "webp"
            | "svg"
            | "ico"
            | "bmp"
            | "txt"
            | "md"
            | "nfo"
            | "diz"
            | "sfv"
            | "md5"
            | "sha1"
            | "sha256"
            | "sha512"
            | "asc"
            | "sig"
            | "xml"
            | "json"
            | "yaml"
            | "yml"
            | "ini"
            | "cfg"
            | "log"
            | "part"
            | "tmp"
            | "crdownload"
            | "db"
            | "sqlite"
            | "php"
    )
}

/// Derives a clean human-readable display title from a scoped URL path.
pub fn derive_display_title(path: &str, base_prefix: &str) -> String {
    let rel = path.strip_prefix(base_prefix).unwrap_or(path).trim_matches('/');
    let parts: Vec<String> = rel
        .split('/')
        .filter(|s| !s.is_empty())
        .map(percent_decode)
        .collect();
    let Some(filename) = parts.last() else {
        return path.to_string();
    };

    let stem = strip_known_extensions(filename);
    let clean_stem = clean_title_chars(&stem);

    // If the file is inside a subdirectory and has a generic name like `setup`, `game`, `install`,
    // prefix with the parent directory name.
    if parts.len() >= 2 {
        let lower_stem = clean_stem.to_ascii_lowercase();
        let parent = clean_title_chars(&parts[parts.len() - 2]);
        if !parent.is_empty()
            && (lower_stem.len() <= 8
                || matches!(
                    lower_stem.as_str(),
                    "setup" | "install" | "installer" | "game" | "data" | "disc1" | "disc 1"
                ))
        {
            return format!("{} — {}", parent, clean_stem);
        }
    }

    if clean_stem.is_empty() {
        filename.clone()
    } else {
        clean_stem
    }
}

fn strip_known_extensions(filename: &str) -> String {
    let lower = filename.to_ascii_lowercase();
    for compound in [".tar.gz", ".tar.xz", ".tar.bz2", ".tar.zst"] {
        if lower.ends_with(compound) {
            return filename[..filename.len() - compound.len()].to_string();
        }
    }
    if let Some((stem, ext)) = filename.rsplit_once('.') {
        if !stem.is_empty() && ext.len() <= 8 && ext.chars().all(|c| c.is_ascii_alphanumeric()) {
            return stem.to_string();
        }
    }
    filename.to_string()
}

fn clean_title_chars(raw: &str) -> String {
    let replaced: String = raw
        .chars()
        .map(|c| if c == '_' { ' ' } else { c })
        .collect();
    replaced.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FetchMode {
    Auto,
    WebDav,
}

fn fetch_directory_entries(
    paths: &HubPaths,
    dir_url: &str,
    mode: &mut FetchMode,
) -> Result<Vec<IndexEntry>> {
    let base_headers = site_auth::merge_headers_for_url(paths, dir_url, &BTreeMap::new());

    if *mode == FetchMode::WebDav {
        return fetch_webdav_propfind(dir_url, &base_headers);
    }

    let mut get_headers = base_headers.clone();
    get_headers
        .entry("Accept".to_string())
        .or_insert_with(|| "application/json, text/html;q=0.9, */*;q=0.5".to_string());

    pace_request();
    let resp = http::request_with_map("GET", dir_url, None, &get_headers, 30, true)
        .with_context(|| format!("Failed to fetch directory index '{}'", dir_url))?;

    if resp.status >= 200 && resp.status < 300 {
        if let Some(json_entries) = parse_nginx_json(&resp.body) {
            return Ok(json_entries);
        }
        let html_entries = parse_html_autoindex(&resp.body);
        if !html_entries.is_empty() {
            return Ok(html_entries);
        }
    }

    // Fallback to WebDAV PROPFIND (Depth: 1) when GET returns 405/403/501 or no directory links.
    if let Ok(dav_entries) = fetch_webdav_propfind(dir_url, &base_headers) {
        *mode = FetchMode::WebDav;
        return Ok(dav_entries);
    }

    if resp.status >= 400 || resp.status == 0 {
        bail!("HTTP {} for {}", resp.status, dir_url);
    }
    Ok(Vec::new())
}

fn fetch_webdav_propfind(
    dir_url: &str,
    base_headers: &BTreeMap<String, String>,
) -> Result<Vec<IndexEntry>> {
    let mut headers = base_headers.clone();
    headers.insert("Depth".to_string(), "1".to_string());
    headers.insert("Accept".to_string(), "application/xml, text/xml".to_string());

    pace_request();
    let resp = http::request_with_map(
        "PROPFIND",
        dir_url,
        Some(("application/xml; charset=utf-8", PROPFIND_BODY)),
        &headers,
        30,
        true,
    )
    .with_context(|| format!("WebDAV PROPFIND failed for '{}'", dir_url))?;

    if resp.status != 207 && !(resp.status >= 200 && resp.status < 300) {
        bail!("WebDAV PROPFIND returned HTTP {} for {}", resp.status, dir_url);
    }
    parse_webdav_multistatus(&resp.body)
}

/// Crawls an HTTP directory index or WebDAV folder up to `max_depth` levels and `max_pages`
/// total directory fetches, returning normalized [`SourceRelease`] items.
pub fn sync_http_index(
    paths: &HubPaths,
    raw_url: &str,
    max_depth: usize,
    max_pages: usize,
) -> Result<(String, Vec<SourceRelease>)> {
    let mut root = parse_scoped_url(raw_url)?;
    if !root.path.ends_with('/') {
        root.path.push('/');
    }
    let canonical_url = root.to_url_string();
    let page_cap = max_pages.clamp(1, MAX_CRAWL_PAGES);
    let depth_cap = max_depth.min(4);

    let mut queue: VecDeque<(ScopedUrl, usize)> = VecDeque::new();
    let mut visited_dirs: HashSet<String> = HashSet::new();
    let mut seen_files: HashSet<String> = HashSet::new();
    let mut releases: Vec<SourceRelease> = Vec::new();
    let mut mode = FetchMode::Auto;
    let mut pages_fetched = 0usize;

    visited_dirs.insert(canonical_url.clone());
    queue.push_back((root.clone(), 0));

    while let Some((current_dir, depth)) = queue.pop_front() {
        if pages_fetched >= page_cap {
            break;
        }
        let dir_url = current_dir.to_url_string();
        pages_fetched += 1;

        let entries = match fetch_directory_entries(paths, &dir_url, &mut mode) {
            Ok(list) => list,
            Err(err) => {
                if depth == 0 {
                    return Err(err);
                }
                continue;
            }
        };

        for entry in entries {
            let Some(resolved) = resolve_in_scope(&root, &current_dir, &entry.href, entry.is_dir)
            else {
                continue;
            };
            let resolved_url = resolved.to_url_string();
            if entry.is_dir {
                if depth < depth_cap && visited_dirs.insert(resolved_url) {
                    queue.push_back((resolved, depth + 1));
                }
                continue;
            }
            if should_skip_file(&resolved.path) {
                continue;
            }
            if !seen_files.insert(resolved_url.clone()) {
                continue;
            }

            let title = derive_display_title(&resolved.path, &root.path);
            releases.push(SourceRelease {
                title,
                uris: vec![resolved_url],
                upload_date: entry.mtime,
                file_size: entry.size_label,
                mooncellar_slug: None,
                mooncellar_id: None,
                steam_app_id: None,
                version: None,
                platform: None,
                executable_hint: None,
                headers: BTreeMap::new(),
            });
        }
    }

    Ok((canonical_url, releases))
}

/// Tests connectivity and auth for an HTTP Index / WebDAV source (used by `site_auth_test`).
pub fn test_auth(paths: &HubPaths, raw_url: &str) -> SiteAuthTestResult {
    let domain = site_auth::normalize_domain(raw_url);
    let root = match parse_scoped_url(raw_url) {
        Ok(r) => r,
        Err(e) => {
            return SiteAuthTestResult {
                domain,
                ok: false,
                status: "invalid_url".to_string(),
                message: e.to_string(),
            };
        }
    };
    let mut mode = FetchMode::Auto;
    match fetch_directory_entries(paths, &root.to_url_string(), &mut mode) {
        Ok(entries) => SiteAuthTestResult {
            domain: domain.clone(),
            ok: true,
            status: "ok".to_string(),
            message: format!(
                "{} reachable ({} entries, {})",
                domain,
                entries.len(),
                if mode == FetchMode::WebDav {
                    "WebDAV"
                } else {
                    "HTTP Index"
                }
            ),
        },
        Err(e) => SiteAuthTestResult {
            domain,
            ok: false,
            status: "error".to_string(),
            message: e.to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nginx_json_autoindex() {
        let json = r#"[
            { "name": "RPGs", "type": "directory", "mtime": "Mon, 01 Jan 2024 12:00:00 GMT" },
            { "name": "Elden Ring v1.12.zip", "type": "file", "mtime": "Tue, 02 Jan 2024 12:00:00 GMT", "size": 5368709120 }
        ]"#;
        let entries = parse_nginx_json(json).unwrap();
        assert_eq!(entries.len(), 2);
        assert!(entries[0].is_dir);
        assert_eq!(entries[0].href, "RPGs/");
        assert!(!entries[1].is_dir);
        assert_eq!(entries[1].size_label.as_deref(), Some("5.00 GB"));
    }

    #[test]
    fn parses_nginx_apache_caddy_python_html_listings() {
        // Nginx + Apache + Caddy + Python http.server style entries in one document
        let html = r##"
        <html><body>
        <a href="?C=N;O=D">Name</a>
        <a href="../">Parent Directory</a>
        <a href="#top">Top</a>
        <a href="https://evil.example.com/malware.zip">Evil</a>
        <a href="Hollow_Knight_v1.5.zip">Hollow_Knight_v1.5.zip</a>  14-Feb-2024 10:20  1.4G
        <tr><td><a href="Sub%20Folder/">Sub Folder/</a></td><td>2024-03-01</td><td>-</td></tr>
        <tr><td><a href="Celeste%20(Linux).tar.gz">Celeste (Linux).tar.gz</a></td><td>2024-03-05</td><td>850 MB</td></tr>
        <li><a href="index.html">index.html</a></li>
        </body></html>
        "##;
        let entries = parse_html_autoindex(html);
        // Should skip `?C=N;O=D`, `../`, `#top`, and `Name`
        assert!(entries.iter().all(|e| !e.href.starts_with('?') && e.href != "../" && !e.href.starts_with('#')));
        let hk = entries.iter().find(|e| e.href == "Hollow_Knight_v1.5.zip").unwrap();
        assert!(!hk.is_dir);
        assert_eq!(hk.mtime.as_deref(), Some("14-Feb-2024"));
        assert_eq!(hk.size_label.as_deref(), Some("1.4 G"));

        let sub = entries.iter().find(|e| e.href == "Sub%20Folder/").unwrap();
        assert!(sub.is_dir);

        let celeste = entries.iter().find(|e| e.href == "Celeste%20(Linux).tar.gz").unwrap();
        assert_eq!(celeste.mtime.as_deref(), Some("2024-03-05"));
        assert_eq!(celeste.size_label.as_deref(), Some("850 MB"));
    }

    #[test]
    fn parses_webdav_multistatus_xml() {
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
        <D:multistatus xmlns:D="DAV:">
          <D:response>
            <D:href>/remote.php/dav/files/user/Games/</D:href>
            <D:propstat><D:prop>
              <D:resourcetype><D:collection/></D:resourcetype>
            </D:prop></D:propstat>
          </D:response>
          <D:response>
            <D:href>/remote.php/dav/files/user/Games/Indie/</D:href>
            <D:propstat><D:prop>
              <D:resourcetype><D:collection/></D:resourcetype>
              <D:getlastmodified>Wed, 10 Jan 2024 08:00:00 GMT</D:getlastmodified>
            </D:prop></D:propstat>
          </D:response>
          <D:response>
            <D:href>/remote.php/dav/files/user/Games/Hades%20II.7z</D:href>
            <D:propstat><D:prop>
              <D:resourcetype/>
              <D:getcontentlength>3221225472</D:getcontentlength>
              <D:getlastmodified>Thu, 11 Jan 2024 09:30:00 GMT</D:getlastmodified>
            </D:prop></D:propstat>
          </D:response>
        </D:multistatus>"#;

        let entries = parse_webdav_multistatus(xml).unwrap();
        assert_eq!(entries.len(), 3);
        assert!(entries[0].is_dir);
        assert!(entries[1].is_dir);
        assert!(!entries[2].is_dir);
        assert_eq!(entries[2].size_label.as_deref(), Some("3.00 GB"));
        assert_eq!(
            entries[2].mtime.as_deref(),
            Some("Thu, 11 Jan 2024 09:30:00 GMT")
        );

        let root = parse_scoped_url("https://nas.local/remote.php/dav/files/user/Games/").unwrap();
        // Self-href is ignored by resolve_in_scope
        assert!(resolve_in_scope(&root, &root, &entries[0].href, true).is_none());
        let indie = resolve_in_scope(&root, &root, &entries[1].href, true).unwrap();
        assert_eq!(
            indie.to_url_string(),
            "https://nas.local/remote.php/dav/files/user/Games/Indie/"
        );
        let hades = resolve_in_scope(&root, &root, &entries[2].href, false).unwrap();
        assert_eq!(
            hades.to_url_string(),
            "https://nas.local/remote.php/dav/files/user/Games/Hades%20II.7z"
        );
    }

    #[test]
    fn enforces_scope_and_blocks_path_traversal() {
        let root = parse_scoped_url("https://files.example.com/games/pc/").unwrap();
        let sub = parse_scoped_url("https://files.example.com/games/pc/rpg/").unwrap();

        // Allowed child
        let ok = resolve_in_scope(&root, &sub, "Witcher 3.zip", false).unwrap();
        assert_eq!(
            ok.to_url_string(),
            "https://files.example.com/games/pc/rpg/Witcher%203.zip"
        );

        // Parent escape above base prefix
        assert!(resolve_in_scope(&root, &root, "../secret.zip", false).is_none());
        assert!(resolve_in_scope(&root, &sub, "../../secret.zip", false).is_none());
        assert!(resolve_in_scope(&root, &sub, "%2e%2e/%2e%2e/secret.zip", false).is_none());

        // Cross-origin and protocol-relative escapes
        assert!(resolve_in_scope(&root, &root, "https://other.example.com/games/pc/a.zip", false).is_none());
        assert!(resolve_in_scope(&root, &root, "//other.example.com/games/pc/a.zip", false).is_none());
        assert!(resolve_in_scope(&root, &root, "/other/path/a.zip", false).is_none());
    }

    #[test]
    fn filters_non_game_files_and_derives_clean_titles() {
        assert!(should_skip_file("/games/index.html"));
        assert!(should_skip_file("/games/.DS_Store"));
        assert!(should_skip_file("/games/checksums.sha256"));
        assert!(should_skip_file("/games/cover.png"));
        assert!(!should_skip_file("/games/DOOM_Eternal.zip"));
        assert!(!should_skip_file("/games/Celeste.tar.gz"));

        assert_eq!(
            derive_display_title("/games/Hollow_Knight_v1.5.zip", "/games/"),
            "Hollow Knight v1.5"
        );
        assert_eq!(
            derive_display_title("/games/DOOM%201993/setup.exe", "/games/"),
            "DOOM 1993 — setup"
        );
    }

    #[test]
    fn parses_html_autoindex_with_multibyte_utf8_across_tail_boundary() {
        // 319 ASCII bytes + a 2-byte Cyrillic character straddling byte 320
        let padding = "x".repeat(319);
        let html = format!(
            r#"<a href="Game.zip">Game.zip</a> {}Я 15-Oct-2025 12:00 12.5M"#,
            padding
        );
        let entries = parse_html_autoindex(&html);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].href, "Game.zip");
    }
}
