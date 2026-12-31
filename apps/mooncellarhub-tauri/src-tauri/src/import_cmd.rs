use crate::{load_launcher_names, paths_or_err, tray, TauriReporter};
use mooncellarhub_core::{faugus_import, legacy_import, lutris_import, wlib_import};
use tauri::AppHandle;

fn format_import_summary(
    source: &str,
    imported: usize,
    updated: usize,
    skipped: usize,
    icons: usize,
    prefixes: usize,
    runners: Option<usize>,
) -> String {
    if tray::is_ru() {
        match runners {
            Some(r) => format!(
                "Импорт из {source}: добавлено {imported}, обновлено {updated}, пропущено {skipped}, иконок {icons}, префиксов {prefixes}, раннеров {r}"
            ),
            None => format!(
                "Импорт из {source}: добавлено {imported}, обновлено {updated}, пропущено {skipped}, иконок {icons}, префиксов {prefixes}"
            ),
        }
    } else {
        match runners {
            Some(r) => format!(
                "{source} import: added {imported}, updated {updated}, skipped {skipped}, icons {icons}, prefixes {prefixes}, runners {r}"
            ),
            None => format!(
                "{source} import: added {imported}, updated {updated}, skipped {skipped}, icons {icons}, prefixes {prefixes}"
            ),
        }
    }
}

#[tauri::command]
pub(crate) async fn faugus_preview_import(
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
pub(crate) async fn faugus_import_games(
    app: AppHandle,
    options: faugus_import::FaugusImportOptions,
) -> Result<String, String> {
    let reporter_app = app.clone();
    let summary = tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let reporter = TauriReporter { app: reporter_app };
        let report = faugus_import::import_faugus(&paths, &options, &reporter)
            .map_err(|e| format!("{e:#}"))?;
        Ok::<_, String>(format_import_summary(
            "Faugus",
            report.imported,
            report.updated,
            report.skipped,
            report.icons_copied,
            report.prefixes_added,
            None,
        ))
    })
    .await
    .map_err(|e| e.to_string())??;

    tray::refresh_menu(&app, load_launcher_names());
    Ok(summary)
}

#[tauri::command]
pub(crate) async fn wlib_preview_import(
    data_dir: String,
) -> Result<wlib_import::WlibImportPreview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        wlib_import::preview_import(&paths, std::path::Path::new(&data_dir))
            .map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn wlib_import_games(
    app: AppHandle,
    options: wlib_import::WlibImportOptions,
) -> Result<String, String> {
    let reporter_app = app.clone();
    let summary = tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let reporter = TauriReporter { app: reporter_app };
        let report = wlib_import::import_wlib(&paths, &options, &reporter)
            .map_err(|e| format!("{e:#}"))?;
        Ok::<_, String>(format_import_summary(
            "wLib",
            report.imported,
            report.updated,
            report.skipped,
            report.icons_copied,
            report.prefixes_added,
            None,
        ))
    })
    .await
    .map_err(|e| e.to_string())??;

    tray::refresh_menu(&app, load_launcher_names());
    Ok(summary)
}

#[tauri::command]
pub(crate) async fn lutris_preview_import(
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
pub(crate) async fn lutris_import_games(
    app: AppHandle,
    options: lutris_import::LutrisImportOptions,
) -> Result<String, String> {
    let reporter_app = app.clone();
    let summary = tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let reporter = TauriReporter { app: reporter_app };
        let report = lutris_import::import_lutris(&paths, &options, &reporter)
            .map_err(|e| format!("{e:#}"))?;
        Ok::<_, String>(format_import_summary(
            "Lutris",
            report.imported,
            report.updated,
            report.skipped,
            report.icons_copied,
            report.prefixes_added,
            Some(report.runners_added),
        ))
    })
    .await
    .map_err(|e| e.to_string())??;

    tray::refresh_menu(&app, load_launcher_names());
    Ok(summary)
}

#[tauri::command]
pub(crate) async fn legacy_preview_import(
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

#[tauri::command]
pub(crate) async fn legacy_import_hlu(
    app: AppHandle,
    options: legacy_import::LegacyImportOptions,
) -> Result<String, String> {
    let reporter_app = app.clone();
    let summary = tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let reporter = TauriReporter { app: reporter_app };
        let report = legacy_import::import_legacy_hlu(&paths, &options, &reporter)
            .map_err(|e| format!("{e:#}"))?;
        Ok::<_, String>(format_import_summary(
            "HLU",
            report.imported,
            report.updated,
            report.skipped,
            report.icons_copied,
            report.prefixes_added,
            Some(report.runners_added),
        ))
    })
    .await
    .map_err(|e| e.to_string())??;

    tray::refresh_menu(&app, load_launcher_names());
    Ok(summary)
}
