//! Official Libretro Buildbot core catalog, metadata parser, and core installer.
//!
//! Fetches the core index from `buildbot.libretro.com/nightly/linux/<arch>/latest/.index-extended`
//! and core metadata from `buildbot.libretro.com/assets/frontend/info.zip`, caching both locally
//! under the MoonCellarHub cache directory.

use crate::detect;
use crate::http;
use crate::paths::HubPaths;
use crate::sources;
use crate::Reporter;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const INFO_ZIP_URL: &str = "https://buildbot.libretro.com/assets/frontend/info.zip";
const CATALOG_CACHE_TTL_SECS: u64 = 24 * 3600;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CoreInfoMeta {
    pub display_name: String,
    pub core_name: String,
    pub system_name: String,
    pub manufacturer: String,
    pub extensions: Vec<String>,
    pub categories: String,
    pub license: String,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RetroCoreCatalogItem {
    pub id: String,
    pub filename: String,
    pub display_name: String,
    pub core_name: String,
    pub system_name: String,
    pub manufacturer: String,
    pub extensions: Vec<String>,
    pub categories: String,
    pub license: String,
    pub notes: String,
    pub build_date: String,
    pub crc32: String,
    pub download_url: String,
    pub installed: bool,
    pub installed_path: Option<String>,
    pub installed_crc32: Option<String>,
    pub update_available: bool,
    pub removable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RetroCoreCatalog {
    pub arch: String,
    pub cores_dir: String,
    pub info_dir: String,
    pub checked_at: u64,
    pub updates_available_count: usize,
    pub cores: Vec<RetroCoreCatalogItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct IndexEntry {
    pub id: String,
    pub build_date: String,
    pub crc32: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RetroCoreUpdateFailure {
    pub id: String,
    pub error: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RetroCoreBatchUpdateResult {
    pub updated: Vec<String>,
    pub failed: Vec<RetroCoreUpdateFailure>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedCatalogData {
    fetched_at: u64,
    arch: String,
    entries: Vec<IndexEntry>,
    infos: HashMap<String, CoreInfoMeta>,
}

const CRC32_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut crc = i as u32;
        let mut j = 0;
        while j < 8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
            j += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
};

fn crc32_update(mut crc: u32, bytes: &[u8]) -> u32 {
    for &b in bytes {
        let idx = ((crc ^ (b as u32)) & 0xFF) as usize;
        crc = (crc >> 8) ^ CRC32_TABLE[idx];
    }
    crc
}

/// Computes lowercase 8-char hex IEEE 802.3 CRC32 for an in-memory byte slice.
pub fn crc32_ieee(bytes: &[u8]) -> u32 {
    !crc32_update(0xFFFF_FFFF, bytes)
}

/// Computes lowercase 8-char hex IEEE 802.3 CRC32 for an in-memory byte slice.
pub fn crc32_hex(bytes: &[u8]) -> String {
    format!("{:08x}", crc32_ieee(bytes))
}

/// Streams a file and computes its lowercase 8-char hex IEEE 802.3 CRC32.
pub fn crc32_file_hex(path: &Path) -> Result<String> {
    let file = fs::File::open(path)
        .with_context(|| format!("Failed to open {} for CRC32 check", path.display()))?;
    let mut reader = BufReader::with_capacity(64 * 1024, file);
    let mut buf = [0u8; 64 * 1024];
    let mut crc = 0xFFFF_FFFFu32;
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        crc = crc32_update(crc, &buf[..n]);
    }
    Ok(format!("{:08x}", !crc))
}

fn normalize_crc32(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() == 8 && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        trimmed.to_ascii_lowercase()
    } else {
        String::new()
    }
}

fn is_update_available(remote_crc32: &str, installed_crc32: Option<&str>) -> bool {
    if remote_crc32.is_empty() {
        return false;
    }
    match installed_crc32 {
        Some(local) if !local.is_empty() => !local.eq_ignore_ascii_case(remote_crc32),
        _ => false,
    }
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Maps Rust `std::env::consts::ARCH` to Libretro Buildbot Linux arch directory name.
pub fn buildbot_arch() -> &'static str {
    match std::env::consts::ARCH {
        "aarch64" => "aarch64",
        "arm" => "armhf",
        "x86" => "x86",
        _ => "x86_64",
    }
}

fn index_url(arch: &str) -> String {
    format!("https://buildbot.libretro.com/nightly/linux/{arch}/latest/.index-extended")
}

fn core_zip_url(arch: &str, core_id: &str) -> String {
    format!("https://buildbot.libretro.com/nightly/linux/{arch}/latest/{core_id}.so.zip")
}

fn is_valid_core_id(core_id: &str) -> bool {
    !core_id.is_empty()
        && core_id.len() <= 128
        && core_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.')
        && !core_id.contains("..")
}

/// Chooses the user-writable `(cores_dir, info_dir)` where MoonCellarHub installs RetroArch cores.
pub fn resolve_install_dirs(paths: &HubPaths) -> (PathBuf, PathBuf) {
    let native_base = paths.home().join(".config/retroarch");
    if native_base.exists() {
        return (native_base.join("cores"), native_base.join("info"));
    }
    let flatpak_base = paths
        .home()
        .join(".var/app/org.libretro.RetroArch/config/retroarch");
    if flatpak_base.exists() {
        return (flatpak_base.join("cores"), flatpak_base.join("info"));
    }
    (native_base.join("cores"), native_base.join("info"))
}

fn cache_root(paths: &HubPaths) -> PathBuf {
    paths.root().join("Cache")
}

pub fn cached_info_dir(paths: &HubPaths) -> PathBuf {
    cache_root(paths).join("retroarch-info")
}

fn catalog_cache_file(paths: &HubPaths) -> PathBuf {
    cache_root(paths).join("retroarch-cores-cache.json")
}

/// Parses `.index-extended` lines (`<date> <crc32> <filename>.so.zip`).
pub fn parse_index_extended(raw: &str) -> Vec<IndexEntry> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let mut parts = line.split_whitespace();
        let Some(date) = parts.next() else { continue };
        let Some(crc) = parts.next() else { continue };
        let Some(file) = parts.next() else { continue };
        let Some(core_id) = file.strip_suffix(".so.zip") else {
            continue;
        };
        if is_valid_core_id(core_id) {
            out.push(IndexEntry {
                id: core_id.to_string(),
                build_date: date.to_string(),
                crc32: normalize_crc32(crc),
            });
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out.dedup_by(|a, b| a.id == b.id);
    out
}

/// Parses a Libretro `.info` file (`key = "value"`).
pub fn parse_core_info(raw: &str) -> CoreInfoMeta {
    let mut meta = CoreInfoMeta::default();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim().trim_matches('"').trim().to_string();
        match key {
            "display_name" => meta.display_name = val,
            "corename" => meta.core_name = val,
            "systemname" => meta.system_name = val,
            "manufacturer" => meta.manufacturer = val,
            "supported_extensions" => {
                meta.extensions = val
                    .split('|')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect();
            }
            "categories" => meta.categories = val,
            "license" => meta.license = val,
            "notes" => meta.notes = val,
            _ => {}
        }
    }
    meta
}

fn load_infos_from_dir(dir: &Path) -> HashMap<String, CoreInfoMeta> {
    let mut map = HashMap::new();
    for entry in walkdir::WalkDir::new(dir).max_depth(3).into_iter().flatten() {
        let path = entry.path();
        if !path.is_file() || path.extension().and_then(|e| e.to_str()) != Some("info") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if let Ok(text) = fs::read_to_string(path) {
            map.insert(stem.to_string(), parse_core_info(&text));
        }
    }
    map
}

fn refresh_info_zip(paths: &HubPaths) -> Result<HashMap<String, CoreInfoMeta>> {
    let info_dir = cached_info_dir(paths);
    fs::create_dir_all(&info_dir)?;
    let tmp_zip = cache_root(paths).join("retroarch-info.tmp.zip");
    http::download_file(INFO_ZIP_URL, &tmp_zip)
        .context("Failed to download Libretro info.zip")?;
    let res = sources::extract_archive(&tmp_zip, &info_dir);
    let _ = fs::remove_file(&tmp_zip);
    res.context("Failed to extract Libretro info.zip")?;
    Ok(load_infos_from_dir(&info_dir))
}

fn load_or_fetch_cached_catalog(
    paths: &HubPaths,
    arch: &str,
    force_refresh: bool,
) -> Result<CachedCatalogData> {
    let cache_path = catalog_cache_file(paths);
    if !force_refresh {
        if let Ok(text) = fs::read_to_string(&cache_path) {
            if let Ok(cached) = serde_json::from_str::<CachedCatalogData>(&text) {
                if cached.arch == arch
                    && !cached.entries.is_empty()
                    && !cached.infos.is_empty()
                    && unix_now().saturating_sub(cached.fetched_at) < CATALOG_CACHE_TTL_SECS
                {
                    return Ok(cached);
                }
            }
        }
    }

    let raw_index = http::get_text(&index_url(arch), None)
        .context("Failed to fetch Libretro Buildbot core index")?;
    let entries = parse_index_extended(&raw_index);
    if entries.is_empty() {
        bail!("Libretro Buildbot returned an empty core index for {arch}");
    }

    let infos = match refresh_info_zip(paths) {
        Ok(map) => map,
        Err(_) => load_infos_from_dir(&cached_info_dir(paths)),
    };

    let data = CachedCatalogData {
        fetched_at: unix_now(),
        arch: arch.to_string(),
        entries,
        infos,
    };
    let _ = fs::create_dir_all(cache_root(paths));
    if let Ok(json) = serde_json::to_string(&data) {
        let _ = fs::write(&cache_path, json);
    }
    Ok(data)
}

/// Fetches the Libretro Buildbot core catalog (using 24h local cache unless `force_refresh`)
/// and overlays currently installed cores on disk.
pub fn fetch_catalog(paths: &HubPaths, force_refresh: bool) -> Result<RetroCoreCatalog> {
    let arch = buildbot_arch();
    let (cores_dir, info_dir) = resolve_install_dirs(paths);
    let data = load_or_fetch_cached_catalog(paths, arch, force_refresh)?;

    let installed_cores = detect::scan_cores();
    let mut installed_by_id: HashMap<String, String> = HashMap::new();
    for core in &installed_cores {
        if let Some(stem) = Path::new(&core.path).file_stem().and_then(|s| s.to_str()) {
            installed_by_id
                .entry(stem.to_string())
                .or_insert_with(|| core.path.clone());
        }
    }

    let user_home = paths.home();
    let checked_at = data.fetched_at;
    let mut cores: Vec<RetroCoreCatalogItem> = data
        .entries
        .into_iter()
        .map(|entry| {
            let id = entry.id;
            let build_date = entry.build_date;
            let crc32 = entry.crc32;
            let meta = data.infos.get(&id).cloned().unwrap_or_default();
            let filename = format!("{id}.so");
            let installed_path = {
                let cand = cores_dir.join(&filename);
                if cand.is_file() {
                    Some(cand.to_string_lossy().into_owned())
                } else {
                    installed_by_id.get(&id).cloned()
                }
            };
            let installed = installed_path.is_some();
            let installed_crc32 = installed_path
                .as_deref()
                .and_then(|p| crc32_file_hex(Path::new(p)).ok());
            let update_available =
                installed && is_update_available(&crc32, installed_crc32.as_deref());
            let removable = installed_path
                .as_deref()
                .map(|p| Path::new(p).starts_with(user_home))
                .unwrap_or(false);
            let display_name = if meta.display_name.is_empty() {
                id.clone()
            } else {
                meta.display_name
            };
            RetroCoreCatalogItem {
                download_url: core_zip_url(arch, &id),
                id,
                filename,
                display_name,
                core_name: meta.core_name,
                system_name: meta.system_name,
                manufacturer: meta.manufacturer,
                extensions: meta.extensions,
                categories: meta.categories,
                license: meta.license,
                notes: meta.notes,
                build_date,
                crc32,
                installed,
                installed_path,
                installed_crc32,
                update_available,
                removable,
            }
        })
        .collect();

    cores.sort_by(|a, b| {
        b.update_available
            .cmp(&a.update_available)
            .then_with(|| b.installed.cmp(&a.installed))
            .then_with(|| a.display_name.to_lowercase().cmp(&b.display_name.to_lowercase()))
    });

    let updates_available_count = cores.iter().filter(|c| c.update_available).count();

    Ok(RetroCoreCatalog {
        arch: arch.to_string(),
        cores_dir: cores_dir.to_string_lossy().into_owned(),
        info_dir: info_dir.to_string_lossy().into_owned(),
        checked_at,
        updates_available_count,
        cores,
    })
}

/// Downloads and installs a Libretro core `.so` (and `.info` metadata if cached) into
/// the active user RetroArch cores directory.
pub fn install_core(paths: &HubPaths, core_id: &str, reporter: &dyn Reporter) -> Result<String> {
    let id = core_id.trim().trim_end_matches(".so");
    if !is_valid_core_id(id) {
        bail!("Invalid RetroArch core id: {core_id}");
    }
    let arch = buildbot_arch();
    let (cores_dir, info_dir) = resolve_install_dirs(paths);
    fs::create_dir_all(&cores_dir)
        .with_context(|| format!("Failed to create cores directory {}", cores_dir.display()))?;

    let url = core_zip_url(arch, id);
    let tmp_dir = cache_root(paths).join(format!("retroarch-dl-{}-{}", id, unix_now()));
    fs::create_dir_all(&tmp_dir)?;
    let tmp_zip = tmp_dir.join(format!("{id}.so.zip"));

    reporter.log(&format!("Downloading RetroArch core {id} ({arch})..."));
    let download_res = http::download(&url, &tmp_zip, reporter);
    if let Err(err) = download_res {
        let _ = fs::remove_dir_all(&tmp_dir);
        return Err(err).with_context(|| format!("Failed to download {url}"));
    }

    reporter.log(&format!("Extracting {id}.so..."));
    if let Err(err) = sources::extract_archive(&tmp_zip, &tmp_dir) {
        let _ = fs::remove_dir_all(&tmp_dir);
        return Err(err).with_context(|| format!("Failed to extract {id}.so.zip"));
    }

    let expected_so = tmp_dir.join(format!("{id}.so"));
    let extracted_so = if expected_so.is_file() {
        expected_so
    } else {
        fs::read_dir(&tmp_dir)
            .ok()
            .and_then(|rd| {
                rd.flatten()
                    .map(|e| e.path())
                    .find(|p| p.extension().and_then(|e| e.to_str()) == Some("so"))
            })
            .ok_or_else(|| anyhow::anyhow!("Archive {id}.so.zip did not contain a .so file"))?
    };

    let dest_so = cores_dir.join(format!("{id}.so"));
    fs::copy(&extracted_so, &dest_so)
        .with_context(|| format!("Failed to install core to {}", dest_so.display()))?;
    let _ = fs::remove_dir_all(&tmp_dir);

    // Also copy `.info` metadata into RetroArch's info dir if available in our cache.
    let cached_info = cached_info_dir(paths).join(format!("{id}.info"));
    if cached_info.is_file() && fs::create_dir_all(&info_dir).is_ok() {
        let _ = fs::copy(&cached_info, info_dir.join(format!("{id}.info")));
    }

    reporter.progress(1.0, &format!("Installed {id}"));
    reporter.log(&format!("Installed RetroArch core at {}", dest_so.display()));
    Ok(dest_so.to_string_lossy().into_owned())
}

/// Updates all installed RetroArch cores that have an available update (or the explicit
/// subset provided in `core_ids`), continuing past individual failures and returning a summary.
pub fn update_outdated_cores(
    paths: &HubPaths,
    core_ids: Option<&[String]>,
    reporter: &dyn Reporter,
) -> Result<RetroCoreBatchUpdateResult> {
    let never_cancelled = AtomicBool::new(false);
    update_outdated_cores_cancellable(paths, core_ids, reporter, &never_cancelled)
}

struct BatchStepReporter<'a> {
    inner: &'a dyn Reporter,
    base: f32,
    span: f32,
    prefix: String,
}

impl<'a> Reporter for BatchStepReporter<'a> {
    fn log(&self, line: &str) {
        self.inner.log(line);
    }

    fn progress(&self, fraction: f32, label: &str) {
        let clamped = fraction.clamp(0.0, 1.0);
        let overall = (self.base + clamped * self.span).clamp(0.0, 1.0);
        let combined = if label.trim().is_empty() {
            self.prefix.clone()
        } else {
            format!("{} — {}", self.prefix, label.trim())
        };
        self.inner.progress(overall, &combined);
    }
}

/// Cancellable variant of [`update_outdated_cores`] for background download managers.
pub fn update_outdated_cores_cancellable(
    paths: &HubPaths,
    core_ids: Option<&[String]>,
    reporter: &dyn Reporter,
    cancelled: &AtomicBool,
) -> Result<RetroCoreBatchUpdateResult> {
    let targets: Vec<String> = match core_ids {
        Some(ids) if !ids.is_empty() => {
            let mut deduped = Vec::new();
            for raw in ids {
                let id = raw.trim().trim_end_matches(".so").to_string();
                if !id.is_empty() && !deduped.contains(&id) {
                    deduped.push(id);
                }
            }
            deduped
        }
        _ => fetch_catalog(paths, true)?
            .cores
            .into_iter()
            .filter(|c| c.update_available)
            .map(|c| c.id)
            .collect(),
    };

    let total = targets.len();
    if total == 0 {
        return Ok(RetroCoreBatchUpdateResult {
            updated: Vec::new(),
            failed: Vec::new(),
        });
    }

    let mut updated = Vec::new();
    let mut failed = Vec::new();
    for (idx, id) in targets.into_iter().enumerate() {
        if cancelled.load(Ordering::SeqCst) {
            reporter.log("RetroArch batch update cancelled");
            break;
        }
        let prefix = format!("Updating RetroArch core {}/{}: {}", idx + 1, total, id);
        reporter.progress(
            idx as f32 / total as f32,
            &prefix,
        );
        let step_reporter = BatchStepReporter {
            inner: reporter,
            base: idx as f32 / total as f32,
            span: 1.0 / total as f32,
            prefix,
        };
        match install_core(paths, &id, &step_reporter) {
            Ok(_) => updated.push(id),
            Err(err) => {
                let message = format!("{err:#}");
                reporter.log(&format!("Failed to update RetroArch core {id}: {message}"));
                failed.push(RetroCoreUpdateFailure { id, error: message });
            }
        }
    }
    if !cancelled.load(Ordering::SeqCst) {
        reporter.progress(
            1.0,
            &format!("Updated {}/{} RetroArch cores", updated.len(), total),
        );
    }
    Ok(RetroCoreBatchUpdateResult { updated, failed })
}

/// Removes a user-installed RetroArch core `.so` from user-writable RetroArch core directories.
pub fn remove_core(paths: &HubPaths, core_id: &str) -> Result<()> {
    let id = core_id.trim().trim_end_matches(".so");
    if !is_valid_core_id(id) {
        bail!("Invalid RetroArch core id: {core_id}");
    }
    let filename = format!("{id}.so");
    let candidates = [
        paths.home().join(".config/retroarch/cores").join(&filename),
        paths
            .home()
            .join(".var/app/org.libretro.RetroArch/config/retroarch/cores")
            .join(&filename),
    ];
    let mut removed = false;
    for path in candidates {
        if path.is_file() {
            fs::remove_file(&path)
                .with_context(|| format!("Failed to remove {}", path.display()))?;
            removed = true;
        }
    }
    if !removed {
        bail!("Core {id} was not found in user RetroArch cores directories");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_index_extended_extracts_so_zips_and_dates() {
        let sample = "\
2026-12-28 A1B2C3D4 snes9x_libretro.so.zip
2026-12-27 deadbeef mgba_libretro.so.zip
2026-12-27 11223344 README.txt
2026-12-28 99887766 snes9x_libretro.so.zip
";
        let entries = parse_index_extended(sample);
        assert_eq!(entries.len(), 2);
        assert_eq!(
            entries[0],
            IndexEntry {
                id: "mgba_libretro".to_string(),
                build_date: "2026-12-27".to_string(),
                crc32: "deadbeef".to_string(),
            }
        );
        assert_eq!(
            entries[1],
            IndexEntry {
                id: "snes9x_libretro".to_string(),
                build_date: "2026-12-28".to_string(),
                crc32: "a1b2c3d4".to_string(),
            }
        );
    }

    #[test]
    fn crc32_matches_standard_ieee_vectors() {
        assert_eq!(crc32_hex(b""), "00000000");
        assert_eq!(crc32_hex(b"123456789"), "cbf43926");
    }

    #[test]
    fn crc32_file_matches_in_memory_hash() {
        let tmp = std::env::temp_dir().join(format!("mch-crc32-test-{}.bin", unix_now()));
        fs::write(&tmp, b"123456789").unwrap();
        let file_crc = crc32_file_hex(&tmp).unwrap();
        let _ = fs::remove_file(&tmp);
        assert_eq!(file_crc, "cbf43926");
    }

    #[test]
    fn update_available_compares_crc32_case_insensitively() {
        assert!(!is_update_available("deadbeef", Some("DEADBEEF")));
        assert!(!is_update_available("deadbeef", Some("deadbeef")));
        assert!(is_update_available("deadbeef", Some("cafebabe")));
        assert!(!is_update_available("", Some("cafebabe")));
        assert!(!is_update_available("deadbeef", None));
    }

    #[test]
    fn parse_core_info_extracts_display_name_system_and_extensions() {
        let raw = r#"
# Software Information
display_name = "Nintendo - SNES / SFC (Snes9x)"
categories = "Emulator"
corename = "Snes9x"
supported_extensions = "smc|sfc|swc|fig|bs"
license = "Non-commercial"
manufacturer = "Nintendo"
systemname = "Super Nintendo Entertainment System"
notes = "Works without BIOS."
"#;
        let meta = parse_core_info(raw);
        assert_eq!(meta.display_name, "Nintendo - SNES / SFC (Snes9x)");
        assert_eq!(meta.core_name, "Snes9x");
        assert_eq!(meta.system_name, "Super Nintendo Entertainment System");
        assert_eq!(meta.manufacturer, "Nintendo");
        assert_eq!(meta.extensions, vec!["smc", "sfc", "swc", "fig", "bs"]);
        assert_eq!(meta.license, "Non-commercial");
        assert_eq!(meta.notes, "Works without BIOS.");
    }
}
