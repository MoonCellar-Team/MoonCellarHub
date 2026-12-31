//! Update checks for all Packages page utilities, Proton channels, and catalog packages.
//!
//! Caches remote latest versions on disk (6-hour TTL) while always reading local installed
//! versions fresh from disk so counts and button states update immediately after an install.

use crate::http;
use crate::legendary;
use crate::model::{GitPackage, ReleasePackage};
use crate::packages;
use crate::paths::HubPaths;
use crate::shell;
use crate::store;
use crate::umu::{self, ProtonSource};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const CACHE_TTL_SECS: u64 = 6 * 3600;
const DEDICATED_RELEASE_PACKAGES: [&str; 2] = ["Luxtorpeda", "GE-Proton"];

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UpdateItemStatus {
    pub id: String,
    pub installed: bool,
    pub installed_version: Option<String>,
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PackageUpdatesReport {
    pub checked_at: u64,
    pub umu_run: UpdateItemStatus,
    pub umu_components: UpdateItemStatus,
    pub proton: HashMap<String, UpdateItemStatus>,
    pub luxtorpeda: UpdateItemStatus,
    pub legendary: UpdateItemStatus,
    pub winetricks: UpdateItemStatus,
    pub aria2c: UpdateItemStatus,
    pub release_packages: HashMap<String, UpdateItemStatus>,
    pub git_packages: HashMap<String, UpdateItemStatus>,
    pub umu_updates_count: usize,
    pub proton_updates_count: usize,
    pub tools_updates_count: usize,
    pub catalog_updates_count: usize,
    pub total_updates_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedRemoteVersion {
    version: String,
    #[serde(default)]
    asset_name: Option<String>,
    fetched_at: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct RemoteVersionCache {
    entries: HashMap<String, CachedRemoteVersion>,
}

enum RemoteTarget {
    UmuRun,
    UmuComponents,
    Proton(ProtonSource),
    Luxtorpeda(ReleasePackage),
    Legendary,
    Winetricks,
    Aria2c,
    ReleasePkg(String, ReleasePackage),
    GitPkg(String, GitPackage),
}

impl RemoteTarget {
    fn cache_key(&self) -> String {
        match self {
            Self::UmuRun => "umu:run".to_string(),
            Self::UmuComponents => "umu:components".to_string(),
            Self::Proton(src) => format!("proton:{}", src.id()),
            Self::Luxtorpeda(pkg) => format!("release:Luxtorpeda:{}/{}", pkg.author, pkg.git_name),
            Self::Legendary => "tool:legendary".to_string(),
            Self::Winetricks => "tool:winetricks".to_string(),
            Self::Aria2c => "tool:aria2c".to_string(),
            Self::ReleasePkg(name, pkg) => {
                format!("release:{name}:{}/{}", pkg.author, pkg.git_name)
            }
            Self::GitPkg(name, pkg) => format!("git:{name}:{}", pkg.url),
        }
    }
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn cache_path(paths: &HubPaths) -> PathBuf {
    paths.root().join("Cache").join("package-updates.json")
}

fn load_cache(paths: &HubPaths) -> RemoteVersionCache {
    let path = cache_path(paths);
    fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_cache(paths: &HubPaths, cache: &RemoteVersionCache) {
    let path = cache_path(paths);
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(cache) {
        let _ = fs::write(&path, json);
    }
}

fn strip_archive_suffix(name: &str) -> &str {
    for suffix in [".tar.xz", ".tar.gz", ".tar.zst", ".tgz", ".zip"] {
        if let Some(stripped) = name.strip_suffix(suffix) {
            return stripped;
        }
    }
    name
}

fn normalize_version_token(raw: &str) -> String {
    let trimmed = raw.trim();
    let without_v = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    without_v.to_ascii_lowercase()
}

/// Compares an installed version string against a remote tag (and optional archive asset name).
pub fn versions_match(installed: &str, latest_tag: &str, latest_asset: Option<&str>) -> bool {
    let inst = normalize_version_token(installed);
    let tag = normalize_version_token(latest_tag);
    if inst.is_empty() || tag.is_empty() {
        return false;
    }
    if inst == tag {
        return true;
    }
    // Winetricks distro builds often report "<date>-next" while GitHub release tags are "<date>".
    if inst.strip_suffix("-next") == Some(tag.as_str()) {
        return true;
    }
    if let Some(asset) = latest_asset {
        let asset_base = normalize_version_token(strip_archive_suffix(asset));
        if !asset_base.is_empty() && inst == asset_base {
            return true;
        }
    }
    // Some Proton `version` files store e.g. `proton-cachyos-10.0-20260101-slr-x86_64`
    // while the GitHub tag is `cachyos-10.0-20260101-slr`.
    if inst.contains(&tag) && tag.len() >= 6 {
        return true;
    }
    false
}

/// Reads the installed version of a Proton `<Source> Latest` directory.
pub fn read_proton_dir_version(dir: &Path) -> Option<String> {
    if let Some(marker) = packages::read_version_marker(dir) {
        return Some(marker);
    }
    let version_file = dir.join("version");
    let raw = fs::read_to_string(version_file).ok()?;
    let line = raw.lines().next()?.trim();
    if line.is_empty() {
        return None;
    }
    let mut parts = line.split_whitespace();
    let first = parts.next()?;
    if first.chars().all(|c| c.is_ascii_digit()) {
        if let Some(second) = parts.next() {
            return Some(second.to_string());
        }
    }
    Some(line.to_string())
}

fn parse_legendary_version_output(stdout: &str) -> Option<String> {
    // Example: `legendary version "0.20.36", codename "Direct Action"`
    if let Some(start) = stdout.find('"') {
        let rest = &stdout[start + 1..];
        if let Some(end) = rest.find('"') {
            let ver = rest[..end].trim();
            if !ver.is_empty() {
                return Some(ver.to_string());
            }
        }
    }
    stdout
        .split_whitespace()
        .find(|tok| tok.chars().next().is_some_and(|c| c.is_ascii_digit()))
        .map(|s| s.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != '-').to_string())
        .filter(|s| !s.is_empty())
}

fn detect_legendary_cli_version(bin: &str) -> Option<String> {
    let mut cmd = Command::new(bin);
    cmd.arg("--version");
    shell::clean_host_command(&mut cmd);
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    parse_legendary_version_output(&stdout)
}

fn detect_winetricks_cli_version(bin: &str) -> Option<String> {
    let mut cmd = Command::new(bin);
    cmd.arg("--version");
    shell::clean_host_command(&mut cmd);
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    stdout
        .split_whitespace()
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn git_local_head(dir: &Path) -> Option<String> {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(dir).arg("rev-parse").arg("HEAD");
    shell::clean_host_command(&mut cmd);
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let sha = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if sha.is_empty() { None } else { Some(sha) }
}

fn git_remote_head(url: &str) -> Result<String> {
    let mut cmd = Command::new("git");
    cmd.arg("ls-remote").arg(url).arg("HEAD");
    shell::clean_host_command(&mut cmd);
    let out = cmd.output().with_context(|| format!("failed to run git ls-remote for {url}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        bail!("git ls-remote failed: {}", stderr.trim());
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let sha = stdout
        .split_whitespace()
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .context("empty git ls-remote output")?;
    Ok(sha.to_string())
}

fn short_sha(sha: &str) -> String {
    sha.chars().take(7).collect()
}

fn fetch_latest_github_release_for_package(pkg: &ReleasePackage) -> Result<(String, Option<String>)> {
    let url = format!(
        "https://api.github.com/repos/{}/{}/releases",
        pkg.author, pkg.git_name
    );
    let json = http::get_json(&url, None)
        .with_context(|| format!("failed to query GitHub releases for {}/{}", pkg.author, pkg.git_name))?;
    let releases = json
        .as_array()
        .with_context(|| format!("unexpected releases JSON for {}/{}", pkg.author, pkg.git_name))?;
    let suffix = format!(".{}", pkg.extension);
    for release in releases.iter().take(10) {
        let Some(assets) = release["assets"].as_array() else {
            continue;
        };
        let picked = assets.iter().find_map(|asset| {
            let download = asset["browser_download_url"].as_str()?;
            if !download.ends_with(&suffix) {
                return None;
            }
            let name = asset["name"]
                .as_str()
                .unwrap_or_else(|| download.rsplit('/').next().unwrap_or(download));
            Some(name.to_string())
        });
        if let Some(asset_name) = picked {
            let tag = release["tag_name"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| strip_archive_suffix(&asset_name).to_string());
            return Ok((tag, Some(asset_name)));
        }
    }
    bail!("no matching .{} release found for {}/{}", pkg.extension, pkg.author, pkg.git_name)
}

fn fetch_remote_version(target: &RemoteTarget) -> Result<(String, Option<String>)> {
    match target {
        RemoteTarget::UmuRun => {
            let json = http::get_json(umu::UMU_RELEASES_API, None)
                .context("failed to query Faugus/umu-launcher releases")?;
            let releases = json
                .as_array()
                .filter(|arr| !arr.is_empty())
                .context("Faugus/umu-launcher returned no releases")?;
            let tag = releases[0]["tag_name"]
                .as_str()
                .filter(|s| !s.is_empty())
                .context("missing tag_name in umu-launcher release")?;
            Ok((tag.to_string(), None))
        }
        RemoteTarget::UmuComponents => {
            let json = http::get_json(umu::COMPONENTS_LATEST_API, None)
                .context("failed to query Faugus/components latest release")?;
            let tag = json["tag_name"]
                .as_str()
                .filter(|s| !s.is_empty())
                .context("missing tag_name in Faugus/components release")?;
            Ok((tag.to_string(), None))
        }
        RemoteTarget::Proton(source) => {
            let json = http::get_json(source.releases_api(), None)
                .with_context(|| format!("failed to query {} releases", source.latest_dir_name()))?;
            let releases = json
                .as_array()
                .with_context(|| format!("unexpected releases JSON for {}", source.id()))?;
            let suffix = source.asset_suffix();
            for release in releases.iter().take(10) {
                let Some(tag) = release["tag_name"].as_str().filter(|s| !s.is_empty()) else {
                    continue;
                };
                let Some(assets) = release["assets"].as_array() else {
                    continue;
                };
                let picked = assets.iter().find_map(|asset| {
                    let url = asset["browser_download_url"].as_str()?;
                    let name = asset["name"]
                        .as_str()
                        .unwrap_or_else(|| url.rsplit('/').next().unwrap_or(url));
                    if name.ends_with(suffix) && !name.ends_with(".sha512sum") {
                        Some(name.to_string())
                    } else {
                        None
                    }
                });
                if let Some(asset_name) = picked {
                    return Ok((tag.to_string(), Some(asset_name)));
                }
            }
            bail!("no downloadable releases found for {}", source.latest_dir_name())
        }
        RemoteTarget::Luxtorpeda(pkg) => fetch_latest_github_release_for_package(pkg),
        RemoteTarget::Legendary => {
            let json = http::get_json(legendary::LEGENDARY_LATEST_API, None)
                .context("failed to query legendary latest release")?;
            let tag = json["tag_name"]
                .as_str()
                .filter(|s| !s.is_empty())
                .context("missing tag_name in legendary release")?;
            Ok((tag.to_string(), None))
        }
        RemoteTarget::Winetricks => {
            let json = http::get_json(packages::WINETRICKS_LATEST_API, None)
                .context("failed to query winetricks latest release")?;
            let tag = json["tag_name"]
                .as_str()
                .filter(|s| !s.is_empty())
                .context("missing tag_name in winetricks release")?;
            Ok((tag.to_string(), None))
        }
        RemoteTarget::Aria2c => {
            let json = http::get_json(packages::ARIA2_STATIC_LATEST_API, None)
                .context("failed to query aria2c latest release")?;
            let tag = json["tag_name"]
                .as_str()
                .filter(|s| !s.is_empty())
                .context("missing tag_name in aria2c release")?;
            Ok((tag.to_string(), None))
        }
        RemoteTarget::ReleasePkg(_, pkg) => fetch_latest_github_release_for_package(pkg),
        RemoteTarget::GitPkg(_, pkg) => {
            let sha = git_remote_head(&pkg.url)?;
            Ok((sha, None))
        }
    }
}

fn find_proton_latest_dir(umu_status: &umu::UmuStatus, source: ProtonSource) -> Option<PathBuf> {
    let expected = source.latest_dir_name();
    umu_status
        .proton_tools
        .iter()
        .find(|t| t.name == expected)
        .map(|t| PathBuf::from(&t.path))
}

fn build_status(
    id: impl Into<String>,
    installed: bool,
    installed_version: Option<String>,
    remote: Option<Result<(String, Option<String>), String>>,
) -> UpdateItemStatus {
    let id = id.into();
    if !installed {
        return UpdateItemStatus {
            id,
            installed: false,
            installed_version: None,
            latest_version: None,
            update_available: false,
            error: None,
        };
    }
    match remote {
        Some(Ok((latest, asset))) => {
            let update_available = match installed_version.as_deref() {
                Some(inst) => !versions_match(inst, &latest, asset.as_deref()),
                None => true,
            };
            UpdateItemStatus {
                id,
                installed: true,
                installed_version,
                latest_version: Some(latest),
                update_available,
                error: None,
            }
        }
        Some(Err(err)) => UpdateItemStatus {
            id,
            installed: true,
            installed_version,
            latest_version: None,
            update_available: false,
            error: Some(err),
        },
        None => UpdateItemStatus {
            id,
            installed: true,
            installed_version,
            latest_version: None,
            update_available: false,
            error: None,
        },
    }
}

/// Checks installed utilities, Proton Latest channels, and catalog packages for updates.
///
/// Uses a 6-hour disk cache for remote latest versions unless `refresh` is true.
/// Local installed versions are always inspected fresh from disk.
pub fn check_all_updates(paths: &HubPaths, refresh: bool) -> PackageUpdatesReport {
    let now = unix_now();
    let mut cache = load_cache(paths);
    let pkgs = store::load_packages(paths).unwrap_or_default();

    let umu_status = umu::status(paths);
    let lux_status = packages::luxtorpeda_status(paths);
    let leg_status = legendary::status(paths);
    let wt_status = packages::winetricks_status(paths);
    let aria2c_status = packages::aria2c_status(paths);
    let lux_pkg = packages::luxtorpeda_package(&pkgs);

    // Collect local installed info + remote targets to check.
    let umu_run_installed = umu_status.managed;
    let umu_run_ver = if umu_run_installed {
        umu_status.umu_version.clone()
    } else {
        None
    };

    let umu_comp_installed = umu_status.eac_installed && umu_status.be_installed;
    let umu_comp_ver = if umu_comp_installed {
        umu_status.components_version.clone()
    } else {
        None
    };

    let mut proton_local: HashMap<String, (bool, Option<String>)> = HashMap::new();
    for src in ProtonSource::ALL {
        let dir = find_proton_latest_dir(&umu_status, src);
        let installed = dir.is_some();
        let ver = dir.as_deref().and_then(read_proton_dir_version);
        proton_local.insert(src.id().to_string(), (installed, ver));
    }

    let leg_ver = if leg_status.installed {
        leg_status.version.clone().or_else(|| {
            leg_status
                .binary_path
                .as_deref()
                .and_then(detect_legendary_cli_version)
        })
    } else {
        None
    };

    let wt_ver = if wt_status.installed {
        wt_status.version.clone().or_else(|| {
            wt_status
                .binary_path
                .as_deref()
                .and_then(detect_winetricks_cli_version)
        })
    } else {
        None
    };

    let aria2c_ver = if aria2c_status.installed {
        aria2c_status.version.clone()
    } else {
        None
    };

    let mut release_local: HashMap<String, (bool, Option<String>)> = HashMap::new();
    for (name, pkg) in &pkgs.release {
        if DEDICATED_RELEASE_PACKAGES.contains(&name.as_str()) {
            continue;
        }
        let dir = packages::resolve_release_install_path(paths, name, pkg);
        let installed = dir.as_ref().is_some_and(|p| p.is_dir());
        let ver = if installed {
            dir.as_deref().and_then(packages::read_version_marker)
        } else {
            None
        };
        release_local.insert(name.clone(), (installed, ver));
    }

    let mut git_local: HashMap<String, (bool, Option<String>)> = HashMap::new();
    for (name, pkg) in &pkgs.git {
        let dir = paths.packages().join(packages::package_dir_name(&pkg.url));
        let installed = dir.join(".git").exists();
        let ver = if installed { git_local_head(&dir) } else { None };
        git_local.insert(name.clone(), (installed, ver));
    }

    // Build list of remote targets needed (only for installed items).
    let mut targets: Vec<RemoteTarget> = Vec::new();
    if umu_run_installed {
        targets.push(RemoteTarget::UmuRun);
    }
    if umu_comp_installed {
        targets.push(RemoteTarget::UmuComponents);
    }
    for src in ProtonSource::ALL {
        if proton_local.get(src.id()).is_some_and(|(inst, _)| *inst) {
            targets.push(RemoteTarget::Proton(src));
        }
    }
    if lux_status.installed {
        targets.push(RemoteTarget::Luxtorpeda(lux_pkg.clone()));
    }
    if leg_status.installed {
        targets.push(RemoteTarget::Legendary);
    }
    if wt_status.installed {
        targets.push(RemoteTarget::Winetricks);
    }
    if aria2c_status.installed {
        targets.push(RemoteTarget::Aria2c);
    }
    for (name, pkg) in &pkgs.release {
        if DEDICATED_RELEASE_PACKAGES.contains(&name.as_str()) {
            continue;
        }
        if release_local.get(name).is_some_and(|(inst, _)| *inst) {
            targets.push(RemoteTarget::ReleasePkg(name.clone(), pkg.clone()));
        }
    }
    for (name, pkg) in &pkgs.git {
        if git_local.get(name).is_some_and(|(inst, _)| *inst) {
            targets.push(RemoteTarget::GitPkg(name.clone(), pkg.clone()));
        }
    }

    let mut resolved: HashMap<String, Result<(String, Option<String>), String>> = HashMap::new();
    let mut to_fetch: Vec<RemoteTarget> = Vec::new();

    for target in targets {
        let key = target.cache_key();
        if !refresh {
            if let Some(entry) = cache.entries.get(&key) {
                if now.saturating_sub(entry.fetched_at) < CACHE_TTL_SECS {
                    resolved.insert(key, Ok((entry.version.clone(), entry.asset_name.clone())));
                    continue;
                }
            }
        }
        to_fetch.push(target);
    }

    if !to_fetch.is_empty() {
        let fetched: Vec<(String, Result<(String, Option<String>), String>)> =
            std::thread::scope(|s| {
                let handles: Vec<_> = to_fetch
                    .iter()
                    .map(|target| {
                        s.spawn(move || {
                            let key = target.cache_key();
                            let res = fetch_remote_version(target).map_err(|e| e.to_string());
                            (key, res)
                        })
                    })
                    .collect();
                handles
                    .into_iter()
                    .filter_map(|h| h.join().ok())
                    .collect()
            });

        let mut cache_dirty = false;
        for (key, res) in fetched {
            if let Ok((ref version, ref asset_name)) = res {
                cache.entries.insert(
                    key.clone(),
                    CachedRemoteVersion {
                        version: version.clone(),
                        asset_name: asset_name.clone(),
                        fetched_at: now,
                    },
                );
                cache_dirty = true;
            }
            resolved.insert(key, res);
        }
        if cache_dirty {
            save_cache(paths, &cache);
        }
    }

    let umu_run = build_status(
        "umu-run",
        umu_run_installed,
        umu_run_ver,
        resolved.remove("umu:run"),
    );
    let umu_components = build_status(
        "umu-components",
        umu_comp_installed,
        umu_comp_ver,
        resolved.remove("umu:components"),
    );

    let mut proton = HashMap::new();
    for src in ProtonSource::ALL {
        let id = src.id().to_string();
        let (installed, ver) = proton_local.remove(&id).unwrap_or((false, None));
        let key = format!("proton:{id}");
        proton.insert(
            id.clone(),
            build_status(id, installed, ver, resolved.remove(&key)),
        );
    }

    let lux_key = format!("release:Luxtorpeda:{}/{}", lux_pkg.author, lux_pkg.git_name);
    let luxtorpeda = build_status(
        "luxtorpeda",
        lux_status.installed,
        lux_status.version,
        resolved.remove(&lux_key),
    );

    let legendary = build_status(
        "legendary",
        leg_status.installed,
        leg_ver,
        resolved.remove("tool:legendary"),
    );

    let winetricks = build_status(
        "winetricks",
        wt_status.installed,
        wt_ver,
        resolved.remove("tool:winetricks"),
    );

    let aria2c = build_status(
        "aria2c",
        aria2c_status.installed,
        aria2c_ver,
        resolved.remove("tool:aria2c"),
    );

    let mut release_packages = HashMap::new();
    for (name, pkg) in &pkgs.release {
        if DEDICATED_RELEASE_PACKAGES.contains(&name.as_str()) {
            continue;
        }
        let (installed, ver) = release_local.remove(name).unwrap_or((false, None));
        let key = format!("release:{name}:{}/{}", pkg.author, pkg.git_name);
        release_packages.insert(
            name.clone(),
            build_status(name.clone(), installed, ver, resolved.remove(&key)),
        );
    }

    let mut git_packages = HashMap::new();
    for (name, pkg) in &pkgs.git {
        let (installed, ver) = git_local.remove(name).unwrap_or((false, None));
        let key = format!("git:{name}:{}", pkg.url);
        let remote = resolved.remove(&key);
        let status = if !installed {
            UpdateItemStatus {
                id: name.clone(),
                installed: false,
                installed_version: None,
                latest_version: None,
                update_available: false,
                error: None,
            }
        } else {
            match remote {
                Some(Ok((remote_sha, _))) => {
                    let update_available = match ver.as_deref() {
                        Some(local_sha) => !local_sha.eq_ignore_ascii_case(&remote_sha),
                        None => true,
                    };
                    UpdateItemStatus {
                        id: name.clone(),
                        installed: true,
                        installed_version: ver.as_deref().map(short_sha),
                        latest_version: Some(short_sha(&remote_sha)),
                        update_available,
                        error: None,
                    }
                }
                Some(Err(err)) => UpdateItemStatus {
                    id: name.clone(),
                    installed: true,
                    installed_version: ver.as_deref().map(short_sha),
                    latest_version: None,
                    update_available: false,
                    error: Some(err),
                },
                None => UpdateItemStatus {
                    id: name.clone(),
                    installed: true,
                    installed_version: ver.as_deref().map(short_sha),
                    latest_version: None,
                    update_available: false,
                    error: None,
                },
            }
        };
        git_packages.insert(name.clone(), status);
    }

    let umu_updates_count =
        usize::from(umu_run.update_available) + usize::from(umu_components.update_available);
    let proton_updates_count = proton.values().filter(|v| v.update_available).count();
    let tools_updates_count = usize::from(luxtorpeda.update_available)
        + usize::from(legendary.update_available)
        + usize::from(winetricks.update_available)
        + usize::from(aria2c.update_available);
    let catalog_updates_count = release_packages
        .values()
        .filter(|v| v.update_available)
        .count()
        + git_packages.values().filter(|v| v.update_available).count();
    let total_updates_count =
        umu_updates_count + proton_updates_count + tools_updates_count + catalog_updates_count;

    PackageUpdatesReport {
        checked_at: now,
        umu_run,
        umu_components,
        proton,
        luxtorpeda,
        legendary,
        winetricks,
        aria2c,
        release_packages,
        git_packages,
        umu_updates_count,
        proton_updates_count,
        tools_updates_count,
        catalog_updates_count,
        total_updates_count,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_match_handles_v_prefix_and_proton_formats() {
        assert!(versions_match("v0.20.36", "0.20.36", None));
        assert!(versions_match("0.20.36", "v0.20.36", None));
        assert!(versions_match("GE-Proton10-4", "GE-Proton10-4", Some("GE-Proton10-4.tar.gz")));
        assert!(!versions_match("GE-Proton10-3", "GE-Proton10-4", Some("GE-Proton10-4.tar.gz")));
        assert!(versions_match(
            "proton-cachyos-10.0-20260101-slr-x86_64",
            "cachyos-10.0-20260101-slr",
            Some("proton-cachyos-10.0-20260101-slr-x86_64.tar.xz")
        ));
        assert!(versions_match("20250102-next", "20250102", None));
    }

    #[test]
    fn parses_legendary_version_output() {
        let out = "legendary version \"0.20.36\", codename \"Direct Action\"\n";
        assert_eq!(parse_legendary_version_output(out).as_deref(), Some("0.20.36"));
    }

    #[test]
    fn reads_proton_version_from_marker_or_version_file() {
        let dir = std::env::temp_dir().join(format!(
            "mooncellarhub-proton-ver-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        fs::write(dir.join("version"), "1741234567 GE-Proton9-25\n").unwrap();
        assert_eq!(read_proton_dir_version(&dir).as_deref(), Some("GE-Proton9-25"));

        fs::write(dir.join(".mooncellarhub-version"), "GE-Proton10-4\n").unwrap();
        assert_eq!(read_proton_dir_version(&dir).as_deref(), Some("GE-Proton10-4"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn extracts_github_release_tag_from_url() {
        assert_eq!(
            packages::extract_tag_from_release_url(
                "https://github.com/luxtorpeda-dev/luxtorpeda/releases/download/v73/luxtorpeda-v73.tar.xz"
            )
            .as_deref(),
            Some("v73")
        );
    }
}
