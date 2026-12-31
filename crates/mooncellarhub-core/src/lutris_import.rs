//! Read-only importer for Lutris (`pga.db`, `games/*.yml`, `runners/*.yml`, `system.yml`, artwork).
//!
//! Supports both Flatpak (`~/.var/app/net.lutris.Lutris/...`) and native XDG
//! (`~/.local/share/lutris` / `~/.config/lutris`) installations as well as
//! custom directory paths. Never modifies Lutris files.

use crate::detect;
use crate::faugus_import::ImportReport;
use crate::launcher_ops::{self, GenerateKind};
use crate::model::{Launcher, LauncherInfo, LauncherSetting, NamedPath};
use crate::paths::HubPaths;
use crate::sgdb::IconFetcher;
use crate::shell;
use crate::store;
use crate::umu;
use crate::Reporter;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_yaml_ng::{Mapping, Value};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LutrisSource {
    pub kind: String,
    pub label: String,
    pub data_dir: String,
    pub config_dir: Option<String>,
    pub games_count: usize,
    pub supported_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LutrisGamePreview {
    pub id: i64,
    pub slug: String,
    pub title: String,
    pub lutris_runner: String,
    pub runner_version: String,
    pub resolved_type: String,
    pub supported: bool,
    pub exec: String,
    pub working_dir: String,
    pub prefix: String,
    pub category: String,
    pub hidden: bool,
    pub is_steam: bool,
    pub playtime_seconds: u64,
    pub icon_path: Option<String>,
    pub already_exists: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LutrisImportPreview {
    pub data_dir: String,
    pub config_dir: Option<String>,
    pub games: Vec<LutrisGamePreview>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LutrisImportOptions {
    pub data_dir: String,
    #[serde(default)]
    pub config_dir: Option<String>,
    /// When non-empty, only games whose Lutris DB `id` is in this list are imported.
    #[serde(default)]
    pub selected_ids: Vec<i64>,
    #[serde(default)]
    pub overwrite: bool,
    #[serde(default)]
    pub include_hidden: bool,
    #[serde(default)]
    pub include_steam: bool,
    #[serde(default = "default_true")]
    pub import_icons: bool,
    #[serde(default = "default_true")]
    pub import_playtime: bool,
    #[serde(default = "default_true")]
    pub register_prefixes: bool,
    #[serde(default)]
    pub generate_files: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Default)]
struct LutrisDbGame {
    id: i64,
    name: String,
    slug: String,
    runner: String,
    executable: String,
    directory: String,
    configpath: String,
    hidden: bool,
    service: String,
    service_id: String,
    playtime_hours: f64,
    categories: Vec<String>,
}

#[derive(Debug, Default)]
struct MergedYamlConfig {
    game: Mapping,
    wine: Mapping,
    system: Mapping,
    libretro: Mapping,
}

fn expand_tilde(path: &str, home: &Path) -> String {
    let trimmed = path.trim();
    if trimmed == "~" {
        return home.to_string_lossy().into_owned();
    }
    if let Some(rest) = trimmed.strip_prefix("~/") {
        return home.join(rest).to_string_lossy().into_owned();
    }
    trimmed.to_string()
}

fn expand_path(path: &Path, home: &Path) -> PathBuf {
    PathBuf::from(expand_tilde(&path.to_string_lossy(), home))
}

fn resolve_data_and_config(
    input_dir: &Path,
    explicit_config: Option<&Path>,
    home: &Path,
) -> (PathBuf, Option<PathBuf>) {
    let expanded = expand_path(input_dir, home);
    // Allow user to point at `.../pga.db`, `.../data/lutris`, or Flatpak root `~/.var/app/net.lutris.Lutris`.
    let data_dir = if expanded.file_name().and_then(|n| n.to_str()) == Some("pga.db") {
        expanded.parent().unwrap_or(&expanded).to_path_buf()
    } else if expanded.join("pga.db").is_file() {
        expanded.clone()
    } else if expanded.join("data/lutris/pga.db").is_file() {
        expanded.join("data/lutris")
    } else {
        expanded
    };

    if let Some(cfg) = explicit_config
        .map(|p| expand_path(p, home))
        .filter(|p| p.is_dir())
    {
        return (data_dir, Some(cfg));
    }

    // Sibling `config/lutris` (Flatpak layout: `<app>/data/lutris` -> `<app>/config/lutris`)
    if let Some(parent_data) = data_dir.parent() {
        if let Some(app_root) = parent_data.parent() {
            let sibling_cfg = app_root.join("config/lutris");
            if sibling_cfg.is_dir() {
                return (data_dir, Some(sibling_cfg));
            }
        }
    }

    // Standard native XDG config dir when data_dir is under `~/.local/share/lutris`
    let xdg_data = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/share"))
        .join("lutris");
    if fs::canonicalize(&data_dir).ok() == fs::canonicalize(&xdg_data).ok() {
        let xdg_cfg = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"))
            .join("lutris");
        if xdg_cfg.is_dir() {
            return (data_dir, Some(xdg_cfg));
        }
    }

    // Self-contained custom folder containing `games/` or `system.yml`
    if data_dir.join("games").is_dir() || data_dir.join("system.yml").is_file() {
        return (data_dir.clone(), Some(data_dir));
    }

    (data_dir, None)
}

/// Auto-detects Flatpak and native XDG installations of Lutris.
pub fn detect_installations(paths: &HubPaths) -> Vec<LutrisSource> {
    if paths.is_sandboxed() {
        return Vec::new();
    }
    let mut found = Vec::new();
    let home = paths.home();

    let flatpak_data = home.join(".var/app/net.lutris.Lutris/data/lutris");
    let flatpak_cfg = home.join(".var/app/net.lutris.Lutris/config/lutris");
    if flatpak_data.join("pga.db").is_file() {
        if let Some(src) = inspect_source(
            paths,
            "flatpak",
            "Lutris (Flatpak)",
            &flatpak_data,
            Some(&flatpak_cfg),
        ) {
            found.push(src);
        }
    }

    let native_data = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/share"))
        .join("lutris");
    let native_cfg = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"))
        .join("lutris");
    if native_data.join("pga.db").is_file() {
        let same_as_flatpak = found.iter().any(|existing| {
            fs::canonicalize(&existing.data_dir).ok() == fs::canonicalize(&native_data).ok()
        });
        if !same_as_flatpak {
            if let Some(src) = inspect_source(
                paths,
                "native",
                "Lutris (Native)",
                &native_data,
                Some(&native_cfg),
            ) {
                found.push(src);
            }
        }
    }

    found
}

fn inspect_source(
    paths: &HubPaths,
    kind: &str,
    label: &str,
    data_dir: &Path,
    config_dir: Option<&Path>,
) -> Option<LutrisSource> {
    let games = load_db_games(data_dir).ok()?;
    let cfg_dir = config_dir.filter(|p| p.is_dir());
    let supported_count = games
        .iter()
        .filter(|g| {
            let yml = load_merged_yaml(cfg_dir, g);
            let (rtype, _) = resolve_runner_and_type(paths, data_dir, g, &yml);
            !matches!(rtype, "unsupported")
        })
        .count();
    Some(LutrisSource {
        kind: kind.to_string(),
        label: label.to_string(),
        data_dir: data_dir.to_string_lossy().into_owned(),
        config_dir: cfg_dir.map(|p| p.to_string_lossy().into_owned()),
        games_count: games.len(),
        supported_count,
    })
}

const PYTHON_READ_PGA_SCRIPT: &str = r#"
import json, sqlite3, sys
from urllib.parse import quote

db_path = sys.argv[1]
uri = "file:" + quote(db_path, safe="/") + "?mode=ro"
conn = sqlite3.connect(uri, uri=True)
try:
    cols = {row[1].lower() for row in conn.execute("PRAGMA table_info(games)")}
    if not cols:
        raise RuntimeError("table `games` not found")
    def sel_str(name):
        return f"COALESCE(CAST({name} AS TEXT), '')" if name in cols else "''"
    def sel_int(name, default_val):
        return f"COALESCE({name}, {default_val})" if name in cols else str(default_val)
    def sel_real(name):
        return f"COALESCE(CAST({name} AS REAL), 0.0)" if name in cols else "0.0"

    cats = {}
    try:
        for gid, cname in conn.execute(
            "SELECT gc.game_id, c.name FROM games_categories gc "
            "JOIN categories c ON c.id = gc.category_id"
        ):
            cats.setdefault(gid, []).append(str(cname))
    except Exception:
        pass

    sql = (
        f"SELECT id, {sel_str('name')}, {sel_str('slug')}, {sel_str('runner')}, "
        f"{sel_str('executable')}, {sel_str('directory')}, {sel_str('configpath')}, "
        f"{sel_int('installed', 1)}, {sel_int('hidden', 0)}, {sel_str('service')}, "
        f"{sel_str('service_id')}, {sel_real('playtime')} "
        f"FROM games WHERE {sel_int('installed', 1)} != 0 "
        f"ORDER BY LOWER({sel_str('name')}) ASC, id ASC"
    )
    out = []
    for row in conn.execute(sql):
        gid = int(row[0])
        out.append({
            "id": gid,
            "name": str(row[1]).strip(),
            "slug": str(row[2]).strip(),
            "runner": str(row[3]).strip(),
            "executable": str(row[4]).strip(),
            "directory": str(row[5]).strip(),
            "configpath": str(row[6]).strip(),
            "installed": int(row[7]) != 0,
            "hidden": int(row[8]) != 0,
            "service": str(row[9]).strip(),
            "service_id": str(row[10]).strip(),
            "playtime_hours": float(row[11]) if row[11] is not None else 0.0,
            "categories": cats.get(gid, []),
        })
    print(json.dumps(out))
finally:
    conn.close()
"#;

#[derive(Debug, Deserialize)]
struct RawDbGame {
    id: i64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    slug: String,
    #[serde(default)]
    runner: String,
    #[serde(default)]
    executable: String,
    #[serde(default)]
    directory: String,
    #[serde(default)]
    configpath: String,
    #[serde(default)]
    installed: bool,
    #[serde(default)]
    hidden: bool,
    #[serde(default)]
    service: String,
    #[serde(default)]
    service_id: String,
    #[serde(default)]
    playtime_hours: f64,
    #[serde(default)]
    categories: Vec<String>,
}

fn load_db_games(data_dir: &Path) -> Result<Vec<LutrisDbGame>> {
    let db_path = data_dir.join("pga.db");
    if !db_path.is_file() {
        bail!("pga.db not found in {}", data_dir.display());
    }
    let mut cmd = Command::new("python3");
    shell::clean_host_command(&mut cmd);
    cmd.arg("-c").arg(PYTHON_READ_PGA_SCRIPT).arg(&db_path);
    let output = cmd
        .output()
        .with_context(|| format!("cannot run python3 to read {}", db_path.display()))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!(
            "failed to read Lutris database {}: {}",
            db_path.display(),
            stderr.trim()
        );
    }
    let raw_games: Vec<RawDbGame> = serde_json::from_slice(&output.stdout)
        .with_context(|| format!("cannot parse JSON output from {}", db_path.display()))?;

    let mut games = Vec::new();
    for raw in raw_games {
        if raw.name.is_empty() || !raw.installed {
            continue;
        }
        let mut hidden = raw.hidden;
        if raw.categories.iter().any(|c| c.eq_ignore_ascii_case(".hidden")) {
            hidden = true;
        }
        let playtime_hours = if raw.playtime_hours.is_finite() && raw.playtime_hours > 0.0 {
            raw.playtime_hours
        } else {
            0.0
        };
        games.push(LutrisDbGame {
            id: raw.id,
            name: raw.name,
            slug: raw.slug,
            runner: raw.runner,
            executable: raw.executable,
            directory: raw.directory,
            configpath: raw.configpath,
            hidden,
            service: raw.service,
            service_id: raw.service_id,
            playtime_hours,
            categories: raw.categories,
        });
    }
    Ok(games)
}

fn read_yaml_mapping(path: &Path) -> Option<Mapping> {
    let raw = fs::read_to_string(path).ok()?;
    if raw.trim().is_empty() {
        return None;
    }
    match serde_yaml_ng::from_str::<Value>(&raw).ok()? {
        Value::Mapping(m) => Some(m),
        _ => None,
    }
}

fn merge_mapping_shallow(target: &mut Mapping, overlay: &Mapping) {
    for (k, v) in overlay {
        if v.is_null() {
            continue;
        }
        // Merge nested maps (e.g. `system.env`, `wine.overrides`) key-by-key.
        if let (Some(Value::Mapping(dst_map)), Value::Mapping(src_map)) = (target.get_mut(k), v) {
            for (nk, nv) in src_map {
                if !nv.is_null() {
                    dst_map.insert(nk.clone(), nv.clone());
                }
            }
        } else {
            target.insert(k.clone(), v.clone());
        }
    }
}

fn apply_yaml_file(merged: &mut MergedYamlConfig, path: &Path) {
    let Some(root) = read_yaml_mapping(path) else {
        return;
    };
    if let Some(Value::Mapping(m)) = root.get(Value::String("system".into())) {
        merge_mapping_shallow(&mut merged.system, m);
    }
    if let Some(Value::Mapping(m)) = root.get(Value::String("wine".into())) {
        merge_mapping_shallow(&mut merged.wine, m);
    }
    if let Some(Value::Mapping(m)) = root.get(Value::String("libretro".into())) {
        merge_mapping_shallow(&mut merged.libretro, m);
    }
    if let Some(Value::Mapping(m)) = root.get(Value::String("game".into())) {
        merge_mapping_shallow(&mut merged.game, m);
    }
}

fn load_merged_yaml(config_dir: Option<&Path>, game: &LutrisDbGame) -> MergedYamlConfig {
    let mut merged = MergedYamlConfig::default();
    let Some(cfg_dir) = config_dir else {
        return merged;
    };

    // 1. Global system defaults
    let system_yml = cfg_dir.join("system.yml");
    if system_yml.is_file() {
        apply_yaml_file(&mut merged, &system_yml);
    }

    // 2. Runner defaults (`runners/<runner>.yml`)
    if !game.runner.is_empty() {
        let runner_yml = cfg_dir.join("runners").join(format!("{}.yml", game.runner));
        if runner_yml.is_file() {
            apply_yaml_file(&mut merged, &runner_yml);
        }
    }

    // 3. Per-game config (`games/<configpath>.yml`)
    if !game.configpath.is_empty() {
        let filename = if game.configpath.ends_with(".yml") || game.configpath.ends_with(".yaml") {
            game.configpath.clone()
        } else {
            format!("{}.yml", game.configpath)
        };
        let game_yml = cfg_dir.join("games").join(filename);
        if game_yml.is_file() {
            apply_yaml_file(&mut merged, &game_yml);
        }
    }

    merged
}

fn map_get<'a>(map: &'a Mapping, key: &str) -> Option<&'a Value> {
    map.get(Value::String(key.to_string()))
}

fn val_str(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

fn val_bool(v: Option<&Value>) -> Option<bool> {
    match v {
        Some(Value::Bool(b)) => Some(*b),
        Some(Value::Number(n)) => n.as_i64().map(|x| x != 0),
        Some(Value::String(s)) => match s.trim().to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" | "on" => Some(true),
            "false" | "0" | "no" | "off" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

fn val_string_map(v: Option<&Value>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Some(Value::Mapping(m)) = v else {
        return out;
    };
    for (k, val) in m {
        let key = val_str(Some(k));
        let value = val_str(Some(val));
        if !key.is_empty() {
            out.insert(key, value);
        }
    }
    out
}

fn is_proton_like_version(version: &str, data_dir: &Path) -> bool {
    let lower = version.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    if lower.contains("proton") || lower.contains("umu") {
        return true;
    }
    // Check if the referenced folder contains a `proton` script
    let candidates = [
        PathBuf::from(version),
        data_dir.join("runners/proton").join(version),
        data_dir.join("runners/wine").join(version),
    ];
    candidates.iter().any(|dir| dir.join("proton").is_file())
}

fn resolve_proton_runner(paths: &HubPaths, data_dir: &Path, version: &str) -> String {
    let trimmed = version.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("ge-proton") {
        return umu::normalize_proton_path("Proton-GE Latest", paths);
    }
    let lutris_proton = data_dir.join("runners/proton").join(trimmed);
    if lutris_proton.join("proton").is_file() {
        return lutris_proton.to_string_lossy().into_owned();
    }
    let lutris_wine_proton = data_dir.join("runners/wine").join(trimmed);
    if lutris_wine_proton.join("proton").is_file() {
        return lutris_wine_proton.to_string_lossy().into_owned();
    }
    umu::normalize_proton_path(trimmed, paths)
}

fn resolve_wine_runner(data_dir: &Path, version: &str, home: &Path) -> String {
    let trimmed = version.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("system") {
        if Path::new("/usr/bin/wine").is_file() {
            return "/usr/bin/wine".to_string();
        }
        return "wine".to_string();
    }
    let expanded = PathBuf::from(expand_tilde(trimmed, home));
    if expanded.is_file() {
        return expanded.to_string_lossy().into_owned();
    }
    if expanded.join("bin/wine").is_file() {
        return expanded.join("bin/wine").to_string_lossy().into_owned();
    }
    let lutris_wine = data_dir.join("runners/wine").join(trimmed).join("bin/wine");
    if lutris_wine.is_file() {
        return lutris_wine.to_string_lossy().into_owned();
    }
    trimmed.to_string()
}

fn resolve_retroarch_core(data_dir: &Path, raw_core: &str, home: &Path) -> String {
    let trimmed = raw_core.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let expanded = PathBuf::from(expand_tilde(trimmed, home));
    if expanded.is_file() {
        return expanded.to_string_lossy().into_owned();
    }
    let filename = if trimmed.ends_with(".so") {
        trimmed.to_string()
    } else if trimmed.ends_with("_libretro") {
        format!("{trimmed}.so")
    } else {
        format!("{trimmed}_libretro.so")
    };
    let lutris_core = data_dir.join("runners/retroarch/cores").join(&filename);
    if lutris_core.is_file() {
        return lutris_core.to_string_lossy().into_owned();
    }
    // Check detected RetroArch core directories
    for core in detect::scan_cores() {
        let p = Path::new(&core.path);
        if p.file_name().and_then(|n| n.to_str()) == Some(filename.as_str()) {
            return core.path;
        }
    }
    trimmed.to_string()
}

fn resolve_retroarch_executable(data_dir: &Path, yml: &MergedYamlConfig, home: &Path) -> String {
    let custom = val_str(map_get(&yml.libretro, "runner_executable"));
    if !custom.is_empty() {
        return expand_tilde(&custom, home);
    }
    let lutris_ra = data_dir.join("runners/retroarch/retroarch");
    if lutris_ra.is_file() {
        return lutris_ra.to_string_lossy().into_owned();
    }
    "retroarch".to_string()
}

/// Returns `(resolved_launcher_type, display_runner_version)`.
fn resolve_runner_and_type(
    paths: &HubPaths,
    data_dir: &Path,
    game: &LutrisDbGame,
    yml: &MergedYamlConfig,
) -> (&'static str, String) {
    match game.runner.to_ascii_lowercase().as_str() {
        "wine" => {
            let version = val_str(map_get(&yml.wine, "version"));
            if version.is_empty() || is_proton_like_version(&version, data_dir) {
                let display = if version.is_empty() {
                    "Proton-GE".to_string()
                } else {
                    version
                };
                ("umu", display)
            } else {
                let _ = paths;
                ("wine", version)
            }
        }
        "linux" => ("linux", "Linux".to_string()),
        "libretro" => {
            let core = val_str(map_get(&yml.game, "core"));
            ("retroarch", core)
        }
        "steam" => ("steam", "Steam".to_string()),
        other => {
            let label = if other.is_empty() {
                "Unknown".to_string()
            } else {
                game.runner.clone()
            };
            ("unsupported", label)
        }
    }
}

fn resolve_exec_and_working_dir(
    game: &LutrisDbGame,
    yml: &MergedYamlConfig,
    rtype: &str,
    home: &Path,
) -> (String, String) {
    let game_dir = expand_tilde(&game.directory, home);
    let raw_wd = expand_tilde(&val_str(map_get(&yml.game, "working_dir")), home);
    let resolved_wd = if raw_wd.is_empty() {
        String::new()
    } else if Path::new(&raw_wd).is_absolute() || game_dir.is_empty() {
        raw_wd
    } else {
        Path::new(&game_dir)
            .join(&raw_wd)
            .to_string_lossy()
            .into_owned()
    };

    if rtype == "retroarch" {
        let raw_rom = expand_tilde(&val_str(map_get(&yml.game, "main_file")), home);
        let rom = if raw_rom.is_empty() {
            expand_tilde(&game.executable, home)
        } else if Path::new(&raw_rom).is_absolute() || game_dir.is_empty() {
            raw_rom
        } else {
            Path::new(&game_dir)
                .join(&raw_rom)
                .to_string_lossy()
                .into_owned()
        };
        return (rom, resolved_wd);
    }

    if rtype == "steam" {
        let appid = {
            let from_yml = val_str(map_get(&yml.game, "appid"));
            if !from_yml.is_empty() {
                from_yml
            } else {
                game.service_id.clone()
            }
        };
        return (appid, String::new());
    }

    let raw_exe = {
        let from_yml = val_str(map_get(&yml.game, "exe"));
        if !from_yml.is_empty() {
            expand_tilde(&from_yml, home)
        } else {
            expand_tilde(&game.executable, home)
        }
    };
    let exec = if raw_exe.is_empty() || Path::new(&raw_exe).is_absolute() {
        raw_exe
    } else if !resolved_wd.is_empty() {
        Path::new(&resolved_wd)
            .join(&raw_exe)
            .to_string_lossy()
            .into_owned()
    } else if !game_dir.is_empty() {
        Path::new(&game_dir)
            .join(&raw_exe)
            .to_string_lossy()
            .into_owned()
    } else {
        raw_exe
    };

    // Only keep working_dir when it explicitly differs from parent(exec) (or for linux launchers).
    let effective_wd = if resolved_wd.is_empty() {
        String::new()
    } else {
        let exec_parent = Path::new(&exec)
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        if rtype != "linux"
            && !exec_parent.is_empty()
            && resolved_wd.trim_end_matches('/') == exec_parent.trim_end_matches('/')
        {
            String::new()
        } else {
            resolved_wd
        }
    };

    (exec, effective_wd)
}

fn find_game_icon(data_dir: &Path, slug: &str, home: &Path) -> Option<PathBuf> {
    if slug.is_empty() {
        return None;
    }

    // 1. Installed desktop icon (`lutris_<slug>.png`)
    let icon_roots = [
        home.join(".local/share/icons/hicolor/128x128/apps"),
        home.join(".var/app/net.lutris.Lutris/data/icons/hicolor/128x128/apps"),
    ];
    for dir in &icon_roots {
        for ext in ["png", "svg", "jpg", "jpeg", "webp"] {
            let cand = dir.join(format!("lutris_{slug}.{ext}"));
            if cand.is_file() {
                return Some(cand);
            }
        }
    }

    // 2. Coverart and banners inside Lutris data_dir
    for sub in ["coverart", "banners"] {
        let dir = data_dir.join(sub);
        for ext in ["png", "jpg", "jpeg", "webp"] {
            let cand = dir.join(format!("{slug}.{ext}"));
            if cand.is_file() {
                return Some(cand);
            }
        }
    }

    None
}

fn pick_category(game: &LutrisDbGame) -> String {
    game.categories
        .iter()
        .find(|c| !c.starts_with('.') && !c.trim().is_empty())
        .cloned()
        .unwrap_or_else(|| "Game".to_string())
}

fn infer_store(service: &str) -> Option<String> {
    match service.trim().to_ascii_lowercase().as_str() {
        "egs" | "epic" | "epicgames" | "epic-games" => Some("egs".to_string()),
        "gog" => Some("gog".to_string()),
        "ea" | "ea_app" | "origin" => Some("ea".to_string()),
        "ubisoft" | "uplay" | "ubisoft_connect" => Some("ubisoft".to_string()),
        "battlenet" | "battle.net" => Some("battlenet".to_string()),
        "amazon" | "amazon_games" => Some("amazon".to_string()),
        "humble" | "humblebundle" => Some("humble".to_string()),
        "itchio" | "itch" => Some("itchio".to_string()),
        _ => None,
    }
}

fn format_env_assignment(key: &str, value: &str) -> String {
    if value.is_empty() {
        return format!("{key}=\"\"");
    }
    if value
        .chars()
        .any(|c| c.is_whitespace() || matches!(c, '"' | '\'' | ';' | '&' | '|' | '$'))
    {
        let escaped = value.replace('\\', "\\\\").replace('"', "\\\"");
        format!("{key}=\"{escaped}\"")
    } else {
        format!("{key}={value}")
    }
}

fn build_gamescope_command(system: &Mapping) -> String {
    let mut parts = vec!["gamescope".to_string()];
    let game_res = val_str(map_get(system, "gamescope_game_res"));
    if let Some((w, h)) = game_res.split_once('x') {
        if !w.is_empty() && !h.is_empty() {
            parts.push(format!("-w {w} -h {h}"));
        }
    }
    let output_res = val_str(map_get(system, "gamescope_output_res"));
    if let Some((w, h)) = output_res.split_once('x') {
        if !w.is_empty() && !h.is_empty() {
            parts.push(format!("-W {w} -H {h}"));
        }
    }
    let fps = val_str(map_get(system, "gamescope_fps_limiter"));
    if !fps.is_empty() && fps != "0" {
        parts.push(format!("-r {fps}"));
    }
    let window_type = val_str(map_get(system, "gamescope_window_type"));
    if !window_type.is_empty() {
        parts.push(window_type);
    }
    if val_bool(map_get(system, "gamescope_force_grab_cursor")) == Some(true) {
        parts.push("--force-grab-cursor".to_string());
    }
    parts.push("--".to_string());
    parts.join(" ")
}

fn playtime_to_seconds(hours: f64) -> u64 {
    if !hours.is_finite() || hours <= 0.0 {
        return 0;
    }
    (hours * 3600.0).round() as u64
}

/// Scans a Lutris directory (`pga.db` + config YAML files) and returns a preview
/// of all installed games.
pub fn preview_import(
    paths: &HubPaths,
    data_dir: &Path,
    config_dir: Option<&Path>,
) -> Result<LutrisImportPreview> {
    let (data_dir, cfg_dir) = resolve_data_and_config(data_dir, config_dir, paths.home());
    let games = load_db_games(&data_dir)?;
    let existing: HashSet<String> = store::load_launchers(paths)
        .unwrap_or_default()
        .into_iter()
        .map(|l| l.name.to_lowercase())
        .collect();

    let previews = games
        .into_iter()
        .map(|g| {
            let yml = load_merged_yaml(cfg_dir.as_deref(), &g);
            let (rtype, runner_version) =
                resolve_runner_and_type(paths, &data_dir, &g, &yml);
            let supported = rtype != "unsupported";
            let is_steam = rtype == "steam";
            let (exec, working_dir) =
                resolve_exec_and_working_dir(&g, &yml, rtype, paths.home());
            let prefix = if matches!(rtype, "umu" | "wine") {
                expand_tilde(&val_str(map_get(&yml.game, "prefix")), paths.home())
            } else {
                String::new()
            };
            let icon_path = find_game_icon(&data_dir, &g.slug, paths.home())
                .map(|p| p.to_string_lossy().into_owned());
            let already_exists = existing.contains(&g.name.to_lowercase());
            let category = pick_category(&g);
            let playtime_seconds = playtime_to_seconds(g.playtime_hours);

            LutrisGamePreview {
                id: g.id,
                slug: g.slug,
                title: g.name,
                lutris_runner: g.runner,
                runner_version,
                resolved_type: rtype.to_string(),
                supported,
                exec,
                working_dir,
                prefix,
                category,
                hidden: g.hidden,
                is_steam,
                playtime_seconds,
                icon_path,
                already_exists,
            }
        })
        .collect();

    Ok(LutrisImportPreview {
        data_dir: data_dir.to_string_lossy().into_owned(),
        config_dir: cfg_dir.map(|p| p.to_string_lossy().into_owned()),
        games: previews,
    })
}

fn convert_game(
    paths: &HubPaths,
    data_dir: &Path,
    game: &LutrisDbGame,
    yml: &MergedYamlConfig,
) -> Option<(Launcher, Vec<String>)> {
    let (rtype, _) = resolve_runner_and_type(paths, data_dir, game, yml);
    if rtype == "unsupported" {
        return None;
    }

    let mut warnings = Vec::new();
    let category = pick_category(game);
    let (exec, working_dir) = resolve_exec_and_working_dir(game, yml, rtype, paths.home());
    let working_dir_opt = (!working_dir.is_empty()).then_some(working_dir);
    let pre_launch = {
        let s = val_str(map_get(&yml.system, "prelaunch_command"));
        (!s.is_empty()).then_some(s)
    };
    let post_launch = {
        let s = val_str(map_get(&yml.system, "postexit_command"));
        (!s.is_empty()).then_some(s)
    };

    let mut settings: Vec<LauncherSetting> = Vec::new();
    let mut extra_vars: Vec<String> = Vec::new();

    // `system.env`
    let env_map = val_string_map(map_get(&yml.system, "env"));
    for (k, v) in &env_map {
        extra_vars.push(format_env_assignment(k, v));
    }

    // `wine.overrides` -> WINEDLLOVERRIDES
    if matches!(rtype, "umu" | "wine") {
        let overrides = val_string_map(map_get(&yml.wine, "overrides"));
        if !overrides.is_empty() && !env_map.contains_key("WINEDLLOVERRIDES") {
            let joined = overrides
                .iter()
                .map(|(dll, mode)| format!("{dll}={mode}"))
                .collect::<Vec<_>>()
                .join(";");
            extra_vars.push(format!("WINEDLLOVERRIDES=\"{joined}\""));
        }
        if val_bool(map_get(&yml.wine, "esync")) == Some(false) {
            if rtype == "umu" {
                extra_vars.push("PROTON_NO_ESYNC=1".to_string());
            } else {
                extra_vars.push("WINEESYNC=0".to_string());
            }
        }
        if val_bool(map_get(&yml.wine, "fsync")) == Some(false) {
            if rtype == "umu" {
                extra_vars.push("PROTON_NO_FSYNC=1".to_string());
            } else {
                extra_vars.push("WINEFSYNC=0".to_string());
            }
        }
        if val_bool(map_get(&yml.wine, "desktop")) == Some(true) {
            let res = val_str(map_get(&yml.wine, "wine_desktop"));
            let res = if res.is_empty() {
                "1280x720".to_string()
            } else {
                res
            };
            settings.push(LauncherSetting {
                name: "Enable virtual desktop".to_string(),
                value: format!("explorer /desktop=Lutris,{res}"),
            });
        }
    }

    // `system.prefix_command`
    let prefix_cmd = val_str(map_get(&yml.system, "prefix_command"));
    if !prefix_cmd.is_empty() {
        extra_vars.push(prefix_cmd);
    }

    if !extra_vars.is_empty() {
        settings.push(LauncherSetting {
            name: "Add variables or commands".to_string(),
            value: extra_vars.join(" "),
        });
    }

    if val_bool(map_get(&yml.system, "gamemode")) == Some(true) {
        settings.push(LauncherSetting {
            name: "Enable gamemode".to_string(),
            value: "gamemoderun".to_string(),
        });
    }
    if val_bool(map_get(&yml.system, "mangohud")) == Some(true) {
        settings.push(LauncherSetting {
            name: "Enable MangoHud".to_string(),
            value: "mangohud".to_string(),
        });
    }
    if val_bool(map_get(&yml.system, "gamescope")) == Some(true) {
        settings.push(LauncherSetting {
            name: "Enable gamescope".to_string(),
            value: build_gamescope_command(&yml.system),
        });
    }

    let mut game_args = val_str(map_get(&yml.game, "args"));

    let info = match rtype {
        "steam" => {
            let steam_args = format!(
                "-nobigpicture -nochatui -nofriendsui -silent -applaunch {}",
                exec
            );
            if game_args.is_empty() {
                game_args = steam_args;
            } else {
                game_args = format!("{steam_args} {game_args}");
            }
            LauncherInfo {
                kind: "linux".to_string(),
                exec: Some("steam".to_string()),
                category: Some(category),
                pre_launch,
                post_launch,
                ..Default::default()
            }
        }
        "linux" => LauncherInfo {
            kind: "linux".to_string(),
            exec: (!exec.is_empty()).then_some(exec),
            working_dir: working_dir_opt,
            category: Some(category),
            pre_launch,
            post_launch,
            ..Default::default()
        },
        "retroarch" => {
            let raw_core = val_str(map_get(&yml.game, "core"));
            let resolved_core = resolve_retroarch_core(data_dir, &raw_core, paths.home());
            if !resolved_core.is_empty() && !Path::new(&resolved_core).is_file() {
                warnings.push(format!(
                    "{}: RetroArch core `{}` was not found on disk",
                    game.name, raw_core
                ));
            }
            let ra_exec = resolve_retroarch_executable(data_dir, yml, paths.home());
            LauncherInfo {
                kind: "retroarch".to_string(),
                executable: Some(ra_exec),
                core: (!resolved_core.is_empty()).then_some(resolved_core),
                rom: (!exec.is_empty()).then_some(exec),
                category: Some(category),
                pre_launch,
                post_launch,
                ..Default::default()
            }
        }
        "wine" => {
            let raw_ver = val_str(map_get(&yml.wine, "version"));
            let resolved_runner = resolve_wine_runner(data_dir, &raw_ver, paths.home());
            if resolved_runner != "wine" && !Path::new(&resolved_runner).is_file() {
                warnings.push(format!(
                    "{}: Wine runner `{}` was not found on disk",
                    game.name, raw_ver
                ));
            }
            let prefix = expand_tilde(&val_str(map_get(&yml.game, "prefix")), paths.home());
            LauncherInfo {
                kind: "wine".to_string(),
                exec: (!exec.is_empty()).then_some(exec),
                working_dir: working_dir_opt,
                category: Some(category),
                prefix: (!prefix.is_empty()).then_some(prefix),
                runner: Some(resolved_runner),
                pre_launch,
                post_launch,
                ..Default::default()
            }
        }
        _ => {
            // `umu`
            let raw_ver = val_str(map_get(&yml.wine, "version"));
            let resolved_runner = resolve_proton_runner(paths, data_dir, &raw_ver);
            let prefix = expand_tilde(&val_str(map_get(&yml.game, "prefix")), paths.home());
            let store = infer_store(&game.service);
            let game_id = if !game.service_id.is_empty() && store.is_some() {
                Some(game.service_id.clone())
            } else {
                None
            };
            LauncherInfo {
                kind: "umu".to_string(),
                exec: (!exec.is_empty()).then_some(exec),
                working_dir: working_dir_opt,
                category: Some(category),
                prefix: (!prefix.is_empty()).then_some(prefix),
                runner: Some(resolved_runner),
                game_id,
                store,
                pre_launch,
                post_launch,
                ..Default::default()
            }
        }
    };

    if !game_args.is_empty() {
        settings.push(LauncherSetting {
            name: "Add arguments".to_string(),
            value: game_args,
        });
    }

    Some((
        Launcher {
            name: game.name.clone(),
            info,
            settings,
        },
        warnings,
    ))
}

/// Imports games, icons, prefixes, runners, and playtime from Lutris into MoonCellarHub.
pub fn import_lutris(
    paths: &HubPaths,
    options: &LutrisImportOptions,
    reporter: &dyn Reporter,
) -> Result<ImportReport> {
    let (data_dir, cfg_dir) = resolve_data_and_config(
        Path::new(&options.data_dir),
        options.config_dir.as_deref().map(Path::new),
        paths.home(),
    );
    let games = load_db_games(&data_dir)?;
    let selected: HashSet<i64> = options.selected_ids.iter().copied().collect();

    let mut launchers = store::load_launchers(paths)?;
    let mut prefixes = store::load_prefixes(paths)?;
    let mut runners = store::load_runners(paths)?;
    let mut app_config = store::load_app_config(paths).unwrap_or_default();
    let mut playtime_dirty = false;
    let mut report = ImportReport::default();
    let mut imported_names: Vec<String> = Vec::new();

    let total = games.len().max(1);
    for (idx, game) in games.iter().enumerate() {
        reporter.progress(idx as f32 / total as f32, &game.name);
        if !selected.is_empty() && !selected.contains(&game.id) {
            continue;
        }
        if game.hidden && !options.include_hidden {
            report.skipped += 1;
            continue;
        }

        let yml = load_merged_yaml(cfg_dir.as_deref(), game);
        let (rtype, _) = resolve_runner_and_type(paths, &data_dir, game, &yml);
        if rtype == "unsupported" {
            report.skipped += 1;
            report.warnings.push(format!(
                "Skipped {} (unsupported Lutris runner `{}`)",
                game.name, game.runner
            ));
            continue;
        }
        if rtype == "steam" && !options.include_steam {
            report.skipped += 1;
            continue;
        }

        let Some((converted, conv_warnings)) = convert_game(paths, &data_dir, game, &yml) else {
            report.skipped += 1;
            continue;
        };
        report.warnings.extend(conv_warnings);

        if let Some(pos) = launchers
            .iter()
            .position(|l| l.name.eq_ignore_ascii_case(&converted.name))
        {
            if options.overwrite {
                launchers[pos] = converted.clone();
                report.updated += 1;
                imported_names.push(converted.name.clone());
                reporter.log(&format!("Updated from Lutris: {}", converted.name));
            } else {
                report.skipped += 1;
                reporter.log(&format!("Skipped existing: {}", converted.name));
                continue;
            }
        } else {
            launchers.push(converted.clone());
            report.imported += 1;
            imported_names.push(converted.name.clone());
            reporter.log(&format!("Imported from Lutris: {}", converted.name));
        }

        if options.import_playtime {
            let seconds = playtime_to_seconds(game.playtime_hours);
            if seconds > 0
                && (options.overwrite || app_config.playtime_for(&converted.name) == 0)
            {
                app_config
                    .launcher_playtime
                    .insert(converted.name.clone(), seconds);
                playtime_dirty = true;
            }
        }

        if options.import_icons {
            if let Some(icon_src) = find_game_icon(&data_dir, &game.slug, paths.home()) {
                let ext = icon_src
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.to_lowercase())
                    .filter(|e| launcher_ops::ICON_EXTENSIONS.contains(&e.as_str()))
                    .unwrap_or_else(|| "png".to_string());
                let dest = paths.icons().join(format!("{}.{}", converted.name, ext));
                if options.overwrite || launcher_ops::find_icon(paths, &converted.name).is_none() {
                    if let Some(parent) = dest.parent() {
                        fs::create_dir_all(parent).ok();
                    }
                    launcher_ops::remove_icons_for(paths, &converted.name);
                    if fs::copy(&icon_src, &dest).is_ok() {
                        report.icons_copied += 1;
                    }
                }
            }
        }

        if options.register_prefixes && converted.info.is_wine_like() {
            let pfx_kind = converted.info.prefix_kind();
            if let Some(pfx) = converted.info.prefix.as_deref().filter(|s| !s.is_empty()) {
                let list = prefixes.list_mut(pfx_kind);
                if !list.iter().any(|p| p.path == pfx) {
                    let name = Path::new(pfx)
                        .file_name()
                        .map(|n| format!("Lutris: {}", n.to_string_lossy()))
                        .unwrap_or_else(|| format!("Lutris: {}", converted.name));
                    list.push(NamedPath {
                        name,
                        path: pfx.to_string(),
                    });
                    report.prefixes_added += 1;
                }
            }
            if let Some(run) = converted.info.runner.as_deref().filter(|s| !s.is_empty()) {
                let runner_kind = if matches!(pfx_kind, "proton" | "umu") {
                    "proton"
                } else {
                    "wine"
                };
                let valid_runner = if runner_kind == "proton" {
                    Path::new(run).is_dir()
                } else {
                    Path::new(run).is_file()
                };
                if valid_runner {
                    let list = runners.list_mut(runner_kind);
                    if !list.iter().any(|r| r.path == run) {
                        let name = Path::new(run)
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| run.to_string());
                        list.push(NamedPath {
                            name,
                            path: run.to_string(),
                        });
                        report.runners_added += 1;
                    }
                }
            }
        }
    }

    store::sort_launchers(&mut launchers);
    store::save_launchers(paths, &launchers)?;
    if report.prefixes_added > 0 {
        store::save_prefixes(paths, &prefixes)?;
    }
    if report.runners_added > 0 {
        store::save_runners(paths, &runners)?;
    }
    if playtime_dirty {
        store::save_app_config(paths, &app_config)?;
    }

    if options.generate_files && !imported_names.is_empty() {
        let icons = IconFetcher::new();
        for name in &imported_names {
            if let Some(launcher) = launchers.iter().find(|l| &l.name == name) {
                if let Err(err) =
                    launcher_ops::generate(paths, launcher, GenerateKind::All, &icons, reporter)
                {
                    report
                        .warnings
                        .push(format!("failed to generate files for {}: {}", name, err));
                }
            }
        }
        launcher_ops::update_desktop_database(paths);
    }

    reporter.progress(1.0, "Done");
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::init;
    use crate::SilentReporter;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("mch-lutris-{tag}-{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn setup_fixture(root: &Path) -> (PathBuf, PathBuf) {
        let data_dir = root.join("data/lutris");
        let cfg_dir = root.join("config/lutris");
        fs::create_dir_all(data_dir.join("coverart")).unwrap();
        fs::create_dir_all(data_dir.join("runners/wine/wine-ge-8-26/bin")).unwrap();
        fs::write(data_dir.join("runners/wine/wine-ge-8-26/bin/wine"), "#!/bin/sh\n").unwrap();
        fs::create_dir_all(data_dir.join("runners/proton/GE-Proton9-20")).unwrap();
        fs::write(data_dir.join("runners/proton/GE-Proton9-20/proton"), "#!/bin/sh\n").unwrap();
        fs::create_dir_all(data_dir.join("runners/retroarch/cores")).unwrap();
        fs::write(data_dir.join("runners/retroarch/retroarch"), "#!/bin/sh\n").unwrap();
        fs::write(
            data_dir.join("runners/retroarch/cores/snes9x_libretro.so"),
            "fake-so",
        )
        .unwrap();
        fs::create_dir_all(cfg_dir.join("games")).unwrap();
        fs::create_dir_all(cfg_dir.join("runners")).unwrap();

        fs::write(data_dir.join("coverart/cyberpunk.png"), "PNG").unwrap();

        fs::write(
            cfg_dir.join("system.yml"),
            "system:\n  gamemode: true\n  env:\n    GLOBAL_VAR: '1'\n",
        )
        .unwrap();
        fs::write(
            cfg_dir.join("runners/wine.yml"),
            "wine:\n  version: GE-Proton9-20\n",
        )
        .unwrap();

        // Game 1: UMU / Proton game with custom working_dir, env, overrides, pre/post launch
        fs::write(
            cfg_dir.join("games/cyberpunk-1.yml"),
            r#"
game:
  exe: bin/x64/Cyberpunk2077.exe
  prefix: /prefixes/cyberpunk
  working_dir: /games/cyberpunk
  args: --launcher-skip
wine:
  overrides:
    dinput8: n,b
system:
  mangohud: true
  env:
    DXVK_HUD: fps
  prelaunch_command: echo before
  postexit_command: echo after
"#,
        )
        .unwrap();

        // Game 2: Classic Wine game
        fs::write(
            cfg_dir.join("games/classic-2.yml"),
            r#"
game:
  exe: /games/classic/game.exe
  prefix: /prefixes/classic
wine:
  version: wine-ge-8-26
  esync: false
"#,
        )
        .unwrap();

        // Game 3: Native Linux game
        fs::write(
            cfg_dir.join("games/celeste-3.yml"),
            r#"
game:
  exe: /games/celeste/Celeste
  working_dir: /games/celeste
  args: --windowed
"#,
        )
        .unwrap();

        // Game 4: RetroArch / libretro game
        fs::write(
            cfg_dir.join("games/chrono-4.yml"),
            r#"
game:
  core: snes9x
  main_file: /roms/snes/ChronoTrigger.sfc
"#,
        )
        .unwrap();

        let sql = r#"
            CREATE TABLE games (
                id INTEGER PRIMARY KEY,
                name TEXT,
                slug TEXT,
                runner TEXT,
                executable TEXT,
                directory TEXT,
                configpath TEXT,
                installed INTEGER,
                hidden INTEGER,
                service TEXT,
                service_id TEXT,
                playtime REAL
            );
            CREATE TABLE categories (
                id INTEGER PRIMARY KEY,
                name TEXT
            );
            CREATE TABLE games_categories (
                game_id INTEGER,
                category_id INTEGER
            );
            INSERT INTO categories (id, name) VALUES (1, 'RPG'), (2, '.hidden');
            INSERT INTO games VALUES
                (1, 'Cyberpunk 2077', 'cyberpunk', 'wine', '', '/games/cyberpunk', 'cyberpunk-1', 1, 0, 'gog', '1423049311', 12.5),
                (2, 'Classic RPG', 'classic', 'wine', '', '/games/classic', 'classic-2', 1, 0, '', '', 2.0),
                (3, 'Celeste', 'celeste', 'linux', '', '/games/celeste', 'celeste-3', 1, 0, '', '', 0.0),
                (4, 'Chrono Trigger', 'chrono', 'libretro', '', '/roms/snes', 'chrono-4', 1, 0, '', '', 5.25),
                (5, 'Uninstalled Game', 'uninstalled', 'wine', '', '', '', 0, 0, 'gog', '99', 1.0),
                (6, 'Hidden Game', 'hidden-game', 'linux', '/bin/true', '', '', 1, 0, '', '', 0.0),
                (7, 'Dolphin Game', 'dolphin-game', 'dolphin', '', '', '', 1, 0, '', '', 0.0);
            INSERT INTO games_categories VALUES (1, 1), (6, 2);
        "#;
        let status = Command::new("python3")
            .arg("-c")
            .arg("import sqlite3, sys; c = sqlite3.connect(sys.argv[1]); c.executescript(sys.argv[2]); c.commit(); c.close()")
            .arg(data_dir.join("pga.db"))
            .arg(sql)
            .status()
            .unwrap();
        assert!(status.success());

        (data_dir, cfg_dir)
    }

    #[test]
    fn preview_and_import_lutris_games() {
        let root = tmp_dir("import");
        let hub_root = root.join("hub");
        let paths = HubPaths::with_root(&hub_root);
        init::ensure_layout(&paths).unwrap();
        let (data_dir, cfg_dir) = setup_fixture(&root);

        let preview = preview_import(&paths, &data_dir, Some(&cfg_dir)).unwrap();
        // Uninstalled game (id 5) must be excluded.
        assert_eq!(preview.games.len(), 6);

        let cp = preview.games.iter().find(|g| g.id == 1).unwrap();
        assert_eq!(cp.resolved_type, "umu");
        assert_eq!(cp.exec, "/games/cyberpunk/bin/x64/Cyberpunk2077.exe");
        assert_eq!(cp.working_dir, "/games/cyberpunk");
        assert_eq!(cp.category, "RPG");
        assert_eq!(cp.playtime_seconds, 45000);
        assert!(cp.icon_path.is_some());

        let hidden = preview.games.iter().find(|g| g.id == 6).unwrap();
        assert!(hidden.hidden);

        let dolphin = preview.games.iter().find(|g| g.id == 7).unwrap();
        assert!(!dolphin.supported);
        assert_eq!(dolphin.resolved_type, "unsupported");

        let opts = LutrisImportOptions {
            data_dir: data_dir.to_string_lossy().into_owned(),
            config_dir: Some(cfg_dir.to_string_lossy().into_owned()),
            selected_ids: vec![],
            overwrite: false,
            include_hidden: false,
            include_steam: false,
            import_icons: true,
            import_playtime: true,
            register_prefixes: true,
            generate_files: false,
        };
        let report = import_lutris(&paths, &opts, &SilentReporter).unwrap();
        assert_eq!(report.imported, 4);
        assert_eq!(report.skipped, 2); // hidden + unsupported dolphin
        assert_eq!(report.icons_copied, 1);
        assert_eq!(report.prefixes_added, 2);
        assert_eq!(report.runners_added, 2);

        let launchers = store::load_launchers(&paths).unwrap();
        assert_eq!(launchers.len(), 4);

        let cp_l = launchers.iter().find(|l| l.name == "Cyberpunk 2077").unwrap();
        assert_eq!(cp_l.info.kind, "umu");
        assert_eq!(cp_l.info.working_dir.as_deref(), Some("/games/cyberpunk"));
        assert_eq!(cp_l.info.store.as_deref(), Some("gog"));
        assert_eq!(cp_l.info.game_id.as_deref(), Some("1423049311"));
        assert_eq!(cp_l.info.pre_launch.as_deref(), Some("echo before"));
        assert_eq!(cp_l.info.post_launch.as_deref(), Some("echo after"));
        assert!(cp_l.enabled("Enable gamemode"));
        assert!(cp_l.enabled("Enable MangoHud"));
        assert_eq!(cp_l.setting("Add arguments"), Some("--launcher-skip"));
        let vars = cp_l.setting("Add variables or commands").unwrap();
        assert!(vars.contains("GLOBAL_VAR=1"));
        assert!(vars.contains("DXVK_HUD=fps"));
        assert!(vars.contains("WINEDLLOVERRIDES=\"dinput8=n,b\""));

        let classic_l = launchers.iter().find(|l| l.name == "Classic RPG").unwrap();
        assert_eq!(classic_l.info.kind, "wine");
        assert!(classic_l.info.runner.as_deref().unwrap().ends_with("wine-ge-8-26/bin/wine"));
        assert!(classic_l
            .setting("Add variables or commands")
            .unwrap()
            .contains("WINEESYNC=0"));

        let celeste_l = launchers.iter().find(|l| l.name == "Celeste").unwrap();
        assert_eq!(celeste_l.info.kind, "linux");
        assert_eq!(celeste_l.info.working_dir.as_deref(), Some("/games/celeste"));

        let chrono_l = launchers.iter().find(|l| l.name == "Chrono Trigger").unwrap();
        assert_eq!(chrono_l.info.kind, "retroarch");
        assert!(chrono_l.info.core.as_deref().unwrap().ends_with("snes9x_libretro.so"));
        assert_eq!(
            chrono_l.info.rom.as_deref(),
            Some("/roms/snes/ChronoTrigger.sfc")
        );

        let app_cfg = store::load_app_config(&paths).unwrap();
        assert_eq!(app_cfg.playtime_for("Cyberpunk 2077"), 45000);
        assert_eq!(app_cfg.playtime_for("Classic RPG"), 7200);
        assert_eq!(app_cfg.playtime_for("Chrono Trigger"), 18900);

        let _ = fs::remove_dir_all(&root);
    }
}
