//! End-to-end checks for the parts that touch the user's data directory:
//! layout bootstrap, JSON round-trip and generated launchers.

use mooncellarhub_core::command;
use mooncellarhub_core::launcher_ops;
use mooncellarhub_core::model::{Launcher, LauncherInfo, LauncherSetting, NamedPath, PrefixLists};
use mooncellarhub_core::paths::HubPaths;
use mooncellarhub_core::{init, store};
use std::path::PathBuf;

struct TempRoot(PathBuf);

impl TempRoot {
    fn new(tag: &str) -> Self {
        let unique = format!(
            "mooncellarhub-test-{tag}-{}-{:?}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let path = std::env::temp_dir().join(unique);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn paths(&self) -> HubPaths {
        HubPaths::with_root(&self.0)
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn wine_launcher() -> Launcher {
    Launcher {
        name: "Test Game".to_string(),
        info: LauncherInfo {
            kind: "wine".to_string(),
            exec: Some("/home/deck/games/test/game.exe".to_string()),
            category: Some("Testing".to_string()),
            prefix: Some("/home/deck/.wine".to_string()),
            runner: Some("/usr/bin/wine".to_string()),
            ..Default::default()
        },
        settings: vec![
            LauncherSetting {
                name: "Add arguments".to_string(),
                value: "-windowed".to_string(),
            },
            LauncherSetting {
                name: "Enable gamemode".to_string(),
                value: "gamemoderun".to_string(),
            },
            LauncherSetting {
                name: "Enable debug".to_string(),
                value: "on".to_string(),
            },
            // Empty values must be ignored, exactly like the original script.
            LauncherSetting {
                name: "Enable MangoHud".to_string(),
                value: String::new(),
            },
        ],
    }
}

#[test]
fn bootstrap_creates_layout_and_seeds() {
    let temp = TempRoot::new("layout");
    let paths = temp.paths();
    init::ensure_layout(&paths).unwrap();

    for dir in [
        paths.scripts(),
        paths.icons(),
        paths.packages(),
        paths.releases(),
        paths.logs(),
        paths.history(),
        paths.proton(),
        paths.apps(),
        paths.desktop_directories(),
        paths.menus(),
    ] {
        assert!(dir.is_dir(), "missing {}", dir.display());
    }

    let prefixes = store::load_prefixes(&paths).unwrap();
    assert_eq!(prefixes.wine.len(), 1);
    assert!(prefixes.wine[0].path.ends_with(".wine"));
    assert_eq!(prefixes.proton[0].path, paths.proton().to_string_lossy());

    let runners = store::load_runners(&paths).unwrap();
    assert_eq!(runners.wine[0].path, "/usr/bin/wine");
    assert!(runners.proton.is_empty());

    // Sandboxed runs must keep every menu file inside the overridden root.
    for dir in [
        paths.apps(),
        paths.desktop_directories(),
        paths.menus(),
        paths.global_apps(),
    ] {
        assert!(
            dir.starts_with(paths.root()),
            "{} escapes the sandbox",
            dir.display()
        );
    }

    let menu = std::fs::read_to_string(paths.menus().join("mooncellarhub.menu")).unwrap();
    assert!(menu.contains("<Name>MoonCellarHub</Name>"));
    let directory =
        std::fs::read_to_string(paths.desktop_directories().join("mooncellarhub.directory")).unwrap();
    assert!(directory.contains("Icon="));
    assert!(paths.image().is_file(), "MoonCellarHub.png should be written");
}

#[test]
fn launchers_round_trip_with_camel_case_keys() {
    let temp = TempRoot::new("json");
    let paths = temp.paths();
    init::ensure_layout(&paths).unwrap();

    let mut launcher = wine_launcher();
    launcher.info.runner_type = Some("proton".to_string());
    launcher.info.save_path = Some("/saves".to_string());
    store::save_launchers(&paths, &[launcher.clone()]).unwrap();

    let raw = std::fs::read_to_string(paths.launchers_file()).unwrap();
    assert!(
        raw.contains("\"runnerType\": \"proton\""),
        "raw json: {raw}"
    );
    assert!(raw.contains("\"savePath\": \"/saves\""), "raw json: {raw}");

    let loaded = store::load_launchers(&paths).unwrap();
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].name, launcher.name);
    assert_eq!(loaded[0].info.kind, "wine");
    assert_eq!(loaded[0].info.runner_type.as_deref(), Some("proton"));
    assert_eq!(loaded[0].settings.len(), 4);
}

#[test]
fn sorting_groups_by_name_then_category() {
    let mut launchers = vec![
        Launcher {
            name: "Zeta".to_string(),
            ..Default::default()
        },
        Launcher {
            name: "alpha".to_string(),
            info: LauncherInfo {
                category: Some("B".to_string()),
                ..Default::default()
            },
            ..Default::default()
        },
        Launcher {
            name: "alpha".to_string(),
            info: LauncherInfo {
                category: Some("A".to_string()),
                ..Default::default()
            },
            ..Default::default()
        },
    ];
    store::sort_launchers(&mut launchers);
    let names: Vec<&str> = launchers.iter().map(|l| l.name.as_str()).collect();
    // `alpha` sorts before `Zeta` case-insensitively.
    assert_eq!(names, vec!["alpha", "alpha", "Zeta"]);
    assert_eq!(launchers[0].info.category.as_deref(), Some("A"));
    assert_eq!(launchers[1].info.category.as_deref(), Some("B"));
}

#[test]
fn wine_command_matches_original_order() {
    let temp = TempRoot::new("command");
    let paths = temp.paths();
    init::ensure_layout(&paths).unwrap();
    let launcher = wine_launcher();

    let expected = format!(
        "cd \"/home/deck/games/test\"; WINEPREFIX=\"/home/deck/.wine\" gamemoderun \"/usr/bin/wine\" \
\"/home/deck/games/test/game.exe\" -windowed &> \"{}/Test_Game.log\"",
        paths.logs().display()
    );
    assert_eq!(command::build(&launcher, &paths), expected);
}

#[test]
fn linux_command_without_settings() {
    let temp = TempRoot::new("linux");
    let paths = temp.paths();
    init::ensure_layout(&paths).unwrap();
    let launcher = Launcher {
        name: "Editor".to_string(),
        info: LauncherInfo {
            kind: "linux".to_string(),
            exec: Some("/usr/bin/foo".to_string()),
            ..Default::default()
        },
        settings: Vec::new(),
    };
    assert_eq!(
        command::build(&launcher, &paths),
        "\"/usr/bin/foo\" &> /dev/null"
    );
}

#[test]
fn generate_writes_script_and_desktop_entry() {
    let temp = TempRoot::new("generate");
    let paths = temp.paths();
    init::ensure_layout(&paths).unwrap();
    let launcher = wine_launcher();
    store::save_launchers(&paths, std::slice::from_ref(&launcher)).unwrap();

    let script = launcher_ops::write_script(&paths, &launcher).unwrap();
    assert_eq!(script, paths.scripts().join("Testing").join("Test Game.sh"));
    let body = std::fs::read_to_string(&script).unwrap();
    assert!(body.starts_with("#!/bin/bash\n"));
    assert!(body.contains("WINEPREFIX="));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&script).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755);
    }

    // An explicit icon keeps the icon fetcher (network) out of the test.
    let desktop = launcher_ops::write_desktop(
        &paths,
        &launcher,
        Some("/tmp/icon.png"),
        &mooncellarhub_core::sgdb::IconFetcher::new(),
        &mooncellarhub_core::SilentReporter,
    )
    .unwrap();
    let entry = std::fs::read_to_string(&desktop).unwrap();
    assert!(entry.contains("Name=Test Game"));
    assert!(entry.contains(&format!("Exec=\"{}\"", script.display())));
    assert!(entry.contains("Icon=/tmp/icon.png"));
    assert!(entry.contains("Categories=MoonCellarHub;Games;"));
}

#[test]
fn prefix_lists_switch_by_kind() {
    let lists = PrefixLists {
        wine: vec![NamedPath {
            name: "w".to_string(),
            path: "/w".to_string(),
        }],
        proton: vec![NamedPath {
            name: "p".to_string(),
            path: "/p".to_string(),
        }],
        umu: vec![NamedPath {
            name: "u".to_string(),
            path: "/u".to_string(),
        }],
    };
    assert_eq!(lists.list("wine")[0].name, "w");
    assert_eq!(lists.list("proton")[0].name, "p");
    assert_eq!(lists.list("umu")[0].name, "u");
    assert_eq!(lists.list("legendary")[0].name, "w");
}

#[test]
fn empty_names_are_hidden_from_the_list() {
    let temp = TempRoot::new("emptyname");
    let paths = temp.paths();
    init::ensure_layout(&paths).unwrap();
    std::fs::write(
        paths.launchers_file(),
        r#"[{"name":"","info":{"type":"linux"}},{"name":"Kept","info":{"type":"linux"}}]"#,
    )
    .unwrap();
    let loaded = store::load_launchers(&paths).unwrap();
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].name, "Kept");
}
