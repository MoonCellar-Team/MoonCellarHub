//! Filesystem layout used by MoonCellarHub.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct HubPaths {
    home: PathBuf,
    root: PathBuf,
    /// Where the `.desktop` files go. Normally `$HOME`, but a sandboxed root
    /// keeps them next to the data so tests never touch the real menu.
    menu_root: PathBuf,
}

impl HubPaths {
    /// `$HOME` + `~/.local/share/MoonCellarHub`, overridable with `MOONCELLARHUB_DATA_DIR`
    /// (used by the tests and by portable runs).
    pub fn detect() -> Self {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home"));
        let override_root = std::env::var_os("MOONCELLARHUB_DATA_DIR").map(PathBuf::from);
        Self::detect_with(home, override_root)
    }

    /// Pure variant of [`HubPaths::detect`] used by tests.
    ///
    /// An overridden data directory also owns the menu files, so portable runs
    /// and tests never rewrite the real application menu.
    pub fn detect_with(home: PathBuf, override_root: Option<PathBuf>) -> Self {
        match override_root {
            Some(root) => {
                let menu_root = root.clone();
                Self {
                    home,
                    root,
                    menu_root,
                }
            }
            None => Self {
                root: home.join(".local/share/MoonCellarHub"),
                menu_root: home.clone(),
                home,
            },
        }
    }

    pub fn with_root(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        Self {
            home: dirs::home_dir().unwrap_or_default(),
            menu_root: root.clone(),
            root,
        }
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn prefixes_file(&self) -> PathBuf {
        self.root.join("prefixes.json")
    }

    pub fn runners_file(&self) -> PathBuf {
        self.root.join("runners.json")
    }

    pub fn launchers_file(&self) -> PathBuf {
        self.root.join("launchers.json")
    }

    pub fn settings_file(&self) -> PathBuf {
        self.root.join("settings.json")
    }

    pub fn packages_file(&self) -> PathBuf {
        self.root.join("packages.json")
    }

    pub fn scripts(&self) -> PathBuf {
        self.root.join("Scripts")
    }

    pub fn icons(&self) -> PathBuf {
        self.root.join("Icons")
    }

    pub fn packages(&self) -> PathBuf {
        self.root.join("Packages")
    }

    pub fn releases(&self) -> PathBuf {
        self.packages().join("Releases")
    }

    pub fn history(&self) -> PathBuf {
        self.root.join(".history")
    }

    pub fn logs(&self) -> PathBuf {
        self.root.join(".logs")
    }

    pub fn proton(&self) -> PathBuf {
        self.root.join(".proton")
    }

    /// Where the `.desktop` files are installed.
    pub fn apps(&self) -> PathBuf {
        self.menu_root.join(".local/share/applications/MoonCellarHub")
    }

    pub fn desktop_directories(&self) -> PathBuf {
        self.menu_root.join(".local/share/desktop-directories")
    }

    pub fn menus(&self) -> PathBuf {
        self.menu_root.join(".config/menus/applications-merged")
    }

    pub fn global_apps(&self) -> PathBuf {
        self.menu_root.join(".local/share/applications")
    }

    /// Generic launcher icon.
    pub fn image(&self) -> PathBuf {
        self.root.join("MoonCellarHub.png")
    }

    pub fn legendary_dir(&self) -> PathBuf {
        self.home.join(".config/legendary")
    }

    /// Steam installation that Proton launchers point their
    /// `STEAM_COMPAT_CLIENT_INSTALL_PATH` at.
    pub fn steam_install_path(&self) -> String {
        let native = self.home.join(".steam/steam");
        let flatpak = self
            .home
            .join(".var/app/com.valvesoftware.Steam/.steam/steam");
        if native.exists() {
            native.to_string_lossy().into_owned()
        } else if flatpak.exists() {
            flatpak.to_string_lossy().into_owned()
        } else {
            String::new()
        }
    }

    pub fn is_flatpak_steam(&self) -> bool {
        !self.home.join(".steam/steam").exists()
            && self.home.join(".var/app/com.valvesoftware.Steam").exists()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_layout_uses_home() {
        let home = PathBuf::from("/home/user");
        let paths = HubPaths::detect_with(home.clone(), None);
        assert_eq!(paths.root(), home.join(".local/share/MoonCellarHub"));
        assert_eq!(paths.apps(), home.join(".local/share/applications/MoonCellarHub"));
        assert_eq!(paths.steam_install_path(), "");
    }

    #[test]
    fn overridden_root_is_sandboxed() {
        let sandbox = PathBuf::from("/tmp/mooncellarhub-sandbox");
        let paths = HubPaths::detect_with(PathBuf::from("/home/user"), Some(sandbox.clone()));
        assert_eq!(paths.root(), sandbox);
        assert!(paths.apps().starts_with(&sandbox));
        assert!(paths.menus().starts_with(&sandbox));
        assert!(paths.global_apps().starts_with(&sandbox));
        assert!(paths.desktop_directories().starts_with(&sandbox));
        assert_eq!(
            paths.legendary_dir(),
            PathBuf::from("/home/user/.config/legendary")
        );
    }
}
