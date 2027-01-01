//! HTTP through the system `curl`.
//!
//! Deliberately avoids TLS crates: SteamOS machines often lack C headers, and
//! the original script also relied on external download tools.

use crate::shell;
use crate::Reporter;
use anyhow::{bail, Result};
use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

pub const DEFAULT_UA: &str = "MoonCellarHub/0.1";
const UA: &str = DEFAULT_UA;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    pub status: u16,
    pub body: String,
    pub final_url: String,
}

fn escape_curl_config_value(val: &str) -> String {
    let mut out = String::with_capacity(val.len() + 2);
    out.push('"');
    for ch in val.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\r' | '\n' => {}
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
}

/// Formats `User-Agent` and custom headers for `curl -K -` (stdin config),
/// preventing `Cookie` and `Authorization` values from appearing in `/proc/<pid>/cmdline`.
pub fn format_curl_config(headers: &BTreeMap<String, String>) -> String {
    let mut lines = Vec::new();
    let mut custom_ua: Option<&str> = None;
    for (key, value) in headers {
        let k = key.trim();
        let v = value.trim();
        if k.is_empty() || v.is_empty() || k.contains(['\r', '\n']) || v.contains(['\r', '\n']) {
            continue;
        }
        if k.eq_ignore_ascii_case("user-agent") {
            custom_ua = Some(v);
        } else {
            lines.push(format!(
                "header = {}",
                escape_curl_config_value(&format!("{}: {}", k, v))
            ));
        }
    }
    lines.push(format!(
        "user-agent = {}",
        escape_curl_config_value(custom_ua.unwrap_or(DEFAULT_UA))
    ));
    lines.join("\n") + "\n"
}

/// Executes an HTTP request using `curl -K -` so sensitive headers (`Cookie`, `Authorization`)
/// stay off the command line. Does NOT treat non-2xx HTTP statuses as process errors; callers
/// inspect `HttpResponse.status`.
pub fn request_with_map(
    method: &str,
    url: &str,
    raw_body: Option<(&str, &str)>,
    headers: &BTreeMap<String, String>,
    timeout_secs: u64,
    follow_redirects: bool,
) -> Result<HttpResponse> {
    let mut cmd = Command::new("curl");
    let timeout = timeout_secs.max(1).to_string();
    cmd.args(["-sS", "--compressed", "--max-time", &timeout, "-X", method]);
    if follow_redirects {
        cmd.arg("-L");
    }
    cmd.args(["-K", "-"]);

    let mut config = format_curl_config(headers);
    if let Some((content_type, payload)) = raw_body {
        config.push_str(&format!(
            "header = {}\n",
            escape_curl_config_value(&format!("Content-Type: {}", content_type))
        ));
        cmd.args(["--data-raw", payload]);
    }

    const SENTINEL: &str = "\n__MCH_HTTP_META__\n";
    cmd.args([
        "-w",
        &format!("{}%{{http_code}}\n%{{url_effective}}", SENTINEL),
        url,
    ])
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    shell::clean_host_command(&mut cmd);

    let mut child = cmd
        .spawn()
        .map_err(|err| anyhow::anyhow!("cannot start curl for {}: {}", url, err))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(config.as_bytes());
    }
    let out = child
        .wait_with_output()
        .map_err(|err| anyhow::anyhow!("curl failed for {}: {}", url, err))?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let detail = stderr
            .trim()
            .lines()
            .last()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("exit status {}", out.status));
        bail!("request failed for {}: {}", url, detail);
    }

    let raw = String::from_utf8_lossy(&out.stdout);
    let (body, meta) = raw
        .rsplit_once(SENTINEL)
        .ok_or_else(|| anyhow::anyhow!("unexpected curl response format for {}", url))?;
    let mut meta_lines = meta.lines();
    let status = meta_lines
        .next()
        .and_then(|s| s.trim().parse::<u16>().ok())
        .unwrap_or(0);
    let final_url = meta_lines.next().unwrap_or(url).trim().to_string();

    Ok(HttpResponse {
        status,
        body: body.to_string(),
        final_url,
    })
}

/// Executes an HTTP GET returning `(status_code, raw_bytes)` using `curl -K -`.
pub fn request_bytes_with_map(
    url: &str,
    headers: &BTreeMap<String, String>,
    timeout_secs: u64,
    follow_redirects: bool,
) -> Result<(u16, Vec<u8>)> {
    let mut cmd = Command::new("curl");
    let timeout = timeout_secs.max(1).to_string();
    cmd.args(["-sS", "--max-time", &timeout]);
    if follow_redirects {
        cmd.arg("-L");
    }
    cmd.args(["-K", "-"]);

    let config = format_curl_config(headers);
    const SENTINEL: &[u8] = b"\n__MCH_STATUS__:";
    cmd.args(["-w", "\n__MCH_STATUS__:%{http_code}", url])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    shell::clean_host_command(&mut cmd);

    let mut child = cmd
        .spawn()
        .map_err(|err| anyhow::anyhow!("cannot start curl for {}: {}", url, err))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(config.as_bytes());
    }
    let out = child
        .wait_with_output()
        .map_err(|err| anyhow::anyhow!("curl failed for {}: {}", url, err))?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let detail = stderr
            .trim()
            .lines()
            .last()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("exit status {}", out.status));
        bail!("request failed for {}: {}", url, detail);
    }

    let bytes = out.stdout;
    let pos = bytes
        .windows(SENTINEL.len())
        .rposition(|w| w == SENTINEL)
        .ok_or_else(|| anyhow::anyhow!("unexpected curl response format for {}", url))?;
    let status_bytes = &bytes[pos + SENTINEL.len()..];
    let status = std::str::from_utf8(status_bytes)
        .ok()
        .and_then(|s| s.trim().parse::<u16>().ok())
        .unwrap_or(0);
    Ok((status, bytes[..pos].to_vec()))
}

/// GET returning body text with custom headers (using stdin curl config). Fails on HTTP >= 400.
pub fn get_text_with_headers(
    url: &str,
    headers: &BTreeMap<String, String>,
    timeout_secs: u64,
) -> Result<String> {
    let resp = request_with_map("GET", url, None, headers, timeout_secs, true)?;
    if resp.status >= 400 || resp.status == 0 {
        bail!("HTTP {} for {}", resp.status, url);
    }
    Ok(resp.body)
}

/// Appends User-Agent (`-A`, defaulting to `DEFAULT_UA`) and any custom `-H` headers to `curl`.
pub fn apply_curl_headers(cmd: &mut Command, headers: &BTreeMap<String, String>) {
    let mut custom_ua: Option<&str> = None;
    for (key, value) in headers {
        let k = key.trim();
        let v = value.trim();
        if k.is_empty() || v.is_empty() || k.contains(['\r', '\n']) || v.contains(['\r', '\n']) {
            continue;
        }
        if k.eq_ignore_ascii_case("user-agent") {
            custom_ua = Some(v);
        } else {
            cmd.args(["-H", &format!("{}: {}", k, v)]);
        }
    }
    cmd.args(["-A", custom_ua.unwrap_or(DEFAULT_UA)]);
}

/// HTTP request returning the body as text. Errors include the curl message.
pub fn request_text(
    method: &str,
    url: &str,
    body: Option<&str>,
    authorization: Option<&str>,
    extra_headers: &[(&str, &str)],
    timeout_secs: u64,
) -> Result<String> {
    let mut cmd = Command::new("curl");
    let timeout = timeout_secs.max(1).to_string();
    cmd.args([
        "-sSL",
        "--compressed",
        "--fail-with-body",
        "--max-time",
        &timeout,
        "-X",
        method,
        "-K",
        "-",
    ]);

    let mut header_map = BTreeMap::new();
    header_map.insert("User-Agent".to_string(), UA.to_string());
    if let Some(token) = authorization {
        header_map.insert("Authorization".to_string(), token.to_string());
    }
    for (k, v) in extra_headers {
        header_map.insert((*k).to_string(), (*v).to_string());
    }
    if let Some(payload) = body {
        header_map.insert("Content-Type".to_string(), "application/json".to_string());
        cmd.args(["--data-raw", payload]);
    }
    let config = format_curl_config(&header_map);

    cmd.arg(url)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    shell::clean_host_command(&mut cmd);

    let mut child = cmd
        .spawn()
        .map_err(|err| anyhow::anyhow!("cannot start curl for {}: {}", url, err))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(config.as_bytes());
    }
    let out = child
        .wait_with_output()
        .map_err(|err| anyhow::anyhow!("curl failed for {}: {}", url, err))?;
    if !out.status.success() {
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        let detail = stdout
            .trim()
            .lines()
            .next()
            .filter(|s| !s.is_empty())
            .or_else(|| {
                stderr
                    .trim()
                    .lines()
                    .last()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            })
            .map(str::to_string)
            .unwrap_or_else(|| format!("exit status {}", out.status));
        bail!("request failed for {}: {}", url, detail);
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// GET returning the body as text. Errors include the curl message.
pub fn get_text(url: &str, authorization: Option<&str>) -> Result<String> {
    request_text("GET", url, None, authorization, &[], 60)
}

/// GET returning parsed JSON.
pub fn get_json(url: &str, authorization: Option<&str>) -> Result<serde_json::Value> {
    get_json_with_headers(url, authorization, &[], 60)
}

/// GET with extra headers returning parsed JSON.
pub fn get_json_with_headers(
    url: &str,
    authorization: Option<&str>,
    extra_headers: &[(&str, &str)],
    timeout_secs: u64,
) -> Result<serde_json::Value> {
    let text = request_text("GET", url, None, authorization, extra_headers, timeout_secs)?;
    serde_json::from_str(&text).map_err(|err| anyhow::anyhow!("invalid JSON from {}: {}", url, err))
}

/// POST JSON returning parsed JSON (or `Value::Null` on empty 204/200 response).
pub fn post_json(
    url: &str,
    body: &serde_json::Value,
    authorization: Option<&str>,
    extra_headers: &[(&str, &str)],
    timeout_secs: u64,
) -> Result<serde_json::Value> {
    let serialized = serde_json::to_string(body)?;
    let text = request_text(
        "POST",
        url,
        Some(&serialized),
        authorization,
        extra_headers,
        timeout_secs,
    )?;
    if text.trim().is_empty() {
        return Ok(serde_json::Value::Null);
    }
    serde_json::from_str(&text).map_err(|err| anyhow::anyhow!("invalid JSON from {}: {}", url, err))
}

/// DELETE request ignoring empty response body.
pub fn delete(url: &str, authorization: Option<&str>, timeout_secs: u64) -> Result<()> {
    let _ = request_text("DELETE", url, None, authorization, &[], timeout_secs)?;
    Ok(())
}

/// PUT JSON returning parsed JSON (or `Value::Null` on empty 204/200 response).
pub fn put_json(
    url: &str,
    body: &serde_json::Value,
    authorization: Option<&str>,
    extra_headers: &[(&str, &str)],
    timeout_secs: u64,
) -> Result<serde_json::Value> {
    let serialized = serde_json::to_string(body)?;
    let text = request_text(
        "PUT",
        url,
        Some(&serialized),
        authorization,
        extra_headers,
        timeout_secs,
    )?;
    if text.trim().is_empty() {
        return Ok(serde_json::Value::Null);
    }
    serde_json::from_str(&text).map_err(|err| anyhow::anyhow!("invalid JSON from {}: {}", url, err))
}

/// DELETE request with extra headers, ignoring empty response body.
pub fn delete_with_headers(
    url: &str,
    authorization: Option<&str>,
    extra_headers: &[(&str, &str)],
    timeout_secs: u64,
) -> Result<()> {
    let _ = request_text("DELETE", url, None, authorization, extra_headers, timeout_secs)?;
    Ok(())
}

/// Downloads a URL directly into `dest` using `curl` with clean host environment.
pub fn download_file(url: &str, dest: &Path) -> Result<()> {
    if let Some(dir) = dest.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut cmd = Command::new("curl");
    cmd.args([
        "-sSL",
        "--fail",
        "--max-time",
        "60",
        "-A",
        UA,
        "-o",
        &dest.to_string_lossy(),
        url,
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::piped());
    shell::clean_host_command(&mut cmd);

    let out = cmd
        .output()
        .map_err(|err| anyhow::anyhow!("cannot start curl for {}: {}", url, err))?;
    if !out.status.success() {
        let _ = fs::remove_file(dest);
        let stderr = String::from_utf8_lossy(&out.stderr);
        let detail = stderr
            .trim()
            .lines()
            .last()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("exit status {}", out.status));
        bail!("download failed for {}: {}", url, detail);
    }
    Ok(())
}

fn remote_size(url: &str, headers: &BTreeMap<String, String>) -> Option<u64> {
    let mut cmd = Command::new("curl");
    cmd.args(["-sIL", "--max-time", "30", "-K", "-"]);
    cmd.arg(url)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    shell::clean_host_command(&mut cmd);
    let config = format_curl_config(headers);
    let mut child = cmd.spawn().ok()?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(config.as_bytes());
    }
    let out = child.wait_with_output().ok()?;
    if !out.status.success() {
        return None;
    }
    let mut size = None;
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        if let Some((key, value)) = line.split_once(':') {
            if key.trim().eq_ignore_ascii_case("content-length") {
                if let Ok(parsed) = value.trim().parse::<u64>() {
                    size = Some(parsed);
                }
            }
        }
    }
    size
}

/// Streams a URL into `dest`, reporting progress while curl works.
pub fn download(url: &str, dest: &Path, reporter: &dyn Reporter) -> Result<()> {
    download_with_headers(url, dest, &BTreeMap::new(), reporter)
}

/// Streams a URL into `dest` with optional custom HTTP headers, reporting progress while curl works.
pub fn download_with_headers(
    url: &str,
    dest: &Path,
    headers: &BTreeMap<String, String>,
    reporter: &dyn Reporter,
) -> Result<()> {
    download_with_headers_and_limit(url, dest, headers, None, reporter)
}

/// Streams a URL into `dest` with optional custom HTTP headers and optional speed limit in KiB/s.
pub fn download_with_headers_and_limit(
    url: &str,
    dest: &Path,
    headers: &BTreeMap<String, String>,
    speed_limit_kbps: Option<u64>,
    reporter: &dyn Reporter,
) -> Result<()> {
    if let Some(dir) = dest.parent() {
        fs::create_dir_all(dir)?;
    }
    let total = remote_size(url, headers);
    let mut cmd = Command::new("curl");
    cmd.args(["-sSL", "--fail", "-K", "-"]);
    if let Some(kbps) = speed_limit_kbps.filter(|&v| v > 0) {
        cmd.args(["--limit-rate", &format!("{kbps}k")]);
    }
    cmd.args(["-o", &dest.to_string_lossy(), url])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    shell::clean_host_command(&mut cmd);
    let config = format_curl_config(headers);
    let mut child = cmd
        .spawn()
        .map_err(|err| anyhow::anyhow!("cannot start curl: {}", err))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(config.as_bytes());
    }

    // Drain stderr concurrently (capped at 64 KiB) so curl can never deadlock on a full pipe.
    let stderr_handle = child.stderr.take().map(|mut stderr| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = stderr.by_ref().take(64 * 1024).read_to_end(&mut buf);
            let _ = std::io::copy(&mut stderr, &mut std::io::sink());
            String::from_utf8_lossy(&buf).into_owned()
        })
    });

    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let stderr_text = stderr_handle
                    .and_then(|h| h.join().ok())
                    .unwrap_or_default();
                if status.success() {
                    let size = fs::metadata(dest).map(|m| m.len()).unwrap_or(0);
                    reporter.progress(1.0, &format!("downloaded {}", human_size(size)));
                    return Ok(());
                }
                fs::remove_file(dest).ok();
                bail!(
                    "download failed for {}: {}",
                    url,
                    stderr_text.trim()
                );
            }
            Ok(None) => {
                let size = fs::metadata(dest).map(|m| m.len()).unwrap_or(0);
                let fraction = total
                    .map(|t| (size as f32 / t.max(1) as f32).min(0.99))
                    .unwrap_or(0.0);
                reporter.progress(fraction, &format!("downloading {}", human_size(size)));
                std::thread::sleep(Duration::from_millis(150));
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                if let Some(h) = stderr_handle {
                    let _ = h.join();
                }
                bail!("curl failed: {}", err);
            }
        }
    }
}

pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KiB", "MiB", "GiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{} {}", bytes, UNITS[0])
    } else {
        format!("{:.1} {}", value, UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_human_readable() {
        assert_eq!(human_size(999), "999 B");
        assert_eq!(human_size(2048), "2.0 KiB");
        assert_eq!(human_size(5 * 1024 * 1024), "5.0 MiB");
    }
}
