//! HTTP through the system `curl`.
//!
//! Deliberately avoids TLS crates: SteamOS machines often lack C headers, and
//! the original script also relied on external download tools.

use crate::shell;
use crate::Reporter;
use anyhow::{bail, Result};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

pub const DEFAULT_UA: &str = "MoonCellarHub/0.1";
const UA: &str = DEFAULT_UA;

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
        "--fail-with-body",
        "--max-time",
        &timeout,
        "-A",
        UA,
        "-X",
        method,
    ]);
    if let Some(token) = authorization {
        cmd.args(["-H", &format!("Authorization: {}", token)]);
    }
    for (k, v) in extra_headers {
        cmd.args(["-H", &format!("{}: {}", k, v)]);
    }
    if let Some(payload) = body {
        cmd.args(["-H", "Content-Type: application/json", "--data-raw", payload]);
    }
    cmd.arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    shell::clean_host_command(&mut cmd);

    let out = cmd
        .output()
        .map_err(|err| anyhow::anyhow!("cannot start curl for {}: {}", url, err))?;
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
    cmd.args(["-sIL", "--max-time", "30"]);
    apply_curl_headers(&mut cmd, headers);
    cmd.arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    shell::clean_host_command(&mut cmd);
    let out = cmd.output().ok()?;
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
    if let Some(dir) = dest.parent() {
        fs::create_dir_all(dir)?;
    }
    let total = remote_size(url, headers);
    let mut cmd = Command::new("curl");
    cmd.args(["-sSL", "--fail"]);
    apply_curl_headers(&mut cmd, headers);
    cmd.args(["-o", &dest.to_string_lossy(), url])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    shell::clean_host_command(&mut cmd);
    let mut child = cmd
        .spawn()
        .map_err(|err| anyhow::anyhow!("cannot start curl: {}", err))?;

    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if status.success() {
                    let size = fs::metadata(dest).map(|m| m.len()).unwrap_or(0);
                    reporter.progress(1.0, &format!("downloaded {}", human_size(size)));
                    return Ok(());
                }
                fs::remove_file(dest).ok();
                let output = child
                    .wait_with_output()
                    .map_err(|err| anyhow::anyhow!("curl failed: {}", err))?;
                bail!(
                    "download failed for {}: {}",
                    url,
                    String::from_utf8_lossy(&output.stderr).trim()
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
            Err(err) => bail!("curl failed: {}", err),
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
