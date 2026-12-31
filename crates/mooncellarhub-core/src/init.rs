//! First-run setup: directories, default JSON, desktop menu integration.

use crate::model::{NamedPath, PrefixLists};
use crate::paths::HubPaths;
use anyhow::{Context, Result};
use std::fs;
use std::path::Path;

const APP_ICON: &[u8] = include_bytes!("../../../assets/app-icon.png");

const DIRECTORY_ENTRY: &str = "[Desktop Entry]\nType=Directory\nName=MoonCellarHub\n";
const MENU_ENTRY: &str = r#"<!DOCTYPE Menu PUBLIC "-//freedesktop//DTD Menu 1.0//EN" "http://www.freedesktop.org/standards/menu-spec/1.0/menu.dtd">
<Menu>
  <Name>Applications</Name>
  <Menu>
    <Name>MoonCellarHub</Name>
    <Directory>mooncellarhub.directory</Directory>
    <Include>
      <Category>MoonCellarHub</Category>
    </Include>
  </Menu>
</Menu>
"#;

/// Presents the app in the desktop menu next to the generated launchers.
pub fn ensure_layout(paths: &HubPaths) -> Result<()> {
    for dir in [
        paths.root().to_path_buf(),
        paths.scripts(),
        paths.icons(),
        paths.packages(),
        paths.releases(),
        paths.logs(),
        paths.history(),
        paths.proton(),
        paths.umu_prefix(),
        paths.apps(),
        paths.umu_dir(),
        paths.umu_components_dir(),
        paths.desktop_directories(),
        paths.menus(),
    ] {
        fs::create_dir_all(&dir).with_context(|| format!("cannot create {}", dir.display()))?;
    }

    if !paths.prefixes_file().exists() {
        let prefixes = PrefixLists {
            wine: vec![NamedPath {
                name: "Default".to_string(),
                path: paths.home().join(".wine").to_string_lossy().into_owned(),
            }],
            proton: vec![NamedPath {
                name: "Default".to_string(),
                path: paths.proton().to_string_lossy().into_owned(),
            }],
            umu: vec![NamedPath {
                name: "Default".to_string(),
                path: paths.umu_prefix().to_string_lossy().into_owned(),
            }],
        };
        crate::store::save_prefixes(paths, &prefixes)?;
    }
    if !paths.runners_file().exists() {
        let runners = PrefixLists {
            wine: vec![NamedPath {
                name: "Default".to_string(),
                path: "/usr/bin/wine".to_string(),
            }],
            proton: Vec::new(),
            umu: Vec::new(),
        };
        crate::store::save_runners(paths, &runners)?;
    }
    if !paths.launchers_file().exists() {
        crate::store::save_launchers(paths, &[])?;
    }

    write_if_missing(
        &paths.desktop_directories().join("mooncellarhub.directory"),
        &format!("{}Icon={}\n", DIRECTORY_ENTRY, paths.image().display()),
    )?;
    write_if_missing(&paths.menus().join("mooncellarhub.menu"), MENU_ENTRY)?;

    if !paths.image().exists() {
        fs::write(paths.image(), APP_ICON).context("cannot write MoonCellarHub.png")?;
    }

    let executable = app_executable();
    let entry = format!(
        "[Desktop Entry]\nName=MoonCellarHub\nComment=MoonCellarHub Game Launcher\nExec=\"{}\"\nIcon={}\nTerminal=false\nType=Application\nCategories=MoonCellarHub;Games;\n",
        executable,
        paths.image().display()
    );
    let entry_path = paths.global_apps().join("MoonCellarHub.desktop");
    // Replace a stale entry pointing at an older executable path.
    let stale = fs::read_to_string(&entry_path)
        .map(|current| current != entry && !current.contains(&executable))
        .unwrap_or(false);
    if stale {
        fs::write(&entry_path, &entry)
            .with_context(|| format!("cannot update {}", entry_path.display()))?;
    } else {
        write_if_missing(&entry_path, &entry)?;
    }

    crate::launcher_ops::update_desktop_database(paths);
    Ok(())
}

fn write_if_missing(path: &Path, body: &str) -> Result<()> {
    if path.exists() {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(path, body).with_context(|| format!("cannot write {}", path.display()))
}

fn app_executable() -> String {
    // `APPIMAGE` is set by the AppImage runtime and points at the single file
    // the user actually keeps; the mounted binary path is temporary.
    std::env::var("MOONCELLARHUB_EXEC")
        .ok()
        .filter(|value| !value.is_empty())
        .or_else(|| {
            std::env::var("APPIMAGE")
                .ok()
                .filter(|value| !value.is_empty())
        })
        .or_else(|| {
            std::env::current_exe()
                .ok()
                .map(|path| path.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| "mooncellarhub-tauri".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_seeds_defaults() {
        let root = std::env::temp_dir().join(format!("mooncellarhub-layout-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let paths = HubPaths::with_root(&root);
        std::env::set_var("MOONCELLARHUB_EXEC", "/usr/bin/mooncellarhub-tauri");
        ensure_layout(&paths).unwrap();

        assert!(paths.scripts().is_dir());
        assert!(paths.logs().is_dir());
        assert!(paths.prefixes_file().exists());
        assert!(paths.runners_file().exists());
        assert!(paths.launchers_file().exists());
        assert!(paths.image().exists());
        assert!(paths.menus().join("mooncellarhub.menu").exists());

        // A stale entry is replaced with one that launches this binary.
        let entry = paths.global_apps().join("MoonCellarHub.desktop");
        fs::write(&entry, "Exec=node /old/launcher\n").unwrap();
        ensure_layout(&paths).unwrap();
        let refreshed = fs::read_to_string(&entry).unwrap();
        assert!(
            refreshed.contains("Exec=\"/usr/bin/mooncellarhub-tauri\""),
            "{refreshed}"
        );

        // Inside an AppImage the menu entry must point at the AppImage itself.
        std::env::remove_var("MOONCELLARHUB_EXEC");
        std::env::set_var("APPIMAGE", "/home/deck/Apps/MoonCellarHub.AppImage");
        ensure_layout(&paths).unwrap();
        let packaged = fs::read_to_string(&entry).unwrap();
        assert!(
            packaged.contains("Exec=\"/home/deck/Apps/MoonCellarHub.AppImage\""),
            "{packaged}"
        );
        std::env::remove_var("APPIMAGE");

        let prefixes = crate::store::load_prefixes(&paths).unwrap();
        assert_eq!(prefixes.wine.len(), 1);
        assert_eq!(prefixes.proton[0].path, paths.proton().to_string_lossy());
        std::env::remove_var("MOONCELLARHUB_EXEC");
        let _ = fs::remove_dir_all(&root);
    }
}
