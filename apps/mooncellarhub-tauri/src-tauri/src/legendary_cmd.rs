use crate::{download_manager, paths_or_err, tray, TauriReporter};
use mooncellarhub_core::{legendary, shell, Reporter};
use serde::Serialize;
use tauri::{AppHandle, Manager};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LegendGameDto {
    pub(crate) app_name: String,
    pub(crate) app_title: String,
    pub(crate) banner_url: Option<String>,
    pub(crate) poster_url: Option<String>,
}

#[tauri::command]
pub(crate) async fn legendary_list(installed: bool) -> Result<Vec<LegendGameDto>, String> {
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
pub(crate) async fn legendary_info(app_name: String) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        legendary::info_in(&paths, &app_name).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn legendary_check_updates() -> Result<Vec<legendary::LegendaryUpdateInfo>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        legendary::check_updates_in(&paths).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn legendary_start_download(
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
pub(crate) async fn legendary_open_auth_url() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        legendary::open_auth_url().map_err(|e| e.to_string())?;
        Ok(legendary::AUTH_URL.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn legendary_auth_code(app: AppHandle, code: String) -> Result<String, String> {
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
pub(crate) async fn legendary_action(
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
        let cmd = action.command_for(&bin).ok_or_else(|| {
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
