use crate::{download_manager, list_push, paths_or_err, run_streaming, tr, tray, TauriReporter};
use mooncellarhub_core::{packages, store, umu, wine};
use tauri::{AppHandle, Manager};

#[tauri::command]
pub(crate) async fn prefix_create(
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
pub(crate) async fn prefix_delete(
    kind: String,
    index: usize,
    remove_dir: bool,
) -> Result<String, String> {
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
pub(crate) async fn prefix_run(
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
pub(crate) async fn run_winetricks(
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
pub(crate) async fn install_dxvk(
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
                if !paths.packages().join("dxvk/dlls/dxvk-master").exists() {
                    packages::install_named_git(&paths, &pkgs, "DXVK", reporter)
                        .map_err(|e| format!("{e:#}"))?;
                }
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
pub(crate) async fn install_vkd3d(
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
                if !paths
                    .packages()
                    .join("vkd3d-proton/dlls/vkd3d-proton-master/setup_vkd3d_proton.sh")
                    .exists()
                {
                    packages::install_named_git(&paths, &pkgs, "VKD3D", reporter)
                        .map_err(|e| format!("{e:#}"))?;
                }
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
pub(crate) async fn runner_add(kind: String, name: String, path: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let mut lists = store::load_runners(&paths).map_err(|e| e.to_string())?;
        let runner_kind = if kind == "umu" { "proton" } else { kind.as_str() };
        list_push(&mut lists, runner_kind, &name, &path);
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
pub(crate) async fn runner_delete(
    kind: String,
    index: usize,
    remove_dir: bool,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let mut lists = store::load_runners(&paths).map_err(|e| e.to_string())?;
        let runner_kind = if kind == "umu" { "proton" } else { kind.as_str() };
        let list = lists.list_mut(runner_kind);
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
