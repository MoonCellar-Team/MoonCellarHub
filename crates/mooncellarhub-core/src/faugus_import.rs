//! Read-only importer for Faugus Launcher (`games.json`, `config.json`, `envar.json`, icons).
//!
//! Supports both Flatpak (`~/.var/app/io.github.Faugus.faugus-launcher/...`) and
//! native XDG (`~/.local/share/faugus-launcher` / `~/.config/faugus-launcher`)
//! installations as well as custom directory paths. Never modifies Faugus files.

use crate::launcher_ops::{self, GenerateKind};
use crate::model::{Launcher, LauncherInfo, LauncherSetting, NamedPath};
use crate::paths::HubPaths;
use crate::sgdb::IconFetcher;
use crate::store;
use crate::umu;
use crate::Reporter;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FaugusSource {
    pub kind: String,
    pub label: String,
    pub data_dir: String,
    pub config_dir: Option<String>,
    pub games_count: usize,
    pub default_runner: Option<String>,
    pub default_prefix: Option<String>,
    pub has_umu_run: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FaugusGamePreview {
    pub gameid: String,
    pub title: String,
    pub runner: String,
    pub resolved_type: String,
    pub exec: String,
    pub prefix: String,
    pub category: String,
    pub hidden: bool,
    pub is_steam: bool,
    pub icon_path: Option<String>,
    pub already_exists: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FaugusImportPreview {
    pub data_dir: String,
    pub config_dir: Option<String>,
    pub default_runner: String,
    pub default_prefix: String,
    pub games: Vec<FaugusGamePreview>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FaugusImportOptions {
    pub data_dir: String,
    #[serde(default)]
    pub config_dir: Option<String>,
    /// When non-empty, only games whose `gameid` is in this list are imported.
    #[serde(default)]
    pub selected_gameids: Vec<String>,
    #[serde(default)]
    pub overwrite: bool,
    #[serde(default)]
    pub include_hidden: bool,
    #[serde(default)]
    pub include_steam: bool,
    #[serde(default = "default_true")]
    pub import_icons: bool,
    #[serde(default = "default_true")]
    pub register_prefixes: bool,
    #[serde(default)]
    pub generate_files: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub imported: usize,
    pub updated: usize,
    pub skipped: usize,
    pub prefixes_added: usize,
    pub runners_added: usize,
    pub icons_copied: usize,
    pub warnings: Vec<String>,
}

#[derive(Debug, Default)]
struct FaugusConfig {
    default_runner: String,
    default_prefix: String,
    wayland: bool,
    wow64: bool,
    lossless_location: String,
    global_env: Vec<String>,
}

#[derive(Debug, Default)]
struct FaugusGame {
    gameid: String,
    title: String,
    path: String,
    prefix: String,
    launch_arguments: String,
    game_arguments: String,
    mangohud: bool,
    gamemode: bool,
    sdl_enabled: bool,
    runner: String,
    addapp_enabled: bool,
    addapp_bat: String,
    icon: String,
    cover: String,
    lossless_enabled: bool,
    lossless_multiplier: String,
    lossless_flow: String,
    lossless_performance: bool,
    lossless_hdr: bool,
    lossless_present: String,
    hidden: bool,
    category: String,
    pre_launch: String,
    post_launch: String,
    disable_umu: bool,
    runtime: String,
}

fn val_bool(v: &serde_json::Value) -> bool {
    match v {
        serde_json::Value::Bool(b) => *b,
        serde_json::Value::Number(n) => n.as_i64().map(|x| x != 0).unwrap_or(false),
        serde_json::Value::String(s) => {
            let t = s.trim().to_lowercase();
            matches!(t.as_str(), "true" | "1" | "yes" | "on" | "addapp_enabled")
        }
        _ => false,
    }
}

fn val_str(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.trim().to_string(),
        serde_json::Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

fn parse_game(obj: &serde_json::Value) -> Option<FaugusGame> {
    if !obj.is_object() {
        return None;
    }
    let gameid = val_str(&obj["gameid"]);
    let title = val_str(&obj["title"]);
    if gameid.is_empty() && title.is_empty() {
        return None;
    }
    let resolved_title = if title.is_empty() {
        gameid.clone()
    } else {
        title
    };
    let resolved_id = if gameid.is_empty() {
        slugify(&resolved_title)
    } else {
        gameid
    };

    Some(FaugusGame {
        gameid: resolved_id,
        title: resolved_title,
        path: val_str(&obj["path"]),
        prefix: val_str(&obj["prefix"]),
        launch_arguments: val_str(&obj["launch_arguments"]),
        game_arguments: val_str(&obj["game_arguments"]),
        mangohud: val_bool(&obj["mangohud"]),
        gamemode: val_bool(&obj["gamemode"]),
        sdl_enabled: val_bool(&obj["sdl_enabled"]),
        runner: val_str(&obj["runner"]),
        addapp_enabled: val_bool(&obj["addapp_enabled"]),
        addapp_bat: val_str(&obj["addapp_bat"]),
        icon: val_str(&obj["icon"]),
        cover: val_str(&obj["cover"]),
        lossless_enabled: val_bool(&obj["lossless_enabled"]),
        lossless_multiplier: val_str(&obj["lossless_multiplier"]),
        lossless_flow: val_str(&obj["lossless_flow"]),
        lossless_performance: val_bool(&obj["lossless_performance"]),
        lossless_hdr: val_bool(&obj["lossless_hdr"]),
        lossless_present: val_str(&obj["lossless_present"]),
        hidden: val_bool(&obj["hidden"]),
        category: val_str(&obj["category"]),
        pre_launch: val_str(&obj["pre_launch"]),
        post_launch: val_str(&obj["post_launch"]),
        disable_umu: val_bool(&obj["disable_umu"]),
        runtime: val_str(&obj["runtime"]),
    })
}

fn slugify(text: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    out.trim_end_matches('-').to_string()
}

fn load_config(paths: &HubPaths, config_dir: Option<&Path>) -> FaugusConfig {
    let mut cfg = FaugusConfig {
        default_runner: "Proton-CachyOS Latest".to_string(),
        default_prefix: paths.home().join("Faugus").to_string_lossy().into_owned(),
        ..Default::default()
    };
    let Some(dir) = config_dir else {
        return cfg;
    };
    if let Ok(raw) = fs::read_to_string(dir.join("config.json")) {
        if let Ok(json) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(r) = json.get("default-runner").map(val_str).filter(|s| !s.is_empty()) {
                cfg.default_runner = r;
            }
            if let Some(p) = json.get("default-prefix").map(val_str).filter(|s| !s.is_empty()) {
                cfg.default_prefix = expand_tilde(&p, paths.home());
            }
            cfg.wayland = json
                .get("wayland-driver")
                .or_else(|| json.get("wayland"))
                .map(val_bool)
                .unwrap_or(false);
            cfg.wow64 = json
                .get("wow64-enabled")
                .or_else(|| json.get("wow64"))
                .map(val_bool)
                .unwrap_or(false);
            if let Some(loc) = json
                .get("lossless-location")
                .map(val_str)
                .filter(|s| !s.is_empty())
            {
                cfg.lossless_location = expand_tilde(&loc, paths.home());
            }
        }
    }
    if let Ok(raw) = fs::read_to_string(dir.join("envar.json")) {
        if let Ok(list) = serde_json::from_str::<Vec<String>>(&raw) {
            cfg.global_env = list
                .into_iter()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
        }
    }
    cfg
}

fn expand_tilde(path: &str, home: &Path) -> String {
    if let Some(rest) = path.strip_prefix("~/") {
        home.join(rest).to_string_lossy().into_owned()
    } else if path == "~" {
        home.to_string_lossy().into_owned()
    } else {
        path.to_string()
    }
}

fn load_games(data_dir: &Path) -> Result<Vec<FaugusGame>> {
    let file = data_dir.join("games.json");
    if !file.is_file() {
        bail!("games.json not found in {}", data_dir.display());
    }
    let raw = fs::read_to_string(&file)
        .with_context(|| format!("cannot read {}", file.display()))?;
    if raw.trim().is_empty() {
        return Ok(Vec::new());
    }
    let json: serde_json::Value = serde_json::from_str(&raw)
        .with_context(|| format!("cannot parse {}", file.display()))?;
    let Some(arr) = json.as_array() else {
        bail!("{} does not contain a JSON array", file.display());
    };
    Ok(arr.iter().filter_map(parse_game).collect())
}

fn expand_path(path: &Path, home: &Path) -> PathBuf {
    PathBuf::from(expand_tilde(&path.to_string_lossy(), home))
}

fn resolve_data_and_config(
    input_dir: &Path,
    explicit_config: Option<&Path>,
    home: &Path,
) -> (PathBuf, Option<PathBuf>) {
    let expanded_input = expand_path(input_dir, home);
    // Allow user to point either at `.../data/faugus-launcher`, `.../games.json`,
    // or the Flatpak root `~/.var/app/io.github.Faugus.faugus-launcher`.
    let data_dir = if expanded_input.file_name().and_then(|n| n.to_str()) == Some("games.json") {
        expanded_input.parent().unwrap_or(&expanded_input).to_path_buf()
    } else if expanded_input.join("games.json").is_file() {
        expanded_input.clone()
    } else if expanded_input.join("data/faugus-launcher/games.json").is_file() {
        expanded_input.join("data/faugus-launcher")
    } else {
        expanded_input
    };

    if let Some(cfg) = explicit_config.map(|p| expand_path(p, home)).filter(|p| p.is_dir()) {
        return (data_dir, Some(cfg));
    }

    // Try sibling `config/faugus-launcher` (Flatpak layout)
    if let Some(parent_data) = data_dir.parent() {
        if let Some(app_root) = parent_data.parent() {
            let sibling_cfg = app_root.join("config/faugus-launcher");
            if sibling_cfg.is_dir() {
                return (data_dir, Some(sibling_cfg));
            }
        }
    }
    if data_dir.join("config.json").is_file() {
        return (data_dir.clone(), Some(data_dir));
    }
    (data_dir, None)
}

/// Auto-detects Flatpak and native XDG installations of Faugus Launcher.
pub fn detect_installations(paths: &HubPaths) -> Vec<FaugusSource> {
    if paths.is_sandboxed() {
        return Vec::new();
    }
    let mut found = Vec::new();
    let home = paths.home();

    let flatpak_data =
        home.join(".var/app/io.github.Faugus.faugus-launcher/data/faugus-launcher");
    let flatpak_cfg =
        home.join(".var/app/io.github.Faugus.faugus-launcher/config/faugus-launcher");
    if flatpak_data.join("games.json").is_file() {
        if let Some(src) = inspect_source(paths, "flatpak", "Faugus Launcher (Flatpak)", &flatpak_data, Some(&flatpak_cfg)) {
            found.push(src);
        }
    }

    let native_data = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/share"))
        .join("faugus-launcher");
    let native_cfg = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"))
        .join("faugus-launcher");
    if native_data.join("games.json").is_file() {
        let same_as_flatpak = found.iter().any(|existing| {
            fs::canonicalize(&existing.data_dir).ok() == fs::canonicalize(&native_data).ok()
        });
        if !same_as_flatpak {
            if let Some(src) = inspect_source(paths, "native", "Faugus Launcher (Native)", &native_data, Some(&native_cfg)) {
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
) -> Option<FaugusSource> {
    let games = load_games(data_dir).ok()?;
    let cfg_dir = config_dir.filter(|p| p.is_dir());
    let cfg = load_config(paths, cfg_dir);
    Some(FaugusSource {
        kind: kind.to_string(),
        label: label.to_string(),
        data_dir: data_dir.to_string_lossy().into_owned(),
        config_dir: cfg_dir.map(|p| p.to_string_lossy().into_owned()),
        games_count: games.len(),
        default_runner: Some(cfg.default_runner),
        default_prefix: Some(cfg.default_prefix),
        has_umu_run: data_dir.join("umu-run").is_file(),
    })
}

fn find_game_icon(data_dir: &Path, game: &FaugusGame, home: &Path) -> Option<PathBuf> {
    if !game.icon.is_empty() {
        let p = PathBuf::from(expand_tilde(&game.icon, home));
        if p.is_file() {
            return Some(p);
        }
    }
    let icons_dir = data_dir.join("icons");
    for ext in ["png", "ico", "svg", "jpg", "jpeg", "webp"] {
        let cand = icons_dir.join(format!("{}.{}", game.gameid, ext));
        if cand.is_file() {
            return Some(cand);
        }
    }
    if !game.cover.is_empty() {
        let p = PathBuf::from(expand_tilde(&game.cover, home));
        if p.is_file() {
            return Some(p);
        }
    }
    let cover_cand = data_dir.join("covers").join(format!("{}.png", game.gameid));
    if cover_cand.is_file() {
        return Some(cover_cand);
    }
    None
}

fn resolved_launcher_type(game: &FaugusGame) -> &'static str {
    if game.runner.eq_ignore_ascii_case("Steam") {
        "steam"
    } else if game.runner.eq_ignore_ascii_case("Linux-Native") {
        if game.disable_umu
            || game.runtime.is_empty()
            || game.runtime.eq_ignore_ascii_case("disable-runtime")
        {
            "linux"
        } else {
            "umu"
        }
    } else {
        "umu"
    }
}

/// Scans a Faugus directory and returns a preview of all importable games.
pub fn preview_import(
    paths: &HubPaths,
    data_dir: &Path,
    config_dir: Option<&Path>,
) -> Result<FaugusImportPreview> {
    let (data_dir, cfg_dir) = resolve_data_and_config(data_dir, config_dir, paths.home());
    let games = load_games(&data_dir)?;
    let cfg = load_config(paths, cfg_dir.as_deref());
    let existing: HashSet<String> = store::load_launchers(paths)
        .unwrap_or_default()
        .into_iter()
        .map(|l| l.name.to_lowercase())
        .collect();

    let previews = games
        .into_iter()
        .map(|g| {
            let rtype = resolved_launcher_type(&g);
            let is_steam = rtype == "steam";
            let exec = if g.addapp_enabled && !g.addapp_bat.is_empty() {
                expand_tilde(&g.addapp_bat, paths.home())
            } else {
                expand_tilde(&g.path, paths.home())
            };
            let prefix = if g.prefix.is_empty() && rtype == "umu" && !g.runner.eq_ignore_ascii_case("Linux-Native") {
                format!("{}/default", cfg.default_prefix.trim_end_matches('/'))
            } else {
                expand_tilde(&g.prefix, paths.home())
            };
            let icon_path = find_game_icon(&data_dir, &g, paths.home())
                .map(|p| p.to_string_lossy().into_owned());
            let already_exists = existing.contains(&g.title.to_lowercase());
            FaugusGamePreview {
                gameid: g.gameid,
                title: g.title,
                runner: if g.runner.is_empty() || g.runner.eq_ignore_ascii_case("Default") {
                    cfg.default_runner.clone()
                } else {
                    g.runner
                },
                resolved_type: rtype.to_string(),
                exec,
                prefix,
                category: if g.category.is_empty() {
                    "Game".to_string()
                } else {
                    g.category
                },
                hidden: g.hidden,
                is_steam,
                icon_path,
                already_exists,
            }
        })
        .collect();

    Ok(FaugusImportPreview {
        data_dir: data_dir.to_string_lossy().into_owned(),
        config_dir: cfg_dir.map(|p| p.to_string_lossy().into_owned()),
        default_runner: cfg.default_runner,
        default_prefix: cfg.default_prefix,
        games: previews,
    })
}

fn convert_game(paths: &HubPaths, cfg: &FaugusConfig, game: &FaugusGame) -> Launcher {
    let rtype = resolved_launcher_type(game);
    let category = if game.category.is_empty() {
        "Game".to_string()
    } else {
        game.category.clone()
    };
    let pre_launch = (!game.pre_launch.is_empty()).then(|| game.pre_launch.clone());
    let post_launch = (!game.post_launch.is_empty()).then(|| game.post_launch.clone());

    let mut settings: Vec<LauncherSetting> = Vec::new();
    let mut extra_vars: Vec<String> = Vec::new();

    if !cfg.global_env.is_empty() {
        extra_vars.extend(cfg.global_env.iter().cloned());
    }

    let normalized_launch_args = game
        .launch_arguments
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if !normalized_launch_args.is_empty() {
        extra_vars.push(normalized_launch_args.clone());
    }

    if game.lossless_enabled {
        extra_vars.push("LSFG_LEGACY=1".to_string());
        extra_vars.push("LSFGVK_ENV=1".to_string());
        if !game.lossless_multiplier.is_empty() {
            extra_vars.push(format!("LSFG_MULTIPLIER={}", game.lossless_multiplier));
            extra_vars.push(format!("LSFGVK_MULTIPLIER={}", game.lossless_multiplier));
        }
        if let Ok(flow) = game.lossless_flow.parse::<f64>() {
            let scaled = if flow > 1.0 { flow / 100.0 } else { flow };
            extra_vars.push(format!("LSFG_FLOW_SCALE={:.2}", scaled));
            extra_vars.push(format!("LSFGVK_FLOW_SCALE={:.2}", scaled));
        }
        if game.lossless_performance {
            extra_vars.push("LSFG_PERFORMANCE_MODE=1".to_string());
            extra_vars.push("LSFGVK_PERFORMANCE_MODE=1".to_string());
        }
        if game.lossless_hdr {
            extra_vars.push("LSFG_HDR_MODE=1".to_string());
        }
        if !game.lossless_present.is_empty() && game.lossless_present != "false" {
            extra_vars.push(format!(
                "LSFG_EXPERIMENTAL_PRESENT_MODE={}",
                game.lossless_present
            ));
        }
        if !cfg.lossless_location.is_empty() {
            extra_vars.push(format!("LSFG_DLL_PATH=\"{}\"", cfg.lossless_location));
            extra_vars.push(format!("LSFGVK_DLL_PATH=\"{}\"", cfg.lossless_location));
        }
    }

    if !extra_vars.is_empty() {
        settings.push(LauncherSetting {
            name: "Add variables or commands".to_string(),
            value: extra_vars.join(" "),
        });
    }
    if game.sdl_enabled {
        settings.push(LauncherSetting {
            name: "Prefer SDL".to_string(),
            value: "PROTON_PREFER_SDL=1".to_string(),
        });
    }

    let mut game_args = game.game_arguments.trim().to_string();

    let info = match rtype {
        "steam" => {
            let appid = game.path.trim();
            let steam_args = format!("-nobigpicture -nochatui -nofriendsui -silent -applaunch {}", appid);
            if game_args.is_empty() {
                game_args = steam_args;
            } else {
                game_args = format!("{} {}", steam_args, game_args);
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
            exec: Some(expand_tilde(&game.path, paths.home())),
            category: Some(category),
            pre_launch,
            post_launch,
            ..Default::default()
        },
        _ => {
            let is_linux_native = game.runner.eq_ignore_ascii_case("Linux-Native");
            let exec = if game.addapp_enabled && !game.addapp_bat.is_empty() {
                expand_tilde(&game.addapp_bat, paths.home())
            } else {
                expand_tilde(&game.path, paths.home())
            };
            if is_linux_native {
                LauncherInfo {
                    kind: "umu".to_string(),
                    exec: Some(exec),
                    category: Some(category),
                    game_id: Some(game.gameid.clone()),
                    runtime: Some(game.runtime.clone()),
                    pre_launch,
                    post_launch,
                    ..Default::default()
                }
            } else {
                let raw_runner =
                    if game.runner.is_empty() || game.runner.eq_ignore_ascii_case("Default") {
                        cfg.default_runner.as_str()
                    } else {
                        game.runner.as_str()
                    };
                let resolved_runner = umu::normalize_proton_path(raw_runner, paths);
                let prefix = if game.prefix.is_empty() {
                    format!("{}/default", cfg.default_prefix.trim_end_matches('/'))
                } else {
                    expand_tilde(&game.prefix, paths.home())
                };
                if cfg.wayland
                    && !normalized_launch_args.contains("PROTON_ENABLE_WAYLAND=")
                    && !resolved_runner.to_lowercase().contains("wineland")
                {
                    settings.push(LauncherSetting {
                        name: "Enable Wayland".to_string(),
                        value: "PROTON_ENABLE_WAYLAND=1".to_string(),
                    });
                }
                if cfg.wow64 && !normalized_launch_args.contains("PROTON_USE_WOW64=") {
                    settings.push(LauncherSetting {
                        name: "Enable WoW64".to_string(),
                        value: "PROTON_USE_WOW64=1".to_string(),
                    });
                }
                LauncherInfo {
                    kind: "umu".to_string(),
                    exec: Some(exec),
                    category: Some(category),
                    prefix: Some(prefix),
                    runner: Some(resolved_runner),
                    game_id: Some(game.gameid.clone()),
                    store: infer_store(&game.gameid),
                    pre_launch,
                    post_launch,
                    ..Default::default()
                }
            }
        }
    };

    if game.gamemode {
        settings.push(LauncherSetting {
            name: "Enable gamemode".to_string(),
            value: "gamemoderun".to_string(),
        });
    }
    if game.mangohud {
        settings.push(LauncherSetting {
            name: "Enable MangoHud".to_string(),
            value: "mangohud".to_string(),
        });
    }

    if !game_args.is_empty() {
        settings.push(LauncherSetting {
            name: "Add arguments".to_string(),
            value: game_args,
        });
    }

    Launcher {
        name: game.title.clone(),
        info,
        settings,
    }
}

fn infer_store(gameid: &str) -> Option<String> {
    let lower = gameid.to_lowercase();
    if lower.contains("battlenet") || lower.contains("battle-net") {
        Some("battlenet".to_string())
    } else if lower == "ea" || lower == "ea-app" || lower.contains("ea-desktop") {
        Some("ea".to_string())
    } else if lower.contains("epic-games") {
        Some("egs".to_string())
    } else if lower.contains("gog-galaxy") {
        Some("gog".to_string())
    } else if lower.contains("ubisoft") {
        Some("ubisoft".to_string())
    } else if lower.contains("amazon-games") {
        Some("amazon".to_string())
    } else {
        None
    }
}

/// Imports games, icons, prefixes and runners from Faugus Launcher into MoonCellarHub.
pub fn import_faugus(
    paths: &HubPaths,
    options: &FaugusImportOptions,
    reporter: &dyn Reporter,
) -> Result<ImportReport> {
    let (data_dir, cfg_dir) = resolve_data_and_config(
        Path::new(&options.data_dir),
        options.config_dir.as_deref().map(Path::new),
        paths.home(),
    );
    let games = load_games(&data_dir)?;
    let cfg = load_config(paths, cfg_dir.as_deref());
    let selected: HashSet<String> = options
        .selected_gameids
        .iter()
        .map(|s| s.to_lowercase())
        .collect();

    let mut launchers = store::load_launchers(paths)?;
    let mut prefixes = store::load_prefixes(paths)?;
    let mut runners = store::load_runners(paths)?;
    let mut report = ImportReport::default();
    let mut imported_names: Vec<String> = Vec::new();

    let total = games.len().max(1);
    for (idx, game) in games.iter().enumerate() {
        reporter.progress(idx as f32 / total as f32, &game.title);
        if !selected.is_empty() && !selected.contains(&game.gameid.to_lowercase()) {
            continue;
        }
        if game.hidden && !options.include_hidden {
            report.skipped += 1;
            continue;
        }
        let rtype = resolved_launcher_type(game);
        if rtype == "steam" && !options.include_steam {
            report.skipped += 1;
            continue;
        }

        let converted = convert_game(paths, &cfg, game);
        if let Some(pos) = launchers
            .iter()
            .position(|l| l.name.eq_ignore_ascii_case(&converted.name))
        {
            if options.overwrite {
                launchers[pos] = converted.clone();
                report.updated += 1;
                imported_names.push(converted.name.clone());
                reporter.log(&format!("Updated from Faugus: {}", converted.name));
            } else {
                report.skipped += 1;
                reporter.log(&format!("Skipped existing: {}", converted.name));
                continue;
            }
        } else {
            launchers.push(converted.clone());
            report.imported += 1;
            imported_names.push(converted.name.clone());
            reporter.log(&format!("Imported from Faugus: {}", converted.name));
        }

        if options.import_icons {
            if let Some(icon_src) = find_game_icon(&data_dir, game, paths.home()) {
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

        if options.register_prefixes {
            if let Some(pfx) = converted.info.prefix.as_deref().filter(|s| !s.is_empty()) {
                let list = prefixes.list_mut(converted.info.prefix_kind());
                let already = list.iter().any(|p| p.path == pfx);
                if !already {
                    let name = Path::new(pfx)
                        .file_name()
                        .map(|n| format!("Faugus: {}", n.to_string_lossy()))
                        .unwrap_or_else(|| converted.name.clone());
                    list.push(NamedPath {
                        name,
                        path: pfx.to_string(),
                    });
                    report.prefixes_added += 1;
                }
            }
            if let Some(run) = converted.info.runner.as_deref().filter(|s| !s.is_empty()) {
                if Path::new(run).is_dir() && !runners.proton.iter().any(|r| r.path == run) {
                    let name = Path::new(run)
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| run.to_string());
                    runners.proton.push(NamedPath {
                        name,
                        path: run.to_string(),
                    });
                    report.runners_added += 1;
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

    reporter.progress(
        1.0,
        &format!(
            "Faugus import: {} imported, {} updated, {} skipped",
            report.imported, report.updated, report.skipped
        ),
    );
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SilentReporter;

    #[test]
    fn imports_faugus_windows_and_linux_games() {
        let root = std::env::temp_dir().join(format!("mooncellarhub-faugus-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let hub_root = root.join("hub");
        let faugus_data = root.join("faugus/data/faugus-launcher");
        let faugus_cfg = root.join("faugus/config/faugus-launcher");
        fs::create_dir_all(faugus_data.join("icons")).unwrap();
        fs::create_dir_all(&faugus_cfg).unwrap();

        let paths = HubPaths::with_root(&hub_root);
        crate::init::ensure_layout(&paths).unwrap();

        fs::write(
            faugus_cfg.join("config.json"),
            r#"{"default-runner":"Proton-GE Latest","default-prefix":"/home/deck/Faugus","wayland":"True","wow64":"False"}"#,
        )
        .unwrap();
        fs::write(faugus_data.join("icons/my-game.png"), b"\x89PNG\r\n\x1a\n").unwrap();
        fs::write(
            faugus_data.join("games.json"),
            r#"[
              {
                "gameid": "my-game",
                "title": "My Game",
                "path": "/games/MyGame/game.exe",
                "prefix": "/home/deck/Faugus/my-game",
                "launch_arguments": "DXVK_HUD=fps\nMESA_EXTENSION_MAX_YEAR=2002",
                "game_arguments": "-windowed",
                "mangohud": true,
                "gamemode": "",
                "sdl_enabled": true,
                "runner": "Default",
                "category": false,
                "hidden": false,
                "pre_launch": "echo before",
                "post_launch": "echo after"
              },
              {
                "gameid": "native-app",
                "title": "Native App",
                "path": "/usr/bin/native-game",
                "runner": "Linux-Native",
                "disable_umu": true,
                "runtime": "disable-runtime",
                "hidden": false
              },
              {
                "gameid": "steam-only",
                "title": "Steam Only",
                "path": "123456",
                "runner": "Steam",
                "hidden": false
              }
            ]"#,
        )
        .unwrap();

        let preview = preview_import(&paths, &faugus_data, Some(&faugus_cfg)).unwrap();
        assert_eq!(preview.games.len(), 3);
        assert_eq!(preview.games[0].resolved_type, "umu");
        assert_eq!(preview.games[1].resolved_type, "linux");
        assert_eq!(preview.games[2].resolved_type, "steam");

        let report = import_faugus(
            &paths,
            &FaugusImportOptions {
                data_dir: faugus_data.to_string_lossy().into_owned(),
                config_dir: Some(faugus_cfg.to_string_lossy().into_owned()),
                selected_gameids: Vec::new(),
                overwrite: false,
                include_hidden: false,
                include_steam: false,
                import_icons: true,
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

        let launchers = store::load_launchers(&paths).unwrap();
        let game = launchers.iter().find(|l| l.name == "My Game").unwrap();
        assert_eq!(game.info.kind, "umu");
        assert_eq!(game.info.game_id.as_deref(), Some("my-game"));
        assert_eq!(game.info.pre_launch.as_deref(), Some("echo before"));
        assert_eq!(game.info.post_launch.as_deref(), Some("echo after"));
        assert!(game.enabled("Enable MangoHud"));
        assert!(game.enabled("Prefer SDL"));
        assert!(game.enabled("Enable Wayland"));
        assert_eq!(game.setting("Add arguments"), Some("-windowed"));
        assert!(launcher_ops::find_icon(&paths, "My Game").is_some());

        let _ = fs::remove_dir_all(&root);
    }
}
