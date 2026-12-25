//! Launcher lifecycle: script/desktop generation, icons, executable discovery.

use crate::command;
use crate::model::Launcher;
use crate::paths::HubPaths;
use crate::sgdb::IconFetcher;
use crate::Reporter;
use anyhow::{Context, Result};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GenerateKind {
    All,
    Scripts,
    Desktop,
}

impl GenerateKind {
    pub fn label(self) -> &'static str {
        match self {
            GenerateKind::All => "launchers",
            GenerateKind::Scripts => "scripts",
            GenerateKind::Desktop => "desktop files",
        }
    }
}

pub fn category(launcher: &Launcher) -> String {
    launcher
        .info
        .category
        .clone()
        .filter(|c| {
            let t = c.trim();
            !t.is_empty() && !t.eq_ignore_ascii_case("undefined")
        })
        .unwrap_or_else(|| "General".to_string())
}

pub fn script_path(paths: &HubPaths, launcher: &Launcher) -> PathBuf {
    paths
        .scripts()
        .join(category(launcher))
        .join(format!("{}.sh", launcher.name))
}

pub fn desktop_path(paths: &HubPaths, launcher: &Launcher) -> PathBuf {
    paths.apps().join(format!("{}.desktop", launcher.name))
}

pub fn icon_path(paths: &HubPaths, launcher: &Launcher) -> PathBuf {
    paths.icons().join(format!("{}.ico", launcher.name))
}

pub const ICON_EXTENSIONS: [&str; 6] = ["ico", "png", "svg", "jpg", "jpeg", "webp"];

/// Finds an existing cached icon for `launcher_name` regardless of extension
/// (`.ico` first for backwards compatibility with `hlu-js`, then `.png`, `.svg`, etc.).
pub fn find_icon(paths: &HubPaths, launcher_name: &str) -> Option<PathBuf> {
    let icons_dir = paths.icons();
    for ext in ICON_EXTENSIONS {
        let candidate = icons_dir.join(format!("{}.{}", launcher_name, ext));
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Removes any previously cached icons for `launcher_name` across all known extensions.
pub fn remove_icons_for(paths: &HubPaths, launcher_name: &str) {
    let icons_dir = paths.icons();
    for ext in ICON_EXTENSIONS {
        let candidate = icons_dir.join(format!("{}.{}", launcher_name, ext));
        if candidate.is_file() {
            fs::remove_file(candidate).ok();
        }
    }
}

pub fn script_text(paths: &HubPaths, launcher: &Launcher) -> String {
    command::script_body(&command::build(launcher, paths))
}

/// Writes `<userPath>/Scripts/<category>/<name>.sh` and makes it executable.
pub fn write_script(paths: &HubPaths, launcher: &Launcher) -> Result<PathBuf> {
    let path = script_path(paths, launcher);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    }
    fs::write(&path, script_text(paths, launcher))
        .with_context(|| format!("cannot write {}", path.display()))?;
    let mut perms = fs::metadata(&path)?.permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&path, perms)?;
    Ok(path)
}

fn resolve_icon(paths: &HubPaths, launcher: &Launcher, provided: Option<&str>) -> String {
    if let Some(icon) = provided.filter(|i| !i.trim().is_empty()) {
        return icon.to_string();
    }
    if let Some(cached) = find_icon(paths, &launcher.name) {
        return cached.to_string_lossy().into_owned();
    }
    paths.image().to_string_lossy().into_owned()
}

/// Writes the `.desktop` entry, generating the script first when needed.
pub fn write_desktop(
    paths: &HubPaths,
    launcher: &Launcher,
    provided_icon: Option<&str>,
    icons: &IconFetcher,
    reporter: &dyn Reporter,
) -> Result<PathBuf> {
    let script = write_script(paths, launcher)?;
    let mut icon = resolve_icon(paths, launcher, provided_icon);
    if provided_icon.is_none() && icon == paths.image().to_string_lossy() {
        let cached = icon_path(paths, launcher);
        if icons.fetch_icon(&launcher.name, &cached).unwrap_or(false) {
            reporter.log(&format!("icon found for {}", launcher.name));
            icon = cached.to_string_lossy().into_owned();
        } else {
            reporter.log(&format!(
                "no SteamGridDB icon for {}, using MoonCellarHub icon",
                launcher.name
            ));
        }
    }

    let desktop = desktop_path(paths, launcher);
    if let Some(dir) = desktop.parent() {
        fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    }
    let body = format!(
        "[Desktop Entry]\nName={}\nExec=\"{}\"\nType=Application\nIcon={}\nCategories=MoonCellarHub;Games;\nKeywords=MoonCellarHub;\n",
        launcher.name,
        script.display(),
        icon
    );
    fs::write(&desktop, body).with_context(|| format!("cannot write {}", desktop.display()))?;
    let _ = fs::set_permissions(&desktop, fs::Permissions::from_mode(0o644));
    Ok(desktop)
}

pub fn generate(
    paths: &HubPaths,
    launcher: &Launcher,
    kind: GenerateKind,
    icons: &IconFetcher,
    reporter: &dyn Reporter,
) -> Result<()> {
    if matches!(kind, GenerateKind::All | GenerateKind::Scripts) {
        let path = write_script(paths, launcher)?;
        reporter.log(&format!("script: {}", path.display()));
    }
    if matches!(kind, GenerateKind::All | GenerateKind::Desktop) {
        let path = write_desktop(paths, launcher, None, icons, reporter)?;
        reporter.log(&format!("desktop: {}", path.display()));
    }
    Ok(())
}

pub fn generate_all(
    paths: &HubPaths,
    launchers: &[Launcher],
    kind: GenerateKind,
    icons: &IconFetcher,
    reporter: &dyn Reporter,
) -> Result<usize> {
    if matches!(kind, GenerateKind::All | GenerateKind::Scripts) {
        fs::remove_dir_all(paths.scripts()).ok();
        fs::create_dir_all(paths.scripts())?;
    }
    if matches!(kind, GenerateKind::All | GenerateKind::Desktop) {
        fs::remove_dir_all(paths.apps()).ok();
        fs::create_dir_all(paths.apps())?;
    }
    let mut done = 0;
    for (index, launcher) in launchers.iter().enumerate() {
        reporter.progress(index as f32 / launchers.len().max(1) as f32, &launcher.name);
        generate(paths, launcher, kind, icons, reporter)?;
        done += 1;
    }
    reporter.progress(1.0, &format!("{} {}", done, kind.label()));
    update_desktop_database(paths);
    Ok(done)
}

/// Removes the generated files of one launcher.
pub fn remove_generated(paths: &HubPaths, launcher: &Launcher, scripts: bool, desktop: bool) {
    if scripts {
        fs::remove_file(script_path(paths, launcher)).ok();
    }
    if desktop {
        fs::remove_file(desktop_path(paths, launcher)).ok();
        update_desktop_database(paths);
    }
}

pub fn update_desktop_database(paths: &HubPaths) {
    let _ = crate::shell::run(&format!(
        "update-desktop-database \"{}\"",
        paths.global_apps().display()
    ));
}

/// Executables next to the current one — the same "pick the right file"
/// helper the original script showed in the terminal.
pub fn executable_list(launcher: &Launcher) -> Vec<String> {
    let Some(dir) = launcher.info.exec_dir() else {
        return Vec::new();
    };
    let wine_like = launcher.info.is_wine_like();
    let mut files = Vec::new();
    let Ok(entries) = fs::read_dir(&dir) else {
        return files;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        if wine_like {
            let is_exe = path
                .extension()
                .map(|e| e.to_string_lossy().eq_ignore_ascii_case("exe"))
                .unwrap_or(false);
            if !is_exe {
                continue;
            }
        } else if meta.permissions().mode() & 0o111 == 0 {
            continue;
        }
        files.push(path.to_string_lossy().into_owned());
    }
    files.sort_by_key(|file| file.to_lowercase());
    files
}

/// Finds a launcher file inside a directory (used when the executable path has
/// no name yet, e.g. after dropping a folder).
pub fn first_executable(dir: &Path, wine_like: bool) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter(|path| {
            if wine_like {
                path.extension()
                    .map(|e| e.to_string_lossy().eq_ignore_ascii_case("exe"))
                    .unwrap_or(false)
            } else {
                true
            }
        })
        .collect();
    candidates.sort();
    candidates.into_iter().next()
}
