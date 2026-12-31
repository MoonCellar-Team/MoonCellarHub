mod download_manager;
mod gamepad;
mod mooncellar_cmd;
mod process_manager;
mod providers_cmd;
mod tray;
mod window_state;

use mooncellarhub_core::launcher_ops::{ArtworkKind, GenerateKind};
use mooncellarhub_core::model::{
    Launcher, NamedPath, PackagesFile, PrefixLists, ReleaseAsset, SettingGroup,
};
use mooncellarhub_core::{
    command, detect, faugus_import, launcher_ops, legacy_import, legendary, lutris_import,
    packages, retroarch, sgdb, shell, steam_shortcuts, store, umu, update, wine, wlib_import,
    HubPaths, Reporter,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use tauri::{AppHandle, Emitter, Manager};

struct TauriReporter {
    app: AppHandle,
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
    icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    poster: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    banner: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hero: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    logo: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ArtworkUpdateDto {
    artwork: LauncherArtworkDto,
    #[serde(skip_serializing_if = "Option::is_none")]
    icon_data_url: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SgdbDownloadAllResultDto {
    artwork: LauncherArtworkDto,
    downloaded: Vec<ArtworkKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    icon_data_url: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AddToSteamResponseDto {
    result: steam_shortcuts::AddToSteamResult,
    artwork: LauncherArtworkDto,
    #[serde(skip_serializing_if = "Option::is_none")]
    icon_data_url: Option<String>,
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
struct LegendGameDto {
    app_name: String,
    app_title: String,
    banner_url: Option<String>,
    poster_url: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TrayStatusDto {
    available: bool,
    close_to_tray: bool,
}

fn b64_encode(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub(crate) fn read_icon_data_url(path: &std::path::Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.is_empty() {
        return None;
    }
    let mime = if bytes.starts_with(b"\x89PNG") {
        "image/png"
    } else if bytes.starts_with(b"\xff\xd8") {
        "image/jpeg"
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else if bytes.starts_with(b"<svg") || bytes.starts_with(b"<?xml") {
        "image/svg+xml"
    } else {
        "image/x-icon"
    };
    Some(format!("data:{mime};base64,{}", b64_encode(&bytes)))
}

pub(crate) fn collect_launcher_artwork(paths: &HubPaths, name: &str) -> LauncherArtworkDto {
    let path_str = |kind| {
        launcher_ops::find_artwork(paths, name, kind).map(|p| p.to_string_lossy().into_owned())
    };
    LauncherArtworkDto {
        icon: path_str(ArtworkKind::Icon),
        poster: path_str(ArtworkKind::Poster),
        banner: path_str(ArtworkKind::Banner),
        hero: path_str(ArtworkKind::Hero),
        logo: path_str(ArtworkKind::Logo),
    }
}

fn paths_or_err() -> Result<HubPaths, String> {
    mooncellarhub_core::bootstrap().map_err(|e| e.to_string())
}

fn tr<'a>(en: &'a str, ru: &'a str) -> &'a str {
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
    let mut cfg = store::load_app_config(&paths).unwrap_or_default();
    cfg.record_recent_launcher(name);
    if let Err(err) = store::save_app_config(&paths, &cfg) {
        eprintln!("MoonCellarHub: failed to save recent launchers: {err}");
    }
    tray::refresh_menu(app, cfg.recent_existing_launchers(&existing));
    Ok(if tray::is_ru() {
        format!("Запущен {name}")
    } else {
        format!("Launched {name}")
    })
}

fn run_streaming(command_line: &str, reporter: &dyn Reporter) -> Result<(), String> {
    reporter.log(&format!("$ {command_line}"));
    let out = shell::run_streaming(command_line, &mut |line| reporter.log(line));
    if out.ok() {
        Ok(())
    } else {
        Err(out.error_line())
    }
}

fn list_push(lists: &mut PrefixLists, kind: &str, name: &str, path: &str) {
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

        let mut launcher_icons = HashMap::new();
        let mut launcher_artwork = HashMap::new();
        let mut launcher_exports = HashMap::new();
        let launchers_in_steam = steam_shortcuts::list_launchers_in_steam(&paths, &launchers);
        for launcher in &launchers {
            if let Some(p) = launcher_ops::find_icon(&paths, &launcher.name) {
                if let Some(url) = read_icon_data_url(&p) {
                    launcher_icons.insert(launcher.name.clone(), url);
                }
            }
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

fn slugify_prefix_name(name: &str) -> String {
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
                let mut cfg = store::load_app_config(&paths).unwrap_or_default();
                cfg.rename_recent_launcher(prev, &name);
                cfg.rename_launcher_playtime(prev, &name);
                let _ = store::save_app_config(&paths, &cfg);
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
) -> Result<String, String> {
    let message = tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let mut launchers = store::load_launchers(&paths).map_err(|e| e.to_string())?;
        let target = launchers.iter().find(|l| l.name == name).cloned();
        launchers.retain(|l| l.name != name);
        store::save_launchers(&paths, &launchers).map_err(|e| e.to_string())?;
        if let Some(launcher) = target {
            if scripts || desktop {
                launcher_ops::remove_generated(&paths, &launcher, scripts, desktop);
            }
        }
        let mut cfg = store::load_app_config(&paths).unwrap_or_default();
        cfg.remove_launcher_playtime(&name);
        let _ = store::save_app_config(&paths, &cfg);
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
            if pkg_name == "GE-Wine" {
                if let Some(runner) = wine::ge_wine_runner(&paths) {
                    let mut lists = store::load_runners(&paths).map_err(|e| format!("{e:#}"))?;
                    list_push(&mut lists, "proton", &runner.name, &runner.path);
                    store::save_runners(&paths, &lists).map_err(|e| format!("{e:#}"))?;
                    reporter.log("GE-Wine added to runners list");
                }
            }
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
async fn prefix_create(
    app: AppHandle,
    kind: String,
    arch: String,
    name: String,
    prefix: String,
    runner: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let reporter = TauriReporter { app };
        let cmd = wine::create_prefix_command_for(&paths, &kind, &arch, &prefix, &runner);
        run_streaming(&cmd, &reporter)?;
        let mut lists = store::load_prefixes(&paths).map_err(|e| e.to_string())?;
        let label = if name.trim().is_empty() {
            std::path::Path::new(&prefix)
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| prefix.clone())
        } else {
            name
        };
        list_push(&mut lists, &kind, &label, &prefix);
        store::save_prefixes(&paths, &lists).map_err(|e| e.to_string())?;
        Ok(if tray::is_ru() {
            format!("Префикс {label} создан")
        } else {
            format!("Prefix {label} created")
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn prefix_delete(kind: String, index: usize, remove_dir: bool) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let mut lists = store::load_prefixes(&paths).map_err(|e| e.to_string())?;
        let list = lists.list_mut(&kind);
        if index >= list.len() {
            return Err(if tray::is_ru() {
                format!("Префикс #{} не существует", index + 1)
            } else {
                format!("Prefix #{} does not exist", index + 1)
            });
        }
        let removed = list.remove(index);
        if remove_dir {
            let dir = std::path::Path::new(&removed.path);
            if dir.is_dir() {
                std::fs::remove_dir_all(dir).ok();
            }
        }
        store::save_prefixes(&paths, &lists).map_err(|e| e.to_string())?;
        Ok(if tray::is_ru() {
            format!("Префикс {} удалён", removed.name)
        } else {
            format!("Prefix {} deleted", removed.name)
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn prefix_run(
    app: AppHandle,
    kind: String,
    prefix: String,
    runner: String,
    command: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let reporter = TauriReporter { app };
        let full = wine::prefix_command(&paths, &kind, &prefix, &runner, &command);
        run_streaming(&full, &reporter)?;
        Ok(if tray::is_ru() {
            format!("Команда {command} завершена")
        } else {
            format!("Command {command} finished")
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn run_winetricks(
    app: AppHandle,
    kind: String,
    prefix: String,
    runner: String,
    args: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        if !packages::winetricks_available(&paths) {
            return Err(tr("winetricks is not installed", "winetricks не установлен").to_string());
        }
        if kind == "umu" && umu::resolve_umu_run(&paths).is_none() {
            return Err(tr("umu-run is not installed", "umu-run не установлен").to_string());
        }
        let reporter = TauriReporter { app };
        let full = wine::winetricks_command(&paths, &kind, &prefix, &runner, &args);
        run_streaming(&full, &reporter)?;
        Ok(tr("winetricks finished", "winetricks завершён").to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn install_dxvk(
    app: AppHandle,
    prefix: String,
    runner: String,
    git: bool,
) -> Result<download_manager::DownloadTask, String> {
    let paths = paths_or_err()?;
    let mgr = app.state::<download_manager::DownloadManager>();
    let install_dir = prefix.clone();
    mgr.start_managed_job(
        app.clone(),
        download_manager::StartManagedJobParams {
            kind: "wine".to_string(),
            slug: format!("dxvk-{prefix}"),
            title: if git { "DXVK (git)" } else { "DXVK" }.to_string(),
            subtitle: "Wine Prefix · Component Install".to_string(),
            uri: format!("wine://dxvk/{}", if git { "git" } else { "release" }),
            install_dir,
        },
        move |reporter, _cancelled| {
            let pkgs = store::load_packages(&paths).map_err(|e| format!("{e:#}"))?;
            let full = if git {
                packages::install_named_git(&paths, &pkgs, "DXVK", reporter)
                    .map_err(|e| format!("{e:#}"))?;
                wine::dxvk_git_command(&paths, &prefix, &runner)
            } else {
                if !paths.releases().join("dxvk").exists() {
                    if let Some(pkg) = pkgs.release.get("DXVK") {
                        let assets =
                            packages::fetch_releases(&pkg.author, &pkg.git_name, &pkg.extension)
                                .map_err(|e| format!("{e:#}"))?;
                        if let Some(asset) = assets.first() {
                            packages::install_named_release(&paths, &pkgs, "DXVK", asset, reporter)
                                .map_err(|e| format!("{e:#}"))?;
                        }
                    }
                }
                wine::dxvk_release_command(&paths, &prefix, &runner)
            };
            run_streaming(&full, reporter)?;
            Ok(Some("DXVK installed into prefix".to_string()))
        },
    )
}

#[tauri::command]
async fn install_vkd3d(
    app: AppHandle,
    prefix: String,
    runner: String,
    git: bool,
) -> Result<download_manager::DownloadTask, String> {
    let paths = paths_or_err()?;
    let mgr = app.state::<download_manager::DownloadManager>();
    let install_dir = prefix.clone();
    mgr.start_managed_job(
        app.clone(),
        download_manager::StartManagedJobParams {
            kind: "wine".to_string(),
            slug: format!("vkd3d-{prefix}"),
            title: if git { "VKD3D (git)" } else { "VKD3D" }.to_string(),
            subtitle: "Wine Prefix · Component Install".to_string(),
            uri: format!("wine://vkd3d/{}", if git { "git" } else { "release" }),
            install_dir,
        },
        move |reporter, _cancelled| {
            let pkgs = store::load_packages(&paths).map_err(|e| format!("{e:#}"))?;
            let full = if git {
                packages::install_named_git(&paths, &pkgs, "VKD3D", reporter)
                    .map_err(|e| format!("{e:#}"))?;
                wine::vkd3d_git_command(&paths, &prefix, &runner)
            } else {
                if !paths.releases().join("vkd3d-proton").exists() {
                    if let Some(pkg) = pkgs.release.get("VKD3D") {
                        let assets =
                            packages::fetch_releases(&pkg.author, &pkg.git_name, &pkg.extension)
                                .map_err(|e| format!("{e:#}"))?;
                        if let Some(asset) = assets.first() {
                            packages::install_named_release(&paths, &pkgs, "VKD3D", asset, reporter)
                                .map_err(|e| format!("{e:#}"))?;
                        }
                    }
                }
                wine::vkd3d_release_command(&paths, &prefix)
            };
            run_streaming(&full, reporter)?;
            Ok(Some("VKD3D installed into prefix".to_string()))
        },
    )
}

#[tauri::command]
async fn runner_add(kind: String, name: String, path: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let mut lists = store::load_runners(&paths).map_err(|e| e.to_string())?;
        list_push(&mut lists, &kind, &name, &path);
        store::save_runners(&paths, &lists).map_err(|e| e.to_string())?;
        Ok(if tray::is_ru() {
            format!("Раннер {name} добавлен")
        } else {
            format!("Runner {name} added")
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn runner_delete(kind: String, index: usize, remove_dir: bool) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let mut lists = store::load_runners(&paths).map_err(|e| e.to_string())?;
        let list = lists.list_mut(&kind);
        if index >= list.len() {
            return Err(if tray::is_ru() {
                format!("Раннер #{} не существует", index + 1)
            } else {
                format!("Runner #{} does not exist", index + 1)
            });
        }
        let removed = list.remove(index);
        if remove_dir {
            let dir = std::path::Path::new(&removed.path);
            if dir.is_dir() && dir != paths.proton() {
                std::fs::remove_dir_all(dir).ok();
            }
        }
        store::save_runners(&paths, &lists).map_err(|e| e.to_string())?;
        Ok(if tray::is_ru() {
            format!("Раннер {} удалён", removed.name)
        } else {
            format!("Runner {} deleted", removed.name)
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn legendary_list(installed: bool) -> Result<Vec<LegendGameDto>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let games = legendary::list_games_in(&paths, installed).map_err(|e| e.to_string())?;
        Ok(games
            .into_iter()
            .map(|g| LegendGameDto {
                app_name: g.app_name,
                app_title: g.app_title,
                banner_url: g.banner_url,
                poster_url: g.poster_url,
            })
            .collect())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn legendary_info(app_name: String) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        legendary::info_in(&paths, &app_name).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn legendary_check_updates() -> Result<Vec<legendary::LegendaryUpdateInfo>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        legendary::check_updates_in(&paths).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn legendary_start_download(
    app: AppHandle,
    action: String,
    app_name: String,
    app_title: String,
    cover: Option<String>,
    base_path: Option<String>,
) -> Result<download_manager::DownloadTask, String> {
    let mgr = app.state::<download_manager::DownloadManager>();
    mgr.start_legendary(
        app.clone(),
        download_manager::StartLegendaryDownloadParams {
            action,
            app_name,
            app_title,
            cover,
            base_path,
        },
    )
}

#[tauri::command]
async fn legendary_open_auth_url() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        legendary::open_auth_url().map_err(|e| e.to_string())?;
        Ok(legendary::AUTH_URL.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn legendary_auth_code(app: AppHandle, code: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let reporter = TauriReporter { app };
        legendary::auth_with_code(&paths, &code, &mut |line| reporter.log(line))
            .map_err(|e| e.to_string())?;
        Ok(if tray::is_ru() {
            "Вход в Epic Games выполнен".to_string()
        } else {
            "Signed in to Epic Games".to_string()
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn legendary_action(
    app: AppHandle,
    kind: String,
    app_name: Option<String>,
    path: Option<String>,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let reporter = TauriReporter { app };
        let app_id = app_name.unwrap_or_default();
        let dir = path.unwrap_or_default();
        if kind == "sign_in" {
            return Err(if tray::is_ru() {
                "Используйте окно входа Epic Games и вставьте authorizationCode".to_string()
            } else {
                "Use the Epic Games sign-in modal and paste authorizationCode".to_string()
            });
        }
        let action = match kind.as_str() {
            "sign_out" => legendary::Action::SignOut,
            "install" => legendary::Action::Install {
                app: app_id,
                base_path: dir,
            },
            "verify" => legendary::Action::Verify { app: app_id },
            "repair" => legendary::Action::Repair { app: app_id },
            "update" => legendary::Action::Update { app: app_id },
            "uninstall" => legendary::Action::Uninstall { app: app_id },
            "check_updates" => legendary::Action::CheckUpdates,
            "upload_saves" => legendary::Action::UploadSaves,
            "fix_saves" => legendary::Action::FixSaves,
            "eos_update" => legendary::Action::EosUpdate,
            "eos_remove" => legendary::Action::EosRemove,
            _ => {
                return Err(if tray::is_ru() {
                    format!("Неизвестное действие legendary: {kind}")
                } else {
                    format!("Unknown legendary action: {kind}")
                })
            }
        };
        let bin = legendary::command_path(&paths);
        let cmd = action
            .command_for(&bin)
            .ok_or_else(|| {
                if tray::is_ru() {
                    format!("Не хватает аргументов для {}", action.label())
                } else {
                    format!("Missing arguments for {}", action.label())
                }
            })?;
        let env_cmd = format!("PYTHONUNBUFFERED=1 {cmd}");
        reporter.log(&format!("$ {cmd}"));
        let out = shell::run_streaming(&env_cmd, &mut |line| {
            reporter.log(line);
            if let Some((fraction, label)) = legendary::parse_progress_line(line) {
                reporter.progress(fraction, &label);
            }
        });
        if !out.ok() {
            return Err(out.error_line());
        }
        Ok(if tray::is_ru() {
            format!("{} завершено", action.label())
        } else {
            format!("{} completed", action.label())
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn copy_to_clipboard(text: String) -> Result<(), String> {
    let candidates: &[(&str, &[&str])] = &[
        ("wl-copy", &[]),
        ("xclip", &["-selection", "clipboard"]),
        ("xsel", &["--clipboard", "--input"]),
    ];
    for (bin, args) in candidates {
        let mut cmd = std::process::Command::new(bin);
        cmd
            .args(*args)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        shell::clean_host_command(&mut cmd);
        if let Ok(mut child) = cmd.spawn()
        {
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
}

#[tauri::command]
async fn sgdb_search(query: String) -> Result<Vec<sgdb::SgdbGame>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let fetcher = sgdb::IconFetcher::new();
        fetcher.search_games(&query, 12).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn sgdb_icons(game_id: u64) -> Result<Vec<sgdb::SgdbAsset>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let fetcher = sgdb::IconFetcher::new();
        fetcher
            .list_assets(game_id, ArtworkKind::Icon, 16)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn sgdb_assets(game_id: u64, kind: ArtworkKind) -> Result<Vec<sgdb::SgdbAsset>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let fetcher = sgdb::IconFetcher::new();
        fetcher
            .list_assets(game_id, kind, 24)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn sgdb_download_all_artwork(
    name: String,
    game_id: u64,
    overwrite: bool,
) -> Result<SgdbDownloadAllResultDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let name = name.trim();
        if name.is_empty() {
            return Err(tr(
                "Enter a launcher name first",
                "Сначала укажите название лаунчера",
            )
            .to_string());
        }
        let paths = paths_or_err()?;
        let fetcher = sgdb::IconFetcher::new();
        let downloaded = fetcher
            .download_all_artwork(&paths, name, game_id, overwrite, &ArtworkKind::ALL)
            .map_err(|e| e.to_string())?;
        let artwork = collect_launcher_artwork(&paths, name);
        let icon_data_url = launcher_ops::find_icon(&paths, name).and_then(|p| read_icon_data_url(&p));
        Ok(SgdbDownloadAllResultDto {
            artwork,
            downloaded,
            icon_data_url,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn set_launcher_icon_url(name: String, url: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let name = name.trim();
        if name.is_empty() {
            return Err(tr(
                "Enter a launcher name first",
                "Сначала укажите название лаунчера",
            )
            .to_string());
        }
        let paths = paths_or_err()?;
        let dest = launcher_ops::save_artwork_from_url(&paths, name, ArtworkKind::Icon, &url)
            .map_err(|e| e.to_string())?;
        read_icon_data_url(&dest).ok_or_else(|| {
            tr(
                "Icon was downloaded, but could not be read",
                "Иконка скачана, но не читается",
            )
            .to_string()
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn set_launcher_icon_file(name: String, file_path: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let name = name.trim();
        if name.is_empty() {
            return Err(tr(
                "Enter a launcher name first",
                "Сначала укажите название лаунчера",
            )
            .to_string());
        }
        let src = std::path::Path::new(file_path.trim());
        let paths = paths_or_err()?;
        let dest = launcher_ops::save_artwork_from_file(&paths, name, ArtworkKind::Icon, src)
            .map_err(|e| e.to_string())?;
        read_icon_data_url(&dest).ok_or_else(|| {
            tr(
                "File was copied, but could not be read",
                "Файл скопирован, но не читается",
            )
            .to_string()
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn set_launcher_artwork_url(
    name: String,
    kind: ArtworkKind,
    url: String,
) -> Result<ArtworkUpdateDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let name = name.trim();
        if name.is_empty() {
            return Err(tr(
                "Enter a launcher name first",
                "Сначала укажите название лаунчера",
            )
            .to_string());
        }
        let paths = paths_or_err()?;
        let dest = launcher_ops::save_artwork_from_url(&paths, name, kind, &url)
            .map_err(|e| e.to_string())?;
        let icon_data_url = if kind == ArtworkKind::Icon {
            read_icon_data_url(&dest)
        } else {
            None
        };
        Ok(ArtworkUpdateDto {
            artwork: collect_launcher_artwork(&paths, name),
            icon_data_url,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn set_launcher_artwork_file(
    name: String,
    kind: ArtworkKind,
    file_path: String,
) -> Result<ArtworkUpdateDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let name = name.trim();
        if name.is_empty() {
            return Err(tr(
                "Enter a launcher name first",
                "Сначала укажите название лаунчера",
            )
            .to_string());
        }
        let paths = paths_or_err()?;
        let src = std::path::Path::new(file_path.trim());
        let dest = launcher_ops::save_artwork_from_file(&paths, name, kind, src)
            .map_err(|e| e.to_string())?;
        let icon_data_url = if kind == ArtworkKind::Icon {
            read_icon_data_url(&dest)
        } else {
            None
        };
        Ok(ArtworkUpdateDto {
            artwork: collect_launcher_artwork(&paths, name),
            icon_data_url,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn remove_launcher_artwork(
    name: String,
    kind: ArtworkKind,
) -> Result<LauncherArtworkDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let name = name.trim();
        if name.is_empty() {
            return Err(tr(
                "Enter a launcher name first",
                "Сначала укажите название лаунчера",
            )
            .to_string());
        }
        let paths = paths_or_err()?;
        launcher_ops::remove_artwork_for(&paths, name, kind);
        Ok(collect_launcher_artwork(&paths, name))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn steam_accounts() -> Result<Vec<steam_shortcuts::SteamAccount>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        Ok(steam_shortcuts::list_steam_accounts(&paths))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn steam_shortcut_status(
    name: String,
) -> Result<Vec<steam_shortcuts::SteamShortcutStatus>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let launchers = store::load_launchers(&paths).map_err(|e| e.to_string())?;
        let Some(launcher) = launchers.iter().find(|l| l.name == name) else {
            return Ok(Vec::new());
        };
        Ok(steam_shortcuts::check_launcher_in_steam(&paths, launcher))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn add_launcher_to_steam(
    app: AppHandle,
    name: String,
    options: steam_shortcuts::AddToSteamOptions,
) -> Result<AddToSteamResponseDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let reporter = TauriReporter { app };
        let mut launchers = store::load_launchers(&paths).map_err(|e| e.to_string())?;
        let idx = launchers
            .iter()
            .position(|l| l.name == name)
            .ok_or_else(|| format!("Launcher '{}' not found", name))?;
        let sgdb = sgdb::IconFetcher::new();
        let result = steam_shortcuts::add_launcher_to_steam(
            &paths,
            &launchers[idx],
            &options,
            &sgdb,
            &reporter,
        )
        .map_err(|e| e.to_string())?;
        if let Some(game_id) = result.sgdb_game_id {
            if launchers[idx].info.sgdb_id != Some(game_id) {
                launchers[idx].info.sgdb_id = Some(game_id);
                let _ = store::save_launchers(&paths, &launchers);
            }
        }
        let artwork = collect_launcher_artwork(&paths, &name);
        let icon_data_url =
            launcher_ops::find_icon(&paths, &name).and_then(|p| read_icon_data_url(&p));
        Ok(AddToSteamResponseDto {
            result,
            artwork,
            icon_data_url,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn remove_launcher_from_steam(
    name: String,
    account_id: Option<String>,
) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let launchers = store::load_launchers(&paths).map_err(|e| e.to_string())?;
        let launcher = launchers
            .iter()
            .find(|l| l.name == name)
            .ok_or_else(|| format!("Launcher '{}' not found", name))?;
        steam_shortcuts::remove_launcher_from_steam(&paths, launcher, account_id.as_deref())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn steam_self_status() -> Result<Vec<steam_shortcuts::SteamShortcutStatus>, String> {
    let paths = paths_or_err()?;
    Ok(steam_shortcuts::check_self_in_steam(&paths))
}

#[tauri::command]
async fn add_self_to_steam(
    app: AppHandle,
    account_id: Option<String>,
) -> Result<steam_shortcuts::AddToSteamResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let reporter = TauriReporter { app };
        steam_shortcuts::add_self_to_steam(&paths, account_id.as_deref(), &reporter)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn remove_self_from_steam(account_id: Option<String>) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        steam_shortcuts::remove_self_from_steam(&paths, account_id.as_deref())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn add_all_launchers_to_steam(
    app: AppHandle,
    options: steam_shortcuts::AddAllToSteamOptions,
) -> Result<steam_shortcuts::AddAllToSteamResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let reporter = TauriReporter { app };
        let mut launchers = store::load_launchers(&paths).map_err(|e| e.to_string())?;
        let sgdb = sgdb::IconFetcher::new();
        let result = steam_shortcuts::add_all_launchers_to_steam(
            &paths,
            &launchers,
            &options,
            &sgdb,
            &reporter,
        )
        .map_err(|e| e.to_string())?;
        if !result.updated_sgdb_ids.is_empty() {
            for (name, game_id) in &result.updated_sgdb_ids {
                if let Some(l) = launchers.iter_mut().find(|l| l.name == *name) {
                    l.info.sgdb_id = Some(*game_id);
                }
            }
            let _ = store::save_launchers(&paths, &launchers);
        }
        Ok(result)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn remove_launcher_export(name: String, kind: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let launchers = store::load_launchers(&paths).map_err(|e| e.to_string())?;
        let launcher = launchers
            .iter()
            .find(|l| l.name == name)
            .ok_or_else(|| format!("Launcher '{}' not found", name))?;
        match kind.as_str() {
            "scripts" => {
                launcher_ops::remove_generated(&paths, launcher, true, false);
                Ok(format!("Removed script for {name}"))
            }
            "desktop" => {
                launcher_ops::remove_generated(&paths, launcher, false, true);
                Ok(format!("Removed .desktop entry for {name}"))
            }
            "steam" => {
                steam_shortcuts::remove_launcher_from_all_steam(&paths, launcher)
                    .map_err(|e| e.to_string())?;
                Ok(format!("Removed {name} from Steam"))
            }
            other => Err(format!("Unknown export kind: {other}")),
        }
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
fn set_close_to_tray(
    enabled: bool,
    state: tauri::State<'_, tray::TrayState>,
) -> Result<TrayStatusDto, String> {
    let paths = paths_or_err()?;
    let mut cfg = store::load_app_config(&paths).unwrap_or_default();
    cfg.close_to_tray = enabled;
    store::save_app_config(&paths, &cfg).map_err(|e| format!("{e:#}"))?;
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
fn set_language(app: AppHandle, language: String) -> Result<String, String> {
    let paths = paths_or_err()?;
    let normalized = mooncellarhub_core::model::normalize_language(&language).to_string();
    let mut cfg = store::load_app_config(&paths).unwrap_or_default();
    cfg.language = normalized.clone();
    store::save_app_config(&paths, &cfg).map_err(|e| format!("{e:#}"))?;
    tray::refresh_language(&app, &normalized);
    Ok(normalized)
}

#[tauri::command]
fn save_default_launcher_executables(
    executables: BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>, String> {
    let paths = paths_or_err()?;
    let mut cfg = store::load_app_config(&paths).unwrap_or_default();
    cfg.set_default_launcher_executables(executables);
    store::save_app_config(&paths, &cfg).map_err(|e| format!("{e:#}"))?;
    Ok(cfg.default_launcher_executables)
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

#[tauri::command]
async fn faugus_preview_import(
    data_dir: String,
    config_dir: Option<String>,
) -> Result<faugus_import::FaugusImportPreview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        faugus_import::preview_import(
            &paths,
            std::path::Path::new(&data_dir),
            config_dir.as_deref().map(std::path::Path::new),
        )
        .map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn faugus_import_games(
    app: AppHandle,
    options: faugus_import::FaugusImportOptions,
) -> Result<String, String> {
    let reporter_app = app.clone();
    let summary = tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let reporter = TauriReporter { app: reporter_app };
        let report = faugus_import::import_faugus(&paths, &options, &reporter)
            .map_err(|e| format!("{e:#}"))?;
        let summary = if tray::is_ru() {
            format!(
                "Импорт из Faugus: добавлено {}, обновлено {}, пропущено {}, иконок {}, префиксов {}",
                report.imported,
                report.updated,
                report.skipped,
                report.icons_copied,
                report.prefixes_added
            )
        } else {
            format!(
                "Faugus import: added {}, updated {}, skipped {}, icons {}, prefixes {}",
                report.imported,
                report.updated,
                report.skipped,
                report.icons_copied,
                report.prefixes_added
            )
        };
        Ok::<_, String>(summary)
    })
    .await
    .map_err(|e| e.to_string())??;

    tray::refresh_menu(&app, load_launcher_names());
    Ok(summary)
}

#[tauri::command]
async fn wlib_preview_import(data_dir: String) -> Result<wlib_import::WlibImportPreview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        wlib_import::preview_import(&paths, std::path::Path::new(&data_dir))
            .map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn wlib_import_games(
    app: AppHandle,
    options: wlib_import::WlibImportOptions,
) -> Result<String, String> {
    let reporter_app = app.clone();
    let summary = tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let reporter = TauriReporter { app: reporter_app };
        let report = wlib_import::import_wlib(&paths, &options, &reporter)
            .map_err(|e| format!("{e:#}"))?;
        let summary = if tray::is_ru() {
            format!(
                "Импорт из wLib: добавлено {}, обновлено {}, пропущено {}, иконок {}, префиксов {}",
                report.imported,
                report.updated,
                report.skipped,
                report.icons_copied,
                report.prefixes_added
            )
        } else {
            format!(
                "wLib import: added {}, updated {}, skipped {}, icons {}, prefixes {}",
                report.imported,
                report.updated,
                report.skipped,
                report.icons_copied,
                report.prefixes_added
            )
        };
        Ok::<_, String>(summary)
    })
    .await
    .map_err(|e| e.to_string())??;

    tray::refresh_menu(&app, load_launcher_names());
    Ok(summary)
}

#[tauri::command]
async fn lutris_preview_import(
    data_dir: String,
    config_dir: Option<String>,
) -> Result<lutris_import::LutrisImportPreview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        lutris_import::preview_import(
            &paths,
            std::path::Path::new(&data_dir),
            config_dir.as_deref().map(std::path::Path::new),
        )
        .map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn lutris_import_games(
    app: AppHandle,
    options: lutris_import::LutrisImportOptions,
) -> Result<String, String> {
    let reporter_app = app.clone();
    let summary = tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let reporter = TauriReporter { app: reporter_app };
        let report = lutris_import::import_lutris(&paths, &options, &reporter)
            .map_err(|e| format!("{e:#}"))?;
        let summary = if tray::is_ru() {
            format!(
                "Импорт из Lutris: добавлено {}, обновлено {}, пропущено {}, иконок {}, префиксов {}, раннеров {}",
                report.imported,
                report.updated,
                report.skipped,
                report.icons_copied,
                report.prefixes_added,
                report.runners_added
            )
        } else {
            format!(
                "Lutris import: added {}, updated {}, skipped {}, icons {}, prefixes {}, runners {}",
                report.imported,
                report.updated,
                report.skipped,
                report.icons_copied,
                report.prefixes_added,
                report.runners_added
            )
        };
        Ok::<_, String>(summary)
    })
    .await
    .map_err(|e| e.to_string())??;

    tray::refresh_menu(&app, load_launcher_names());
    Ok(summary)
}

#[tauri::command]
async fn legacy_preview_import(
    source_dir: String,
) -> Result<legacy_import::LegacyImportPreview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        legacy_import::preview_legacy_import(&paths, std::path::Path::new(&source_dir))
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
async fn legacy_import_hlu(
    app: AppHandle,
    options: legacy_import::LegacyImportOptions,
) -> Result<String, String> {
    let reporter_app = app.clone();
    let summary = tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let reporter = TauriReporter { app: reporter_app };
        let report = legacy_import::import_legacy_hlu(&paths, &options, &reporter)
            .map_err(|e| format!("{e:#}"))?;
        let summary = if tray::is_ru() {
            format!(
                "Импорт из HLU: добавлено {}, обновлено {}, пропущено {}, иконок {}, префиксов {}, раннеров {}",
                report.imported,
                report.updated,
                report.skipped,
                report.icons_copied,
                report.prefixes_added,
                report.runners_added
            )
        } else {
            format!(
                "HLU import: added {}, updated {}, skipped {}, icons {}, prefixes {}, runners {}",
                report.imported,
                report.updated,
                report.skipped,
                report.icons_copied,
                report.prefixes_added,
                report.runners_added
            )
        };
        Ok::<_, String>(summary)
    })
    .await
    .map_err(|e| e.to_string())??;

    tray::refresh_menu(&app, load_launcher_names());
    Ok(summary)
}

fn percent_decode_path(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (
                (bytes[i + 1] as char).to_digit(16),
                (bytes[i + 2] as char).to_digit(16),
            ) {
                out.push(((h << 4) | l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn serve_artwork_protocol(uri_path: &str) -> tauri::http::Response<Vec<u8>> {
    let error_response = |status: u16, msg: &str| {
        tauri::http::Response::builder()
            .status(status)
            .header("Content-Type", "text/plain; charset=utf-8")
            .body(msg.as_bytes().to_vec())
            .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()))
    };

    let trimmed = uri_path.strip_prefix('/').unwrap_or(uri_path);
    let mut decoded = percent_decode_path(trimmed);
    if !decoded.starts_with('/') {
        decoded.insert(0, '/');
    }

    let Ok(paths) = paths_or_err() else {
        return error_response(500, "Failed to resolve hub paths");
    };
    let Ok(canon_root) = std::fs::canonicalize(paths.root()) else {
        return error_response(404, "Hub root not found");
    };
    let Ok(canon_file) = std::fs::canonicalize(&decoded) else {
        return error_response(404, "Artwork not found");
    };
    if !canon_file.starts_with(&canon_root) || !canon_file.is_file() {
        return error_response(403, "Access denied");
    }

    let Ok(bytes) = std::fs::read(&canon_file) else {
        return error_response(500, "Failed to read artwork");
    };
    let mime = match canon_file
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("ico") => "image/x-icon",
        Some("svg") => "image/svg+xml",
        Some("gif") => "image/gif",
        _ => "application/octet-stream",
    };

    tauri::http::Response::builder()
        .status(200)
        .header("Content-Type", mime)
        .header("Cache-Control", "no-store")
        .header("Access-Control-Allow-Origin", "*")
        .body(bytes)
        .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .register_uri_scheme_protocol("mchart", |_ctx, request| {
            serve_artwork_protocol(request.uri().path())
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
            copy_to_clipboard,
            sgdb_search,
            sgdb_icons,
            sgdb_assets,
            sgdb_download_all_artwork,
            set_launcher_icon_url,
            set_launcher_icon_file,
            set_launcher_artwork_url,
            set_launcher_artwork_file,
            remove_launcher_artwork,
            steam_accounts,
            steam_shortcut_status,
            steam_self_status,
            add_launcher_to_steam,
            add_all_launchers_to_steam,
            remove_launcher_from_steam,
            add_self_to_steam,
            remove_self_from_steam,
            remove_launcher_export,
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
            retroarch_list_cores_catalog,
            retroarch_install_core,
            retroarch_update_cores,
            retroarch_remove_core,
            prefix_create,
            prefix_delete,
            prefix_run,
            run_winetricks,
            install_dxvk,
            install_vkd3d,
            runner_add,
            runner_delete,
            legendary_list,
            legendary_info,
            legendary_check_updates,
            legendary_start_download,
            legendary_action,
            legendary_open_auth_url,
            legendary_auth_code,
            tray_status,
            set_close_to_tray,
            get_language,
            set_language,
            hide_to_tray,
            quit_app,
            umu_install,
            umu_install_components,
            umu_setup_all,
            umu_fetch_proton_releases,
            umu_install_proton_latest,
            umu_install_proton_release,
            umu_remove_proton,
            umu_search_database,
            faugus_preview_import,
            faugus_import_games,
            lutris_preview_import,
            lutris_import_games,
            wlib_preview_import,
            wlib_import_games,
            legacy_preview_import,
            legacy_import_hlu,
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
