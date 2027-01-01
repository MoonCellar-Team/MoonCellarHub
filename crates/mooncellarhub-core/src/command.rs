//! Launcher command generation.
//!
//! This is a faithful port of `launcherCommand()` from the original script:
//! settings are turned into a single bash line that the launcher script,
//! the desktop file and the "run" action all share.

use crate::model::{Launcher, LauncherInfo};
use crate::paths::HubPaths;
use std::path::{Path, PathBuf};

/// Environment prefixes produced by the settings editor come first, then the
/// runner, then the executable and finally the user arguments.
pub fn build(launcher: &Launcher, paths: &HubPaths) -> String {
    let info = &launcher.info;
    let app_cfg = crate::store::load_app_config(paths).unwrap_or_default();
    let mut pre_env: Vec<String> = Vec::new();
    let mut pre_wrappers: Vec<String> = Vec::new();
    let mut mid: Vec<String> = Vec::new();
    let mut post: Vec<String> = Vec::new();
    let mut debug = String::from("&> /dev/null");
    let mut debug_enabled = false;
    let mut gamescope: Option<String> = None;
    let mut strangle: Option<String> = None;
    let effective_umu_runner = resolve_with_default(&info.runner, app_cfg.default_executable_for("umu"));
    let is_wineland = (info.kind == "umu"
        || (info.kind == "legendary" && info.runner_type.as_deref() == Some("umu")))
        && effective_umu_runner.to_lowercase().contains("wineland");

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
    let is_proton_based = matches!(info.kind.as_str(), "proton" | "umu")
        || (info.kind == "legendary"
            && matches!(
                info.runner_type.as_deref().unwrap_or("wine"),
                "proton" | "umu"
            ));
    if is_proton_based {
        let has_host_lc_all = pre_env.iter().any(|item| {
            split_shell_tokens(item)
                .iter()
                .any(|tok| tok.starts_with("HOST_LC_ALL="))
        });
        if !has_host_lc_all {
            let lc_all_val = pre_env.iter().find_map(|item| {
                split_shell_tokens(item)
                    .into_iter()
                    .find_map(|tok| tok.strip_prefix("LC_ALL=").map(str::to_string))
            });
            if let Some(val) = lc_all_val {
                pre_env.push(format!("HOST_LC_ALL={}", val));
            }
        }
    }
    let mut pre: Vec<String> = Vec::with_capacity(pre_env.len() + pre_wrappers.len() + 2);
    pre.extend(pre_env.iter().cloned());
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
            let runner = resolve_with_default(&info.runner, app_cfg.default_executable_for("wine"));
            let wd = effective_working_dir(info, &exec);
            if !wd.is_empty() {
                complete.push(format!("cd \"{}\";", wd));
            }
            complete.push(format!("WINEPREFIX=\"{}\"", opt(&info.prefix)));
            complete.extend(pre.clone());
            complete.push(format!("\"{}\"", runner));
            complete.extend(mid.clone());
            complete.push(format!("\"{}\"", exec));
            complete.extend(post.clone());
            complete.push(debug);
        }
        "proton" => {
            let exec = opt(&info.exec);
            let runner = resolve_proton_runner(
                &info.runner,
                app_cfg.default_executable_for("proton"),
                paths,
            );
            let prefix = info
                .prefix
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .unwrap_or_else(|| paths.proton().to_string_lossy().into_owned());
            let wd = effective_working_dir(info, &exec);
            if !wd.is_empty() {
                complete.push(format!("cd \"{}\";", wd));
            }
            complete.push(format!(
                "STEAM_COMPAT_CLIENT_INSTALL_PATH=\"{}\"",
                steam_path
            ));
            complete.push(format!("STEAM_COMPAT_DATA_PATH=\"{}\"", prefix));
            complete.extend(pre.clone());
            complete.push(format!("\"{}\" run \"{}\"", runner, exec));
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
                    .unwrap_or_else(|| paths.umu_prefix().to_string_lossy().into_owned());
                let proton = crate::umu::normalize_proton_path(&effective_umu_runner, paths);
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
            let trimmed_prefix = info
                .prefix
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let mut had_pre_step = false;
            if let Some(save_path) = info.save_path.as_deref().filter(|s| !s.is_empty()) {
                complete.push(format!(
                    "{leg} sync-saves -y --skip-upload --save-path \"{}\" {} {};",
                    save_path, id, debug
                ));
                had_pre_step = true;
            }
            if runner_type == "wine" {
                let runner =
                    resolve_with_default(&info.runner, app_cfg.default_executable_for("wine"));
                complete.extend(pre.clone());
                let mut cmd = format!("{leg} launch --skip-version-check --wine \"{}\"", runner);
                if let Some(pfx) = trimmed_prefix {
                    cmd.push_str(&format!(" --wine-prefix \"{}\"", pfx));
                }
                cmd.push_str(&format!(" {}", id));
                complete.push(cmd);
            } else if runner_type == "umu" {
                let runner =
                    resolve_with_default(&info.runner, app_cfg.default_executable_for("umu"));
                let proton = crate::umu::normalize_proton_path(&runner, paths);
                let umu_bin = crate::umu::umu_run_command_path(paths);
                let prefix = trimmed_prefix
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| paths.umu_prefix().to_string_lossy().into_owned());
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
                complete.push(format!("WINEPREFIX=\"{}\"", prefix));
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
                if debug_enabled {
                    complete.push("UMU_LOG=1".to_string());
                    complete.push("PROTON_LOG=1".to_string());
                    complete.push(format!("PROTON_LOG_DIR=\"{}\"", paths.logs().display()));
                }
                complete.extend(pre.clone());
                complete.push(format!(
                    "{leg} launch --skip-version-check --no-wine --wrapper \"{}\" {}",
                    umu_bin, id
                ));
            } else {
                let runner = resolve_proton_runner(
                    &info.runner,
                    app_cfg.default_executable_for("proton"),
                    paths,
                );
                let prefix = trimmed_prefix
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| paths.proton().to_string_lossy().into_owned());
                complete.push(format!(
                    "STEAM_COMPAT_CLIENT_INSTALL_PATH=\"{}\"",
                    steam_path
                ));
                complete.push(format!("STEAM_COMPAT_DATA_PATH=\"{}\"", prefix));
                complete.extend(pre.clone());
                complete.push(format!(
                    "{leg} launch --skip-version-check --no-wine --wrapper \"\\\"{}\\\" run\" {}",
                    runner,
                    id
                ));
            }
            complete.extend(post.clone());
            complete.push(if had_pre_step {
                debug.replace('>', ">>")
            } else {
                debug
            });
        }
        "steam" => {
            complete.extend(pre.clone());
            complete.push("%command%".to_string());
            complete.extend(post.clone());
        }
        "retroarch" => {
            complete.extend(pre.clone());
            let core = opt(&info.core);
            let rom = opt(&info.rom);
            let exec =
                resolve_with_default(&info.executable, app_cfg.default_executable_for("retroarch"));
            let bin = format_emulator_bin(&exec, "retroarch", &[&rom, &core], &pre_env);
            complete.push(format!(
                "{} --verbose -L \"{}\" \"{}\"",
                bin, core, rom
            ));
            complete.extend(post.clone());
            complete.push(debug);
        }
        "pcsx2" => {
            complete.extend(pre.clone());
            let rom = opt(&info.rom);
            let exec =
                resolve_with_default(&info.executable, app_cfg.default_executable_for("pcsx2"));
            let bin = format_emulator_bin(&exec, "pcsx2-qt", &[&rom], &pre_env);
            complete.push(format!("{} -batch -fullscreen", bin));
            complete.extend(post.clone());
            complete.push(format!("-- \"{}\"", rom));
            complete.push(debug);
        }
        "dolphin" => {
            complete.extend(pre.clone());
            let rom = opt(&info.rom);
            let exec =
                resolve_with_default(&info.executable, app_cfg.default_executable_for("dolphin"));
            let bin = format_emulator_bin(&exec, "dolphin-emu", &[&rom], &pre_env);
            complete.push(format!("{} -b -e \"{}\"", bin, rom));
            complete.extend(post.clone());
            complete.push(debug);
        }
        "eden" => {
            complete.extend(pre.clone());
            let rom = opt(&info.rom);
            let exec =
                resolve_with_default(&info.executable, app_cfg.default_executable_for("eden"));
            let bin = format_emulator_bin(&exec, "eden", &[&rom], &pre_env);
            complete.push(format!("{} -f -g \"{}\"", bin, rom));
            complete.extend(post.clone());
            complete.push(debug);
        }
        "rpcs3" => {
            complete.extend(pre.clone());
            let rom = opt(&info.rom);
            let exec =
                resolve_with_default(&info.executable, app_cfg.default_executable_for("rpcs3"));
            let bin = format_emulator_bin(&exec, "rpcs3", &[&rom], &pre_env);
            complete.push(format!("{} --no-gui \"{}\"", bin, rom));
            complete.extend(post.clone());
            complete.push(debug);
        }
        "duckstation" => {
            complete.extend(pre.clone());
            let rom = opt(&info.rom);
            let exec = resolve_with_default(
                &info.executable,
                app_cfg.default_executable_for("duckstation"),
            );
            let bin = format_emulator_bin(&exec, "duckstation-qt", &[&rom], &pre_env);
            complete.push(format!("{} -batch -fullscreen", bin));
            complete.extend(post.clone());
            complete.push(format!("-- \"{}\"", rom));
            complete.push(debug);
        }
        "ppsspp" => {
            complete.extend(pre.clone());
            let rom = opt(&info.rom);
            let exec =
                resolve_with_default(&info.executable, app_cfg.default_executable_for("ppsspp"));
            let bin = format_emulator_bin(&exec, "PPSSPPSDL", &[&rom], &pre_env);
            complete.push(format!("{} --fullscreen", bin));
            complete.extend(post.clone());
            complete.push(format!("\"{}\"", rom));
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

fn format_emulator_bin(
    raw: &str,
    fallback: &str,
    extra_paths: &[&str],
    pre_env: &[String],
) -> String {
    let trimmed = raw.trim();
    let effective = if trimmed.is_empty() { fallback } else { trimmed };
    let normalized = normalize_flatpak_export(effective);
    let effective = normalized.as_deref().unwrap_or(effective);
    if effective.starts_with("flatpak ") {
        inject_flatpak_flags(effective, extra_paths, pre_env)
    } else {
        format!("\"{}\"", effective)
    }
}

fn resolve_with_default(field: &Option<String>, default: Option<&str>) -> String {
    if let Some(val) = field.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        val.to_string()
    } else if let Some(def) = default.map(str::trim).filter(|s| !s.is_empty()) {
        def.to_string()
    } else {
        String::new()
    }
}

fn resolve_proton_runner(
    field: &Option<String>,
    default: Option<&str>,
    paths: &HubPaths,
) -> String {
    let raw = resolve_with_default(field, default);
    let candidate = if raw.is_empty() {
        let normalized = crate::umu::normalize_proton_path("", paths);
        if Path::new(&normalized).exists() {
            normalized
        } else {
            String::new()
        }
    } else {
        raw
    };
    crate::wine::resolve_proton_executable(&candidate)
}

/// Converts Flatpak export wrapper paths (e.g.
/// `/var/lib/flatpak/exports/bin/org.DolphinEmu.dolphin-emu` or
/// `~/.local/share/flatpak/exports/bin/org.DolphinEmu.dolphin-emu`) into
/// `flatpak run <app-id>` so we can inject `--filesystem=...` flags for ROMs
/// stored outside the default sandbox (e.g. on an SD card or via symlinks).
fn normalize_flatpak_export(raw: &str) -> Option<String> {
    const MARKER: &str = "/flatpak/exports/bin/";
    let (_, app_id) = raw.rsplit_once(MARKER)?;
    if app_id.is_empty() || app_id.contains('/') || app_id.chars().any(char::is_whitespace) {
        return None;
    }
    Some(format!("flatpak run {}", app_id))
}

fn is_forbidden_flatpak_fs_dir(path: &Path) -> bool {
    let s = path.to_string_lossy();
    const EXACT: &[&str] = &[
        "/", "/usr", "/lib", "/lib64", "/bin", "/sbin", "/etc", "/proc", "/sys", "/dev", "/var",
        "/run", "/app", "/tmp",
    ];
    if EXACT.contains(&s.as_ref()) {
        return true;
    }
    const PREFIXES: &[&str] = &[
        "/usr/", "/lib/", "/lib64/", "/bin/", "/sbin/", "/etc/", "/proc/", "/sys/", "/dev/",
        "/app/",
    ];
    PREFIXES.iter().any(|p| s.starts_with(p))
}

fn inject_flatpak_flags(flatpak_cmd: &str, extra_paths: &[&str], pre_env: &[String]) -> String {
    let Some(rest) = flatpak_cmd.strip_prefix("flatpak run ") else {
        return flatpak_cmd.to_string();
    };
    let mut dirs: Vec<PathBuf> = Vec::new();
    let mut push_dir = |dir: PathBuf| {
        if dir.is_dir() && !is_forbidden_flatpak_fs_dir(&dir) && !dirs.contains(&dir) {
            dirs.push(dir);
        }
    };
    for raw_path in extra_paths {
        let trimmed = raw_path.trim();
        if trimmed.is_empty() {
            continue;
        }
        let path = Path::new(trimmed);
        if let Ok(canon) = std::fs::canonicalize(path) {
            if let Some(parent) = canon.parent() {
                push_dir(parent.to_path_buf());
            }
        }
        if let Some(parent) = path.parent() {
            push_dir(parent.to_path_buf());
        }
    }
    let mut flags: Vec<String> = dirs
        .into_iter()
        .map(|d| {
            let escaped = d.to_string_lossy().replace('"', "\\\"");
            format!("--filesystem=\"{}\"", escaped)
        })
        .collect();
    for entry in pre_env {
        for tok in split_shell_tokens(entry) {
            if is_env_assignment_token(&tok) {
                flags.push(format!("--env={}", tok));
            }
        }
    }
    if flags.is_empty() {
        return flatpak_cmd.to_string();
    }
    format!("flatpak run {} {}", flags.join(" "), rest)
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

fn split_shell_tokens(raw: &str) -> Vec<String> {
    let bytes = raw.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut tokens = Vec::new();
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
        tokens.push(raw[tok_start..i].to_string());
    }
    tokens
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
    fn proton_command_resolves_proton_directory_to_binary() {
        let proton_dir = std::env::temp_dir().join(format!(
            "mch-test-proton-dir-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&proton_dir).unwrap();
        let proton_bin = proton_dir.join("proton");
        std::fs::write(&proton_bin, b"#!/bin/sh\n").unwrap();

        let mut l = launcher("proton");
        l.info.runner = Some(proton_dir.to_string_lossy().into_owned());
        let cmd = build(&l, &paths());
        let _ = std::fs::remove_dir_all(&proton_dir);
        assert!(
            cmd.contains(&format!(
                "\"{}\" run \"/games/Game/Game.exe\"",
                proton_bin.display()
            )),
            "expected resolved proton binary in command, got: {cmd}"
        );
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
        lists.list_mut("umu").push(NamedPath {
            name: "u".into(),
            path: "/u".into(),
        });
        assert_eq!(lists.list("proton").len(), 1);
        assert_eq!(lists.list("proton")[0].name, "p");
        assert_eq!(lists.list("umu").len(), 1);
        assert_eq!(lists.list("umu")[0].name, "u");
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
    fn legendary_empty_prefix_uses_safe_defaults_and_skips_blocking_update() {
        let p = paths();

        let mut umu_info = LauncherInfo::new("legendary");
        umu_info.id = Some("e7d92786abe54fae9319c1ddb94ae271".into());
        umu_info.runner_type = Some("umu".into());
        let umu_cmd = build(
            &Launcher {
                name: "Cris Tales".into(),
                info: umu_info,
                settings: vec![],
            },
            &p,
        );
        assert!(!umu_cmd.contains("WINEPREFIX=\"\""));
        assert!(umu_cmd.contains(&format!("WINEPREFIX=\"{}\"", p.umu_prefix().display())));
        assert!(!umu_cmd.contains("update -y --update-only"));
        assert!(umu_cmd.contains("launch --skip-version-check --no-wine --wrapper"));

        let mut proton_info = LauncherInfo::new("legendary");
        proton_info.id = Some("Sugar".into());
        proton_info.runner_type = Some("proton".into());
        proton_info.runner = Some("/compat/Proton-GE/proton".into());
        let proton_cmd = build(
            &Launcher {
                name: "Rocket League".into(),
                info: proton_info,
                settings: vec![],
            },
            &p,
        );
        assert!(proton_cmd.contains(&format!("STEAM_COMPAT_DATA_PATH=\"{}\"", p.proton().display())));
        assert!(proton_cmd.contains("--wrapper \"\\\"/compat/Proton-GE/proton\\\" run\" Sugar"));

        let mut wine_info = LauncherInfo::new("legendary");
        wine_info.id = Some("Sugar".into());
        wine_info.runner_type = Some("wine".into());
        wine_info.runner = Some("/usr/bin/wine".into());
        let wine_cmd = build(
            &Launcher {
                name: "Rocket League".into(),
                info: wine_info,
                settings: vec![],
            },
            &p,
        );
        assert!(!wine_cmd.contains("--wine-prefix \"\""));
        assert!(wine_cmd.contains("launch --skip-version-check --wine \"/usr/bin/wine\" Sugar"));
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

    #[test]
    fn emulator_commands_support_native_and_flatpak() {
        let mut pcsx2 = LauncherInfo::new("pcsx2");
        pcsx2.executable = Some("flatpak run net.pcsx2.PCSX2".into());
        pcsx2.rom = Some("/roms/ps2/Naruto.iso".into());
        let cmd = build(
            &Launcher {
                name: "Naruto".into(),
                info: pcsx2,
                settings: vec![],
            },
            &paths(),
        );
        assert!(cmd.contains("flatpak run net.pcsx2.PCSX2 -batch -fullscreen -- \"/roms/ps2/Naruto.iso\""));

        let mut dolphin = LauncherInfo::new("dolphin");
        dolphin.executable = Some("flatpak run org.DolphinEmu.dolphin-emu".into());
        dolphin.rom = Some("/roms/gc/WindWaker.rvz".into());
        let d_cmd = build(
            &Launcher {
                name: "Wind Waker".into(),
                info: dolphin,
                settings: vec![],
            },
            &paths(),
        );
        assert!(d_cmd.contains("flatpak run org.DolphinEmu.dolphin-emu -b -e \"/roms/gc/WindWaker.rvz\""));

        let mut eden = LauncherInfo::new("eden");
        eden.executable = Some("/home/deck/Applications/Eden.AppImage".into());
        eden.rom = Some("/roms/switch/Game.nsp".into());
        let e_cmd = build(
            &Launcher {
                name: "Switch Game".into(),
                info: eden,
                settings: vec![],
            },
            &paths(),
        );
        assert!(e_cmd.contains("\"/home/deck/Applications/Eden.AppImage\" -f -g \"/roms/switch/Game.nsp\""));

        let mut rpcs3 = LauncherInfo::new("rpcs3");
        rpcs3.rom = Some("/roms/ps3/BLUS/PS3_GAME/USRDIR/EBOOT.BIN".into());
        let r_cmd = build(
            &Launcher {
                name: "PS3 Game".into(),
                info: rpcs3,
                settings: vec![],
            },
            &paths(),
        );
        assert!(r_cmd.contains("\"rpcs3\" --no-gui \"/roms/ps3/BLUS/PS3_GAME/USRDIR/EBOOT.BIN\""));

        let mut duckstation = LauncherInfo::new("duckstation");
        duckstation.executable = Some("flatpak run org.duckstation.DuckStation".into());
        duckstation.rom = Some("/roms/ps1/MetalGearSolid.chd".into());
        let ds_cmd = build(
            &Launcher {
                name: "MGS".into(),
                info: duckstation,
                settings: vec![],
            },
            &paths(),
        );
        assert!(ds_cmd.contains(
            "flatpak run org.duckstation.DuckStation -batch -fullscreen -- \"/roms/ps1/MetalGearSolid.chd\""
        ));

        let mut duckstation_native = LauncherInfo::new("duckstation");
        duckstation_native.rom = Some("/roms/ps1/Castlevania.cue".into());
        let ds_native_cmd = build(
            &Launcher {
                name: "SOTN".into(),
                info: duckstation_native,
                settings: vec![],
            },
            &paths(),
        );
        assert!(ds_native_cmd.contains(
            "\"duckstation-qt\" -batch -fullscreen -- \"/roms/ps1/Castlevania.cue\""
        ));

        let mut ppsspp = LauncherInfo::new("ppsspp");
        ppsspp.executable = Some("flatpak run org.ppsspp.PPSSPP".into());
        ppsspp.rom = Some("/roms/psp/Persona3.iso".into());
        let psp_cmd = build(
            &Launcher {
                name: "P3P".into(),
                info: ppsspp,
                settings: vec![],
            },
            &paths(),
        );
        assert!(psp_cmd.contains(
            "flatpak run org.ppsspp.PPSSPP --fullscreen \"/roms/psp/Persona3.iso\""
        ));

        let mut ppsspp_native = LauncherInfo::new("ppsspp");
        ppsspp_native.rom = Some("/roms/psp/CrisisCore.cso".into());
        let psp_native_cmd = build(
            &Launcher {
                name: "Crisis Core".into(),
                info: ppsspp_native,
                settings: vec![],
            },
            &paths(),
        );
        assert!(psp_native_cmd.contains("\"PPSSPPSDL\" --fullscreen \"/roms/psp/CrisisCore.cso\""));
    }

    #[test]
    fn flatpak_export_and_symlinked_rom_inject_filesystem_flags() {
        let root = std::env::temp_dir().join(format!(
            "mooncellarhub-flatpak-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let target_dir = root.join("sd_games/Wii");
        let link_parent = root.join("home_games");
        std::fs::create_dir_all(&target_dir).unwrap();
        std::fs::create_dir_all(&link_parent).unwrap();
        let rom_real = target_dir.join("Pandoras Tower.rvz");
        std::fs::write(&rom_real, b"").unwrap();
        let link_dir = link_parent.join("Wii");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&target_dir, &link_dir).unwrap();
        let rom_via_link = link_dir.join("Pandoras Tower.rvz");

        let mut dolphin = LauncherInfo::new("dolphin");
        dolphin.executable = Some("/var/lib/flatpak/exports/bin/org.DolphinEmu.dolphin-emu".into());
        dolphin.rom = Some(rom_via_link.to_string_lossy().into_owned());
        let cmd = build(
            &Launcher {
                name: "Pandora's Tower".into(),
                info: dolphin,
                settings: vec![],
            },
            &paths(),
        );

        let canon_dir = std::fs::canonicalize(&target_dir).unwrap();
        assert!(
            cmd.contains(&format!("--filesystem=\"{}\"", canon_dir.display())),
            "expected canonical --filesystem flag in: {cmd}"
        );
        assert!(
            cmd.contains("org.DolphinEmu.dolphin-emu -b -e"),
            "expected normalized flatpak run command in: {cmd}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn falls_back_to_configured_default_launcher_executables() {
        let root = std::env::temp_dir().join(format!(
            "mch-default-exec-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let p = HubPaths::with_root(&root);
        let mut cfg = crate::model::AppConfig::default();
        cfg.set_default_launcher_executables(std::collections::BTreeMap::from([
            ("pcsx2".to_string(), "/opt/pcsx2/PCSX2.AppImage".to_string()),
            ("wine".to_string(), "/opt/wine/bin/wine".to_string()),
        ]));
        crate::store::save_app_config(&p, &cfg).unwrap();

        let mut pcsx2 = LauncherInfo::new("pcsx2");
        pcsx2.rom = Some("/roms/ps2/Game.iso".into());
        let pcsx2_cmd = build(
            &Launcher {
                name: "PS2".into(),
                info: pcsx2,
                settings: vec![],
            },
            &p,
        );
        assert!(
            pcsx2_cmd.contains("\"/opt/pcsx2/PCSX2.AppImage\" -batch -fullscreen -- \"/roms/ps2/Game.iso\""),
            "unexpected pcsx2 cmd: {pcsx2_cmd}"
        );

        let mut wine = LauncherInfo::new("wine");
        wine.prefix = Some("/pfx/test".into());
        wine.exec = Some("/games/app.exe".into());
        let wine_cmd = build(
            &Launcher {
                name: "Win".into(),
                info: wine,
                settings: vec![],
            },
            &p,
        );
        assert!(
            wine_cmd.contains("\"/opt/wine/bin/wine\" \"/games/app.exe\""),
            "unexpected wine cmd: {wine_cmd}"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn pcsx2_places_add_arguments_before_double_dash_rom() {
        let mut info = LauncherInfo::new("pcsx2");
        info.executable = Some("/usr/bin/pcsx2-qt".into());
        info.rom = Some("/roms/ps2/Shadow.iso".into());
        let l = Launcher {
            name: "Shadow".into(),
            info,
            settings: vec![LauncherSetting {
                name: "Add arguments".into(),
                value: "-slowboot -nogui".into(),
            }],
        };
        let cmd = build(&l, &paths());
        assert_eq!(
            cmd,
            "\"/usr/bin/pcsx2-qt\" -batch -fullscreen -slowboot -nogui -- \"/roms/ps2/Shadow.iso\" &> /dev/null"
        );
    }

    #[test]
    fn duckstation_and_ppsspp_place_add_arguments_before_rom() {
        let mut ds = LauncherInfo::new("duckstation");
        ds.executable = Some("/usr/bin/duckstation-qt".into());
        ds.rom = Some("/roms/ps1/FF7.chd".into());
        let ds_cmd = build(
            &Launcher {
                name: "FF7".into(),
                info: ds,
                settings: vec![LauncherSetting {
                    name: "Add arguments".into(),
                    value: "-fastboot -nogui".into(),
                }],
            },
            &paths(),
        );
        assert_eq!(
            ds_cmd,
            "\"/usr/bin/duckstation-qt\" -batch -fullscreen -fastboot -nogui -- \"/roms/ps1/FF7.chd\" &> /dev/null"
        );

        let mut psp = LauncherInfo::new("ppsspp");
        psp.executable = Some("/usr/bin/PPSSPPSDL".into());
        psp.rom = Some("/roms/psp/GodOfWar.iso".into());
        let psp_cmd = build(
            &Launcher {
                name: "GoW".into(),
                info: psp,
                settings: vec![LauncherSetting {
                    name: "Add arguments".into(),
                    value: "--escape-exits".into(),
                }],
            },
            &paths(),
        );
        assert_eq!(
            psp_cmd,
            "\"/usr/bin/PPSSPPSDL\" --fullscreen --escape-exits \"/roms/psp/GodOfWar.iso\" &> /dev/null"
        );
    }

    #[test]
    fn flatpak_emulator_forwards_pre_env_via_env_flags() {
        let mut info = LauncherInfo::new("pcsx2");
        info.executable = Some("flatpak run net.pcsx2.PCSX2".into());
        info.rom = Some("/nonexistent/roms/Game.iso".into());
        let l = Launcher {
            name: "PS2 Flatpak".into(),
            info,
            settings: vec![
                LauncherSetting {
                    name: "Set Qt platform".into(),
                    value: "QT_QPA_PLATFORM=wayland".into(),
                },
                LauncherSetting {
                    name: "Disable VSync".into(),
                    value: "vblank_mode=0 __GL_SYNC_TO_VBLANK=0".into(),
                },
            ],
        };
        let cmd = build(&l, &paths());
        assert!(
            cmd.contains("flatpak run --env=QT_QPA_PLATFORM=wayland --env=vblank_mode=0 --env=__GL_SYNC_TO_VBLANK=0 net.pcsx2.PCSX2"),
            "expected forwarded --env flags in: {cmd}"
        );
    }

    #[test]
    fn legendary_supports_pre_launch_and_post_launch() {
        let mut info = LauncherInfo::new("legendary");
        info.id = Some("EpicApp".into());
        info.runner_type = Some("wine".into());
        info.runner = Some("/usr/bin/wine".into());
        info.pre_launch = Some("echo before".into());
        info.post_launch = Some("echo after".into());
        let l = Launcher {
            name: "Epic Game".into(),
            info,
            settings: vec![],
        };
        let cmd = build(&l, &paths());
        assert!(cmd.starts_with("echo before; "), "missing pre_launch: {cmd}");
        assert!(cmd.ends_with("; echo after"), "missing post_launch: {cmd}");
    }

    #[test]
    fn legendary_umu_wineland_skips_enable_wayland() {
        let mut info = LauncherInfo::new("legendary");
        info.id = Some("EpicApp".into());
        info.runner_type = Some("umu".into());
        info.runner = Some("/opt/compat/Wineland-10".into());
        let l = Launcher {
            name: "Epic Wineland".into(),
            info,
            settings: vec![LauncherSetting {
                name: "Enable Wayland".into(),
                value: "PROTON_ENABLE_WAYLAND=1".into(),
            }],
        };
        let cmd = build(&l, &paths());
        assert!(
            !cmd.contains("PROTON_ENABLE_WAYLAND=1"),
            "Wineland should skip Enable Wayland: {cmd}"
        );
    }

    #[test]
    fn proton_and_umu_mirror_lc_all_to_host_lc_all() {
        let mut umu_l = launcher("umu");
        umu_l.settings.push(LauncherSetting {
            name: "Add variables or commands".into(),
            value: "LC_ALL=ru_RU.UTF-8".into(),
        });
        let umu_cmd = build(&umu_l, &paths());
        assert!(
            umu_cmd.contains("HOST_LC_ALL=ru_RU.UTF-8"),
            "UMU should mirror LC_ALL to HOST_LC_ALL: {umu_cmd}"
        );

        let mut proton_l = launcher("proton");
        proton_l.settings.push(LauncherSetting {
            name: "Add variables or commands".into(),
            value: "LC_ALL=ja_JP.UTF-8".into(),
        });
        let proton_cmd = build(&proton_l, &paths());
        assert!(
            proton_cmd.contains("HOST_LC_ALL=ja_JP.UTF-8"),
            "Proton should mirror LC_ALL to HOST_LC_ALL: {proton_cmd}"
        );

        // Explicit HOST_LC_ALL must not be duplicated or overridden.
        umu_l.settings.push(LauncherSetting {
            name: "Set locale (HOST_LC_ALL)".into(),
            value: "HOST_LC_ALL=en_US.UTF-8".into(),
        });
        let explicit_cmd = build(&umu_l, &paths());
        assert!(explicit_cmd.contains("HOST_LC_ALL=en_US.UTF-8"));
        assert!(!explicit_cmd.contains("HOST_LC_ALL=ru_RU.UTF-8"));
    }

    #[test]
    fn proton_empty_runner_falls_back_to_installed_proton_tool() {
        let root = std::env::temp_dir().join(format!(
            "mooncellarhub-test-proton-fallback-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let p = HubPaths::with_root(&root);
        let compat_dir = p.primary_compatibility_dir().join("Proton-GE Latest");
        std::fs::create_dir_all(&compat_dir).unwrap();
        let proton_bin = compat_dir.join("proton");
        std::fs::write(&proton_bin, "#!/bin/sh\n").unwrap();

        let mut info = LauncherInfo::new("proton");
        info.exec = Some("/games/Game/Game.exe".into());
        let l = Launcher {
            name: "Fallback Proton".into(),
            info,
            settings: vec![],
        };
        let cmd = build(&l, &p);
        let _ = std::fs::remove_dir_all(&root);
        assert!(
            cmd.contains(&format!("\"{}\" run \"/games/Game/Game.exe\"", proton_bin.display())),
            "proton with empty runner should fall back to detected Proton binary: {cmd}"
        );
    }
}
