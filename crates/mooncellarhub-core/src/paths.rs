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

    /// True when data is redirected to an isolated directory (tests or portable runs).
    pub fn is_sandboxed(&self) -> bool {
        self.menu_root != self.home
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

    pub fn app_config_file(&self) -> PathBuf {
        self.root.join("app_config.json")
    }

    pub fn mooncellar_config_file(&self) -> PathBuf {
        self.root.join("mooncellar.json")
    }

    pub fn site_auth_file(&self) -> PathBuf {
        self.root.join("site-auth.json")
    }

    pub fn sources_cache_dir(&self) -> PathBuf {
        self.root.join("Cache").join("sources")
    }

    pub fn providers_cache_dir(&self) -> PathBuf {
        self.root.join("Cache").join("providers")
    }

    pub fn downloads_dir(&self) -> PathBuf {
        self.root.join("Downloads")
    }

    pub fn scripts(&self) -> PathBuf {
        self.root.join("Scripts")
    }

    pub fn icons(&self) -> PathBuf {
        self.root.join("Icons")
    }

    pub fn artwork(&self) -> PathBuf {
        self.root.join("Artwork")
    }

    pub fn banners(&self) -> PathBuf {
        self.artwork().join("banners")
    }

    pub fn posters(&self) -> PathBuf {
        self.artwork().join("posters")
    }

    pub fn heroes(&self) -> PathBuf {
        self.artwork().join("heroes")
    }

    pub fn logos(&self) -> PathBuf {
        self.artwork().join("logos")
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

    /// Default UMU prefix directory (`<root>/.umu`), kept separate from direct Proton (`.proton`).
    pub fn umu_prefix(&self) -> PathBuf {
        self.root.join(".umu")
    }

    /// Managed `umu-launcher` directory (`<root>/umu`).
    pub fn umu_dir(&self) -> PathBuf {
        self.root.join("umu")
    }

    /// Managed `umu-run` executable (`<root>/umu/umu-run`).
    pub fn umu_run(&self) -> PathBuf {
        self.umu_dir().join("umu-run")
    }

    pub fn umu_version_file(&self) -> PathBuf {
        self.umu_dir().join("version.txt")
    }

    pub fn umu_components_dir(&self) -> PathBuf {
        self.umu_dir().join("components")
    }

    pub fn umu_eac_dir(&self) -> PathBuf {
        self.umu_components_dir().join("eac")
    }

    pub fn umu_be_dir(&self) -> PathBuf {
        self.umu_components_dir().join("be")
    }

    pub fn umu_components_version_file(&self) -> PathBuf {
        self.umu_components_dir().join("version.txt")
    }

    /// Default base directory for new UMU / Wine prefixes created inside MoonCellarHub.
    pub fn prefixes_dir(&self) -> PathBuf {
        self.root.join("prefixes")
    }

    /// Legacy `hlu-js` data directory (`~/.local/share/Hist`).
    pub fn legacy_hlu_dir(&self) -> PathBuf {
        self.home.join(".local/share/Hist")
    }

    /// Legacy `hlu-js` `.desktop` directory (`~/.local/share/applications/HLU`).
    pub fn legacy_hlu_apps(&self) -> PathBuf {
        self.home.join(".local/share/applications/HLU")
    }

    /// Steam `compatibilitytools.d` directories used for discovering Proton builds
    /// (native Steam, Flatpak Steam, system-wide). Sandboxed runs stay inside `<root>/umu`.
    pub fn steam_compatibility_dirs(&self) -> Vec<PathBuf> {
        if self.is_sandboxed() {
            return vec![self.umu_dir().join("compatibilitytools.d")];
        }
        let mut candidates = Vec::new();
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
            candidates.push(PathBuf::from(xdg).join("Steam/compatibilitytools.d"));
        }
        candidates.push(self.home.join(".local/share/Steam/compatibilitytools.d"));
        candidates.push(self.home.join(".steam/root/compatibilitytools.d"));
        candidates.push(
            self.home
                .join(".var/app/com.valvesoftware.Steam/.local/share/Steam/compatibilitytools.d"),
        );
        candidates.push(
            self.home
                .join(".var/app/com.valvesoftware.Steam/.steam/root/compatibilitytools.d"),
        );
        candidates.push(PathBuf::from("/usr/share/steam/compatibilitytools.d"));

        let mut out = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for dir in candidates {
            let key = std::fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
            if seen.insert(key) {
                out.push(dir);
            }
        }
        out
    }

    /// Writable Steam `compatibilitytools.d` where downloaded Proton builds are installed,
    /// matching Faugus Launcher's `COMPATIBILITY_DIR` resolution.
    pub fn primary_compatibility_dir(&self) -> PathBuf {
        if self.is_sandboxed() {
            return self.umu_dir().join("compatibilitytools.d");
        }
        let native_base = std::env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| self.home.join(".local/share"))
            .join("Steam");
        let flatpak_base = self
            .home
            .join(".var/app/com.valvesoftware.Steam/.local/share/Steam");
        if !native_base.exists() && flatpak_base.exists() {
            flatpak_base.join("compatibilitytools.d")
        } else {
            native_base.join("compatibilitytools.d")
        }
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

    /// Candidate Steam `userdata` directories (native Steam + Flatpak Steam).
    /// Sandboxed runs stay inside `<root>/steam/userdata` so tests never touch real Steam.
    pub fn steam_userdata_dirs(&self) -> Vec<PathBuf> {
        if self.is_sandboxed() {
            return vec![self.root.join("steam/userdata")];
        }
        let mut candidates = Vec::new();
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
            candidates.push(PathBuf::from(xdg).join("Steam/userdata"));
        }
        candidates.push(self.home.join(".local/share/Steam/userdata"));
        candidates.push(self.home.join(".steam/steam/userdata"));
        candidates.push(self.home.join(".steam/root/userdata"));
        candidates.push(
            self.home
                .join(".var/app/com.valvesoftware.Steam/.local/share/Steam/userdata"),
        );
        candidates.push(
            self.home
                .join(".var/app/com.valvesoftware.Steam/.steam/steam/userdata"),
        );

        let mut out = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for dir in candidates {
            if !dir.is_dir() {
                continue;
            }
            let key = std::fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
            if seen.insert(key) {
                out.push(dir);
            }
        }
        out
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
