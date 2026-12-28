//! Launcher command generation.
//!
//! This is a faithful port of `launcherCommand()` from the original script:
//! settings are turned into a single bash line that the launcher script,
//! the desktop file and the "run" action all share.

use crate::model::{Launcher, LauncherInfo};
use crate::paths::HubPaths;

/// Environment prefixes produced by the settings editor come first, then the
/// runner, then the executable and finally the user arguments.
pub fn build(launcher: &Launcher, paths: &HubPaths) -> String {
    let info = &launcher.info;
    let mut pre_env: Vec<String> = Vec::new();
    let mut pre_wrappers: Vec<String> = Vec::new();
    let mut mid: Vec<String> = Vec::new();
    let mut post: Vec<String> = Vec::new();
    let mut debug = String::from("&> /dev/null");
    let mut debug_enabled = false;
    let mut gamescope: Option<String> = None;
    let mut strangle: Option<String> = None;
    let is_wineland = info.kind == "umu"
        && info
            .runner
            .as_deref()
            .map(|r| r.to_lowercase().contains("wineland"))
            .unwrap_or(false);

    for setting in &launcher.settings {
        if setting.value.trim().is_empty() {
            continue;
        }
        if is_wineland && setting.name == "Enable Wayland" {
            continue;
        }
        match setting.name.as_str() {
            "Enable virtual desktop" => mid.push(setting.value.clone()),
            "Add arguments" => post.push(setting.value.clone()),
            "Enable debug" => {
                debug_enabled = true;
                debug = format!(
                    "&> \"{}/{}.log\"",
                    paths.logs().display(),
                    launcher.name.replace(' ', "_")
                )
            }
            "Enable gamescope" => gamescope = Some(setting.value.clone()),
            "Enable libstrangle" => strangle = Some(setting.value.clone()),
            _ => split_env_and_wrappers(&setting.value, &mut pre_env, &mut pre_wrappers),
        }
    }
    let mut pre: Vec<String> = Vec::with_capacity(pre_env.len() + pre_wrappers.len() + 2);
    pre.extend(pre_env);
    pre.extend(pre_wrappers);
    if let Some(value) = strangle {
        pre.push(value);
    }
    if let Some(value) = gamescope {
        pre.push(value);
    }

    let mut complete: Vec<String> = Vec::new();
    let steam_path = paths.steam_install_path();

    if info.kind != "steam" {
        if let Some(pre_cmd) = info.pre_launch.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            complete.push(format!("{};", pre_cmd.trim_end_matches(';')));
        }
    }

    match info.kind.as_str() {
        "wine" => {
            let exec = opt(&info.exec);
            let wd = effective_working_dir(info, &exec);
            if !wd.is_empty() {
                complete.push(format!("cd \"{}\";", wd));
            }
            complete.push(format!("WINEPREFIX=\"{}\"", opt(&info.prefix)));
            complete.extend(pre.clone());
            complete.push(format!("\"{}\"", opt(&info.runner)));
            complete.extend(mid.clone());
            complete.push(format!("\"{}\"", exec));
            complete.extend(post.clone());
            complete.push(debug);
        }
        "proton" => {
            let exec = opt(&info.exec);
            let wd = effective_working_dir(info, &exec);
            if !wd.is_empty() {
                complete.push(format!("cd \"{}\";", wd));
            }
            complete.push(format!(
                "STEAM_COMPAT_CLIENT_INSTALL_PATH=\"{}\"",
                steam_path
            ));
            complete.push(format!("STEAM_COMPAT_DATA_PATH=\"{}\"", opt(&info.prefix)));
            complete.extend(pre.clone());
            complete.push(format!("\"{}\" run \"{}\"", opt(&info.runner), exec));
            complete.extend(mid.clone());
            complete.extend(post.clone());
            complete.push(debug);
        }
        "umu" => {
            let exec = opt(&info.exec);
            let wd = effective_working_dir(info, &exec);
            if !wd.is_empty() {
                complete.push(format!("cd \"{}\";", wd));
            }
            complete.push("UMU_USE_STEAM=1".to_string());
            complete.push("UMU_CONTAINER_NSENTER=1".to_string());
            if paths.umu_eac_dir().is_dir() {
                complete.push(format!(
                    "PROTON_EAC_RUNTIME=\"{}\"",
                    paths.umu_eac_dir().display()
                ));
            }
            if paths.umu_be_dir().is_dir() {
                complete.push(format!(
                    "PROTON_BATTLEYE_RUNTIME=\"{}\"",
                    paths.umu_be_dir().display()
                ));
            }
            let runtime = info
                .runtime
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            if let Some(rt) = runtime {
                if let Some(pfx) = info.prefix.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    complete.push(format!("WINEPREFIX=\"{}\"", pfx));
                }
                complete.push(format!("PROTONPATH=\"{}\"", rt));
            } else {
                let prefix = info
                    .prefix
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| paths.proton().to_string_lossy().into_owned());
                let proton = crate::umu::normalize_proton_path(&opt(&info.runner), paths);
                complete.push(format!("WINEPREFIX=\"{}\"", prefix));
                complete.push(format!("PROTONPATH=\"{}\"", proton));
            }
            if let Some(game_id) = info.game_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                complete.push(format!("GAMEID=\"{}\"", game_id));
            }
            if let Some(store) = info.store.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                complete.push(format!("STORE=\"{}\"", store));
            }
            if debug_enabled && runtime != Some("umu-sniper") {
                complete.push("UMU_LOG=1".to_string());
                complete.push("PROTON_LOG=1".to_string());
                complete.push(format!("PROTON_LOG_DIR=\"{}\"", paths.logs().display()));
            }
            complete.extend(pre.clone());
            let umu_bin = crate::umu::umu_run_command_path(paths);
            complete.push(format!("\"{}\" \"{}\"", umu_bin, exec));
            complete.extend(mid.clone());
            complete.extend(post.clone());
            complete.push(debug);
        }
        "linux" => {
            if let Some(wd) = info
                .working_dir
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                complete.push(format!("cd \"{}\";", wd));
            }
            complete.extend(pre.clone());
            complete.push(format!("\"{}\"", opt(&info.exec)));
            complete.extend(post.clone());
            complete.push(debug);
        }
        "legendary" => {
            let id = opt(&info.id);
            let leg = crate::legendary::command_path(paths);
            let runner_type = info.runner_type.as_deref().unwrap_or("wine");
            let prefix = if runner_type == "proton" {
                format!("{}/pfx", opt(&info.prefix))
            } else {
                opt(&info.prefix)
            };
            if let Some(save_path) = info.save_path.as_deref().filter(|s| !s.is_empty()) {
                complete.push(format!(
                    "{leg} sync-saves -y --skip-upload --save-path \"{}\" {} {};",
                    save_path, id, debug
                ));
            }
            complete.push(format!(
                "{leg} update -y --update-only \"{}\" {};",
                id,
                debug.replace('>', ">>")
            ));
            if runner_type == "wine" {
                complete.extend(pre.clone());
                complete.push(format!(
                    "{leg} launch --wine \"{}\" --wine-prefix \"{}\" {}",
                    opt(&info.runner),
                    prefix,
                    id
                ));
            } else if runner_type == "umu" {
                let proton = crate::umu::normalize_proton_path(&opt(&info.runner), paths);
                let umu_bin = crate::umu::umu_run_command_path(paths);
                complete.push("UMU_USE_STEAM=1".to_string());
                complete.push("UMU_CONTAINER_NSENTER=1".to_string());
                if paths.umu_eac_dir().is_dir() {
                    complete.push(format!(
                        "PROTON_EAC_RUNTIME=\"{}\"",
                        paths.umu_eac_dir().display()
                    ));
                }
                if paths.umu_be_dir().is_dir() {
                    complete.push(format!(
                        "PROTON_BATTLEYE_RUNTIME=\"{}\"",
                        paths.umu_be_dir().display()
                    ));
                }
                complete.push(format!("WINEPREFIX=\"{}\"", opt(&info.prefix)));
                complete.push(format!("PROTONPATH=\"{}\"", proton));
                let effective_game_id = info
                    .game_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .or_else(|| {
                        let trimmed = id.trim();
                        (!trimmed.is_empty()).then_some(trimmed)
                    });
                if let Some(game_id) = effective_game_id {
                    complete.push(format!("GAMEID=\"{}\"", game_id));
                }
                complete.push("STORE=\"egs\"".to_string());
                complete.extend(pre.clone());
                complete.push(format!(
                    "{leg} launch --no-wine --wrapper \"{}\" {}",
                    umu_bin, id
                ));
            } else {
                complete.push(format!(
                    "STEAM_COMPAT_CLIENT_INSTALL_PATH=\"{}\"",
                    steam_path
                ));
                complete.push(format!("STEAM_COMPAT_DATA_PATH=\"{}\"", opt(&info.prefix)));
                complete.extend(pre.clone());
                complete.push(format!(
                    "{leg} launch --no-wine --wrapper \"{}\" run {}",
                    opt(&info.runner),
                    id
                ));
            }
            complete.extend(post.clone());
            complete.push(debug.replace('>', ">>"));
        }
        "steam" => {
            complete.extend(pre.clone());
            complete.push("%command%".to_string());
            complete.extend(post.clone());
        }
        "retroarch" => {
            complete.extend(pre.clone());
            complete.push(format!(
                "\"{}\" --verbose -L \"{}\" \"{}\"",
                opt(&info.executable),
                opt(&info.core),
                opt(&info.rom)
            ));
            complete.extend(post.clone());
            complete.push(debug);
        }
        other => {
            complete.push(format!("# unknown launcher type: {}", other));
        }
    }

    if info.kind != "steam" {
        if let Some(post_cmd) = info.post_launch.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            complete.push(format!("; {}", post_cmd.trim_start_matches(';').trim()));
        }
    }

    complete.retain(|part| !part.is_empty());
    complete.join(" ")
}

fn effective_working_dir(info: &LauncherInfo, exec: &str) -> String {
    if let Some(wd) = info
        .working_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return wd.to_string();
    }
    parent_of(exec)
}

/// Body of `<userPath>/Scripts/<category>/<name>.sh`.
pub fn script_body(command: &str) -> String {
    format!("#!/bin/bash\n{}\n", command)
}

/// `%command%` substitution used by the Steam launch options builder.
pub fn steam_launch_options(
    selected: &[crate::model::LauncherSetting],
    paths: &HubPaths,
) -> String {
    let mut launcher = Launcher {
        name: "Steam Game".to_string(),
        info: LauncherInfo::new("steam"),
        settings: selected.to_vec(),
    };
    launcher.settings.retain(|s| !s.value.trim().is_empty());
    build(&launcher, paths)
}

fn opt(value: &Option<String>) -> String {
    value.clone().unwrap_or_default()
}

fn is_env_assignment_token(tok: &str) -> bool {
    let Some((name, _)) = tok.split_once('=') else {
        return false;
    };
    let mut chars = name.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {
            chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        }
        _ => false,
    }
}

/// Splits a shell prefix fragment into leading `KEY=VALUE` environment assignments
/// and any trailing wrapper command (`gamemoderun`, `mangohud`, `prime-run`, etc.)
/// so env assignments always precede wrapper executables in the generated bash line.
fn split_env_and_wrappers(raw: &str, env_out: &mut Vec<String>, wrapper_out: &mut Vec<String>) {
    let bytes = raw.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut env_end = 0usize;

    while i < len {
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= len {
            break;
        }
        let tok_start = i;
        let mut quote: Option<u8> = None;
        while i < len {
            let b = bytes[i];
            if let Some(q) = quote {
                if b == b'\\' && q == b'"' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if b == q {
                    quote = None;
                }
                i += 1;
            } else if b == b'\'' || b == b'"' {
                quote = Some(b);
                i += 1;
            } else if b == b'\\' && i + 1 < len {
                i += 2;
            } else if b.is_ascii_whitespace() {
                break;
            } else {
                i += 1;
            }
        }
        let tok = &raw[tok_start..i];
        if is_env_assignment_token(tok) {
            env_end = i;
        } else {
            break;
        }
    }

    let env_part = raw[..env_end].trim();
    let rest_part = raw[env_end..].trim();
    if !env_part.is_empty() {
        env_out.push(env_part.to_string());
    }
    if !rest_part.is_empty() {
        wrapper_out.push(rest_part.to_string());
    }
}

/// `path.dirname(exec)` compatibility: a bare file name lives in `"."`.
fn parent_of(exec: &str) -> String {
    if exec.is_empty() {
        return String::new();
    }
    match std::path::Path::new(exec).parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_string_lossy().into_owned(),
        _ => ".".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{LauncherSetting, NamedPath};

    fn paths() -> HubPaths {
        let root = std::env::temp_dir().join("mooncellarhub-test-command");
        HubPaths::with_root(root)
    }

    fn launcher(kind: &str) -> Launcher {
        let mut info = LauncherInfo::new(kind);
        info.exec = Some("/games/Game/Game.exe".into());
        info.prefix = Some("/prefixes/game".into());
        info.runner = Some("/usr/bin/wine".into());
        Launcher {
            name: "Game Name".into(),
            info,
            settings: vec![],
        }
    }

    #[test]
    fn wine_command_layout() {
        let mut l = launcher("wine");
        l.settings = vec![
            LauncherSetting {
                name: "Add variables or commands".into(),
                value: "MANGOHUD=1".into(),
            },
            LauncherSetting {
                name: "Add arguments".into(),
                value: "-dx11".into(),
            },
        ];
        let cmd = build(&l, &paths());
        assert_eq!(
            cmd,
            "cd \"/games/Game\"; WINEPREFIX=\"/prefixes/game\" MANGOHUD=1 \"/usr/bin/wine\" \"/games/Game/Game.exe\" -dx11 &> /dev/null"
        );
    }

    #[test]
    fn proton_command_uses_steam_path() {
        let l = launcher("proton");
        let cmd = build(&l, &paths());
        assert!(cmd.contains("STEAM_COMPAT_DATA_PATH=\"/prefixes/game\""));
        assert!(cmd.contains("\"/usr/bin/wine\" run \"/games/Game/Game.exe\""));
    }

    #[test]
    fn gamescope_wraps_whole_command() {
        let mut l = launcher("wine");
        l.settings = vec![LauncherSetting {
            name: "Enable gamescope".into(),
            value: "gamescope -f --".into(),
        }];
        let cmd = build(&l, &paths());
        assert!(cmd.contains("gamescope -f -- \"/usr/bin/wine\""));
    }

    #[test]
    fn debug_switches_to_log_file() {
        let mut l = launcher("linux");
        l.info.exec = Some("/games/Game/bin/game".into());
        l.settings = vec![LauncherSetting {
            name: "Enable debug".into(),
            value: "on".into(),
        }];
        let cmd = build(&l, &paths());
        assert!(cmd.ends_with("&> \"/tmp/mooncellarhub-test-command/.logs/Game_Name.log\""));
    }

    #[test]
    fn empty_parts_never_produce_double_spaces() {
        let mut l = launcher("linux");
        l.info.prefix = None;
        let cmd = build(&l, &paths());
        assert!(!cmd.contains("  "));
    }

    #[test]
    fn prefix_lists_roundtrip_kind() {
        let mut lists = crate::model::PrefixLists::default();
        lists.list_mut("proton").push(NamedPath {
            name: "p".into(),
            path: "/p".into(),
        });
        assert_eq!(lists.list("proton").len(), 1);
        assert_eq!(lists.list("umu").len(), 1);
        assert!(lists.list("wine").is_empty());
    }

    #[test]
    fn umu_command_sets_env_and_wraps_pre_post_launch() {
        let mut l = launcher("umu");
        l.info.runner = Some("/compat/Proton-CachyOS Latest".into());
        l.info.game_id = Some("umu-12345".into());
        l.info.store = Some("egs".into());
        l.info.pre_launch = Some("echo start".into());
        l.info.post_launch = Some("echo done".into());
        l.settings = vec![
            LauncherSetting {
                name: "Enable MangoHud".into(),
                value: "mangohud".into(),
            },
            LauncherSetting {
                name: "Enable debug".into(),
                value: "on".into(),
            },
        ];
        let cmd = build(&l, &paths());
        assert!(cmd.starts_with("echo start; cd \"/games/Game\";"));
        assert!(cmd.contains("UMU_USE_STEAM=1"));
        assert!(cmd.contains("UMU_CONTAINER_NSENTER=1"));
        assert!(cmd.contains("WINEPREFIX=\"/prefixes/game\""));
        assert!(cmd.contains("PROTONPATH=\"/compat/Proton-CachyOS Latest\""));
        assert!(cmd.contains("GAMEID=\"umu-12345\""));
        assert!(cmd.contains("STORE=\"egs\""));
        assert!(cmd.contains("UMU_LOG=1 PROTON_LOG=1"));
        assert!(cmd.contains("mangohud"));
        assert!(cmd.contains("umu-run\" \"/games/Game/Game.exe\""));
        assert!(cmd.ends_with("; echo done"));
    }

    #[test]
    fn umu_native_runtime_uses_runtime_as_protonpath() {
        let mut info = LauncherInfo::new("umu");
        info.exec = Some("/games/native/bin/game".into());
        info.runtime = Some("umu-sniper".into());
        info.game_id = Some("native-game".into());
        let l = Launcher {
            name: "Native".into(),
            info,
            settings: vec![],
        };
        let cmd = build(&l, &paths());
        assert!(cmd.contains("PROTONPATH=\"umu-sniper\""));
        assert!(!cmd.contains("WINEPREFIX="));
    }

    #[test]
    fn env_vars_always_precede_wrapper_commands() {
        let mut l = launcher("umu");
        l.info.runner = Some("/compat/Proton-GE Latest".into());
        l.settings = vec![
            LauncherSetting {
                name: "Enable gamemode".into(),
                value: "gamemoderun".into(),
            },
            LauncherSetting {
                name: "Enable MangoHud".into(),
                value: "mangohud".into(),
            },
            LauncherSetting {
                name: "Prefer SDL".into(),
                value: "PROTON_PREFER_SDL=1".into(),
            },
            LauncherSetting {
                name: "Enable Wayland".into(),
                value: "PROTON_ENABLE_WAYLAND=1".into(),
            },
        ];
        let cmd = build(&l, &paths());
        let sdl_pos = cmd.find("PROTON_PREFER_SDL=1").unwrap();
        let wayland_pos = cmd.find("PROTON_ENABLE_WAYLAND=1").unwrap();
        let gamemode_pos = cmd.find("gamemoderun").unwrap();
        let mangohud_pos = cmd.find("mangohud").unwrap();
        assert!(sdl_pos < gamemode_pos);
        assert!(wayland_pos < gamemode_pos);
        assert!(gamemode_pos < mangohud_pos);
    }

    #[test]
    fn legendary_umu_falls_back_to_epic_id_for_gameid() {
        let mut info = LauncherInfo::new("legendary");
        info.id = Some("Sugar".into());
        info.runner_type = Some("umu".into());
        info.prefix = Some("/prefixes/sugar".into());
        info.runner = Some("/compat/Proton-GE Latest".into());
        let l = Launcher {
            name: "Rocket League".into(),
            info,
            settings: vec![],
        };
        let cmd = build(&l, &paths());
        assert!(cmd.contains("GAMEID=\"Sugar\""));
        assert!(cmd.contains("STORE=\"egs\""));
    }

    #[test]
    fn working_dir_overrides_exec_parent_and_applies_to_linux() {
        let mut l = launcher("umu");
        l.info.runner = Some("/compat/Proton-GE Latest".into());
        l.info.working_dir = Some("/games/custom-cwd".into());
        let cmd = build(&l, &paths());
        assert!(cmd.starts_with("cd \"/games/custom-cwd\";"));

        let mut linux_l = launcher("linux");
        linux_l.info.exec = Some("/games/native/bin/game".into());
        linux_l.info.working_dir = Some("/games/native".into());
        let linux_cmd = build(&linux_l, &paths());
        assert!(linux_cmd.starts_with("cd \"/games/native\";"));
        assert!(linux_cmd.contains("\"/games/native/bin/game\""));
    }
}
