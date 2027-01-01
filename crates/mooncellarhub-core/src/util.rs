//! Shared low-level helpers used across core modules and the Tauri backend.

use crate::{shell, site_auth};
use anyhow::{bail, Context, Result};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Current Unix timestamp in seconds.
pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Builds a collision-free temporary file path in the same directory as `target`
/// so atomic renames remain on the same filesystem without racing concurrent writers.
pub fn unique_temp_path(target: &Path, suffix: &str) -> PathBuf {
    let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file");
    let temp_name = format!(".{}.{}.{}.{}.tmp", name, suffix, pid, seq);
    match target.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(temp_name),
        _ => PathBuf::from(temp_name),
    }
}

/// Reads at most `max_bytes` from the start of `path` (e.g. for magic-byte sniffing).
pub fn read_file_head(path: &Path, max_bytes: usize) -> std::io::Result<Vec<u8>> {
    let mut file = File::open(path)?;
    let mut buf = vec![0u8; max_bytes];
    let mut total = 0usize;
    while total < max_bytes {
        let n = file.read(&mut buf[total..])?;
        if n == 0 {
            break;
        }
        total += n;
    }
    buf.truncate(total);
    Ok(buf)
}

/// Expands a leading `~` or `~/` against `home`.
pub fn expand_tilde(raw: &str, home: &Path) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed == "~" {
        return home.to_path_buf();
    }
    if let Some(rest) = trimmed.strip_prefix("~/") {
        return home.join(rest);
    }
    PathBuf::from(trimmed)
}

/// Normalizes a user-supplied HTTP/HTTPS base URL and extracts its lowercase domain.
pub fn normalize_http_base_url(base_url: &str, kind_label: &str) -> Result<(String, String)> {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        bail!("{} source URL is empty", kind_label);
    }
    let url = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("https://{}", trimmed)
    };
    let domain = site_auth::normalize_domain(&url);
    if domain.is_empty() {
        bail!("Invalid {} source URL: {}", kind_label.to_lowercase(), base_url);
    }
    Ok((url, domain))
}

/// Simple thread-safe request pacer that reserves slots under a short lock
/// and sleeps outside the mutex so waiting threads do not stall lock acquisition.
pub struct RateLimiter {
    interval: Duration,
    next_allowed: Mutex<Option<Instant>>,
}

impl RateLimiter {
    pub const fn new(interval: Duration) -> Self {
        Self {
            interval,
            next_allowed: Mutex::new(None),
        }
    }

    pub fn wait(&self) {
        let sleep_for = {
            let mut guard = self.next_allowed.lock().unwrap_or_else(|e| e.into_inner());
            let now = Instant::now();
            match *guard {
                Some(allowed_at) if allowed_at > now => {
                    let wait = allowed_at.saturating_duration_since(now);
                    *guard = Some(allowed_at + self.interval);
                    Some(wait)
                }
                _ => {
                    *guard = Some(now + self.interval);
                    None
                }
            }
        };
        if let Some(dur) = sleep_for {
            std::thread::sleep(dur);
        }
    }
}

/// Opens a URL or file URI with `xdg-open` without blocking the caller or leaving a zombie child.
pub fn open_external_detached(target: &str) -> Result<()> {
    let mut cmd = Command::new("xdg-open");
    cmd.arg(target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    shell::clean_host_command(&mut cmd);
    let mut child = cmd
        .spawn()
        .with_context(|| format!("Failed to launch xdg-open for {}", target))?;
    // Reap the child in a tiny background thread so it never lingers as a zombie.
    let _ = std::thread::Builder::new()
        .name("mch-xdg-reap".to_string())
        .spawn(move || {
            let _ = child.wait();
        });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unique_temp_paths_differ_and_stay_in_parent_dir() {
        let p = Path::new("/tmp/config.json");
        let a = unique_temp_path(p, "write");
        let b = unique_temp_path(p, "write");
        assert_ne!(a, b);
        assert_eq!(a.parent(), p.parent());
    }

    #[test]
    fn expand_tilde_resolves_home() {
        let home = Path::new("/home/deck");
        assert_eq!(expand_tilde("~", home), PathBuf::from("/home/deck"));
        assert_eq!(expand_tilde("~/Games", home), PathBuf::from("/home/deck/Games"));
        assert_eq!(expand_tilde("/opt/game", home), PathBuf::from("/opt/game"));
    }
}
