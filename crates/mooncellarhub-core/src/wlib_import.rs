//! Read-only importer for wLib (`wlib.db`, `covers/`, `data-location.json`).
//!
//! Supports Flatpak (`~/.var/app/io.github.kirin_3.wLib/...`), native XDG
//! (`~/.local/share/wLib` / `$XDG_DATA_HOME/wLib`), relocated data folders via
//! `data-location.json`, `WLIB_DATA_DIR`, and custom paths. Never modifies wLib files.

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
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WlibSource {
    pub kind: String,
    pub label: String,
    pub data_dir: String,
    pub games_count: usize,
    pub installed_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WlibGamePreview {
    pub id: i64,
    pub title: String,
    pub developer: String,
    pub engine: String,
    pub launch_mode: String,
    pub resolved_type: String,
    pub supported: bool,
    pub exec: String,
    pub prefix: String,
    pub runner: String,
    pub playtime_seconds: u64,
    pub cover_path: Option<String>,
    pub already_exists: bool,
    pub sandbox_enabled: bool,
    pub block_network: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WlibImportPreview {
    pub data_dir: String,
    pub default_runner: String,
    pub default_prefix: String,
    pub games: Vec<WlibGamePreview>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WlibImportOptions {
    pub data_dir: String,
    /// When non-empty, only games whose wLib DB `id` is in this list are imported.
    #[serde(default)]
    pub selected_ids: Vec<i64>,
    #[serde(default)]
    pub overwrite: bool,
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

#[derive(Debug, Clone, Default, Deserialize)]
struct RawWlibDbDump {
    #[serde(default)]
    settings: BTreeMap<String, String>,
    #[serde(default)]
    games: Vec<RawWlibGame>,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct RawWlibGame {
    id: i64,
    #[serde(default)]
    title: String,
    #[serde(default)]
    developer: String,
    #[serde(default)]
    engine: String,
    #[serde(default)]
    exe_path: String,
    #[serde(default)]
    launch_mode: String,
    #[serde(default)]
    default_launch_mode: String,
    #[serde(default)]
    custom_prefix: String,
    #[serde(default)]
    proton_version: String,
    #[serde(default)]
    command_line_args: String,
    #[serde(default)]
    pre_launch_command: String,
    #[serde(default)]
    post_exit_command: String,
    #[serde(default)]
    run_japanese_locale: bool,
    #[serde(default)]
    run_wayland: bool,
    #[serde(default)]
    gamemode: String,
    #[serde(default)]
    mangohud: String,
    #[serde(default)]
    gamescope: String,
    #[serde(default)]
    sandbox_enabled: bool,
    #[serde(default)]
    block_network: bool,
    #[serde(default)]
    playtime_seconds: i64,
    #[serde(default)]
    cover_local: String,
    #[serde(default)]
    cover_cache: String,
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

fn read_data_location_choice(base_dir: &Path) -> Option<PathBuf> {
    let choice_file = base_dir.join("data-location.json");
    let raw = fs::read_to_string(&choice_file).ok()?;
    let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let chosen = val
        .get("path")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    let p = PathBuf::from(chosen);
    if p.join("wlib.db").is_file() {
        Some(p)
    } else {
        None
    }
}

/// Resolves a user-supplied path (`wlib.db`, data folder, or Flatpak root) to the wLib data directory.
pub fn resolve_data_dir(input: &Path, home: &Path) -> PathBuf {
    let expanded = PathBuf::from(expand_tilde(&input.to_string_lossy(), home));
    if expanded.file_name().and_then(|n| n.to_str()) == Some("wlib.db") {
        return expanded.parent().unwrap_or(&expanded).to_path_buf();
    }
    if let Some(chosen) = read_data_location_choice(&expanded) {
        return chosen;
    }
    if expanded.join("wlib.db").is_file() {
        return expanded;
    }
    let flatpak_nested = expanded.join("data/wLib");
    if let Some(chosen) = read_data_location_choice(&flatpak_nested) {
        return chosen;
    }
    if flatpak_nested.join("wlib.db").is_file() {
        return flatpak_nested;
    }
    expanded
}

const SQLITE_READ_SCRIPT: &str = r#"
import json, sqlite3, sys
from pathlib import Path

db_path = Path(sys.argv[1]).resolve()
uri = db_path.as_uri() + "?mode=ro"
conn = sqlite3.connect(uri, uri=True)
conn.row_factory = sqlite3.Row

settings = {}
try:
    for row in conn.execute("SELECT key, value FROM settings"):
        settings[str(row["key"])] = str(row["value"] or "")
except sqlite3.Error:
    pass

cols = set()
try:
    for row in conn.execute("PRAGMA table_info(games)"):
        cols.add(str(row[1]))
except sqlite3.Error:
    pass

wanted = [
    ("id", "int"),
    ("title", "str"),
    ("developer", "str"),
    ("engine", "str"),
    ("exe_path", "str"),
    ("launch_mode", "str"),
    ("default_launch_mode", "str"),
    ("custom_prefix", "str"),
    ("proton_version", "str"),
    ("command_line_args", "str"),
    ("pre_launch_command", "str"),
    ("post_exit_command", "str"),
    ("run_japanese_locale", "bool"),
    ("run_wayland", "bool"),
    ("gamemode", "str"),
    ("mangohud", "str"),
    ("gamescope", "str"),
    ("sandbox_enabled", "bool"),
    ("block_network", "bool"),
    ("playtime_seconds", "int"),
    ("cover_local", "str"),
    ("cover_cache", "str"),
]

present = [name for name, _ in wanted if name in cols]
games = []
if "id" in present and "title" in present:
    sql = "SELECT " + ", ".join(present) + " FROM games ORDER BY id ASC"
    for row in conn.execute(sql):
        item = {}
        for name, kind in wanted:
            val = row[name] if name in present else None
            if kind == "int":
                try:
                    item[name] = int(val) if val is not None and str(val) != "" else 0
                except (TypeError, ValueError):
                    item[name] = 0
            elif kind == "bool":
                if isinstance(val, bool):
                    item[name] = val
                elif isinstance(val, (int, float)):
                    item[name] = val != 0
                else:
                    item[name] = str(val or "").strip().lower() in ("1", "true", "yes", "on")
            else:
                item[name] = str(val or "")
        games.append(item)

conn.close()
print(json.dumps({"settings": settings, "games": games}))
"#;

fn read_wlib_db(data_dir: &Path) -> Result<RawWlibDbDump> {
    let db_path = data_dir.join("wlib.db");
    if !db_path.is_file() {
        bail!("wlib.db not found in {}", data_dir.display());
    }

    let mut cmd = Command::new("python3");
    cmd.args(["-c", SQLITE_READ_SCRIPT])
        .arg(&db_path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    shell::clean_host_command(&mut cmd);

    let out = cmd
        .output()
        .with_context(|| format!("Cannot run python3 to read {}", db_path.display()))?;
    if !out.status.success() {
        bail!(
            "Failed to read {}: {}",
            db_path.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }

    let dump: RawWlibDbDump = serde_json::from_slice(&out.stdout)
        .with_context(|| format!("Invalid JSON while reading {}", db_path.display()))?;
    Ok(dump)
}

fn resolve_cover_file(data_dir: &Path, game: &RawWlibGame) -> Option<PathBuf> {
    let local = game.cover_local.trim();
    if !local.is_empty() && !local.contains(['/', '\\']) {
        let p = data_dir.join("covers").join(local);
        if p.is_file() {
            return Some(p);
        }
    }
    let cached = game.cover_cache.trim();
    if !cached.is_empty() && !cached.contains(['/', '\\']) {
        let p = data_dir.join("covers/cache").join(cached);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn is_windows_exe(path: &str) -> bool {
    let lower = path.trim().to_ascii_lowercase();
    lower.ends_with(".exe") || lower.ends_with(".bat") || lower.ends_with(".msi")
}

fn is_web_game(path: &str) -> bool {
    let lower = path.trim().to_ascii_lowercase();
    lower.ends_with(".html") || lower.ends_with(".htm")
}

fn effective_launch_mode(game: &RawWlibGame) -> String {
    let dm = game.default_launch_mode.trim().to_ascii_lowercase();
    if !dm.is_empty() {
        return dm;
    }
    let lm = game.launch_mode.trim().to_ascii_lowercase();
    if lm.is_empty() {
        "auto".to_string()
    } else {
        lm
    }
}

fn classify_launcher_type(
    game: &RawWlibGame,
    effective_runner: &str,
    has_umu: bool,
) -> (String, bool) {
    let mode = effective_launch_mode(game);
    let exec = game.exe_path.trim();
    if exec.is_empty() || is_web_game(exec) {
        return ("unsupported".to_string(), false);
    }

    match mode.as_str() {
        "native" => ("linux".to_string(), true),
        "wine_proton" => {
            let kind = if has_umu || effective_runner.to_ascii_lowercase().contains("proton") {
                "umu"
            } else {
                "wine"
            };
            (kind.to_string(), true)
        }
        "rpgmaker_linux" => ("linux".to_string(), true),
        "custom" => ("linux".to_string(), true),
        _ => {
            if is_windows_exe(exec) {
                let kind = if has_umu || effective_runner.to_ascii_lowercase().contains("proton") {
                    "umu"
                } else {
                    "wine"
                };
                (kind.to_string(), true)
            } else {
                ("linux".to_string(), true)
            }
        }
    }
}

fn setting_bool(settings: &BTreeMap<String, String>, key: &str) -> bool {
    settings
        .get(key)
        .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on"))
        .unwrap_or(false)
}

fn resolve_tool_override(per_game: &str, settings: &BTreeMap<String, String>, key: &str) -> bool {
    match per_game.trim().to_ascii_lowercase().as_str() {
        "on" | "true" | "1" => true,
        "off" | "false" | "0" => false,
        _ => setting_bool(settings, key),
    }
}

fn sanitize_name(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| match c {
            '/' | '\\' | '\0' | '\r' | '\n' => ' ',
            _ => c,
        })
        .collect();
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Auto-detects installed wLib data directories on this machine (Flatpak, XDG, `WLIB_DATA_DIR`).
pub fn detect_sources(paths: &HubPaths) -> Vec<WlibSource> {
    let home = paths.home();
    let mut candidates: Vec<(String, String, PathBuf)> = Vec::new();

    if let Ok(env_dir) = std::env::var("WLIB_DATA_DIR") {
        let trimmed = env_dir.trim();
        if !trimmed.is_empty() {
            candidates.push((
                "env".to_string(),
                "wLib (WLIB_DATA_DIR)".to_string(),
                resolve_data_dir(Path::new(trimmed), home),
            ));
        }
    }

    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        let p = PathBuf::from(xdg).join("wLib");
        candidates.push((
            "native".to_string(),
            "wLib (XDG)".to_string(),
            resolve_data_dir(&p, home),
        ));
    }

    candidates.push((
        "native".to_string(),
        "wLib (Native / AppImage)".to_string(),
        resolve_data_dir(&home.join(".local/share/wLib"), home),
    ));

    candidates.push((
        "flatpak".to_string(),
        "wLib (Flatpak)".to_string(),
        resolve_data_dir(
            &home.join(".var/app/io.github.kirin_3.wLib/data/wLib"),
            home,
        ),
    ));

    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut found = Vec::new();

    for (kind, label, dir) in candidates {
        if !dir.join("wlib.db").is_file() {
            continue;
        }
        let canon = fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
        if !seen.insert(canon) {
            continue;
        }
        if let Ok(dump) = read_wlib_db(&dir) {
            let installed_count = dump
                .games
                .iter()
                .filter(|g| !g.exe_path.trim().is_empty())
                .count();
            found.push(WlibSource {
                kind,
                label,
                data_dir: dir.to_string_lossy().into_owned(),
                games_count: dump.games.len(),
                installed_count,
            });
        }
    }

    found
}

/// Scans a wLib installation and returns a preview of installed games ready to import.
pub fn preview_import(paths: &HubPaths, input_dir: &Path) -> Result<WlibImportPreview> {
    let data_dir = resolve_data_dir(input_dir, paths.home());
    let dump = read_wlib_db(&data_dir)?;
    let has_umu = umu::status(paths).installed;

    let default_runner = dump
        .settings
        .get("proton_path")
        .or_else(|| dump.settings.get("default_proton"))
        .cloned()
        .unwrap_or_default();
    let default_prefix = dump
        .settings
        .get("default_prefix")
        .or_else(|| dump.settings.get("wine_prefix"))
        .cloned()
        .unwrap_or_default();

    let existing: HashSet<String> = store::load_launchers(paths)
        .unwrap_or_default()
        .into_iter()
        .map(|l| l.name.to_ascii_lowercase())
        .collect();

    let mut games = Vec::new();
    for g in &dump.games {
        // Skip wishlist / uninstalled entries without an executable path.
        if g.exe_path.trim().is_empty() {
            continue;
        }
        let title = sanitize_name(&g.title);
        if title.is_empty() {
            continue;
        }
        let runner = if g.proton_version.trim().is_empty() {
            default_runner.clone()
        } else {
            g.proton_version.trim().to_string()
        };
        let prefix = if g.custom_prefix.trim().is_empty() {
            default_prefix.clone()
        } else {
            g.custom_prefix.trim().to_string()
        };
        let (resolved_type, supported) = classify_launcher_type(g, &runner, has_umu);
        let cover_path = resolve_cover_file(&data_dir, g).map(|p| p.to_string_lossy().into_owned());
        let already_exists = existing.contains(&title.to_ascii_lowercase());

        games.push(WlibGamePreview {
            id: g.id,
            title,
            developer: g.developer.trim().to_string(),
            engine: g.engine.trim().to_string(),
            launch_mode: effective_launch_mode(g),
            resolved_type,
            supported,
            exec: g.exe_path.trim().to_string(),
            prefix,
            runner,
            playtime_seconds: g.playtime_seconds.max(0) as u64,
            cover_path,
            already_exists,
            sandbox_enabled: g.sandbox_enabled,
            block_network: g.block_network,
        });
    }

    Ok(WlibImportPreview {
        data_dir: data_dir.to_string_lossy().into_owned(),
        default_runner,
        default_prefix,
        games,
    })
}

/// Imports selected installed games, covers, prefixes, and playtime from wLib into MoonCellarHub.
pub fn import_wlib(
    paths: &HubPaths,
    options: &WlibImportOptions,
    reporter: &dyn Reporter,
) -> Result<ImportReport> {
    let data_dir = resolve_data_dir(Path::new(&options.data_dir), paths.home());
    let dump = read_wlib_db(&data_dir)?;
    let has_umu = umu::status(paths).installed;

    let default_runner = dump
        .settings
        .get("proton_path")
        .or_else(|| dump.settings.get("default_proton"))
        .cloned()
        .unwrap_or_default();
    let default_prefix = dump
        .settings
        .get("default_prefix")
        .or_else(|| dump.settings.get("wine_prefix"))
        .cloned()
        .unwrap_or_default();

    let selected_set: HashSet<i64> = options.selected_ids.iter().copied().collect();
    let mut launchers = store::load_launchers(paths)?;
    let mut prefixes = store::load_prefixes(paths)?;
    let mut app_config = store::load_app_config(paths).unwrap_or_default();
    let mut playtime_dirty = false;
    let mut prefixes_dirty = false;
    let mut touched_names: Vec<String> = Vec::new();
    let mut report = ImportReport::default();

    let total = dump.games.len().max(1);
    for (idx, g) in dump.games.iter().enumerate() {
        reporter.progress(idx as f32 / total as f32, &format!("Importing {}...", g.title));

        if g.exe_path.trim().is_empty() {
            continue;
        }
        if !selected_set.is_empty() && !selected_set.contains(&g.id) {
            continue;
        }

        let name = sanitize_name(&g.title);
        if name.is_empty() {
            report.skipped += 1;
            continue;
        }

        let runner = if g.proton_version.trim().is_empty() {
            default_runner.clone()
        } else {
            g.proton_version.trim().to_string()
        };
        let prefix = if g.custom_prefix.trim().is_empty() {
            default_prefix.clone()
        } else {
            g.custom_prefix.trim().to_string()
        };

        let (resolved_type, supported) = classify_launcher_type(g, &runner, has_umu);
        if !supported {
            report.skipped += 1;
            report.warnings.push(format!(
                "Skipped '{}': unsupported target ({})",
                name,
                g.exe_path.trim()
            ));
            continue;
        }

        let existing_idx = launchers
            .iter()
            .position(|l| l.name.eq_ignore_ascii_case(&name));
        if existing_idx.is_some() && !options.overwrite {
            report.skipped += 1;
            continue;
        }

        if g.sandbox_enabled || g.block_network {
            report.warnings.push(format!(
                "'{}': wLib sandbox/no-network flags are not enforced by MoonCellarHub",
                name
            ));
        }

        let mut info = LauncherInfo::new(&resolved_type);
        info.exec = Some(g.exe_path.trim().to_string());
        if matches!(resolved_type.as_str(), "umu" | "proton" | "wine") {
            if !prefix.is_empty() {
                info.prefix = Some(prefix.clone());
                if options.register_prefixes {
                    let list = prefixes.list_mut(&resolved_type);
                    if !list.iter().any(|p| p.path == prefix) {
                        list.push(NamedPath {
                            name: format!("wLib: {}", name),
                            path: prefix.clone(),
                        });
                        prefixes_dirty = true;
                        report.prefixes_added += 1;
                    }
                }
            }
            if !runner.is_empty() {
                info.runner = Some(runner.clone());
            }
        }
        if !g.pre_launch_command.trim().is_empty() {
            info.pre_launch = Some(g.pre_launch_command.trim().to_string());
        }
        if !g.post_exit_command.trim().is_empty() {
            info.post_launch = Some(g.post_exit_command.trim().to_string());
        }

        let mut settings: Vec<LauncherSetting> = Vec::new();
        if resolve_tool_override(&g.mangohud, &dump.settings, "mangohud") {
            settings.push(LauncherSetting {
                name: "Enable MangoHud".to_string(),
                value: "mangohud".to_string(),
            });
        }
        if resolve_tool_override(&g.gamemode, &dump.settings, "gamemode") {
            settings.push(LauncherSetting {
                name: "Enable gamemode".to_string(),
                value: "gamemoderun".to_string(),
            });
        }
        if g.run_wayland {
            settings.push(LauncherSetting {
                name: "Enable Wayland".to_string(),
                value: "PROTON_ENABLE_WAYLAND=1".to_string(),
            });
        }
        let mut extra_vars: Vec<String> = Vec::new();
        if g.run_japanese_locale {
            extra_vars.push("LC_ALL=ja_JP.UTF-8".to_string());
        }
        if resolve_tool_override(&g.gamescope, &dump.settings, "gamescope") {
            extra_vars.push("gamescope --".to_string());
        }
        if !extra_vars.is_empty() {
            settings.push(LauncherSetting {
                name: "Add variables or commands".to_string(),
                value: extra_vars.join(" "),
            });
        }
        if !g.command_line_args.trim().is_empty() {
            if effective_launch_mode(g) == "custom" {
                report.warnings.push(format!(
                    "'{}': wLib custom launch command imported into arguments — verify before launching",
                    name
                ));
            }
            settings.push(LauncherSetting {
                name: "Add arguments".to_string(),
                value: g.command_line_args.trim().to_string(),
            });
        }

        let launcher = Launcher {
            name: name.clone(),
            info,
            settings,
        };

        if let Some(pos) = existing_idx {
            launchers[pos] = launcher;
            report.updated += 1;
        } else {
            launchers.push(launcher);
            report.imported += 1;
        }
        touched_names.push(name.clone());

        if options.import_playtime && g.playtime_seconds > 0 {
            let secs = g.playtime_seconds as u64;
            if options.overwrite || app_config.playtime_for(&name) == 0 {
                app_config.launcher_playtime.insert(name.clone(), secs);
                playtime_dirty = true;
            }
        }

        if options.import_icons {
            if let Some(cover_src) = resolve_cover_file(&data_dir, g) {
                let ext = cover_src
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.to_ascii_lowercase())
                    .filter(|e| launcher_ops::ICON_EXTENSIONS.contains(&e.as_str()));
                if let Some(ext) = ext {
                    if options.overwrite || launcher_ops::find_icon(paths, &name).is_none() {
                        launcher_ops::remove_icons_for(paths, &name);
                        let dest = paths.icons().join(format!("{}.{}", name, ext));
                        let _ = fs::create_dir_all(paths.icons());
                        if fs::copy(&cover_src, &dest).is_ok() {
                            report.icons_copied += 1;
                        }
                    }
                }
            }
        }
    }

    store::sort_launchers(&mut launchers);
    store::save_launchers(paths, &launchers)?;
    if prefixes_dirty {
        store::save_prefixes(paths, &prefixes)?;
    }
    if playtime_dirty {
        store::save_app_config(paths, &app_config)?;
    }

    if options.generate_files && !touched_names.is_empty() {
        let icons = IconFetcher::new();
        for lname in &touched_names {
            if let Some(launcher) = launchers.iter().find(|l| &l.name == lname) {
                if let Err(err) =
                    launcher_ops::generate(paths, launcher, GenerateKind::All, &icons, reporter)
                {
                    report
                        .warnings
                        .push(format!("Generate failed for '{}': {}", lname, err));
                }
            }
        }
        launcher_ops::update_desktop_database(paths);
    }

    reporter.progress(
        1.0,
        &format!(
            "wLib import: {} imported, {} updated, {} skipped",
            report.imported, report.updated, report.skipped
        ),
    );
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SilentReporter;

    fn tmp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mooncellarhub-wlib-test-{}-{}",
            tag,
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn preview_and_import_wlib_games() {
        let root = tmp_dir("import");
        let hub_root = root.join("hub");
        let wlib_dir = root.join("wLib");
        fs::create_dir_all(wlib_dir.join("covers")).unwrap();
        fs::write(wlib_dir.join("covers/cover1.png"), b"\x89PNG\r\n\x1a\n").unwrap();

        let sql = r#"
            CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
            CREATE TABLE games (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                title TEXT NOT NULL,
                developer TEXT DEFAULT '',
                engine TEXT DEFAULT '',
                exe_path TEXT NOT NULL,
                launch_mode TEXT DEFAULT 'auto',
                custom_prefix TEXT DEFAULT '',
                proton_version TEXT DEFAULT '',
                command_line_args TEXT DEFAULT '',
                pre_launch_command TEXT DEFAULT '',
                post_exit_command TEXT DEFAULT '',
                run_japanese_locale INTEGER DEFAULT 0,
                run_wayland INTEGER DEFAULT 0,
                gamemode TEXT DEFAULT 'default',
                mangohud TEXT DEFAULT 'default',
                gamescope TEXT DEFAULT 'default',
                sandbox_enabled INTEGER DEFAULT 0,
                block_network INTEGER DEFAULT 0,
                playtime_seconds INTEGER DEFAULT 0,
                cover_local TEXT DEFAULT '',
                cover_cache TEXT DEFAULT ''
            );
            INSERT INTO settings VALUES ('proton_path', 'GE-Proton9-20'), ('default_prefix', '/prefixes/wlib-default'), ('mangohud', 'true');
            INSERT INTO games (title, developer, engine, exe_path, launch_mode, command_line_args, pre_launch_command, run_japanese_locale, run_wayland, sandbox_enabled, playtime_seconds, cover_local)
            VALUES
                ('VN Game', 'CircleA', 'RPGM', '/games/vn/Game.exe', 'wine_proton', '--fullscreen', 'echo hi', 1, 1, 1, 7200, 'cover1.png'),
                ('Linux Novel', 'DevB', 'RenPy', '/games/ln/start.sh', 'native', '', '', 0, 0, 0, 1800, ''),
                ('Web Game', 'DevC', 'HTML', '/games/web/index.html', 'auto', '', '', 0, 0, 0, 0, ''),
                ('Wishlist Only', 'DevD', 'Unity', '', 'auto', '', '', 0, 0, 0, 0, '');
        "#;

        let status = Command::new("python3")
            .arg("-c")
            .arg("import sqlite3, sys; c = sqlite3.connect(sys.argv[1]); c.executescript(sys.argv[2]); c.commit(); c.close()")
            .arg(wlib_dir.join("wlib.db"))
            .arg(sql)
            .status()
            .unwrap();
        assert!(status.success());

        let paths = HubPaths::with_root(&hub_root);
        crate::init::ensure_layout(&paths).unwrap();

        let preview = preview_import(&paths, &wlib_dir).unwrap();
        // Wishlist game (empty exe_path) is excluded.
        assert_eq!(preview.games.len(), 3);
        let vn = preview.games.iter().find(|g| g.title == "VN Game").unwrap();
        assert_eq!(vn.resolved_type, "umu");
        assert!(vn.supported);
        assert!(vn.cover_path.is_some());
        assert_eq!(vn.playtime_seconds, 7200);

        let web = preview.games.iter().find(|g| g.title == "Web Game").unwrap();
        assert!(!web.supported);

        let report = import_wlib(
            &paths,
            &WlibImportOptions {
                data_dir: wlib_dir.to_string_lossy().into_owned(),
                selected_ids: vec![],
                overwrite: false,
                import_icons: true,
                import_playtime: true,
                register_prefixes: true,
                generate_files: false,
            },
            &SilentReporter,
        )
        .unwrap();

        assert_eq!(report.imported, 2);
        assert_eq!(report.skipped, 1);
        assert_eq!(report.icons_copied, 1);
        assert_eq!(report.prefixes_added, 1);
        assert!(report.warnings.iter().any(|w| w.contains("sandbox")));

        let launchers = store::load_launchers(&paths).unwrap();
        let vn_l = launchers.iter().find(|l| l.name == "VN Game").unwrap();
        assert_eq!(vn_l.info.kind, "umu");
        assert_eq!(vn_l.info.pre_launch.as_deref(), Some("echo hi"));
        assert!(vn_l.enabled("Enable MangoHud"));
        assert!(vn_l.enabled("Enable Wayland"));
        assert_eq!(
            vn_l.setting("Add variables or commands"),
            Some("LC_ALL=ja_JP.UTF-8")
        );
        assert_eq!(vn_l.setting("Add arguments"), Some("--fullscreen"));

        let app_cfg = store::load_app_config(&paths).unwrap();
        assert_eq!(app_cfg.playtime_for("VN Game"), 7200);
        assert_eq!(app_cfg.playtime_for("Linux Novel"), 1800);

        let _ = fs::remove_dir_all(&root);
    }
}
