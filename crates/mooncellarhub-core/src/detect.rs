//! System discovery: Steam libraries, Proton builds, RetroArch cores, GPU and
//! the helper tools the settings catalog refers to.

use crate::model::NamedPath;
use crate::paths::HubPaths;
use crate::shell;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const STEAM_BLOCK_LIST: [&str; 4] = ["228980", "1391110", "1161040", "1826330"];
const STEAM_PROTON_LIST: [&str; 4] = ["1580130", "1493710", "1887720", "1420170"];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SteamApp {
    pub name: String,
    pub appid: String,
    pub path: String,
    pub installdir: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SteamWineApp {
    pub name: String,
    pub appid: String,
    pub path: String,
    pub prefix: String,
}

#[derive(Debug, Clone, Default)]
pub struct SteamCatalog {
    pub wine: Vec<SteamWineApp>,
    pub native: Vec<SteamApp>,
    pub proton_builds: Vec<String>,
    pub block_list: Vec<SteamApp>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RetroCore {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, Default)]
pub struct Tools {
    pub steam: bool,
    pub gamemoderun: bool,
    pub mangohud: bool,
    pub vkbasalt: bool,
    pub strangle: bool,
    pub gamescope: bool,
    pub obs_gamecapture: bool,
    pub winetricks: bool,
    pub legendary: bool,
    pub retroarch: bool,
    pub flatpak: bool,
    pub umu_run: bool,
}

#[derive(Debug, Clone, Default)]
pub struct SystemInfo {
    pub steam: SteamCatalog,
    pub cores: Vec<RetroCore>,
    pub gpu: String,
    pub tools: Tools,
}

impl SystemInfo {
    pub fn scan(paths: &HubPaths) -> Self {
        let mut tools = scan_tools();
        tools.umu_run = crate::umu::resolve_umu_run(paths).is_some();
        tools.legendary = crate::legendary::available_in(paths);
        tools.winetricks = crate::packages::winetricks_available(paths);
        Self {
            steam: scan_steam(paths),
            cores: scan_cores(),
            gpu: gpu_info(),
            tools,
        }
    }
}

fn base_dirs(paths: &HubPaths) -> Vec<PathBuf> {
    let mut bases = Vec::new();
    let native = paths.home().join(".steam");
    if native.exists() {
        bases.push(native);
    }
    let flatpak = paths.home().join(".var/app/com.valvesoftware.Steam/.steam");
    if flatpak.exists() {
        bases.push(flatpak);
    }
    bases
}

/// Steam reads its library list from `libraryfolders.vdf`. Each library holds
/// an `appmanifest_<appid>.acf` per installed app.
pub fn scan_steam(paths: &HubPaths) -> SteamCatalog {
    let mut catalog = SteamCatalog::default();
    let mut libraries: Vec<PathBuf> = Vec::new();

    for base in base_dirs(paths) {
        let vdf = base.join("root/steamapps/libraryfolders.vdf");
        if vdf.exists() {
            libraries.extend(read_vdf_paths(&vdf).into_iter().map(PathBuf::from));
        }
        let direct = base.join("steamapps");
        if direct.exists() {
            libraries.push(base.clone());
        }
    }

    let mut seen = std::collections::HashSet::new();
    for library in libraries {
        let library = library.to_string_lossy().trim_end_matches('/').to_string();
        if !seen.insert(library.clone()) {
            continue;
        }
        let steamapps = Path::new(&library).join("steamapps");
        let Ok(entries) = std::fs::read_dir(&steamapps) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.starts_with("appmanifest_") || !name.ends_with(".acf") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(entry.path()) else {
                continue;
            };
            let fields = parse_acf(&text);
            let appid = fields.get("appid").cloned().unwrap_or_default();
            let app_name = fields.get("name").cloned().unwrap_or_default();
            let installdir = fields.get("installdir").cloned().unwrap_or_default();
            if appid.is_empty() || app_name.is_empty() {
                continue;
            }
            let dir = steamapps.join("common").join(&installdir);
            let app = SteamApp {
                name: app_name,
                appid: appid.clone(),
                path: dir.to_string_lossy().into_owned(),
                installdir,
            };

            if STEAM_BLOCK_LIST.contains(&appid.as_str()) {
                catalog.block_list.push(app);
            } else if STEAM_PROTON_LIST.contains(&appid.as_str()) {
                catalog
                    .proton_builds
                    .push(dir.join("proton").to_string_lossy().into_owned());
            } else {
                let prefix = steamapps.join("compatdata").join(&appid).join("pfx");
                if prefix.exists() {
                    catalog.wine.push(SteamWineApp {
                        name: app.name,
                        appid: app.appid,
                        path: app.path,
                        prefix: prefix.to_string_lossy().into_owned(),
                    });
                } else {
                    catalog.native.push(app);
                }
            }
        }
    }

    // Custom Proton builds installed through Steam (compatibilitytools.d).
    let mut tool_dirs = vec![
        PathBuf::from("/usr/share/steam/compatibilitytools.d"),
        paths.home().join(".steam/root/compatibilitytools.d"),
        paths
            .home()
            .join(".var/app/com.valvesoftware.Steam/.steam/root/compatibilitytools.d"),
    ];
    tool_dirs.dedup();
    for dir in tool_dirs {
        for build in find_named(&dir, "proton", 2) {
            if !catalog.proton_builds.contains(&build) {
                catalog.proton_builds.push(build);
            }
        }
    }

    catalog.proton_builds.sort();
    catalog.proton_builds.dedup();
    catalog
}

fn read_vdf_paths(path: &Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut paths = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if !line.starts_with("\"path\"") {
            continue;
        }
        let mut parts = line.split('"').filter(|p| !p.trim().is_empty());
        let _key = parts.next();
        if let Some(value) = parts.next() {
            let value = value.trim().trim_end_matches('/').to_string();
            if !value.is_empty() {
                paths.push(value);
            }
        }
    }
    paths
}

fn parse_acf(text: &str) -> HashMap<String, String> {
    let mut fields = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if !line.starts_with('"') {
            continue;
        }
        let mut parts = line.split('"').filter(|p| !p.trim().is_empty());
        let key = parts.next().unwrap_or_default().trim().to_string();
        let value = parts
            .next()
            .unwrap_or_default()
            .replace("\\ ", " ")
            .trim()
            .to_string();
        if !key.is_empty() {
            fields.entry(key).or_insert(value);
        }
    }
    fields
}

/// Every file called `name` below `dir`, up to `depth` levels deep.
fn find_named(dir: &Path, name: &str, depth: usize) -> Vec<String> {
    let mut found = Vec::new();
    for entry in walkdir::WalkDir::new(dir)
        .max_depth(depth)
        .follow_links(false)
        .into_iter()
        .flatten()
    {
        if entry.file_type().is_file() && entry.file_name() == name {
            found.push(entry.path().to_string_lossy().into_owned());
        }
    }
    found
}

pub fn retroarch_core_dirs(paths: &HubPaths) -> Vec<(PathBuf, PathBuf)> {
    let mut dirs = Vec::new();
    let config = paths.home().join(".config/retroarch/cores");
    if config.exists() {
        dirs.push((config, paths.home().join(".config/retroarch/info")));
    }
    let flatpak_cores = paths
        .home()
        .join(".var/app/org.libretro.RetroArch/config/retroarch/cores");
    if flatpak_cores.exists() {
        let info = flatpak_info_dir(paths).unwrap_or_else(|| flatpak_cores.join("info"));
        dirs.push((flatpak_cores, info));
    }
    if Path::new("/usr/lib/libretro").exists() {
        dirs.push((
            PathBuf::from("/usr/lib/libretro"),
            PathBuf::from("/usr/share/libretro/info"),
        ));
    }
    dirs
}

fn flatpak_info_dir(paths: &HubPaths) -> Option<PathBuf> {
    let active = paths.home().join(
        ".local/share/flatpak/app/org.libretro.RetroArch/current/active/files/share/libretro/info",
    );
    if active.exists() {
        return Some(active);
    }
    let system = Path::new(
        "/var/lib/flatpak/app/org.libretro.RetroArch/current/active/files/share/libretro/info",
    );
    if system.exists() {
        return Some(system.to_path_buf());
    }
    None
}

pub fn scan_cores() -> Vec<RetroCore> {
    let paths = HubPaths::detect();
    let cached_info_dir = crate::retroarch::cached_info_dir(&paths);
    let mut cores = Vec::new();
    for (core_dir, info_dir) in retroarch_core_dirs(&paths) {
        let Ok(entries) = std::fs::read_dir(&core_dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let file = entry.path();
            if file.extension().map(|e| e != "so").unwrap_or(true) {
                continue;
            }
            let stem = file
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let info_file = format!("{}.info", stem);
            let info_text = std::fs::read_to_string(info_dir.join(&info_file))
                .or_else(|_| std::fs::read_to_string(cached_info_dir.join(&info_file)))
                .ok();
            let name = info_text
                .and_then(|text| {
                    text.lines()
                        .find_map(|line| line.strip_prefix("display_name = "))
                        .map(|s| s.trim().trim_matches('"').trim().to_string())
                        .filter(|s| !s.is_empty())
                })
                .unwrap_or(stem);
            cores.push(RetroCore {
                name,
                path: file.to_string_lossy().into_owned(),
            });
        }
    }
    cores.sort_by_key(|core| core.name.to_lowercase());
    cores.dedup_by(|a, b| a.path == b.path);
    cores
}

/// Vendor string used by the `video` settings limitation.
/// Prefers fast in-process sysfs inspection, falls back to `lspci | grep VGA`,
/// and caches the result for the lifetime of the process.
pub fn gpu_info() -> String {
    static GPU_CACHE: OnceLock<String> = OnceLock::new();
    GPU_CACHE
        .get_or_init(|| {
            let mut vendors = Vec::new();
            if let Ok(entries) = std::fs::read_dir("/sys/class/drm") {
                for entry in entries.flatten() {
                    let vendor_path = entry.path().join("device/vendor");
                    let Ok(vendor) = std::fs::read_to_string(vendor_path) else {
                        continue;
                    };
                    let vendor = vendor.trim().to_lowercase();
                    let name = match vendor.as_str() {
                        "0x10de" => "NVIDIA",
                        "0x1002" => "AMD",
                        "0x8086" => "Intel",
                        _ => continue,
                    };
                    if !vendors.iter().any(|v| v == name) {
                        vendors.push(name.to_string());
                    }
                }
            }
            if !vendors.is_empty() {
                return format!("VGA compatible controller: {}", vendors.join(" / "));
            }
            if let Some(out) = shell::run_ok("lspci | grep VGA") {
                if !out.is_empty() {
                    return out;
                }
            }
            String::new()
        })
        .clone()
}

pub fn scan_tools() -> Tools {
    Tools {
        steam: Path::new("/usr/bin/steam").exists()
            || Path::new("/usr/games/steam").exists()
            || shell::which("steam").is_some(),
        gamemoderun: Path::new("/usr/bin/gamemoderun").exists()
            || shell::which("gamemoderun").is_some(),
        mangohud: shell::which("mangohud").is_some(),
        vkbasalt: [
            "/usr/lib/libvkbasalt.so",
            "/usr/lib64/libvkbasalt.so",
            "/usr/lib/x86_64-linux-gnu/libvkbasalt.so",
            "/opt/vkBasalt/lib/libvkbasalt.so",
        ]
        .iter()
        .any(|p| Path::new(p).exists()),
        strangle: Path::new("/usr/local/bin/strangle").exists()
            || Path::new("/usr/bin/strangle").exists()
            || shell::which("strangle").is_some(),
        gamescope: shell::which("gamescope").is_some(),
        obs_gamecapture: shell::which("obs-gamecapture").is_some(),
        winetricks: shell::which("winetricks").is_some(),
        legendary: shell::which("legendary").is_some(),
        retroarch: shell::which("retroarch").is_some(),
        flatpak: shell::which("flatpak").is_some(),
        umu_run: shell::which("umu-run").is_some(),
    }
}

/// Auto-detects installed emulator launch commands (native binary, AppImage, or Flatpak)
/// for `pcsx2`, `retroarch`, `dolphin`, `eden`, `rpcs3`, `duckstation`, and `ppsspp`.
pub fn detect_emulators(paths: &HubPaths) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    let has_flatpak = shell::which("flatpak").is_some();
    let flatpak_apps: Vec<String> = if has_flatpak {
        shell::run_ok("flatpak list --app --columns=application")
            .map(|out| out.lines().map(|l| l.trim().to_string()).collect())
            .unwrap_or_default()
    } else {
        Vec::new()
    };

    let appimage_dirs = [
        paths.home().join("Applications"),
        paths.home().join(".local/bin"),
        paths.home().join("Emulation/tools/launchers"),
    ];

    struct EmulatorSpec {
        kind: &'static str,
        binaries: &'static [&'static str],
        appimage_hints: &'static [&'static str],
        flatpak_ids: &'static [&'static str],
    }

    const SPECS: [EmulatorSpec; 7] = [
        EmulatorSpec {
            kind: "pcsx2",
            binaries: &["pcsx2-qt", "pcsx2"],
            appimage_hints: &["pcsx2"],
            flatpak_ids: &["net.pcsx2.PCSX2"],
        },
        EmulatorSpec {
            kind: "retroarch",
            binaries: &["retroarch"],
            appimage_hints: &["retroarch"],
            flatpak_ids: &["org.libretro.RetroArch"],
        },
        EmulatorSpec {
            kind: "dolphin",
            binaries: &["dolphin-emu", "dolphin-emu-nogui"],
            appimage_hints: &["dolphin"],
            flatpak_ids: &["org.DolphinEmu.dolphin-emu"],
        },
        EmulatorSpec {
            kind: "eden",
            binaries: &["eden", "eden-cli"],
            appimage_hints: &["eden"],
            flatpak_ids: &["dev.eden_emu.eden", "org.eden_emu.eden"],
        },
        EmulatorSpec {
            kind: "rpcs3",
            binaries: &["rpcs3"],
            appimage_hints: &["rpcs3"],
            flatpak_ids: &["net.rpcs3.RPCS3"],
        },
        EmulatorSpec {
            kind: "duckstation",
            binaries: &["duckstation-qt", "duckstation", "duckstation-nogui"],
            appimage_hints: &["duckstation"],
            flatpak_ids: &["org.duckstation.DuckStation"],
        },
        EmulatorSpec {
            kind: "ppsspp",
            binaries: &["PPSSPPSDL", "ppsspp", "PPSSPPQt", "ppsspp-sdl", "ppsspp-qt"],
            appimage_hints: &["ppsspp"],
            flatpak_ids: &["org.ppsspp.PPSSPP"],
        },
    ];

    for spec in SPECS {
        if let Some(bin) = spec.binaries.iter().find_map(|b| shell::which(b)) {
            found.insert(spec.kind.to_string(), bin);
            continue;
        }
        if let Some(app_id) = spec
            .flatpak_ids
            .iter()
            .find(|id| flatpak_apps.iter().any(|installed| installed.eq_ignore_ascii_case(id)))
        {
            found.insert(spec.kind.to_string(), format!("flatpak run {}", app_id));
            continue;
        }
        'dirs: for dir in &appimage_dirs {
            let Ok(entries) = std::fs::read_dir(dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                let is_launchable = name.ends_with(".appimage") || name.ends_with(".sh");
                if is_launchable && spec.appimage_hints.iter().any(|h| name.contains(h)) {
                    found.insert(spec.kind.to_string(), path.to_string_lossy().into_owned());
                    break 'dirs;
                }
            }
        }
    }

    found
}

/// Steam wine apps and proton builds are offered directly as launcher presets.
pub fn steam_wine_presets(paths: &HubPaths) -> Vec<NamedPath> {
    scan_steam(paths)
        .wine
        .into_iter()
        .map(|app| NamedPath {
            name: app.name,
            path: app.prefix,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acf_parser_unquotes_name() {
        let text = "\"AppState\"\n{\n\t\"appid\"\t\t\"123\"\n\t\"name\"\t\t\"My Game\"\n\t\"installdir\"\t\t\"MyGame\"\n}\n";
        let fields = parse_acf(text);
        assert_eq!(fields["appid"], "123");
        assert_eq!(fields["name"], "My Game");
    }

    #[test]
    fn vdf_parser_extracts_paths() {
        let dir = std::env::temp_dir().join("mooncellarhub-test-vdf");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("libraryfolders.vdf");
        std::fs::write(
            &file,
            "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"/home/user/.steam/steam\"\n\t}\n}\n",
        )
        .unwrap();
        let paths = read_vdf_paths(&file);
        assert_eq!(paths, vec!["/home/user/.steam/steam".to_string()]);
    }
}
