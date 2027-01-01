//! JSON persistence: reading (with defaults) and atomic writing.

use crate::model::*;
use crate::paths::HubPaths;
use anyhow::{Context, Result};
use std::collections::HashMap;
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

#[derive(Clone, PartialEq, Eq)]
struct FileStamp {
    modified: Option<SystemTime>,
    len: u64,
    #[cfg(unix)]
    ino: u64,
}

fn file_stamp(path: &Path) -> Option<FileStamp> {
    let meta = fs::metadata(path).ok()?;
    Some(FileStamp {
        modified: meta.modified().ok(),
        len: meta.len(),
        #[cfg(unix)]
        ino: meta.ino(),
    })
}

fn app_config_cache() -> &'static Mutex<HashMap<PathBuf, (FileStamp, AppConfig)>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, (FileStamp, AppConfig)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn launchers_cache() -> &'static Mutex<HashMap<PathBuf, (FileStamp, Vec<Launcher>)>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, (FileStamp, Vec<Launcher>)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn settings_catalog_cache() -> &'static Mutex<HashMap<PathBuf, (Option<FileStamp>, Vec<SettingGroup>)>>
{
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, (Option<FileStamp>, Vec<SettingGroup>)>>> =
        OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn prefixes_cache() -> &'static Mutex<HashMap<PathBuf, (FileStamp, PrefixLists)>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, (FileStamp, PrefixLists)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Process-wide lock serializing read-modify-write updates to `app_config.json`.
pub fn app_config_io_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

pub fn read_json<T: serde::de::DeserializeOwned + Default>(path: &Path) -> Result<T> {
    if !path.exists() {
        return Ok(T::default());
    }
    let raw =
        fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    if raw.trim().is_empty() {
        return Ok(T::default());
    }
    serde_json::from_str(&raw).with_context(|| format!("cannot parse {}", path.display()))
}

/// Atomic write: temp file in the same directory, then rename. Keeps the
/// launchers file valid even if the process is killed mid-write.
pub fn write_json<T: serde::Serialize + ?Sized>(path: &Path, value: &T) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    }
    let body = serde_json::to_string_pretty(value)? + "\n";
    let tmp = crate::util::unique_temp_path(path, "json");
    fs::write(&tmp, body).with_context(|| format!("cannot write {}", tmp.display()))?;
    if let Err(err) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(err).with_context(|| format!("cannot replace {}", path.display()));
    }
    if let Ok(mut map) = app_config_cache().lock() {
        map.remove(path);
    }
    if let Ok(mut map) = launchers_cache().lock() {
        map.remove(path);
    }
    if let Ok(mut map) = settings_catalog_cache().lock() {
        map.remove(path);
    }
    if let Ok(mut map) = prefixes_cache().lock() {
        map.remove(path);
    }
    Ok(())
}

pub fn load_prefixes(paths: &HubPaths) -> Result<PrefixLists> {
    let path = paths.prefixes_file();
    let stamp = file_stamp(&path);
    if let Some(ref st) = stamp {
        if let Ok(map) = prefixes_cache().lock() {
            if let Some((cached_stamp, cached)) = map.get(&path) {
                if cached_stamp == st {
                    return Ok(cached.clone());
                }
            }
        }
    }
    if !path.exists() {
        return Ok(PrefixLists::default());
    }
    let raw =
        fs::read_to_string(&path).with_context(|| format!("cannot read {}", path.display()))?;
    if raw.trim().is_empty() {
        return Ok(PrefixLists::default());
    }
    let val: serde_json::Value = serde_json::from_str(&raw)
        .with_context(|| format!("cannot parse {}", path.display()))?;
    let has_umu_key = val.as_object().is_some_and(|m| m.contains_key("umu"));
    let mut lists: PrefixLists = serde_json::from_value(val)
        .with_context(|| format!("cannot decode {}", path.display()))?;
    if !has_umu_key {
        lists.umu.push(NamedPath {
            name: "Default".to_string(),
            path: paths.umu_prefix().to_string_lossy().into_owned(),
        });
    }
    if let Some(st) = stamp {
        if let Ok(mut map) = prefixes_cache().lock() {
            map.insert(path, (st, lists.clone()));
        }
    }
    Ok(lists)
}

pub fn save_prefixes(paths: &HubPaths, value: &PrefixLists) -> Result<()> {
    write_json(&paths.prefixes_file(), value)
}

pub fn load_runners(paths: &HubPaths) -> Result<PrefixLists> {
    read_json(&paths.runners_file())
}

pub fn save_runners(paths: &HubPaths, value: &PrefixLists) -> Result<()> {
    write_json(&paths.runners_file(), value)
}

pub fn load_settings_catalog(paths: &HubPaths) -> Result<Vec<SettingGroup>> {
    let file = paths.settings_file();
    let stamp = file_stamp(&file);
    if let Ok(map) = settings_catalog_cache().lock() {
        if let Some((cached_stamp, cached)) = map.get(&file) {
            if cached_stamp == &stamp {
                return Ok(cached.clone());
            }
        }
    }
    let groups: Vec<SettingGroup> = read_json(&file)?;
    let augmented = crate::settings::augment_with_umu_defaults(groups);
    if let Ok(mut map) = settings_catalog_cache().lock() {
        map.insert(file, (stamp, augmented.clone()));
    }
    Ok(augmented)
}

pub fn load_packages(paths: &HubPaths) -> Result<PackagesFile> {
    let mut pkgs: PackagesFile = read_json(&paths.packages_file())?;
    for name in crate::packages::OBSOLETE_GIT_PACKAGES {
        pkgs.git.remove(name);
    }
    for name in crate::packages::OBSOLETE_RELEASE_PACKAGES {
        pkgs.release.remove(name);
    }
    Ok(pkgs)
}

pub fn load_launchers(paths: &HubPaths) -> Result<Vec<Launcher>> {
    let file = paths.launchers_file();
    let stamp = file_stamp(&file);
    if let Some(ref st) = stamp {
        if let Ok(map) = launchers_cache().lock() {
            if let Some((cached_stamp, cached)) = map.get(&file) {
                if cached_stamp == st {
                    return Ok(cached.clone());
                }
            }
        }
    }
    let mut launchers: Vec<Launcher> = read_json(&file)?;
    launchers.retain(|l| !l.name.trim().is_empty());
    sort_launchers(&mut launchers);
    if let Some(st) = stamp {
        if let Ok(mut map) = launchers_cache().lock() {
            map.insert(file, (st, launchers.clone()));
        }
    } else if let Ok(mut map) = launchers_cache().lock() {
        map.remove(&file);
    }
    Ok(launchers)
}

pub fn save_launchers(paths: &HubPaths, value: &[Launcher]) -> Result<()> {
    write_json(&paths.launchers_file(), value)
}

pub fn load_app_config(paths: &HubPaths) -> Result<AppConfig> {
    let file = paths.app_config_file();
    let stamp = file_stamp(&file);
    if let Some(ref st) = stamp {
        if let Ok(map) = app_config_cache().lock() {
            if let Some((cached_stamp, cached)) = map.get(&file) {
                if cached_stamp == st {
                    return Ok(cached.clone());
                }
            }
        }
    }
    let cfg: AppConfig = read_json(&file)?;
    if let Some(st) = stamp {
        if let Ok(mut map) = app_config_cache().lock() {
            map.insert(file, (st, cfg.clone()));
        }
    } else if let Ok(mut map) = app_config_cache().lock() {
        map.remove(&file);
    }
    Ok(cfg)
}

pub fn save_app_config(paths: &HubPaths, value: &AppConfig) -> Result<()> {
    write_json(&paths.app_config_file(), value)
}

/// Atomically loads `app_config.json`, applies `mutate`, and saves it back under a shared lock.
pub fn update_app_config<F>(paths: &HubPaths, mutate: F) -> Result<AppConfig>
where
    F: FnOnce(&mut AppConfig),
{
    let _guard = app_config_io_lock().lock().unwrap_or_else(|e| e.into_inner());
    let mut cfg = load_app_config(paths)?;
    mutate(&mut cfg);
    save_app_config(paths, &cfg)?;
    Ok(cfg)
}

pub fn sort_launchers(launchers: &mut [Launcher]) {
    launchers.sort_by(|a, b| {
        let by_name = a.name.to_lowercase().cmp(&b.name.to_lowercase());
        if by_name.is_eq() {
            let ca = a.info.category.clone().unwrap_or_default();
            let cb = b.info.category.clone().unwrap_or_default();
            ca.to_lowercase().cmp(&cb.to_lowercase())
        } else {
            by_name
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_config_defaults_to_close_to_tray_and_roundtrips() {
        let root = std::env::temp_dir().join(format!(
            "mooncellarhub-app-config-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        let paths = HubPaths::with_root(&root);

        let initial = load_app_config(&paths).unwrap();
        assert!(initial.close_to_tray);
        assert_eq!(initial.language, "en");
        assert_eq!(initial.window_size, None);

        let updated = AppConfig {
            close_to_tray: false,
            language: "ru".to_string(),
            recent_launchers: vec!["Hades II".to_string(), "Ghostrunner".to_string()],
            window_size: Some(WindowSize {
                width: 1440,
                height: 900,
                maximized: true,
            }),
            launcher_playtime: std::collections::BTreeMap::from([("Hades II".to_string(), 3665)]),
            default_launcher_executables: std::collections::BTreeMap::from([(
                "pcsx2".to_string(),
                "/opt/PCSX2.AppImage".to_string(),
            )]),
        };
        save_app_config(&paths, &updated).unwrap();
        assert_eq!(load_app_config(&paths).unwrap(), updated);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn window_size_sanitizes_bounds_and_rejects_zero() {
        assert_eq!(
            WindowSize {
                width: 0,
                height: 760,
                maximized: false,
            }
            .sanitized(None),
            None
        );
        assert_eq!(
            WindowSize {
                width: 400,
                height: 300,
                maximized: false,
            }
            .sanitized(None),
            Some(WindowSize {
                width: MIN_WINDOW_WIDTH,
                height: MIN_WINDOW_HEIGHT,
                maximized: false,
            })
        );
        assert_eq!(
            WindowSize {
                width: 2560,
                height: 1440,
                maximized: true,
            }
            .sanitized(Some((1280, 800))),
            Some(WindowSize {
                width: 1280,
                height: 800,
                maximized: true,
            })
        );
    }

    #[test]
    fn recent_launchers_keeps_five_most_recent_unique_entries() {
        let mut cfg = AppConfig::default();
        for name in ["A", "B", "C", "D", "E", "F", "C"] {
            cfg.record_recent_launcher(name);
        }
        assert_eq!(cfg.recent_launchers, vec!["C", "F", "E", "D", "B"]);

        cfg.rename_recent_launcher("E", "E2");
        assert_eq!(cfg.recent_launchers, vec!["C", "F", "E2", "D", "B"]);

        let existing: Vec<String> = ["B", "C", "E2"].iter().map(|s| s.to_string()).collect();
        assert_eq!(cfg.recent_existing_launchers(&existing), vec!["C", "E2", "B"]);
    }

    #[test]
    fn launcher_playtime_accumulates_renames_and_removes() {
        let mut cfg = AppConfig::default();
        assert_eq!(cfg.playtime_for("Hades II"), 0);

        cfg.add_playtime("Hades II", 120);
        cfg.add_playtime("Hades II", 45);
        cfg.add_playtime("Hades II", 0);
        assert_eq!(cfg.playtime_for("Hades II"), 165);

        cfg.rename_launcher_playtime("Hades II", "Hades 2");
        assert_eq!(cfg.playtime_for("Hades II"), 0);
        assert_eq!(cfg.playtime_for("Hades 2"), 165);

        cfg.remove_launcher_playtime("Hades 2");
        assert_eq!(cfg.playtime_for("Hades 2"), 0);
    }

    #[test]
    fn launcher_favorite_flag_persists_and_defaults_to_false() {
        let root = std::env::temp_dir().join(format!(
            "mooncellarhub-favorite-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        let paths = HubPaths::with_root(&root);

        let mut fav_info = LauncherInfo::new("proton");
        fav_info.favorite = true;
        let regular_info = LauncherInfo::new("linux");

        let initial = vec![
            Launcher {
                name: "Elden Ring".to_string(),
                info: fav_info,
                settings: vec![],
            },
            Launcher {
                name: "Hollow Knight".to_string(),
                info: regular_info,
                settings: vec![],
            },
        ];
        save_launchers(&paths, &initial).unwrap();

        let raw = fs::read_to_string(paths.launchers_file()).unwrap();
        assert!(raw.contains("\"favorite\": true"));
        assert!(!raw.contains("\"favorite\": false"));

        let loaded = load_launchers(&paths).unwrap();
        assert_eq!(loaded.len(), 2);
        assert!(loaded.iter().find(|l| l.name == "Elden Ring").unwrap().info.favorite);
        assert!(!loaded.iter().find(|l| l.name == "Hollow Knight").unwrap().info.favorite);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn load_packages_filters_obsolete_entries() {
        let root = std::env::temp_dir().join(format!(
            "mooncellarhub-obsolete-pkgs-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let paths = HubPaths::with_root(&root);

        let raw = r#"{
          "git": {
            "DXVK": { "url": "https://github.com/doitsujin/dxvk.git" },
            "MF": { "url": "https://github.com/z0z0z/mf-install.git" },
            "MF-Cab": { "url": "https://github.com/z0z0z/mf-installcab.git" }
          },
          "release": {
            "DXVK": { "author": "doitsujin", "git_name": "dxvk", "extension": "tar.gz", "flags": ["archive"] },
            "GE-Wine": { "author": "GloriousEggroll", "git_name": "wine-ge-custom", "extension": "tar.xz", "flags": ["archive", "install"] }
          }
        }"#;
        fs::write(paths.packages_file(), raw).unwrap();

        let pkgs = load_packages(&paths).unwrap();
        assert!(pkgs.git.contains_key("DXVK"));
        assert!(!pkgs.git.contains_key("MF"));
        assert!(!pkgs.git.contains_key("MF-Cab"));
        assert!(pkgs.release.contains_key("DXVK"));
        assert!(!pkgs.release.contains_key("GE-Wine"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn load_prefixes_seeds_default_umu_when_legacy_file_lacks_key() {
        let root = std::env::temp_dir().join(format!(
            "mooncellarhub-umu-prefixes-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let paths = HubPaths::with_root(&root);

        let legacy = r#"{
          "wine": [{ "name": "Default", "path": "/home/test/.wine" }],
          "proton": [{ "name": "Default", "path": "/home/test/.proton" }]
        }"#;
        fs::write(paths.prefixes_file(), legacy).unwrap();

        let loaded = load_prefixes(&paths).unwrap();
        assert_eq!(loaded.proton.len(), 1);
        assert_eq!(loaded.umu.len(), 1);
        assert_eq!(loaded.umu[0].name, "Default");
        assert_eq!(loaded.umu[0].path, paths.umu_prefix().to_string_lossy());

        // Saving an explicitly empty `umu` list keeps it empty on reload.
        let mut emptied = loaded;
        emptied.umu.clear();
        save_prefixes(&paths, &emptied).unwrap();
        let reloaded = load_prefixes(&paths).unwrap();
        assert!(reloaded.umu.is_empty());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn store_cache_tracks_creation_update_and_deletion() {
        let root = std::env::temp_dir().join(format!(
            "mooncellarhub-cache-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        let paths = HubPaths::with_root(&root);

        assert!(load_launchers(&paths).unwrap().is_empty());

        let first = vec![Launcher {
            name: "Alpha".to_string(),
            info: LauncherInfo::new("linux"),
            settings: vec![],
        }];
        save_launchers(&paths, &first).unwrap();
        let loaded1 = load_launchers(&paths).unwrap();
        assert_eq!(loaded1.len(), 1);
        assert_eq!(loaded1[0].name, "Alpha");

        let second = vec![
            Launcher {
                name: "Alpha".to_string(),
                info: LauncherInfo::new("linux"),
                settings: vec![],
            },
            Launcher {
                name: "Beta".to_string(),
                info: LauncherInfo::new("proton"),
                settings: vec![],
            },
        ];
        save_launchers(&paths, &second).unwrap();
        let loaded2 = load_launchers(&paths).unwrap();
        assert_eq!(loaded2.len(), 2);

        let _ = fs::remove_file(paths.launchers_file());
        assert!(load_launchers(&paths).unwrap().is_empty());

        let _ = fs::remove_dir_all(&root);
    }
}
