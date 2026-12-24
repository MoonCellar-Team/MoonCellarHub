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
    let mut pre: Vec<String> = Vec::new();
    let mut mid: Vec<String> = Vec::new();
    let mut post: Vec<String> = Vec::new();
    let mut debug = String::from("&> /dev/null");
    let mut gamescope: Option<String> = None;
    let mut strangle: Option<String> = None;

    for setting in &launcher.settings {
        if setting.value.trim().is_empty() {
            continue;
        }
        match setting.name.as_str() {
            "Enable virtual desktop" => mid.push(setting.value.clone()),
            "Add arguments" => post.push(setting.value.clone()),
            "Enable debug" => {
                debug = format!(
                    "&> \"{}/{}.log\"",
                    paths.logs().display(),
                    launcher.name.replace(' ', "_")
                )
            }
            "Enable gamescope" => gamescope = Some(setting.value.clone()),
            "Enable libstrangle" => strangle = Some(setting.value.clone()),
            _ => pre.push(setting.value.clone()),
        }
    }
    if let Some(value) = strangle {
        pre.push(value);
    }
    if let Some(value) = gamescope {
        pre.push(value);
    }

    let mut complete: Vec<String> = Vec::new();
    let steam_path = paths.steam_install_path();

    match info.kind.as_str() {
        "wine" => {
            let exec = opt(&info.exec);
            complete.push(format!("cd \"{}\";", parent_of(&exec)));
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
            complete.push(format!("cd \"{}\";", parent_of(&exec)));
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
        "linux" => {
            complete.extend(pre.clone());
            complete.push(format!("\"{}\"", opt(&info.exec)));
            complete.extend(post.clone());
            complete.push(debug);
        }
        "legendary" => {
            let id = opt(&info.id);
            let runner_type = info.runner_type.as_deref().unwrap_or("wine");
            let prefix = if runner_type == "proton" {
                format!("{}/pfx", opt(&info.prefix))
            } else {
                opt(&info.prefix)
            };
            if let Some(save_path) = info.save_path.as_deref().filter(|s| !s.is_empty()) {
                complete.push(format!(
                    "legendary sync-saves -y --skip-upload --save-path \"{}\" {} {};",
                    save_path, id, debug
                ));
            }
            complete.push(format!(
                "legendary update -y --update-only \"{}\" {};",
                id,
                debug.replace('>', ">>")
            ));
            if runner_type == "wine" {
                complete.extend(pre.clone());
                complete.push(format!(
                    "legendary launch --wine \"{}\" --wine-prefix \"{}\" {}",
                    opt(&info.runner),
                    prefix,
                    id
                ));
            } else {
                complete.push(format!(
                    "STEAM_COMPAT_CLIENT_INSTALL_PATH=\"{}\"",
                    steam_path
                ));
                complete.push(format!("STEAM_COMPAT_DATA_PATH=\"{}\"", opt(&info.prefix)));
                complete.extend(pre.clone());
                complete.push(format!(
                    "legendary launch --no-wine --wrapper \"{}\" run {}",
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

    complete.retain(|part| !part.is_empty());
    complete.join(" ")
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
        assert!(lists.list("wine").is_empty());
    }
}
