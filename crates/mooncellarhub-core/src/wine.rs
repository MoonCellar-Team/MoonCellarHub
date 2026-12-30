//! Wine/Proton helpers: prefix commands, winetricks, DXVK and vkd3d installs.

use crate::model::NamedPath;
use crate::paths::HubPaths;
use crate::shell;
use std::path::{Path, PathBuf};

/// Commands offered by the "prefix commands" helper.
pub const PREFIX_COMMANDS: [&str; 8] = [
    "winecfg",
    "control",
    "taskmgr",
    "explorer",
    "uninstaller",
    "regedit",
    "wineserver -k",
    "wineserver -k9",
];

pub fn steam_compat_path(paths: &HubPaths) -> String {
    let detected = paths.steam_install_path();
    if detected.is_empty() {
        paths
            .home()
            .join(".steam/steam")
            .to_string_lossy()
            .into_owned()
    } else {
        detected
    }
}

/// Command that runs `command` inside `prefix` with the selected runner.
pub fn prefix_command(
    paths: &HubPaths,
    kind: &str,
    prefix: &str,
    runner: &str,
    command: &str,
) -> String {
    if kind == "proton" {
        format!(
            "STEAM_COMPAT_CLIENT_INSTALL_PATH=\"{}\" STEAM_COMPAT_DATA_PATH=\"{}\" \"{}\" run {}",
            steam_compat_path(paths),
            prefix,
            runner,
            command
        )
    } else if kind == "umu" {
        let proton = crate::umu::normalize_proton_path(runner, paths);
        let trimmed = command.trim();
        if trimmed.starts_with("wineserver") {
            if let Some(ws) = crate::umu::find_wineserver(&proton) {
                let rest = trimmed.strip_prefix("wineserver").unwrap_or("").trim();
                if rest.is_empty() {
                    return format!("WINEPREFIX=\"{}\" \"{}\"", prefix, ws);
                }
                return format!("WINEPREFIX=\"{}\" \"{}\" {}", prefix, ws, rest);
            }
        }
        let umu_bin = crate::umu::umu_run_command_path(paths);
        let unquoted = trimmed.trim_matches('"').trim_matches('\'');
        if unquoted.to_lowercase().ends_with(".reg") && !trimmed.starts_with("regedit") {
            return format!(
                "UMU_USE_STEAM=1 UMU_CONTAINER_NSENTER=1 WINEPREFIX=\"{}\" PROTONPATH=\"{}\" \"{}\" regedit \"{}\"",
                prefix, proton, umu_bin, unquoted
            );
        }
        let quoted_cmd = if Path::new(trimmed).is_file() {
            format!("\"{}\"", trimmed)
        } else {
            trimmed.to_string()
        };
        format!(
            "UMU_USE_STEAM=1 UMU_CONTAINER_NSENTER=1 WINEPREFIX=\"{}\" PROTONPATH=\"{}\" \"{}\" {}",
            prefix, proton, umu_bin, quoted_cmd
        )
    } else {
        format!("WINEPREFIX=\"{}\" \"{}\" {}", prefix, runner, command)
    }
}

/// Builds the shell command to run `winetricks` for the given runner kind:
/// - `umu`: runs through `umu-run` (`GAMEID="winetricks-gui"` when args are empty,
///   or `umu-run winetricks <args>` otherwise).
/// - `proton`: runs through the Proton launcher (`<proton> run "$@"`) via a temporary
///   `WINE` wrapper with `STEAM_COMPAT_*` and Proton's `WINESERVER`.
/// - `wine`: runs `winetricks` directly with `WINEPREFIX` and `WINE`.
pub fn winetricks_command(
    paths: &HubPaths,
    kind: &str,
    prefix: &str,
    runner: &str,
    args: &str,
) -> String {
    let args = args.trim();
    if kind == "umu" {
        let proton = crate::umu::normalize_proton_path(runner, paths);
        let umu_bin = crate::umu::umu_run_command_path(paths);
        let path_prefix = match crate::packages::resolve_winetricks(paths) {
            Some((bin, false)) => bin
                .parent()
                .map(|dir| format!("PATH=\"{}:$PATH\" ", dir.display()))
                .unwrap_or_default(),
            _ => String::new(),
        };
        if args.is_empty() {
            return format!(
                "{}UMU_USE_STEAM=1 UMU_CONTAINER_NSENTER=1 WINEPREFIX=\"{}\" GAMEID=\"winetricks-gui\" STORE=\"none\" PROTONPATH=\"{}\" \"{}\" \"\"",
                path_prefix, prefix, proton, umu_bin
            );
        }
        return format!(
            "{}UMU_USE_STEAM=1 UMU_CONTAINER_NSENTER=1 WINEPREFIX=\"{}\" PROTONPATH=\"{}\" \"{}\" winetricks {}",
            path_prefix, prefix, proton, umu_bin, args
        );
    }

    let winetricks_bin = crate::packages::winetricks_command_path(paths);
    if kind == "proton" {
        let proton_bin = resolve_proton_executable(runner);
        let proton_wine = find_proton_wine(&proton_bin);
        let wineserver = Path::new(&proton_bin)
            .parent()
            .and_then(|dir| crate::umu::find_wineserver(&dir.to_string_lossy()));

        let wrapper_body = match proton_wine {
            Some(wb) => format!(
                "#!/bin/sh\nif [ \"${{1:-}}\" = \"--version\" ]; then exec \"{}\" --version; fi\nexec \"{}\" run \"$@\"",
                wb, proton_bin
            ),
            None => format!("#!/bin/sh\nexec \"{}\" run \"$@\"", proton_bin),
        };
        let escaped_body = wrapper_body.replace('\'', "'\\''");

        let mut env_parts = vec![
            format!("STEAM_COMPAT_CLIENT_INSTALL_PATH=\"{}\"", steam_compat_path(paths)),
            format!("STEAM_COMPAT_DATA_PATH=\"{}\"", prefix),
            format!("WINEPREFIX=\"{}/pfx\"", prefix),
            "WINE=\"$wt_wrap/wine\"".to_string(),
        ];
        if let Some(ws) = wineserver {
            env_parts.push(format!("WINESERVER=\"{}\"", ws));
        }
        let invoke = if args.is_empty() {
            format!("{} {}", env_parts.join(" "), winetricks_bin)
        } else {
            format!("{} {} {}", env_parts.join(" "), winetricks_bin, args)
        };
        return format!(
            "wt_wrap=$(mktemp -d) && trap 'rm -rf \"$wt_wrap\"' EXIT && printf '%s\\n' '{}' > \"$wt_wrap/wine\" && chmod +x \"$wt_wrap/wine\" && {}",
            escaped_body, invoke
        );
    }

    if args.is_empty() {
        format!(
            "WINEPREFIX=\"{}\" WINE=\"{}\" {}",
            prefix, runner, winetricks_bin
        )
    } else {
        format!(
            "WINEPREFIX=\"{}\" WINE=\"{}\" {} {}",
            prefix, runner, winetricks_bin, args
        )
    }
}

pub fn resolve_proton_executable(runner: &str) -> String {
    let p = Path::new(runner);
    if p.is_dir() {
        let candidate = p.join("proton");
        if candidate.is_file() {
            return candidate.to_string_lossy().into_owned();
        }
    }
    runner.to_string()
}

fn find_proton_wine(proton_bin: &str) -> Option<String> {
    if let Some(dir) = Path::new(proton_bin).parent() {
        for rel in [
            "files/bin/wine",
            "dist/bin/wine",
            "files/bin/wine64",
            "dist/bin/wine64",
        ] {
            let cand = dir.join(rel);
            if cand.is_file() {
                return Some(cand.to_string_lossy().into_owned());
            }
        }
    }
    find_wine64(proton_bin)
}

/// `wine64` inside a Proton runner directory (first match, like the original
/// `glob('**/wine64')[0]`).
pub fn find_wine64(runner: &str) -> Option<String> {
    let start = Path::new(runner).parent()?;
    for entry in walkdir::WalkDir::new(start)
        .max_depth(8)
        .follow_links(false)
        .into_iter()
        .flatten()
    {
        if entry.file_type().is_file() && entry.file_name() == "wine64" {
            return Some(entry.path().to_string_lossy().into_owned());
        }
    }
    None
}

pub fn create_prefix_command(arch: &str, prefix: &str, runner: &str) -> String {
    if arch == "32bit" {
        format!(
            "WINEARCH=win32 WINEPREFIX=\"{}\" \"{}\" wineboot -u",
            prefix, runner
        )
    } else {
        format!("WINEPREFIX=\"{}\" \"{}\" wineboot -u", prefix, runner)
    }
}

/// Kind-aware prefix initialization (`umu` initializes via `umu-run wineboot -u`).
pub fn create_prefix_command_for(
    paths: &HubPaths,
    kind: &str,
    arch: &str,
    prefix: &str,
    runner: &str,
) -> String {
    if kind == "umu" {
        let proton = crate::umu::normalize_proton_path(runner, paths);
        let umu_bin = crate::umu::umu_run_command_path(paths);
        if arch == "32bit" || arch == "win32" {
            format!(
                "UMU_USE_STEAM=1 UMU_CONTAINER_NSENTER=1 WINEARCH=win32 WINEPREFIX=\"{}\" PROTONPATH=\"{}\" \"{}\" wineboot -u",
                prefix, proton, umu_bin
            )
        } else {
            format!(
                "UMU_USE_STEAM=1 UMU_CONTAINER_NSENTER=1 WINEPREFIX=\"{}\" PROTONPATH=\"{}\" \"{}\" wineboot -u",
                prefix, proton, umu_bin
            )
        }
    } else if arch == "win32" {
        create_prefix_command("32bit", prefix, runner)
    } else {
        create_prefix_command(arch, prefix, runner)
    }
}
pub fn dxvk_git_command(paths: &HubPaths, prefix: &str, runner: &str) -> String {
    let source = paths.packages().join("dxvk/dlls/dxvk-master");
    copy_dlls(&source, prefix, runner)
}

pub fn dxvk_release_command(paths: &HubPaths, prefix: &str, runner: &str) -> String {
    let source = paths.releases().join("dxvk");
    copy_dlls(&source, prefix, runner)
}

fn copy_dlls(source: &Path, prefix: &str, runner: &str) -> String {
    format!(
        "cp \"{}/x64/\"*.dll \"{}/drive_c/windows/system32\"; cp \"{}/x32/\"*.dll \"{}/drive_c/windows/syswow64\"; WINEPREFIX=\"{}\" \"{}\" wineboot -u",
        source.display(),
        prefix,
        source.display(),
        prefix,
        prefix,
        runner
    )
}

pub fn vkd3d_git_command(paths: &HubPaths, prefix: &str, runner: &str) -> String {
    let script = paths
        .packages()
        .join("vkd3d-proton/dlls/vkd3d-proton-master/setup_vkd3d_proton.sh");
    let runner_dir = Path::new(runner)
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    format!(
        "WINEPREFIX=\"{}\" PATH=\"{}:$PATH\" WINELOADER=\"{}\" \"{}\" install",
        prefix,
        runner_dir,
        runner,
        script.display()
    )
}

pub fn vkd3d_release_command(paths: &HubPaths, prefix: &str) -> String {
    let script = paths.releases().join("vkd3d-proton/setup_vkd3d_proton.sh");
    format!("WINEPREFIX=\"{}\" \"{}\" install", prefix, script.display())
}

pub fn mf_command(paths: &HubPaths) -> String {
    format!(
        "cd \"{}\" && ./mf-install.sh uninstall",
        paths.packages().join("mf-install").display()
    )
}

pub fn mf_cab_command(paths: &HubPaths) -> String {
    format!(
        "cd \"{}\" && ./install-mf-64.sh uninstall",
        paths.packages().join("mf-installcab").display()
    )
}

/// The default Proton prefix created by `ensure_paths` (`<userPath>/.proton`).
pub fn default_proton_prefix(paths: &HubPaths) -> String {
    paths.proton().to_string_lossy().into_owned()
}

/// After GE-Wine is unpacked its runner is registered automatically.
pub fn ge_wine_runner(paths: &HubPaths) -> Option<NamedPath> {
    let path = paths.packages().join("GE-Wine/bin/wine");
    path.exists().then(|| NamedPath {
        name: "GE-Wine".to_string(),
        path: path.to_string_lossy().into_owned(),
    })
}

/// Directory listing helper for the "add runner" dialog: executables called
/// `wine` below the chosen folder.
pub fn wine_candidates(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in walkdir::WalkDir::new(dir)
        .max_depth(6)
        .follow_links(false)
        .into_iter()
        .flatten()
    {
        if entry.file_type().is_file() && entry.file_name() == "wine" {
            found.push(entry.path().to_path_buf());
        }
    }
    found.sort();
    found
}

/// True when the prefix looks like a real wine prefix.
pub fn is_prefix(path: &Path) -> bool {
    path.join("drive_c").exists() || path.join("system.reg").exists()
}

/// Steam wine prefixes are offered as presets in the prefix selector.
pub fn steam_prefix_presets(paths: &HubPaths) -> Vec<NamedPath> {
    crate::detect::steam_wine_presets(paths)
}

pub fn run_prefix_command(command: &str) -> crate::shell::Output {
    shell::run(command)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wine_prefix_command_sets_prefix() {
        let paths = HubPaths::with_root("/tmp/mooncellarhub-test-wine");
        let cmd = prefix_command(&paths, "wine", "/p", "/usr/bin/wine", "winecfg");
        assert_eq!(cmd, "WINEPREFIX=\"/p\" \"/usr/bin/wine\" winecfg");
    }

    #[test]
    fn proton_prefix_command_uses_compat_vars() {
        let paths = HubPaths::with_root("/tmp/mooncellarhub-test-wine");
        let cmd = prefix_command(&paths, "proton", "/p", "/r/proton", "winecfg");
        assert!(cmd.contains("STEAM_COMPAT_DATA_PATH=\"/p\""));
        assert!(cmd.ends_with("\"/r/proton\" run winecfg"));
    }

    #[test]
    fn winetricks_runs_through_proton_wrapper() {
        let paths = HubPaths::with_root("/tmp/mooncellarhub-test-wine");
        let root = std::env::temp_dir().join("mooncellarhub-test-proton-wrap");
        let bin_dir = root.join("files/bin");
        std::fs::create_dir_all(&bin_dir).unwrap();
        std::fs::write(root.join("proton"), b"#!/bin/sh\n").unwrap();
        std::fs::write(bin_dir.join("wine"), b"x").unwrap();
        std::fs::write(bin_dir.join("wineserver"), b"x").unwrap();

        let cmd = winetricks_command(
            &paths,
            "proton",
            "/p",
            &root.join("proton").to_string_lossy(),
            "vcrun2019",
        );
        assert!(cmd.contains("STEAM_COMPAT_CLIENT_INSTALL_PATH="));
        assert!(cmd.contains("STEAM_COMPAT_DATA_PATH=\"/p\""));
        assert!(cmd.contains("WINEPREFIX=\"/p/pfx\""));
        assert!(cmd.contains("WINE=\"$wt_wrap/wine\""));
        assert!(cmd.contains("WINESERVER=\""));
        assert!(cmd.contains("proton\" run \"$@\""));
        assert!(cmd.contains("files/bin/wine\" --version"));
        assert!(cmd.ends_with("winetricks vcrun2019"));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn create_prefix_uses_arch() {
        assert!(create_prefix_command("32bit", "/p", "/w").starts_with("WINEARCH=win32"));
        assert!(create_prefix_command("64bit", "/p", "/w").starts_with("WINEPREFIX="));
    }

    #[test]
    fn umu_prefix_and_winetricks_commands() {
        let paths = HubPaths::with_root("/tmp/mooncellarhub-test-wine");
        let cfg = prefix_command(&paths, "umu", "/p", "/compat/GE-Proton", "winecfg");
        assert!(cfg.contains("WINEPREFIX=\"/p\""));
        assert!(cfg.contains("PROTONPATH=\"/compat/GE-Proton\""));
        assert!(cfg.contains("umu-run\" winecfg"));

        let reg = prefix_command(&paths, "umu", "/p", "/compat/GE-Proton", "/tmp/fix.reg");
        assert!(reg.contains("umu-run\" regedit \"/tmp/fix.reg\""));

        let wt_gui = winetricks_command(&paths, "umu", "/p", "/compat/GE-Proton", "");
        assert!(wt_gui.contains("GAMEID=\"winetricks-gui\""));
        assert!(wt_gui.contains("STORE=\"none\""));

        let wt_cli = winetricks_command(&paths, "umu", "/p", "/compat/GE-Proton", "vcrun2022");
        assert!(wt_cli.ends_with("winetricks vcrun2022"));

        let init = create_prefix_command_for(&paths, "umu", "win32", "/p", "/compat/GE-Proton");
        assert!(init.contains("WINEARCH=win32"));
        assert!(init.contains("wineboot -u"));
    }
}
