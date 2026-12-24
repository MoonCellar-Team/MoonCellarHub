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
    } else {
        format!("WINEPREFIX=\"{}\" \"{}\" {}", prefix, runner, command)
    }
}

/// Proton prefixes live one level deeper than the runner expects, and
/// winetricks needs an absolute path to `wine64` instead of the `proton` stub.
pub fn winetricks_command(
    paths: &HubPaths,
    kind: &str,
    prefix: &str,
    runner: &str,
    args: &str,
) -> String {
    let (real_prefix, real_runner) = if kind == "proton" {
        let wine64 = find_wine64(runner).unwrap_or_else(|| runner.to_string());
        (format!("{}/pfx", prefix), wine64)
    } else {
        (prefix.to_string(), runner.to_string())
    };
    let _ = paths;
    let args = args.trim();
    if args.is_empty() {
        format!(
            "WINEPREFIX=\"{}\" WINE=\"{}\" winetricks",
            real_prefix, real_runner
        )
    } else {
        format!(
            "WINEPREFIX=\"{}\" WINE=\"{}\" winetricks {}",
            real_prefix, real_runner, args
        )
    }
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
    fn winetricks_appends_pfx_for_proton() {
        let paths = HubPaths::with_root("/tmp/mooncellarhub-test-wine");
        let dir = std::env::temp_dir().join("mooncellarhub-test-proton/bin");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("wine64"), b"x").unwrap();
        let cmd = winetricks_command(
            &paths,
            "proton",
            "/p",
            &dir.join("proton").to_string_lossy(),
            "vcrun2019",
        );
        assert!(cmd.contains("WINEPREFIX=\"/p/pfx\""));
        assert!(cmd.contains("wine64"));
        assert!(cmd.ends_with("winetricks vcrun2019"));
    }

    #[test]
    fn create_prefix_uses_arch() {
        assert!(create_prefix_command("32bit", "/p", "/w").starts_with("WINEARCH=win32"));
        assert!(create_prefix_command("64bit", "/p", "/w").starts_with("WINEPREFIX="));
    }
}
