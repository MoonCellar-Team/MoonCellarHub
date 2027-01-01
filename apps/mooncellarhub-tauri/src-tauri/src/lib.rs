mod artwork_cmd;
mod download_manager;
mod gamepad;
mod import_cmd;
mod legendary_cmd;
mod mooncellar_cmd;
mod process_manager;
mod providers_cmd;
mod steam_cmd;
mod tray;
mod window_state;
mod wine_cmd;

pub(crate) use artwork_cmd::{collect_launcher_artwork, read_icon_data_url};

use mooncellarhub_core::launcher_ops::GenerateKind;
use mooncellarhub_core::model::{
    Launcher, NamedPath, PackagesFile, PrefixLists, ReleaseAsset, SettingGroup,
};
use mooncellarhub_core::{
    app_update, command, detect, faugus_import, launcher_ops, legacy_import, legendary,
    lutris_import, package_updates, packages, retroarch, sgdb, shell, steam_shortcuts, store, umu,
    update, wlib_import, HubPaths, Reporter,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use tauri::{AppHandle, Emitter, Manager};

pub(crate) struct TauriReporter {
    pub(crate) app: AppHandle,
}

#[derive(Clone, Serialize)]
struct ProgressPayload {
    fraction: f32,
    label: String,
}

impl Reporter for TauriReporter {
    fn log(&self, line: &str) {
        let _ = self.app.emit("mooncellarhub-log", line.to_string());
    }

    fn progress(&self, fraction: f32, label: &str) {
        let _ = self.app.emit(
            "mooncellarhub-progress",
            ProgressPayload {
                fraction,
                label: label.to_string(),
            },
        );
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ToolsDto {
    steam: bool,
    gamemoderun: bool,
    mangohud: bool,
    vkbasalt: bool,
    strangle: bool,
    gamescope: bool,
    obs_gamecapture: bool,
    winetricks: bool,
    legendary: bool,
    retroarch: bool,
    flatpak: bool,
    umu_run: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SteamAppDto {
    name: String,
    appid: String,
    path: String,
    installdir: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SteamWineAppDto {
    name: String,
    appid: String,
    path: String,
    prefix: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RetroCoreDto {
    name: String,
    path: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SystemInfoDto {
    gpu: String,
    tools: ToolsDto,
    steam_wine: Vec<SteamWineAppDto>,
    steam_native: Vec<SteamAppDto>,
    proton_builds: Vec<String>,
    retro_cores: Vec<RetroCoreDto>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LauncherArtworkDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) poster: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) banner: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) hero: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) logo: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LauncherExportStatusDto {
    steam: bool,
    desktop: bool,
    script: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AppStateDto {
    data_dir: String,
    language: String,
    launchers: Vec<Launcher>,
    launcher_icons: HashMap<String, String>,
    launcher_artwork: HashMap<String, LauncherArtworkDto>,
    launcher_exports: HashMap<String, LauncherExportStatusDto>,
    launcher_playtime: BTreeMap<String, u64>,
    default_launcher_executables: BTreeMap<String, String>,
    running_launchers: Vec<process_manager::RunningLauncherDto>,
    settings_catalog: Vec<SettingGroup>,
    packages: PackagesFile,
    prefixes: PrefixLists,
    runners: PrefixLists,
    system: SystemInfoDto,
    legendary_signed_in: bool,
    legendary_account_id: Option<String>,
    legendary_default_dir: String,
    legendary_status: legendary::LegendaryStatus,
    winetricks_status: packages::WinetricksStatus,
    aria2c_status: packages::Aria2cStatus,
    luxtorpeda: packages::LuxtorpedaStatus,
    umu: umu::UmuStatus,
    faugus_sources: Vec<faugus_import::FaugusSource>,
    lutris_sources: Vec<lutris_import::LutrisSource>,
    wlib_sources: Vec<wlib_import::WlibSource>,
    legacy_hlu: Option<legacy_import::LegacyHluSource>,
    steam_accounts: Vec<steam_shortcuts::SteamAccount>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReleaseAssetDto {
    name: String,
    url: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TrayStatusDto {
    available: bool,
    close_to_tray: bool,
}

pub(crate) fn paths_or_err() -> Result<HubPaths, String> {
    mooncellarhub_core::bootstrap().map_err(|e| e.to_string())
}

pub(crate) fn tr<'a>(en: &'a str, ru: &'a str) -> &'a str {
    if tray::is_ru() {
        ru
    } else {
        en
    }
}

pub(crate) fn load_launcher_names() -> Vec<String> {
    let Ok(paths) = paths_or_err() else {
        return Vec::new();
    };
    let launchers = store::load_launchers(&paths).unwrap_or_default();
    let existing: Vec<String> = launchers.into_iter().map(|l| l.name).collect();
    let cfg = store::load_app_config(&paths).unwrap_or_default();
    cfg.recent_existing_launchers(&existing)
}

pub(crate) fn flush_running_playtime(app: &AppHandle) {
    if let Ok(paths) = paths_or_err() {
        app.state::<process_manager::ProcessManager>()
            .flush_all_playtime(&paths);
    }
}

pub(crate) fn spawn_launcher_by_name(app: &AppHandle, name: &str) -> Result<String, String> {
    let paths = paths_or_err()?;
    let reporter = TauriReporter { app: app.clone() };
    let launchers = store::load_launchers(&paths).map_err(|e| e.to_string())?;
    let launcher = launchers
        .iter()
        .find(|l| l.name == name)
        .ok_or_else(|| {
            if tray::is_ru() {
                format!("Лаунчер {name} не найден")
            } else {
                format!("Launcher {name} not found")
            }
        })?;
    let cmd = command::build(launcher, &paths);
    reporter.log(&format!("$ {cmd}"));
    app.state::<process_manager::ProcessManager>()
        .spawn_launcher(app, paths.clone(), name, &cmd)?;
    let existing: Vec<String> = launchers.iter().map(|l| l.name.clone()).collect();
    let cfg = match store::update_app_config(&paths, |cfg| {
        cfg.record_recent_launcher(name);
    }) {
        Ok(cfg) => cfg,
        Err(err) => {
            eprintln!("MoonCellarHub: failed to save recent launchers: {err}");
            store::load_app_config(&paths).unwrap_or_default()
        }
    };
    tray::refresh_menu(app, cfg.recent_existing_launchers(&existing));
    Ok(if tray::is_ru() {
        format!("Запущен {name}")
    } else {
        format!("Launched {name}")
    })
}

pub(crate) fn run_streaming(command_line: &str, reporter: &dyn Reporter) -> Result<(), String> {
    reporter.log(&format!("$ {command_line}"));
    let out = shell::run_streaming(command_line, &mut |line| reporter.log(line));
    if out.ok() {
        Ok(())
    } else {
        Err(out.error_line())
    }
}

pub(crate) fn list_push(lists: &mut PrefixLists, kind: &str, name: &str, path: &str) {
    let list = lists.list_mut(kind);
    list.retain(|item| item.path != path && item.name != name);
    list.push(NamedPath {
        name: name.to_string(),
        path: path.to_string(),
    });
}

#[tauri::command]
async fn load_state(app: AppHandle) -> Result<AppStateDto, String> {
    let running_launchers = app.state::<process_manager::ProcessManager>().snapshot();
    let state = tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let launchers = store::load_launchers(&paths).unwrap_or_default();
        let settings_catalog = store::load_settings_catalog(&paths).unwrap_or_default();
        let packages = store::load_packages(&paths).unwrap_or_default();
        let prefixes = store::load_prefixes(&paths).unwrap_or_default();
        let runners = store::load_runners(&paths).unwrap_or_default();

        let sys = detect::SystemInfo::scan(&paths);
        let system = SystemInfoDto {
            gpu: sys.gpu,
            tools: ToolsDto {
                steam: sys.tools.steam,
                gamemoderun: sys.tools.gamemoderun,
                mangohud: sys.tools.mangohud,
                vkbasalt: sys.tools.vkbasalt,
                strangle: sys.tools.strangle,
                gamescope: sys.tools.gamescope,
                obs_gamecapture: sys.tools.obs_gamecapture,
                winetricks: sys.tools.winetricks,
                legendary: sys.tools.legendary,
                retroarch: sys.tools.retroarch,
                flatpak: sys.tools.flatpak,
                umu_run: sys.tools.umu_run,
            },
            steam_wine: sys
                .steam
                .wine
                .into_iter()
                .map(|w| SteamWineAppDto {
                    name: w.name,
                    appid: w.appid,
                    path: w.path,
                    prefix: w.prefix,
                })
                .collect(),
            steam_native: sys
                .steam
                .native
                .into_iter()
                .map(|n| SteamAppDto {
                    name: n.name,
                    appid: n.appid,
                    path: n.path,
                    installdir: n.installdir,
                })
                .collect(),
            proton_builds: sys.steam.proton_builds,
            retro_cores: sys
                .cores
                .into_iter()
                .map(|c| RetroCoreDto {
                    name: c.name,
                    path: c.path,
                })
                .collect(),
        };

        let launcher_icons = HashMap::new();
        let mut launcher_artwork = HashMap::new();
        let mut launcher_exports = HashMap::new();
        let launchers_in_steam = steam_shortcuts::list_launchers_in_steam(&paths, &launchers);
        for launcher in &launchers {
            let art = collect_launcher_artwork(&paths, &launcher.name);
            if art.icon.is_some()
                || art.poster.is_some()
                || art.banner.is_some()
                || art.hero.is_some()
                || art.logo.is_some()
            {
                launcher_artwork.insert(launcher.name.clone(), art);
            }
            launcher_exports.insert(
                launcher.name.clone(),
                LauncherExportStatusDto {
                    steam: launchers_in_steam.contains(&launcher.name),
                    desktop: launcher_ops::desktop_path(&paths, launcher).is_file(),
                    script: launcher_ops::script_path(&paths, launcher).is_file(),
                },
            );
        }

        let umu_status = umu::status(&paths);
        let legendary_status = legendary::status(&paths);
        let winetricks_status = packages::winetricks_status(&paths);
        let aria2c_status = packages::aria2c_status(&paths);
        let luxtorpeda = packages::luxtorpeda_status(&paths);
        let faugus_sources = faugus_import::detect_installations(&paths);
        let lutris_sources = lutris_import::detect_installations(&paths);
        let wlib_sources = wlib_import::detect_sources(&paths);
        let legacy_hlu = legacy_import::detect_legacy_hlu(&paths);
        let steam_accounts = steam_shortcuts::list_steam_accounts(&paths);
        let cfg = store::load_app_config(&paths).unwrap_or_default();
        let language = mooncellarhub_core::model::normalize_language(&cfg.language).to_string();
        let launcher_playtime = cfg.launcher_playtime;
        let default_launcher_executables = cfg.default_launcher_executables;

        Ok::<_, String>(AppStateDto {
            data_dir: paths.root().display().to_string(),
            language,
            launchers,
            launcher_icons,
            launcher_artwork,
            launcher_exports,
            launcher_playtime,
            default_launcher_executables,
            running_launchers,
            settings_catalog,
            packages,
            prefixes,
            runners,
            system,
            legendary_signed_in: legendary::signed_in(&paths),
            legendary_account_id: legendary::account_id(&paths),
            legendary_default_dir: legendary::default_install_base(&paths),
            legendary_status,
            winetricks_status,
            aria2c_status,
            luxtorpeda,
            umu: umu_status,
            faugus_sources,
            lutris_sources,
            wlib_sources,
            legacy_hlu,
            steam_accounts,
        })
    })
    .await
    .map_err(|e| e.to_string())??;

    tray::refresh_menu(&app, load_launcher_names());
    Ok(state)
}

#[tauri::command]
fn preview_command(launcher: Launcher) -> Result<String, String> {
    let paths = paths_or_err()?;
    Ok(command::build(&launcher, &paths))
}

fn prefix_kind_for_launcher(info: &mooncellarhub_core::model::LauncherInfo) -> Option<&'static str> {
    match info.kind.as_str() {
        "wine" => Some("wine"),
        "proton" => Some("proton"),
        "umu" => {
            if info.runtime.as_deref() == Some("umu-sniper") {
                None
            } else {
                Some("umu")
            }
        }
        "legendary" => match info.runner_type.as_deref().unwrap_or("umu") {
            "wine" => Some("wine"),
            "proton" => Some("proton"),
            "umu" => Some("umu"),
            _ => None,
        },
        _ => None,
    }
}

pub(crate) fn slugify_prefix_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut last_dash = true;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "game".to_string()
    } else {
        trimmed
    }
}

fn ensure_dedicated_prefix_for_new_launcher(
    paths: &HubPaths,
    launcher: &mut Launcher,
) -> Result<Option<String>, String> {
    let Some(kind) = prefix_kind_for_launcher(&launcher.info) else {
        return Ok(None);
    };
    if launcher
        .info
        .prefix
        .as_deref()
        .map(str::trim)
        .is_some_and(|s| !s.is_empty())
    {
        return Ok(None);
    }

    let base_dir = paths.prefixes_dir();
    std::fs::create_dir_all(&base_dir)
        .map_err(|e| format!("Failed to create prefixes directory: {e}"))?;

    let mut lists = store::load_prefixes(paths).unwrap_or_default();
    let existing_paths: std::collections::HashSet<String> = lists
        .wine
        .iter()
        .chain(lists.proton.iter())
        .chain(lists.umu.iter())
        .map(|item| item.path.trim_end_matches('/').to_string())
        .collect();

    let base_slug = slugify_prefix_name(&launcher.name);
    let mut chosen = base_dir.join(&base_slug);
    let mut suffix = 2usize;
    loop {
        let candidate_str = chosen.to_string_lossy().trim_end_matches('/').to_string();
        if !chosen.exists() && !existing_paths.contains(&candidate_str) {
            break;
        }
        chosen = base_dir.join(format!("{base_slug}-{suffix}"));
        suffix += 1;
    }

    std::fs::create_dir_all(&chosen)
        .map_err(|e| format!("Failed to create prefix directory '{}': {e}", chosen.display()))?;

    let prefix_path = chosen.to_string_lossy().into_owned();
    launcher.info.prefix = Some(prefix_path.clone());
    list_push(&mut lists, kind, &launcher.name, &prefix_path);
    store::save_prefixes(paths, &lists).map_err(|e| e.to_string())?;
    Ok(Some(prefix_path))
}

#[tauri::command]
async fn save_launcher(
    app: AppHandle,
    mut launcher: Launcher,
    previous_name: Option<String>,
) -> Result<String, String> {
    let rename_info = previous_name
        .as_deref()
        .filter(|prev| *prev != launcher.name)
        .map(|prev| (prev.to_string(), launcher.name.clone()));
    let message = tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let mut launchers = store::load_launchers(&paths).map_err(|e| e.to_string())?;
        let is_new = previous_name.is_none() && !launchers.iter().any(|l| l.name == launcher.name);
        if is_new {
            let _ = ensure_dedicated_prefix_for_new_launcher(&paths, &mut launcher)?;
        }
        launchers
            .retain(|l| Some(&l.name) != previous_name.as_ref() && l.name != launcher.name);
        let name = launcher.name.clone();
        if let Some(prev) = previous_name.as_deref() {
            if prev != name {
                launcher_ops::rename_all_artwork(&paths, prev, &name);
                let _ = store::update_app_config(&paths, |cfg| {
                    cfg.rename_recent_launcher(prev, &name);
                    cfg.rename_launcher_playtime(prev, &name);
                });
            }
        }
        launchers.push(launcher);
        store::sort_launchers(&mut launchers);
        store::save_launchers(&paths, &launchers).map_err(|e| e.to_string())?;
        let msg = if tray::is_ru() {
            format!("{name} сохранён")
        } else {
            format!("{name} saved")
        };
        Ok::<_, String>(msg)
    })
    .await
    .map_err(|e| e.to_string())??;

    if let Some((prev, curr)) = rename_info {
        app.state::<process_manager::ProcessManager>()
            .rename_running(&prev, &curr);
    }
    if let Ok(paths) = paths_or_err() {
        app.state::<process_manager::ProcessManager>()
            .refresh_presence(paths);
    }
    tray::refresh_menu(&app, load_launcher_names());
    Ok(message)
}

#[tauri::command]
async fn set_launcher_favorite(name: String, favorite: bool) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let mut launchers = store::load_launchers(&paths).map_err(|e| e.to_string())?;
        let target = launchers
            .iter_mut()
            .find(|l| l.name == name)
            .ok_or_else(|| format!("Launcher not found: {name}"))?;
        if target.info.favorite != favorite {
            target.info.favorite = favorite;
            store::save_launchers(&paths, &launchers).map_err(|e| e.to_string())?;
        }
        Ok::<_, String>(favorite)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn delete_launcher(
    app: AppHandle,
    name: String,
    scripts: bool,
    desktop: bool,
    prefix: Option<bool>,
) -> Result<String, String> {
    let delete_prefix = prefix.unwrap_or(false);
    let message = tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let mut launchers = store::load_launchers(&paths).map_err(|e| e.to_string())?;
        let target = launchers.iter().find(|l| l.name == name).cloned();
        if delete_prefix {
            if let Some(prefix_path) = target
                .as_ref()
                .and_then(|l| l.info.prefix.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                launcher_ops::remove_prefix(&paths, prefix_path).map_err(|e| e.to_string())?;
            }
        }
        launchers.retain(|l| l.name != name);
        store::save_launchers(&paths, &launchers).map_err(|e| e.to_string())?;
        if let Some(launcher) = target {
            if scripts || desktop {
                launcher_ops::remove_generated(&paths, &launcher, scripts, desktop);
            }
        }
        let _ = store::update_app_config(&paths, |cfg| {
            cfg.remove_launcher_playtime(&name);
        });
        let msg = if tray::is_ru() {
            format!("{name} удалён")
        } else {
            format!("{name} deleted")
        };
        Ok::<_, String>(msg)
    })
    .await
    .map_err(|e| e.to_string())??;

    tray::refresh_menu(&app, load_launcher_names());
    Ok(message)
}

#[tauri::command]
async fn generate_launchers(
    app: AppHandle,
    kind: String,
    only: Option<String>,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let reporter = TauriReporter { app };
        let gen_kind = match kind.as_str() {
            "scripts" => GenerateKind::Scripts,
            "desktop" => GenerateKind::Desktop,
            _ => GenerateKind::All,
        };
        let launchers = store::load_launchers(&paths).map_err(|e| e.to_string())?;
        let icons = sgdb::IconFetcher::new();
        match only {
            Some(name) => {
                let launcher = launchers
                    .iter()
                    .find(|l| l.name == name)
                    .ok_or_else(|| {
                        if tray::is_ru() {
                            format!("Лаунчер {name} не найден")
                        } else {
                            format!("Launcher {name} not found")
                        }
                    })?;
                launcher_ops::generate(&paths, launcher, gen_kind, &icons, &reporter)
                    .map_err(|e| e.to_string())?;
                Ok(if tray::is_ru() {
                    format!("Сгенерировано для {name}")
                } else {
                    format!("Generated for {name}")
                })
            }
            None => {
                let count = launcher_ops::generate_all(&paths, &launchers, gen_kind, &icons, &reporter)
                    .map_err(|e| e.to_string())?;
                Ok(if tray::is_ru() {
                    format!("Сгенерировано для {count} лаунчеров")
                } else {
                    format!("Generated for {count} launchers")
                })
            }
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn run_launcher(app: AppHandle, name: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || spawn_launcher_by_name(&app, &name))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn stop_launcher(app: AppHandle, name: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let stopped = app
            .state::<process_manager::ProcessManager>()
            .stop_launcher(&app, &name)?;
        if stopped {
            Ok(if tray::is_ru() {
                format!("Остановка {name}...")
            } else {
                format!("Stopping {name}...")
            })
        } else {
            Ok(if tray::is_ru() {
                format!("{name} не запущен")
            } else {
                format!("{name} is not running")
            })
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn force_kill_launchers(
    app: AppHandle,
) -> Result<process_manager::ForceKillSummary, String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<process_manager::ProcessManager>()
            .force_kill_all(&app)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn running_launchers(app: AppHandle) -> Vec<process_manager::RunningLauncherDto> {
    app.state::<process_manager::ProcessManager>().snapshot()
}

#[tauri::command]
async fn update_settings_catalog(
    app: AppHandle,
) -> Result<download_manager::DownloadTask, String> {
    let paths = paths_or_err()?;
    let install_dir = paths.root().to_string_lossy().into_owned();
    let mgr = app.state::<download_manager::DownloadManager>();
    mgr.start_managed_job(
        app.clone(),
        download_manager::StartManagedJobParams {
            kind: "package".to_string(),
            slug: "settings-catalog".to_string(),
            title: "Settings Catalog".to_string(),
            subtitle: "Catalog · Update".to_string(),
            uri: "mooncellar://catalog/settings".to_string(),
            install_dir,
        },
        move |reporter, _cancelled| {
            update::update_settings(&paths, reporter).map_err(|e| format!("{e:#}"))?;
            Ok(Some("Settings catalog updated".to_string()))
        },
    )
}

#[tauri::command]
async fn install_git_package(
    app: AppHandle,
    name: String,
) -> Result<download_manager::DownloadTask, String> {
    let paths = paths_or_err()?;
    let install_dir = paths.packages().to_string_lossy().into_owned();
    let mgr = app.state::<download_manager::DownloadManager>();
    let pkg_name = name.clone();
    mgr.start_managed_job(
        app.clone(),
        download_manager::StartManagedJobParams {
            kind: "package".to_string(),
            slug: format!("git-{name}"),
            title: name.clone(),
            subtitle: "Git Package · Install".to_string(),
            uri: format!("git://{name}"),
            install_dir,
        },
        move |reporter, _cancelled| {
            let pkgs = store::load_packages(&paths).map_err(|e| format!("{e:#}"))?;
            packages::install_named_git(&paths, &pkgs, &pkg_name, reporter)
                .map_err(|e| format!("{e:#}"))?;
            Ok(Some(format!("{pkg_name} installed")))
        },
    )
}

#[tauri::command]
async fn fetch_package_releases(app: AppHandle, name: String) -> Result<Vec<ReleaseAssetDto>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let reporter = TauriReporter { app };
        let pkgs = store::load_packages(&paths).map_err(|e| e.to_string())?;
        let pkg = pkgs
            .release
            .get(&name)
            .ok_or_else(|| {
                if tray::is_ru() {
                    format!("Пакет {name} не найден")
                } else {
                    format!("Package {name} not found")
                }
            })?;
        reporter.log(&if tray::is_ru() {
            format!("Загрузка релизов {}/{}", pkg.author, pkg.git_name)
        } else {
            format!("Fetching releases {}/{}", pkg.author, pkg.git_name)
        });
        let assets = packages::fetch_releases(&pkg.author, &pkg.git_name, &pkg.extension)
            .map_err(|e| e.to_string())?;
        Ok(assets
            .into_iter()
            .map(|a| ReleaseAssetDto {
                name: a.name,
                url: a.url,
            })
            .collect())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn install_release_package(
    app: AppHandle,
    name: String,
    asset: ReleaseAssetDto,
) -> Result<download_manager::DownloadTask, String> {
    let paths = paths_or_err()?;
    let install_dir = paths.releases().to_string_lossy().into_owned();
    let mgr = app.state::<download_manager::DownloadManager>();
    let pkg_name = name.clone();
    let asset_name = asset.name.clone();
    let asset_url = asset.url.clone();
    mgr.start_managed_job(
        app.clone(),
        download_manager::StartManagedJobParams {
            kind: "package".to_string(),
            slug: format!("release-{name}-{asset_name}"),
            title: format!("{name} ({asset_name})"),
            subtitle: "Release Package · Install".to_string(),
            uri: asset_url.clone(),
            install_dir,
        },
        move |reporter, _cancelled| {
            let pkgs = store::load_packages(&paths).map_err(|e| format!("{e:#}"))?;
            let rel = ReleaseAsset {
                name: asset_name,
                url: asset_url,
            };
            packages::install_named_release(&paths, &pkgs, &pkg_name, &rel, reporter)
                .map_err(|e| format!("{e:#}"))?;
            Ok(Some(format!("{pkg_name} installed")))
        },
    )
}

#[tauri::command]
async fn install_latest_package(
    app: AppHandle,
    name: String,
) -> Result<download_manager::DownloadTask, String> {
    let paths = paths_or_err()?;
    let install_dir = paths.releases().to_string_lossy().into_owned();
    let mgr = app.state::<download_manager::DownloadManager>();
    let pkg_name = name.clone();
    mgr.start_managed_job(
        app.clone(),
        download_manager::StartManagedJobParams {
            kind: "package".to_string(),
            slug: format!("release-{name}-latest"),
            title: name.clone(),
            subtitle: "Release Package · Latest".to_string(),
            uri: format!("package://{name}/latest"),
            install_dir,
        },
        move |reporter, _cancelled| {
            let pkgs = store::load_packages(&paths).map_err(|e| format!("{e:#}"))?;
            let pkg = pkgs
                .release
                .get(&pkg_name)
                .cloned()
                .ok_or_else(|| format!("Package {pkg_name} not found"))?;
            reporter.progress(0.05, &format!("Fetching releases for {pkg_name}..."));
            let assets = packages::fetch_releases(&pkg.author, &pkg.git_name, &pkg.extension)
                .map_err(|e| format!("{e:#}"))?;
            let asset = assets
                .first()
                .ok_or_else(|| format!("No releases found for {pkg_name}"))?;
            packages::install_named_release(&paths, &pkgs, &pkg_name, asset, reporter)
                .map_err(|e| format!("{e:#}"))?;
            Ok(Some(format!("{pkg_name} installed")))
        },
    )
}

#[tauri::command]
async fn luxtorpeda_fetch_releases(app: AppHandle) -> Result<Vec<ReleaseAssetDto>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let reporter = TauriReporter { app };
        let pkgs = store::load_packages(&paths).unwrap_or_default();
        let pkg = packages::luxtorpeda_package(&pkgs);
        reporter.log(&if tray::is_ru() {
            format!("Загрузка релизов {}/{}", pkg.author, pkg.git_name)
        } else {
            format!("Fetching releases {}/{}", pkg.author, pkg.git_name)
        });
        let assets = packages::fetch_releases(&pkg.author, &pkg.git_name, &pkg.extension)
            .map_err(|e| e.to_string())?;
        Ok(assets
            .into_iter()
            .map(|a| ReleaseAssetDto {
                name: a.name,
                url: a.url,
            })
            .collect())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn luxtorpeda_install_latest(
    app: AppHandle,
) -> Result<download_manager::DownloadTask, String> {
    let paths = paths_or_err()?;
    let install_dir = paths.primary_compatibility_dir().to_string_lossy().into_owned();
    let mgr = app.state::<download_manager::DownloadManager>();
    mgr.start_managed_job(
        app.clone(),
        download_manager::StartManagedJobParams {
            kind: "package".to_string(),
            slug: "luxtorpeda-latest".to_string(),
            title: "Luxtorpeda".to_string(),
            subtitle: "Steam Compatibility Tool · Latest".to_string(),
            uri: "luxtorpeda://latest".to_string(),
            install_dir,
        },
        move |reporter, _cancelled| {
            let pkgs = store::load_packages(&paths).unwrap_or_default();
            let pkg = packages::luxtorpeda_package(&pkgs);
            reporter.progress(0.05, "Fetching Luxtorpeda releases...");
            let assets = packages::fetch_releases(&pkg.author, &pkg.git_name, &pkg.extension)
                .map_err(|e| format!("{e:#}"))?;
            let asset = assets
                .first()
                .ok_or_else(|| "No Luxtorpeda releases found".to_string())?;
            packages::install_release(&paths, "Luxtorpeda", &pkg, asset, reporter)
                .map_err(|e| format!("{e:#}"))?;
            Ok(Some("Luxtorpeda installed".to_string()))
        },
    )
}

#[tauri::command]
async fn luxtorpeda_install_release(
    app: AppHandle,
    asset: ReleaseAssetDto,
) -> Result<download_manager::DownloadTask, String> {
    let paths = paths_or_err()?;
    let install_dir = paths.primary_compatibility_dir().to_string_lossy().into_owned();
    let mgr = app.state::<download_manager::DownloadManager>();
    let asset_name = asset.name.clone();
    let asset_url = asset.url.clone();
    mgr.start_managed_job(
        app.clone(),
        download_manager::StartManagedJobParams {
            kind: "package".to_string(),
            slug: format!("luxtorpeda-{asset_name}"),
            title: format!("Luxtorpeda ({asset_name})"),
            subtitle: "Steam Compatibility Tool · Install".to_string(),
            uri: asset_url.clone(),
            install_dir,
        },
        move |reporter, _cancelled| {
            let pkgs = store::load_packages(&paths).unwrap_or_default();
            let pkg = packages::luxtorpeda_package(&pkgs);
            let rel = ReleaseAsset {
                name: asset_name,
                url: asset_url,
            };
            packages::install_release(&paths, "Luxtorpeda", &pkg, &rel, reporter)
                .map_err(|e| format!("{e:#}"))?;
            Ok(Some("Luxtorpeda installed".to_string()))
        },
    )
}

#[tauri::command]
async fn legendary_install(
    app: AppHandle,
) -> Result<download_manager::DownloadTask, String> {
    let paths = paths_or_err()?;
    let install_dir = paths.home().join(".local/bin").to_string_lossy().into_owned();
    let mgr = app.state::<download_manager::DownloadManager>();
    mgr.start_managed_job(
        app.clone(),
        download_manager::StartManagedJobParams {
            kind: "tool".to_string(),
            slug: "legendary".to_string(),
            title: "Legendary CLI".to_string(),
            subtitle: "Tool · Install / Update".to_string(),
            uri: "tool://legendary".to_string(),
            install_dir,
        },
        move |reporter, _cancelled| {
            let res = legendary::install_latest(&paths, reporter).map_err(|e| format!("{e:#}"))?;
            Ok(Some(format!("Legendary {} installed", res.version)))
        },
    )
}

#[tauri::command]
async fn winetricks_install(
    app: AppHandle,
) -> Result<download_manager::DownloadTask, String> {
    let paths = paths_or_err()?;
    let install_dir = paths.home().join(".local/bin").to_string_lossy().into_owned();
    let mgr = app.state::<download_manager::DownloadManager>();
    mgr.start_managed_job(
        app.clone(),
        download_manager::StartManagedJobParams {
            kind: "tool".to_string(),
            slug: "winetricks".to_string(),
            title: "Winetricks".to_string(),
            subtitle: "Tool · Install / Update".to_string(),
            uri: "tool://winetricks".to_string(),
            install_dir,
        },
        move |reporter, _cancelled| {
            let res = packages::install_winetricks(&paths, reporter).map_err(|e| format!("{e:#}"))?;
            Ok(Some(format!("Winetricks {} installed", res.version)))
        },
    )
}

#[tauri::command]
async fn aria2c_install(
    app: AppHandle,
) -> Result<download_manager::DownloadTask, String> {
    let paths = paths_or_err()?;
    let install_dir = paths.home().join(".local/bin").to_string_lossy().into_owned();
    let mgr = app.state::<download_manager::DownloadManager>();
    mgr.start_managed_job(
        app.clone(),
        download_manager::StartManagedJobParams {
            kind: "tool".to_string(),
            slug: "aria2c".to_string(),
            title: "aria2c".to_string(),
            subtitle: "Tool · Install / Update".to_string(),
            uri: "tool://aria2c".to_string(),
            install_dir,
        },
        move |reporter, _cancelled| {
            let res = packages::install_aria2c(&paths, reporter).map_err(|e| format!("{e:#}"))?;
            Ok(Some(format!("aria2c {} installed", res.version)))
        },
    )
}

#[tauri::command]
async fn check_package_updates(
    refresh: Option<bool>,
) -> Result<package_updates::PackageUpdatesReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        Ok(package_updates::check_all_updates(
            &paths,
            refresh.unwrap_or(false),
        ))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn retroarch_list_cores_catalog(
    refresh: Option<bool>,
) -> Result<retroarch::RetroCoreCatalog, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        retroarch::fetch_catalog(&paths, refresh.unwrap_or(false)).map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn retroarch_install_core(
    app: AppHandle,
    core_id: String,
    display_name: Option<String>,
) -> Result<download_manager::DownloadTask, String> {
    let paths = paths_or_err()?;
    let (cores_dir, _) = retroarch::resolve_install_dirs(&paths);
    let clean_id = core_id.trim().trim_end_matches(".so").to_string();
    let title = display_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&clean_id)
        .to_string();
    let mgr = app.state::<download_manager::DownloadManager>();
    let id_for_job = clean_id.clone();
    let title_for_job = title.clone();
    mgr.start_managed_job(
        app.clone(),
        download_manager::StartManagedJobParams {
            kind: "retroarch".to_string(),
            slug: clean_id.clone(),
            title,
            subtitle: format!("RetroArch Core · {clean_id}"),
            uri: format!("retroarch://core/{clean_id}"),
            install_dir: cores_dir.to_string_lossy().into_owned(),
        },
        move |reporter, _cancelled| {
            retroarch::install_core(&paths, &id_for_job, reporter)
                .map_err(|e| format!("{e:#}"))?;
            Ok(Some(format!("Installed {title_for_job}")))
        },
    )
}

#[tauri::command]
async fn retroarch_update_cores(
    app: AppHandle,
    core_ids: Option<Vec<String>>,
) -> Result<download_manager::DownloadTask, String> {
    let paths = paths_or_err()?;
    let (cores_dir, _) = retroarch::resolve_install_dirs(&paths);
    let count_hint = core_ids.as_ref().map(|v| v.len()).unwrap_or(0);
    let title = if count_hint > 0 {
        format!("RetroArch Cores ({count_hint})")
    } else {
        "RetroArch Cores".to_string()
    };
    let mgr = app.state::<download_manager::DownloadManager>();
    mgr.start_managed_job(
        app.clone(),
        download_manager::StartManagedJobParams {
            kind: "retroarch".to_string(),
            slug: "retroarch-batch-update".to_string(),
            title,
            subtitle: "RetroArch · Batch Update".to_string(),
            uri: "retroarch://cores/update-all".to_string(),
            install_dir: cores_dir.to_string_lossy().into_owned(),
        },
        move |reporter, cancelled| {
            let res = retroarch::update_outdated_cores_cancellable(
                &paths,
                core_ids.as_deref(),
                reporter,
                cancelled,
            )
            .map_err(|e| format!("{e:#}"))?;
            if !res.failed.is_empty() {
                let failed_list = res
                    .failed
                    .iter()
                    .map(|f| format!("{}: {}", f.id, f.error))
                    .collect::<Vec<_>>()
                    .join("; ");
                if res.updated.is_empty() {
                    return Err(failed_list);
                }
                return Ok(Some(format!(
                    "Updated {} cores; failed {}: {}",
                    res.updated.len(),
                    res.failed.len(),
                    failed_list
                )));
            }
            Ok(Some(format!("Updated {} RetroArch cores", res.updated.len())))
        },
    )
}

#[tauri::command]
async fn retroarch_remove_core(core_id: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        retroarch::remove_core(&paths, &core_id).map_err(|e| format!("{e:#}"))?;
        Ok(core_id)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn copy_to_clipboard(text: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let candidates: &[(&str, &[&str])] = &[
            ("wl-copy", &[]),
            ("xclip", &["-selection", "clipboard"]),
            ("xsel", &["--clipboard", "--input"]),
        ];
        for (bin, args) in candidates {
            let mut cmd = std::process::Command::new(bin);
            cmd.args(*args)
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null());
            shell::clean_host_command(&mut cmd);
            if let Ok(mut child) = cmd.spawn() {
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(text.as_bytes());
                }
                if let Ok(status) = child.wait() {
                    if status.success() {
                        return Ok(());
                    }
                }
            }
        }
        Err(tr(
            "No system clipboard tool found (wl-copy / xclip / xsel)",
            "Не найден системный инструмент буфера обмена (wl-copy / xclip / xsel)",
        )
        .to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn tray_status(state: tauri::State<'_, tray::TrayState>) -> TrayStatusDto {
    TrayStatusDto {
        available: state.is_available(),
        close_to_tray: state.close_to_tray(),
    }
}

#[tauri::command]
async fn set_close_to_tray(
    enabled: bool,
    state: tauri::State<'_, tray::TrayState>,
) -> Result<TrayStatusDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        store::update_app_config(&paths, |cfg| {
            cfg.close_to_tray = enabled;
        })
        .map(|_| ())
        .map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())??;
    state.set_close_to_tray(enabled);
    Ok(TrayStatusDto {
        available: state.is_available(),
        close_to_tray: state.close_to_tray(),
    })
}

#[tauri::command]
fn get_language(state: tauri::State<'_, tray::TrayState>) -> String {
    state.language()
}

#[tauri::command]
async fn set_language(app: AppHandle, language: String) -> Result<String, String> {
    let normalized = mooncellarhub_core::model::normalize_language(&language).to_string();
    let norm_for_io = normalized.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        store::update_app_config(&paths, |cfg| {
            cfg.language = norm_for_io;
        })
        .map(|_| ())
        .map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())??;
    tray::refresh_language(&app, &normalized);
    Ok(normalized)
}

#[tauri::command]
async fn save_default_launcher_executables(
    executables: BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let cfg = store::update_app_config(&paths, |cfg| {
            cfg.set_default_launcher_executables(executables);
        })
        .map_err(|e| format!("{e:#}"))?;
        Ok(cfg.default_launcher_executables)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn hide_to_tray(
    app: AppHandle,
    state: tauri::State<'_, tray::TrayState>,
) -> Result<(), String> {
    if !state.is_available() {
        return Err(tr(
            "System tray is unavailable in the current environment",
            "Системный трей недоступен в текущем окружении",
        )
        .to_string());
    }
    if tray::hide_main_window(&app) {
        Ok(())
    } else {
        Err(tr(
            "Failed to hide window to tray",
            "Не удалось скрыть окно в трей",
        )
        .to_string())
    }
}

#[tauri::command]
fn quit_app(app: AppHandle) {
    app.state::<download_manager::DownloadManager>().cancel_all();
    tray::request_quit(&app);
}

#[tauri::command]
async fn app_update_get_status(app: AppHandle) -> Result<app_update::AppUpdateStatus, String> {
    let version = app.package_info().version.to_string();
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        Ok(app_update::local_status(&paths, &version))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn app_update_set_config(
    app: AppHandle,
    config: app_update::AppUpdateConfig,
) -> Result<app_update::AppUpdateStatus, String> {
    let version = app.package_info().version.to_string();
    let status = tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        app_update::save_config(&paths, &config).map_err(|e| format!("{e:#}"))?;
        Ok::<_, String>(app_update::local_status(&paths, &version))
    })
    .await
    .map_err(|e| e.to_string())??;
    let _ = app.emit("mooncellarhub-state-changed", "app-update");
    Ok(status)
}

#[tauri::command]
async fn app_update_check(
    app: AppHandle,
    include_prereleases: Option<bool>,
) -> Result<app_update::AppUpdateStatus, String> {
    let version = app.package_info().version.to_string();
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        Ok(app_update::check_for_update(
            &paths,
            &version,
            include_prereleases,
        ))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn app_update_download(
    app: AppHandle,
    release: app_update::AppReleaseInfo,
) -> Result<download_manager::DownloadTask, String> {
    let paths = paths_or_err()?;
    let install_dir = app_update::staging_dir(&paths)
        .to_string_lossy()
        .into_owned();
    let tag = release.tag.clone();
    let url = release.asset_url.clone();
    let mgr = app.state::<download_manager::DownloadManager>();
    mgr.start_managed_job(
        app.clone(),
        download_manager::StartManagedJobParams {
            kind: "app-update".to_string(),
            slug: "mooncellarhub-app-update".to_string(),
            title: format!("MoonCellarHub {tag}"),
            subtitle: format!("AppImage · {}", release.asset_name),
            uri: url,
            install_dir,
        },
        move |reporter, cancelled| {
            let staged = app_update::download_release_update(&paths, &release, reporter, cancelled)
                .map_err(|e| format!("{e:#}"))?;
            Ok(Some(format!(
                "MoonCellarHub {} downloaded and ready to install",
                staged.tag
            )))
        },
    )
}

#[tauri::command]
async fn app_update_install_and_restart(app: AppHandle) -> Result<(), String> {
    let relaunch_path = tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        app_update::apply_staged_update(&paths).map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())??;

    app.state::<download_manager::DownloadManager>().cancel_all();

    let mut cmd = std::process::Command::new(&relaunch_path);
    shell::clean_host_command(&mut cmd);
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("Updated AppImage replaced, but failed to relaunch: {e}"))?;

    tray::request_quit(&app);
    Ok(())
}

#[tauri::command]
async fn umu_install(
    app: AppHandle,
    force: bool,
) -> Result<download_manager::DownloadTask, String> {
    let paths = paths_or_err()?;
    let install_dir = paths.umu_dir().to_string_lossy().into_owned();
    let mgr = app.state::<download_manager::DownloadManager>();
    mgr.start_managed_job(
        app.clone(),
        download_manager::StartManagedJobParams {
            kind: "umu".to_string(),
            slug: "umu-launcher".to_string(),
            title: "umu-launcher".to_string(),
            subtitle: if force { "UMU · Update" } else { "UMU · Install" }.to_string(),
            uri: "umu://launcher".to_string(),
            install_dir,
        },
        move |reporter, _cancelled| {
            let ver = umu::install_or_update_umu(&paths, force, reporter)
                .map_err(|e| format!("{e:#}"))?;
            Ok(Some(format!("umu-run {ver} installed")))
        },
    )
}

#[tauri::command]
async fn umu_install_components(
    app: AppHandle,
    force: bool,
) -> Result<download_manager::DownloadTask, String> {
    let paths = paths_or_err()?;
    let install_dir = paths.umu_components_dir().to_string_lossy().into_owned();
    let mgr = app.state::<download_manager::DownloadManager>();
    mgr.start_managed_job(
        app.clone(),
        download_manager::StartManagedJobParams {
            kind: "umu".to_string(),
            slug: "umu-components".to_string(),
            title: "EAC / BattlEye Runtimes".to_string(),
            subtitle: if force { "UMU · Update" } else { "UMU · Install" }.to_string(),
            uri: "umu://components".to_string(),
            install_dir,
        },
        move |reporter, _cancelled| {
            let ver = umu::install_or_update_components(&paths, force, reporter)
                .map_err(|e| format!("{e:#}"))?;
            Ok(Some(format!("EAC/BattlEye components {ver} installed")))
        },
    )
}

#[tauri::command]
async fn umu_setup_all(
    app: AppHandle,
    force: bool,
) -> Result<download_manager::DownloadTask, String> {
    let paths = paths_or_err()?;
    let install_dir = paths.umu_dir().to_string_lossy().into_owned();
    let mgr = app.state::<download_manager::DownloadManager>();
    mgr.start_managed_job(
        app.clone(),
        download_manager::StartManagedJobParams {
            kind: "umu".to_string(),
            slug: "umu-setup-all".to_string(),
            title: "UMU Full Setup".to_string(),
            subtitle: if force { "UMU · Update All" } else { "UMU · Setup" }.to_string(),
            uri: "umu://setup-all".to_string(),
            install_dir,
        },
        move |reporter, _cancelled| {
            let summary = umu::setup_all(&paths, force, reporter).map_err(|e| format!("{e:#}"))?;
            Ok(Some(format!("UMU ready: {summary}")))
        },
    )
}

#[tauri::command]
async fn umu_fetch_proton_releases(source: String) -> Result<Vec<umu::ProtonRelease>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let src = umu::ProtonSource::parse(&source)
            .ok_or_else(|| {
                if tray::is_ru() {
                    format!("Неизвестный источник Proton: {source}")
                } else {
                    format!("Unknown Proton source: {source}")
                }
            })?;
        umu::fetch_proton_releases(&paths, src).map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn umu_install_proton_latest(
    app: AppHandle,
    source: String,
) -> Result<download_manager::DownloadTask, String> {
    let paths = paths_or_err()?;
    let src = umu::ProtonSource::parse(&source)
        .ok_or_else(|| format!("Unknown Proton source: {source}"))?;
    let install_dir = paths.primary_compatibility_dir().to_string_lossy().into_owned();
    let mgr = app.state::<download_manager::DownloadManager>();
    mgr.start_managed_job(
        app.clone(),
        download_manager::StartManagedJobParams {
            kind: "proton".to_string(),
            slug: format!("proton-{}-latest", src.id()),
            title: src.latest_dir_name().to_string(),
            subtitle: "Proton · Latest".to_string(),
            uri: format!("proton://{}/latest", src.id()),
            install_dir,
        },
        move |reporter, _cancelled| {
            let tool = umu::install_proton_latest(&paths, src, reporter)
                .map_err(|e| format!("{e:#}"))?;
            Ok(Some(format!("{} installed", tool.name)))
        },
    )
}

#[tauri::command]
async fn umu_install_proton_release(
    app: AppHandle,
    source: String,
    release: umu::ProtonRelease,
    as_latest: bool,
) -> Result<download_manager::DownloadTask, String> {
    let paths = paths_or_err()?;
    let src = umu::ProtonSource::parse(&source)
        .ok_or_else(|| format!("Unknown Proton source: {source}"))?;
    let install_dir = paths.primary_compatibility_dir().to_string_lossy().into_owned();
    let mgr = app.state::<download_manager::DownloadManager>();
    let tag = release.tag.clone();
    let asset_url = release.url.clone();
    mgr.start_managed_job(
        app.clone(),
        download_manager::StartManagedJobParams {
            kind: "proton".to_string(),
            slug: format!("proton-{}-{tag}", src.id()),
            title: if as_latest {
                format!("{} ({tag})", src.latest_dir_name())
            } else {
                tag.clone()
            },
            subtitle: "Proton · Install".to_string(),
            uri: asset_url,
            install_dir,
        },
        move |reporter, _cancelled| {
            let tool = umu::install_proton_release(&paths, src, &release, as_latest, reporter)
                .map_err(|e| format!("{e:#}"))?;
            Ok(Some(format!("{} installed", tool.name)))
        },
    )
}

#[tauri::command]
async fn umu_remove_proton(path: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let name = umu::remove_proton_tool(&paths, &path).map_err(|e| format!("{e:#}"))?;
        Ok(if tray::is_ru() {
            format!("{name} удалён")
        } else {
            format!("{name} removed")
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn umu_search_database(
    query: String,
    force_refresh: Option<bool>,
) -> Result<Vec<umu::UmuDatabaseEntry>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        umu::search_database(&paths, &query, force_refresh.unwrap_or(false))
            .map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

fn resolve_picker_start_path(initial_path: Option<&str>, is_dir: bool) -> std::path::PathBuf {
    use std::path::PathBuf;
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"));
    let Some(raw) = initial_path.map(str::trim).filter(|s| !s.is_empty()) else {
        return home;
    };
    let expanded = if raw == "~" {
        home.clone()
    } else if let Some(rest) = raw.strip_prefix("~/") {
        home.join(rest)
    } else {
        PathBuf::from(raw)
    };
    if expanded.exists() {
        if is_dir && expanded.is_file() {
            return expanded.parent().map(PathBuf::from).unwrap_or(home);
        }
        return expanded;
    }
    if let Some(parent) = expanded.parent() {
        if parent.exists() {
            return parent.to_path_buf();
        }
    }
    home
}

fn run_host_picker(program: &str, args: &[String]) -> Option<Result<Option<String>, String>> {
    let mut cmd = std::process::Command::new(program);
    cmd.args(args);
    mooncellarhub_core::shell::clean_host_command(&mut cmd);
    match cmd.output() {
        Ok(out) => {
            if out.status.success() {
                let picked = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if picked.is_empty() {
                    Some(Ok(None))
                } else {
                    Some(Ok(Some(picked)))
                }
            } else {
                // Exit code 1 from kdialog/zenity means user cancelled.
                Some(Ok(None))
            }
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
        Err(err) => Some(Err(format!("Failed to launch {program}: {err}"))),
    }
}

#[tauri::command]
async fn pick_path(
    mode: Option<String>,
    initial_path: Option<String>,
    title: Option<String>,
) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let is_dir = mode
            .as_deref()
            .map(|m| m.eq_ignore_ascii_case("dir") || m.eq_ignore_ascii_case("directory"))
            .unwrap_or(true);
        let start = resolve_picker_start_path(initial_path.as_deref(), is_dir);
        let start_str = start.to_string_lossy().into_owned();
        let dialog_title = title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(if is_dir { "Select folder" } else { "Select file" })
            .to_string();

        let prefer_kdialog = std::env::var("XDG_CURRENT_DESKTOP")
            .map(|d| d.to_ascii_uppercase().contains("KDE"))
            .unwrap_or(false);

        let try_kdialog = || {
            let mut args = vec![
                "--title".to_string(),
                dialog_title.clone(),
                if is_dir {
                    "--getexistingdirectory".to_string()
                } else {
                    "--getopenfilename".to_string()
                },
                start_str.clone(),
            ];
            if !is_dir {
                args.push("*".to_string());
            }
            run_host_picker("kdialog", &args)
        };

        let try_zenity = || {
            let mut args = vec![
                "--file-selection".to_string(),
                format!("--title={dialog_title}"),
                format!(
                    "--filename={}",
                    if start.is_dir() && !start_str.ends_with('/') {
                        format!("{start_str}/")
                    } else {
                        start_str.clone()
                    }
                ),
            ];
            if is_dir {
                args.push("--directory".to_string());
            }
            run_host_picker("zenity", &args)
        };

        let res = if prefer_kdialog {
            try_kdialog().or_else(try_zenity)
        } else {
            try_zenity().or_else(try_kdialog)
        };

        match res {
            Some(outcome) => outcome,
            None => Err(
                "No native file dialog tool found (install kdialog or zenity).".to_string(),
            ),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn is_steamos_gaming_mode() -> bool {
    std::env::var("GAMESCOPE_WAYLAND_DISPLAY")
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false)
        || std::env::var("SteamGamepadUI")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
        || std::env::var("STEAM_DECK")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
}

#[tauri::command]
fn get_connected_gamepad() -> Option<String> {
    gamepad::current_gamepad_name()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .register_uri_scheme_protocol("mchart", |_ctx, request| {
            let if_none_match = request
                .headers()
                .get("if-none-match")
                .and_then(|v| v.to_str().ok());
            artwork_cmd::serve_artwork_protocol(request.uri().path(), if_none_match)
        })
        .manage(process_manager::ProcessManager::default())
        .manage(download_manager::DownloadManager::default())
        .manage(tray::TrayState::default())
        .manage(window_state::WindowState::default())
        .setup(|app| {
            if let Ok(paths) = paths_or_err() {
                let _ = app
                    .asset_protocol_scope()
                    .allow_directory(paths.root(), true);
                app.state::<process_manager::ProcessManager>()
                    .reattach_running(app.handle(), paths);
            }
            window_state::restore(app);
            tray::setup(app);
            gamepad::spawn(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            window_state::handle_window_event(window, event);
            tray::handle_window_event(window, event);
        })
        .invoke_handler(tauri::generate_handler![
            load_state,
            is_steamos_gaming_mode,
            get_connected_gamepad,
            copy_to_clipboard,
            artwork_cmd::sgdb_search,
            artwork_cmd::sgdb_icons,
            artwork_cmd::sgdb_assets,
            artwork_cmd::sgdb_download_all_artwork,
            artwork_cmd::set_launcher_icon_url,
            artwork_cmd::set_launcher_icon_file,
            artwork_cmd::set_launcher_artwork_url,
            artwork_cmd::set_launcher_artwork_file,
            artwork_cmd::remove_launcher_artwork,
            steam_cmd::steam_accounts,
            steam_cmd::steam_shortcut_status,
            steam_cmd::steam_self_status,
            steam_cmd::add_launcher_to_steam,
            steam_cmd::add_all_launchers_to_steam,
            steam_cmd::remove_launcher_from_steam,
            steam_cmd::add_self_to_steam,
            steam_cmd::remove_self_from_steam,
            steam_cmd::remove_launcher_export,
            preview_command,
            save_launcher,
            set_launcher_favorite,
            delete_launcher,
            generate_launchers,
            run_launcher,
            stop_launcher,
            force_kill_launchers,
            running_launchers,
            update_settings_catalog,
            install_git_package,
            fetch_package_releases,
            install_release_package,
            install_latest_package,
            luxtorpeda_fetch_releases,
            luxtorpeda_install_latest,
            luxtorpeda_install_release,
            legendary_install,
            winetricks_install,
            aria2c_install,
            check_package_updates,
            retroarch_list_cores_catalog,
            retroarch_install_core,
            retroarch_update_cores,
            retroarch_remove_core,
            wine_cmd::prefix_create,
            wine_cmd::prefix_delete,
            wine_cmd::prefix_run,
            wine_cmd::run_winetricks,
            wine_cmd::install_dxvk,
            wine_cmd::install_vkd3d,
            wine_cmd::runner_add,
            wine_cmd::runner_delete,
            wine_cmd::disc_inspect_dir,
            wine_cmd::disc_prepare_installer,
            wine_cmd::disc_run_installer,
            wine_cmd::disc_scan_prefix_exes,
            wine_cmd::disc_apply_crack,
            legendary_cmd::legendary_list,
            legendary_cmd::legendary_info,
            legendary_cmd::legendary_check_updates,
            legendary_cmd::legendary_start_download,
            legendary_cmd::legendary_action,
            legendary_cmd::legendary_open_auth_url,
            legendary_cmd::legendary_auth_code,
            tray_status,
            set_close_to_tray,
            get_language,
            set_language,
            hide_to_tray,
            quit_app,
            app_update_get_status,
            app_update_set_config,
            app_update_check,
            app_update_download,
            app_update_install_and_restart,
            umu_install,
            umu_install_components,
            umu_setup_all,
            umu_fetch_proton_releases,
            umu_install_proton_latest,
            umu_install_proton_release,
            umu_remove_proton,
            umu_search_database,
            import_cmd::faugus_preview_import,
            import_cmd::faugus_import_games,
            import_cmd::lutris_preview_import,
            import_cmd::lutris_import_games,
            import_cmd::wlib_preview_import,
            import_cmd::wlib_import_games,
            import_cmd::legacy_preview_import,
            import_cmd::legacy_import_hlu,
            pick_path,
            providers_cmd::site_auth_get,
            providers_cmd::site_auth_upsert,
            providers_cmd::site_auth_import_entries,
            providers_cmd::site_auth_remove,
            providers_cmd::site_auth_test,
            providers_cmd::site_auth_import_from_browser,
            providers_cmd::xenforo_search,
            providers_cmd::xenforo_thread_builds,
            providers_cmd::xenforo_resolve_masked,
            providers_cmd::xenforo_start_download,
            providers_cmd::torrent_api_search,
            providers_cmd::torrent_api_start_download,
            providers_cmd::internet_archive_search,
            providers_cmd::internet_archive_item_files,
            providers_cmd::internet_archive_start_download,
            mooncellar_cmd::get_mooncellar_config,
            mooncellar_cmd::save_mooncellar_config,
            mooncellar_cmd::mooncellar_search_games,
            mooncellar_cmd::mooncellar_get_games_by_ids,
            mooncellar_cmd::mooncellar_resolve_game,
            mooncellar_cmd::mooncellar_get_user_library,
            mooncellar_cmd::mooncellar_save_playthrough,
            mooncellar_cmd::mooncellar_update_playthrough,
            mooncellar_cmd::mooncellar_delete_playthrough,
            mooncellar_cmd::mooncellar_set_rating,
            mooncellar_cmd::mooncellar_remove_rating,
            mooncellar_cmd::mooncellar_start_device_auth,
            mooncellar_cmd::mooncellar_poll_device_token,
            mooncellar_cmd::mooncellar_sign_out,
            mooncellar_cmd::mooncellar_sync_artwork,
            mooncellar_cmd::mooncellar_add_source,
            mooncellar_cmd::mooncellar_import_sources,
            mooncellar_cmd::mooncellar_update_source_command,
            mooncellar_cmd::mooncellar_remove_source,
            mooncellar_cmd::mooncellar_toggle_source,
            mooncellar_cmd::mooncellar_sync_source,
            mooncellar_cmd::mooncellar_sync_all_sources,
            mooncellar_cmd::mooncellar_match_releases,
            mooncellar_cmd::jackett_test,
            mooncellar_cmd::mooncellar_download_release,
            mooncellar_cmd::mooncellar_start_download,
            mooncellar_cmd::mooncellar_list_downloads,
            mooncellar_cmd::mooncellar_cancel_download,
            mooncellar_cmd::mooncellar_remove_download,
            mooncellar_cmd::mooncellar_delete_download_files,
            mooncellar_cmd::mooncellar_delete_downloaded_dir,
            mooncellar_cmd::mooncellar_clear_finished_downloads,
            mooncellar_cmd::mooncellar_rescan_download,
            mooncellar_cmd::mooncellar_has_aria2c,
            mooncellar_cmd::mooncellar_scan_executables,
            mooncellar_cmd::mooncellar_list_downloaded_dirs,
            mooncellar_cmd::mooncellar_list_game_files,
            mooncellar_cmd::detect_emulators,
            save_default_launcher_executables,
            mooncellar_cmd::mooncellar_toggle_launcher_private,
            mooncellar_cmd::open_external_url,
            mooncellar_cmd::open_folder_path,
        ])
        .run(tauri::generate_context!())
        .expect("error while running MoonCellarHub Tauri application");
}
