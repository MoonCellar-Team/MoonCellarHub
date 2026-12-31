//! `umu-launcher` integration modeled after Faugus Launcher.
//!
//! Handles:
//! - Discovering, downloading and updating the managed `umu-run` executable
//!   from `Faugus/umu-launcher`.
//! - Downloading and updating EasyAntiCheat (`eac`) and BattlEye (`be`)
//!   runtimes from `Faugus/components`.
//! - Discovering installed Proton builds across native Steam, Flatpak Steam,
//!   system-wide `compatibilitytools.d` and custom runners.
//! - Downloading versioned or auto-updating "Latest" Proton channels
//!   (Proton-GE, Proton-CachyOS, DW-Proton, Proton-Wineland) directly into
//!   `compatibilitytools.d` with `compatibilitytool.vdf` rewriting.

use crate::http;
use crate::paths::HubPaths;
use crate::shell;
use crate::Reporter;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, SystemTime};

pub const UMU_DATABASE_API: &str = "https://umu.openwinecomponents.org/umu_api.php";
const UMU_DATABASE_CACHE_TTL: Duration = Duration::from_secs(24 * 60 * 60);
const UMU_DATABASE_MAX_RESULTS: usize = 60;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UmuDatabaseEntry {
    #[serde(default)]
    pub title: String,
    #[serde(default, alias = "umu_id")]
    pub umu_id: String,
    #[serde(default)]
    pub store: Option<String>,
    #[serde(default)]
    pub codename: Option<String>,
    #[serde(default)]
    pub acronym: Option<String>,
    #[serde(default, alias = "exe_string")]
    pub exe_string: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
}
use std::path::{Path, PathBuf};

pub const UMU_RELEASES_API: &str = "https://api.github.com/repos/Faugus/umu-launcher/releases";
pub const UMU_DOWNLOAD_BASE: &str =
    "https://github.com/Faugus/umu-launcher/releases/download";
pub const COMPONENTS_LATEST_API: &str =
    "https://api.github.com/repos/Faugus/components/releases/latest";
pub const COMPONENTS_DOWNLOAD_BASE: &str =
    "https://github.com/Faugus/components/releases/download";

/// Steam Runtime containers accepted by `umu-run` via `PROTONPATH` for native Linux games.
pub const UMU_RUNTIMES: [&str; 5] = [
    "umu-steamrt4",
    "umu-sniper",
    "umu-soldier",
    "umu-scout",
    "umu-host",
];

/// Store identifiers recognized by `umu-run` (`STORE=<id>`).
pub const UMU_STORES: [&str; 10] = [
    "none",
    "egs",
    "gog",
    "ea",
    "battlenet",
    "ubisoft",
    "amazon",
    "humble",
    "itchio",
    "zoomplatform",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProtonSource {
    Ge,
    CachyOs,
    Dw,
    Wineland,
}

impl ProtonSource {
    pub const ALL: [Self; 4] = [Self::Ge, Self::CachyOs, Self::Dw, Self::Wineland];

    pub fn parse(id: &str) -> Option<Self> {
        match id.trim().to_lowercase().as_str() {
            "ge" | "proton-ge" | "ge-proton" => Some(Self::Ge),
            "cachyos" | "proton-cachyos" => Some(Self::CachyOs),
            "dw" | "dwproton" | "dw-proton" => Some(Self::Dw),
            "wineland" | "proton-wineland" => Some(Self::Wineland),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Ge => "ge",
            Self::CachyOs => "cachyos",
            Self::Dw => "dw",
            Self::Wineland => "wineland",
        }
    }

    pub fn latest_dir_name(self) -> &'static str {
        match self {
            Self::Ge => "Proton-GE Latest",
            Self::CachyOs => "Proton-CachyOS Latest",
            Self::Dw => "DW-Proton Latest",
            Self::Wineland => "Proton-Wineland Latest",
        }
    }

    pub fn releases_api(self) -> &'static str {
        match self {
            Self::Ge => "https://api.github.com/repos/GloriousEggroll/proton-ge-custom/releases",
            Self::CachyOs => "https://api.github.com/repos/CachyOS/proton-cachyos/releases",
            Self::Dw => "https://dawn.wine/api/v1/repos/dawn-winery/dwproton/releases",
            Self::Wineland => "https://api.github.com/repos/nanomatters/proton-cachyos/releases",
        }
    }

    pub fn asset_suffix(self) -> &'static str {
        match self {
            Self::Ge => ".tar.gz",
            Self::CachyOs | Self::Dw | Self::Wineland => "x86_64.tar.xz",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CompatTool {
    pub name: String,
    pub path: String,
    pub source: String,
    pub is_latest_channel: bool,
    pub removable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProtonRelease {
    pub tag: String,
    pub asset_name: String,
    pub url: String,
    pub installed: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UmuStatus {
    pub installed: bool,
    pub managed: bool,
    pub umu_path: Option<String>,
    pub umu_version: Option<String>,
    pub eac_installed: bool,
    pub be_installed: bool,
    pub components_version: Option<String>,
    pub compatibility_dir: String,
    pub proton_tools: Vec<CompatTool>,
}

/// Locates the `umu-run` executable in priority order:
/// 1. Managed binary (`<root>/umu/umu-run`)
/// 2. System `umu-run` in `PATH`
/// 3. Faugus Launcher's `umu-run` (Flatpak or native) when not sandboxed
pub fn resolve_umu_run(paths: &HubPaths) -> Option<PathBuf> {
    let managed = paths.umu_run();
    if managed.is_file() {
        return Some(managed);
    }
    if let Some(sys) = shell::which("umu-run") {
        let p = PathBuf::from(sys);
        if p.is_file() {
            return Some(p);
        }
    }
    if !paths.is_sandboxed() {
        let faugus_candidates = [
            paths
                .home()
                .join(".var/app/io.github.Faugus.faugus-launcher/data/faugus-launcher/umu-run"),
            paths.home().join(".local/share/faugus-launcher/umu-run"),
        ];
        for cand in faugus_candidates {
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

/// Path embedded in generated launch scripts and command previews.
pub fn umu_run_command_path(paths: &HubPaths) -> String {
    resolve_umu_run(paths)
        .unwrap_or_else(|| paths.umu_run())
        .to_string_lossy()
        .into_owned()
}

pub fn read_trimmed(path: &Path) -> Option<String> {
    fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Collects the complete UMU runtime, anti-cheat and Proton inventory.
pub fn status(paths: &HubPaths) -> UmuStatus {
    let managed_path = paths.umu_run();
    let managed = managed_path.is_file();
    let resolved = resolve_umu_run(paths);
    let umu_version = if managed {
        read_trimmed(&paths.umu_version_file())
    } else if resolved.is_some() {
        Some("external".to_string())
    } else {
        None
    };

    UmuStatus {
        installed: resolved.is_some(),
        managed,
        umu_path: resolved.map(|p| p.to_string_lossy().into_owned()),
        umu_version,
        eac_installed: paths.umu_eac_dir().is_dir(),
        be_installed: paths.umu_be_dir().is_dir(),
        components_version: read_trimmed(&paths.umu_components_version_file()),
        compatibility_dir: paths
            .primary_compatibility_dir()
            .to_string_lossy()
            .into_owned(),
        proton_tools: scan_proton_tools(paths),
    }
}

/// Downloads or updates the managed `umu-run` executable from `Faugus/umu-launcher`.
pub fn install_or_update_umu(
    paths: &HubPaths,
    force: bool,
    reporter: &dyn Reporter,
) -> Result<String> {
    reporter.log("Checking latest umu-run release from Faugus/umu-launcher...");
    let json = http::get_json(UMU_RELEASES_API, None)
        .context("failed to query Faugus/umu-launcher releases")?;
    let releases = json
        .as_array()
        .filter(|arr| !arr.is_empty())
        .context("Faugus/umu-launcher returned no releases")?;
    let latest_tag = releases[0]["tag_name"]
        .as_str()
        .filter(|s| !s.is_empty())
        .context("missing tag_name in umu-launcher release")?
        .to_string();

    let current = read_trimmed(&paths.umu_version_file());
    if !force && paths.umu_run().is_file() && current.as_deref() == Some(latest_tag.as_str()) {
        reporter.log(&format!("umu-run {} is already up to date", latest_tag));
        reporter.progress(1.0, &format!("umu-run {}", latest_tag));
        return Ok(latest_tag);
    }

    fs::create_dir_all(paths.umu_dir())?;
    let url = format!("{}/{}/umu-run", UMU_DOWNLOAD_BASE, latest_tag);
    let tmp = paths.umu_dir().join("umu-run.tmp");
    reporter.log(&format!("Downloading umu-run {} from {}", latest_tag, url));
    http::download(&url, &tmp, reporter)?;

    let mut perms = fs::metadata(&tmp)?.permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&tmp, perms)?;
    fs::rename(&tmp, paths.umu_run()).context("failed to install umu-run binary")?;
    fs::write(paths.umu_version_file(), format!("{}\n", latest_tag))?;

    reporter.log(&format!("Installed umu-run {}", latest_tag));
    reporter.progress(1.0, &format!("umu-run {} installed", latest_tag));
    Ok(latest_tag)
}

/// Downloads or updates EasyAntiCheat (`eac`) and BattlEye (`be`) runtimes from `Faugus/components`.
pub fn install_or_update_components(
    paths: &HubPaths,
    force: bool,
    reporter: &dyn Reporter,
) -> Result<String> {
    reporter.log("Checking latest EAC/BattlEye components from Faugus/components...");
    let json = http::get_json(COMPONENTS_LATEST_API, None)
        .context("failed to query Faugus/components latest release")?;
    let latest_tag = json["tag_name"]
        .as_str()
        .filter(|s| !s.is_empty())
        .context("missing tag_name in Faugus/components release")?
        .to_string();

    let current = read_trimmed(&paths.umu_components_version_file());
    if !force
        && paths.umu_eac_dir().is_dir()
        && paths.umu_be_dir().is_dir()
        && current.as_deref() == Some(latest_tag.as_str())
    {
        reporter.log(&format!(
            "Anti-cheat components {} are already up to date",
            latest_tag
        ));
        reporter.progress(1.0, &format!("components {}", latest_tag));
        return Ok(latest_tag);
    }

    let dir = paths.umu_components_dir();
    fs::create_dir_all(&dir)?;

    for archive_name in ["be.tar.gz", "eac.tar.gz"] {
        let url = format!("{}/{}/{}", COMPONENTS_DOWNLOAD_BASE, latest_tag, archive_name);
        let dest = dir.join(archive_name);
        reporter.log(&format!("Downloading {}", archive_name));
        http::download(&url, &dest, reporter)?;

        let extract_res = extract_tar(&dest, &dir, None, reporter);
        fs::remove_file(&dest).ok();
        if let Err(err) = extract_res {
            bail!("failed to extract {}: {}", archive_name, err);
        }
    }

    fs::write(paths.umu_components_version_file(), format!("{}\n", latest_tag))?;
    reporter.log(&format!("Installed EAC & BattlEye components {}", latest_tag));
    reporter.progress(1.0, &format!("components {} installed", latest_tag));
    Ok(latest_tag)
}

/// Installs or updates both `umu-run` and EAC/BattlEye components.
pub fn setup_all(paths: &HubPaths, force: bool, reporter: &dyn Reporter) -> Result<String> {
    let umu_ver = install_or_update_umu(paths, force, reporter)?;
    let comp_ver = install_or_update_components(paths, force, reporter)?;
    Ok(format!("umu-run {} + components {}", umu_ver, comp_ver))
}

/// Scans all `compatibilitytools.d` directories, Steam Proton installs, and custom runners.
pub fn scan_proton_tools(paths: &HubPaths) -> Vec<CompatTool> {
    let mut tools = Vec::new();
    let mut seen_paths: HashSet<PathBuf> = HashSet::new();
    let primary = paths.primary_compatibility_dir();
    let primary_canon = fs::canonicalize(&primary).unwrap_or_else(|_| primary.clone());

    for dir in paths.steam_compatibility_dirs() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        let source_label = if dir.starts_with("/usr") {
            "system"
        } else if dir.to_string_lossy().contains("com.valvesoftware.Steam") {
            "flatpak-steam"
        } else {
            "steam"
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            if !is_proton_dir(&path) {
                continue;
            }
            let canon = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
            if !seen_paths.insert(canon.clone()) {
                continue;
            }
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let is_latest = name.ends_with(" Latest");
            let removable = canon.starts_with(&primary_canon);
            tools.push(CompatTool {
                name,
                path: path.to_string_lossy().into_owned(),
                source: source_label.to_string(),
                is_latest_channel: is_latest,
                removable,
            });
        }
    }

    if !paths.is_sandboxed() {
        for proton_bin in crate::detect::scan_steam(paths).proton_builds {
            let p = Path::new(&proton_bin);
            let dir = if p.is_file() {
                p.parent().map(|d| d.to_path_buf())
            } else {
                Some(p.to_path_buf())
            };
            let Some(dir) = dir else { continue };
            if !dir.is_dir() {
                continue;
            }
            let canon = fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
            if !seen_paths.insert(canon) {
                continue;
            }
            let name = dir
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| proton_bin.clone());
            tools.push(CompatTool {
                name,
                path: dir.to_string_lossy().into_owned(),
                source: "steam-official".to_string(),
                is_latest_channel: false,
                removable: false,
            });
        }
    }

    if let Ok(runners) = crate::store::load_runners(paths) {
        for runner in runners.proton {
            let dir = strip_proton_executable(&runner.path);
            let p = PathBuf::from(&dir);
            if !p.is_dir() {
                continue;
            }
            let canon = fs::canonicalize(&p).unwrap_or_else(|_| p.clone());
            if !seen_paths.insert(canon) {
                continue;
            }
            tools.push(CompatTool {
                name: if runner.name.is_empty() {
                    p.file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| dir.clone())
                } else {
                    runner.name
                },
                path: dir,
                source: "custom".to_string(),
                is_latest_channel: false,
                removable: false,
            });
        }
    }

    tools.sort_by(|a, b| {
        b.is_latest_channel
            .cmp(&a.is_latest_channel)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    tools
}

fn is_proton_dir(dir: &Path) -> bool {
    dir.join("proton").is_file() || dir.join("compatibilitytool.vdf").is_file()
}

/// Converts a runner path pointing at `.../proton` to its parent directory,
/// since `PROTONPATH` expects the Proton root directory.
pub fn strip_proton_executable(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return String::new();
    }
    let path = Path::new(trimmed);
    if path.file_name().and_then(|n| n.to_str()) == Some("proton") {
        if let Some(parent) = path.parent() {
            let s = parent.to_string_lossy().into_owned();
            if !s.is_empty() {
                return s;
            }
        }
    }
    trimmed.to_string()
}

/// Resolves a runner name, Faugus alias (`Default`, `Proton-CachyOS (System)`,
/// `Proton-GE Latest`), or file path into a value suitable for `PROTONPATH`.
pub fn normalize_proton_path(raw: &str, paths: &HubPaths) -> String {
    let trimmed = raw.trim();
    if UMU_RUNTIMES.contains(&trimmed) {
        return trimmed.to_string();
    }

    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("default") {
        let tools = scan_proton_tools(paths);
        for preferred in ["Proton-CachyOS Latest", "Proton-GE Latest", "DW-Proton Latest"] {
            if let Some(found) = tools.iter().find(|t| t.name == preferred) {
                return found.path.clone();
            }
        }
        if let Some(first) = tools.first() {
            return first.path.clone();
        }
        return "GE-Proton".to_string();
    }

    if trimmed.eq_ignore_ascii_case("Proton-CachyOS (System)") {
        for cand in [
            "/usr/share/steam/compatibilitytools.d/proton-cachyos-slr",
            "/usr/share/steam/compatibilitytools.d/proton-cachyos",
        ] {
            if Path::new(cand).is_dir() {
                return cand.to_string();
            }
        }
    }

    let stripped = strip_proton_executable(trimmed);
    if Path::new(&stripped).is_dir() {
        return stripped;
    }

    let tools = scan_proton_tools(paths);
    if let Some(found) = tools
        .iter()
        .find(|t| t.name.eq_ignore_ascii_case(&stripped))
    {
        return found.path.clone();
    }

    stripped
}

/// Locates `wineserver` inside a Proton directory (`files/bin/wineserver` or `dist/bin/wineserver`).
pub fn find_wineserver(proton_dir: &str) -> Option<String> {
    let base = PathBuf::from(strip_proton_executable(proton_dir));
    for rel in ["files/bin/wineserver", "dist/bin/wineserver", "bin/wineserver"] {
        let cand = base.join(rel);
        if cand.is_file() {
            return Some(cand.to_string_lossy().into_owned());
        }
    }
    None
}

/// Fetches recent Proton releases for a given channel (`ge`, `cachyos`, `dw`, `wineland`).
pub fn fetch_proton_releases(paths: &HubPaths, source: ProtonSource) -> Result<Vec<ProtonRelease>> {
    let json = http::get_json(source.releases_api(), None)
        .with_context(|| format!("failed to fetch releases for {}", source.latest_dir_name()))?;
    let releases = json
        .as_array()
        .with_context(|| format!("unexpected releases JSON for {}", source.id()))?;

    let installed_names: HashSet<String> = scan_proton_tools(paths)
        .into_iter()
        .map(|t| t.name.to_lowercase())
        .collect();
    let suffix = source.asset_suffix();
    let mut out = Vec::new();

    for release in releases.iter().take(20) {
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
                Some((name.to_string(), url.to_string()))
            } else {
                None
            }
        });
        if let Some((asset_name, url)) = picked {
            let dir_guess = strip_archive_suffix(&asset_name);
            let installed = installed_names.contains(&tag.to_lowercase())
                || installed_names.contains(&dir_guess.to_lowercase());
            out.push(ProtonRelease {
                tag: tag.to_string(),
                asset_name,
                url,
                installed,
            });
        }
    }
    Ok(out)
}

fn strip_archive_suffix(name: &str) -> String {
    for suffix in [".tar.xz", ".tar.gz", ".tar.zst", ".tgz"] {
        if let Some(stripped) = name.strip_suffix(suffix) {
            return stripped.to_string();
        }
    }
    name.to_string()
}

fn validate_single_component<'a>(name: &'a str, label: &str) -> Result<&'a str> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains('\0')
    {
        bail!("invalid {}: {:?}", label, name);
    }
    Ok(trimmed)
}

fn extract_tar(
    archive: &Path,
    dest: &Path,
    strip_components: Option<u32>,
    reporter: &dyn Reporter,
) -> Result<()> {
    let mut cmd = std::process::Command::new("tar");
    cmd.arg("-xf").arg(archive).arg("-C").arg(dest);
    if let Some(n) = strip_components {
        cmd.arg(format!("--strip-components={}", n));
    }
    shell::clean_host_command(&mut cmd);
    let output = cmd.output().context("failed to execute tar")?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    for line in stderr.lines().filter(|l| !l.trim().is_empty()) {
        reporter.log(line);
    }
    if !output.status.success() {
        let err_line = stderr
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("tar exited with non-zero status");
        bail!("{}", err_line);
    }
    Ok(())
}

/// Downloads and extracts a specific Proton release into `compatibilitytools.d`.
///
/// When `as_latest_channel` is true, installs into `<compat_dir>/<Source Latest>`
/// and rewrites `compatibilitytool.vdf` so Steam and umu see it as the channel name
/// (matching `faugus.proton_downloader`).
pub fn install_proton_release(
    paths: &HubPaths,
    source: ProtonSource,
    release: &ProtonRelease,
    as_latest_channel: bool,
    reporter: &dyn Reporter,
) -> Result<CompatTool> {
    let compat_dir = paths.primary_compatibility_dir();
    fs::create_dir_all(&compat_dir)
        .with_context(|| format!("cannot create {}", compat_dir.display()))?;

    let asset_name = validate_single_component(&release.asset_name, "release asset_name")?;
    let target_name = if as_latest_channel {
        source.latest_dir_name().to_string()
    } else {
        validate_single_component(&release.tag, "release tag")?.to_string()
    };

    let releases_dir = paths.releases();
    fs::create_dir_all(&releases_dir)?;
    let archive = releases_dir.join(asset_name);

    reporter.log(&format!("Downloading {}", asset_name));
    http::download(&release.url, &archive, reporter)?;

    let staging = compat_dir.join(format!(".{}.installing", target_name));
    let target_dir = compat_dir.join(&target_name);
    if target_dir.parent() != Some(compat_dir.as_path()) {
        fs::remove_file(&archive).ok();
        bail!("refusing to install outside {}", compat_dir.display());
    }

    if staging.exists() {
        fs::remove_dir_all(&staging).ok();
    }
    fs::create_dir_all(&staging)?;

    reporter.log(&format!("Extracting {} into {}", asset_name, target_name));
    let extract_res = extract_tar(&archive, &staging, Some(1), reporter);
    fs::remove_file(&archive).ok();
    if let Err(err) = extract_res {
        fs::remove_dir_all(&staging).ok();
        bail!("failed to extract {}: {}", asset_name, err);
    }

    if as_latest_channel {
        rewrite_compatibilitytool_vdf(&staging, &target_name)?;
        let _ = fs::write(
            staging.join(".mooncellarhub-version"),
            format!("{}\n", release.tag.trim()),
        );
    }

    if target_dir.exists() {
        fs::remove_dir_all(&target_dir)
            .with_context(|| format!("cannot replace {}", target_dir.display()))?;
    }
    fs::rename(&staging, &target_dir).with_context(|| {
        format!(
            "cannot move {} to {}",
            staging.display(),
            target_dir.display()
        )
    })?;

    reporter.progress(1.0, &format!("{} installed", target_name));
    Ok(CompatTool {
        name: target_name,
        path: target_dir.to_string_lossy().into_owned(),
        source: "steam".to_string(),
        is_latest_channel: as_latest_channel,
        removable: true,
    })
}

/// Downloads and installs the latest release of `source` into its `<Name> Latest` folder.
pub fn install_proton_latest(
    paths: &HubPaths,
    source: ProtonSource,
    reporter: &dyn Reporter,
) -> Result<CompatTool> {
    let releases = fetch_proton_releases(paths, source)?;
    let latest = releases
        .first()
        .with_context(|| format!("no downloadable releases found for {}", source.latest_dir_name()))?;
    install_proton_release(paths, source, latest, true, reporter)
}

/// Safely removes a user-installed Proton directory from `primary_compatibility_dir()`.
pub fn remove_proton_tool(paths: &HubPaths, tool_path: &str) -> Result<String> {
    let target = PathBuf::from(tool_path);
    if !target.is_dir() {
        bail!("Proton directory not found: {}", tool_path);
    }
    let primary = paths.primary_compatibility_dir();
    let primary_canon = fs::canonicalize(&primary).unwrap_or(primary);
    let target_canon = fs::canonicalize(&target)?;
    if !target_canon.starts_with(&primary_canon) || target_canon == primary_canon {
        bail!("Refusing to remove Proton outside {}", primary_canon.display());
    }
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| tool_path.to_string());
    fs::remove_dir_all(&target_canon)
        .with_context(|| format!("cannot remove {}", target_canon.display()))?;
    Ok(name)
}

/// Rewrites `compatibilitytool.vdf` so a "Latest" channel directory announces its
/// channel name cleanly to Steam (mirrors Faugus `proton_downloader.py`).
pub fn rewrite_compatibilitytool_vdf(dir: &Path, name: &str) -> Result<()> {
    let vdf = dir.join("compatibilitytool.vdf");
    let Ok(text) = fs::read_to_string(&vdf) else {
        return Ok(());
    };
    let mut out_lines = Vec::new();
    let mut in_compat_tools = false;
    let mut replaced_internal = false;

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed == "\"compat_tools\"" {
            in_compat_tools = true;
            out_lines.push(line.to_string());
            continue;
        }
        if in_compat_tools
            && !replaced_internal
            && trimmed.starts_with('"')
            && trimmed.ends_with('"')
            && trimmed.matches('"').count() == 2
        {
            let indent_len = line.len() - line.trim_start().len();
            let indent = &line[..indent_len];
            out_lines.push(format!("{}\"{}\"", indent, name));
            replaced_internal = true;
            continue;
        }
        if trimmed.starts_with("\"display_name\"") {
            let indent_len = line.len() - line.trim_start().len();
            let indent = &line[..indent_len];
            out_lines.push(format!("{}\"display_name\" \"{}\"", indent, name));
            continue;
        }
        out_lines.push(line.to_string());
    }
    fs::write(&vdf, out_lines.join("\n") + "\n")?;
    Ok(())
}

fn umu_database_cache_path(paths: &HubPaths) -> PathBuf {
    paths.root().join("umu-database.json")
}

fn load_cached_database(path: &Path) -> Option<Vec<UmuDatabaseEntry>> {
    let meta = fs::metadata(path).ok()?;
    let modified = meta.modified().ok()?;
    let age = SystemTime::now().duration_since(modified).ok()?;
    if age > UMU_DATABASE_CACHE_TTL {
        return None;
    }
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str::<Vec<UmuDatabaseEntry>>(&raw).ok()
}

fn fetch_and_cache_database(paths: &HubPaths) -> Result<Vec<UmuDatabaseEntry>> {
    let json = http::get_json(UMU_DATABASE_API, None)
        .context("failed to fetch UMU database")?;
    let entries: Vec<UmuDatabaseEntry> = serde_json::from_value(json)
        .context("unexpected format from UMU database API")?;
    let cache_path = umu_database_cache_path(paths);
    if let Some(parent) = cache_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(serialized) = serde_json::to_string(&entries) {
        let _ = fs::write(&cache_path, serialized);
    }
    Ok(entries)
}

pub fn load_database(paths: &HubPaths, force_refresh: bool) -> Result<Vec<UmuDatabaseEntry>> {
    let cache_path = umu_database_cache_path(paths);
    if !force_refresh {
        if let Some(cached) = load_cached_database(&cache_path) {
            return Ok(cached);
        }
    }
    match fetch_and_cache_database(paths) {
        Ok(entries) => Ok(entries),
        Err(err) => {
            if let Ok(raw) = fs::read_to_string(&cache_path) {
                if let Ok(stale) = serde_json::from_str::<Vec<UmuDatabaseEntry>>(&raw) {
                    return Ok(stale);
                }
            }
            Err(err)
        }
    }
}

fn filter_database_entries(
    entries: Vec<UmuDatabaseEntry>,
    query: &str,
    limit: usize,
) -> Vec<UmuDatabaseEntry> {
    let tokens: Vec<String> = query
        .split_whitespace()
        .map(|s| s.to_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    let full_query = query.trim().to_lowercase();

    let mut matched: Vec<(u8, UmuDatabaseEntry)> = entries
        .into_iter()
        .filter(|entry| !entry.umu_id.trim().is_empty())
        .filter_map(|entry| {
            if tokens.is_empty() {
                return Some((2, entry));
            }
            let title_l = entry.title.to_lowercase();
            let id_l = entry.umu_id.to_lowercase();
            let store_l = entry.store.as_deref().unwrap_or_default().to_lowercase();
            let codename_l = entry.codename.as_deref().unwrap_or_default().to_lowercase();
            let acronym_l = entry.acronym.as_deref().unwrap_or_default().to_lowercase();
            let notes_l = entry.notes.as_deref().unwrap_or_default().to_lowercase();

            let all_match = tokens.iter().all(|tok| {
                title_l.contains(tok)
                    || id_l.contains(tok)
                    || store_l.contains(tok)
                    || codename_l.contains(tok)
                    || acronym_l.contains(tok)
                    || notes_l.contains(tok)
            });
            if !all_match {
                return None;
            }
            let rank = if title_l == full_query || id_l == full_query {
                0
            } else if title_l.starts_with(&full_query) {
                1
            } else {
                2
            };
            Some((rank, entry))
        })
        .collect();

    matched.sort_by(|(ra, a), (rb, b)| {
        ra.cmp(rb)
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
            .then_with(|| a.umu_id.cmp(&b.umu_id))
    });
    matched.into_iter().take(limit).map(|(_, e)| e).collect()
}

pub fn search_database(
    paths: &HubPaths,
    query: &str,
    force_refresh: bool,
) -> Result<Vec<UmuDatabaseEntry>> {
    let entries = load_database(paths, force_refresh)?;
    Ok(filter_database_entries(entries, query, UMU_DATABASE_MAX_RESULTS))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_proton_executable_handles_file_and_dir() {
        assert_eq!(
            strip_proton_executable("/home/deck/.local/share/Steam/compatibilitytools.d/GE-Proton9-25/proton"),
            "/home/deck/.local/share/Steam/compatibilitytools.d/GE-Proton9-25"
        );
        assert_eq!(
            strip_proton_executable("/home/deck/.local/share/Steam/compatibilitytools.d/GE-Proton9-25/"),
            "/home/deck/.local/share/Steam/compatibilitytools.d/GE-Proton9-25"
        );
    }

    #[test]
    fn vdf_rewrite_updates_internal_and_display_name() {
        let root = std::env::temp_dir().join(format!("mooncellarhub-vdf-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let vdf = root.join("compatibilitytool.vdf");
        fs::write(
            &vdf,
            "\"compatibilitytools\"\n{\n  \"compat_tools\"\n  {\n    \"GE-Proton9-25\"\n    {\n      \"install_path\" \".\"\n      \"display_name\" \"GE-Proton9-25\"\n    }\n  }\n}\n",
        )
        .unwrap();
        rewrite_compatibilitytool_vdf(&root, "Proton-GE Latest").unwrap();
        let updated = fs::read_to_string(&vdf).unwrap();
        assert!(updated.contains("\"Proton-GE Latest\""));
        assert!(updated.contains("\"display_name\" \"Proton-GE Latest\""));
        assert!(!updated.contains("GE-Proton9-25"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn scan_and_normalize_finds_sandbox_proton() {
        let root = std::env::temp_dir().join(format!("mooncellarhub-umu-scan-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let paths = HubPaths::with_root(&root);
        let tool_dir = paths.primary_compatibility_dir().join("Proton-GE Latest");
        fs::create_dir_all(&tool_dir).unwrap();
        fs::write(tool_dir.join("proton"), b"#!/bin/sh\n").unwrap();

        let tools = scan_proton_tools(&paths);
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].name, "Proton-GE Latest");
        assert!(tools[0].is_latest_channel);
        assert!(tools[0].removable);
        assert_eq!(
            normalize_proton_path("Default", &paths),
            tool_dir.to_string_lossy()
        );
        assert_eq!(
            normalize_proton_path("Proton-GE Latest", &paths),
            tool_dir.to_string_lossy()
        );
        assert_eq!(
            normalize_proton_path("umu-sniper", &paths),
            "umu-sniper"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn filter_database_entries_matches_multi_token_and_ranks_exact_first() {
        let entries = vec![
            UmuDatabaseEntry {
                title: "Cyberpunk 2077: Phantom Liberty".into(),
                umu_id: "umu-1091500".into(),
                store: Some("egs".into()),
                codename: None,
                acronym: Some("cp77".into()),
                exe_string: None,
                notes: None,
            },
            UmuDatabaseEntry {
                title: "Cyberpunk 2077".into(),
                umu_id: "umu-1091500".into(),
                store: Some("gog".into()),
                codename: Some("1423049311".into()),
                acronym: Some("cp77".into()),
                exe_string: None,
                notes: None,
            },
            UmuDatabaseEntry {
                title: "Borderlands 3".into(),
                umu_id: "umu-397540".into(),
                store: Some("egs".into()),
                codename: Some("Catnip".into()),
                acronym: Some("bl3".into()),
                exe_string: None,
                notes: None,
            },
        ];

        let by_title = filter_database_entries(entries.clone(), "Cyberpunk 2077", 10);
        assert_eq!(by_title.len(), 2);
        assert_eq!(by_title[0].title, "Cyberpunk 2077");

        let by_store = filter_database_entries(entries, "cyberpunk gog", 10);
        assert_eq!(by_store.len(), 1);
        assert_eq!(by_store[0].store.as_deref(), Some("gog"));
    }
}
