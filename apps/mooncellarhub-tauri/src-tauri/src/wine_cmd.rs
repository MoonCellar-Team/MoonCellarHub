use crate::{download_manager, list_push, paths_or_err, run_streaming, tr, tray, TauriReporter};
use mooncellarhub_core::{disc_image, packages, store, umu, wine};
use serde::Serialize;
use std::path::{Path, PathBuf};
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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DiscPreparedResponse {
    pub iso_path: String,
    pub extract_dir: String,
    pub installer_candidates: Vec<String>,
    pub prefix_exes_before: Vec<String>,
    pub prefix_path: String,
}

#[tauri::command]
pub(crate) async fn disc_inspect_dir(
    dir: String,
) -> Result<disc_image::DiscReleaseInspection, String> {
    tauri::async_runtime::spawn_blocking(move || {
        Ok(disc_image::inspect_release_dir(Path::new(dir.trim())))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn disc_prepare_installer(
    app: AppHandle,
    disc_path: String,
    kind: String,
    prefix: Option<String>,
    game_name: Option<String>,
) -> Result<DiscPreparedResponse, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let reporter = TauriReporter { app };
        let effective_kind = match kind.trim() {
            "wine" | "proton" | "umu" => kind.trim().to_string(),
            _ => "umu".to_string(),
        };

        let prefix_path = match prefix.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(existing) => {
                let p = PathBuf::from(existing);
                std::fs::create_dir_all(&p)
                    .map_err(|e| format!("Failed to create prefix directory: {e}"))?;
                existing.to_string()
            }
            None => {
                let base_dir = paths.prefixes_dir();
                std::fs::create_dir_all(&base_dir)
                    .map_err(|e| format!("Failed to create prefixes directory: {e}"))?;
                let mut lists = store::load_prefixes(&paths).unwrap_or_default();
                let existing_paths: std::collections::HashSet<String> = lists
                    .wine
                    .iter()
                    .chain(lists.proton.iter())
                    .chain(lists.umu.iter())
                    .map(|item| item.path.trim_end_matches('/').to_string())
                    .collect();
                let label = game_name
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("disc-game");
                let base_slug = crate::slugify_prefix_name(label);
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
                std::fs::create_dir_all(&chosen).map_err(|e| {
                    format!("Failed to create prefix directory '{}': {e}", chosen.display())
                })?;
                let p_str = chosen.to_string_lossy().into_owned();
                list_push(&mut lists, &effective_kind, label, &p_str);
                let _ = store::save_prefixes(&paths, &lists);
                p_str
            }
        };

        let prepared = disc_image::prepare_disc_installer(
            Path::new(disc_path.trim()),
            Some(Path::new(&prefix_path)),
            &reporter,
        )
        .map_err(|e| e.to_string())?;

        Ok(DiscPreparedResponse {
            iso_path: prepared.iso_path,
            extract_dir: prepared.extract_dir,
            installer_candidates: prepared.installer_candidates,
            prefix_exes_before: prepared.prefix_exes_before,
            prefix_path,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn disc_run_installer(
    app: AppHandle,
    kind: String,
    prefix: String,
    runner: String,
    installer_path: String,
    before_exes: Vec<String>,
) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths_or_err()?;
        let reporter = TauriReporter { app };
        let app_cfg = store::load_app_config(&paths).unwrap_or_default();
        let effective_kind = match kind.trim() {
            "wine" | "proton" | "umu" => kind.trim(),
            _ => "umu",
        };
        let effective_runner = match effective_kind {
            "proton" => {
                let raw = runner.trim();
                let cand = if !raw.is_empty() {
                    raw.to_string()
                } else if let Some(def) = app_cfg.default_executable_for("proton") {
                    def.to_string()
                } else {
                    umu::normalize_proton_path("", &paths)
                };
                wine::resolve_proton_executable(&cand)
            }
            "wine" => {
                let raw = runner.trim();
                if !raw.is_empty() {
                    raw.to_string()
                } else {
                    app_cfg
                        .default_executable_for("wine")
                        .unwrap_or("wine")
                        .to_string()
                }
            }
            _ => runner.trim().to_string(),
        };

        let inst = Path::new(installer_path.trim());
        if !inst.is_file() {
            return Err(format!("Installer file not found: {}", inst.display()));
        }
        let inst_cmd = if installer_path.to_ascii_lowercase().ends_with(".msi") {
            format!("msiexec /i \"{}\"", inst.display())
        } else {
            format!("\"{}\"", inst.display())
        };
        let base_cmd = wine::prefix_command(
            &paths,
            effective_kind,
            prefix.trim(),
            &effective_runner,
            &inst_cmd,
        );
        let full_cmd = if let Some(parent) = inst.parent() {
            format!("cd \"{}\"; {}", parent.display(), base_cmd)
        } else {
            base_cmd
        };

        let _ = run_streaming(&full_cmd, &reporter);
        Ok(disc_image::diff_prefix_executables(
            Path::new(prefix.trim()),
            &before_exes,
        ))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn disc_scan_prefix_exes(
    prefix: String,
    before_exes: Option<Vec<String>>,
) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let before = before_exes.unwrap_or_default();
        Ok(disc_image::diff_prefix_executables(
            Path::new(prefix.trim()),
            &before,
        ))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn disc_apply_crack(
    crack_dir: String,
    target_path: String,
) -> Result<disc_image::ApplyCrackResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        disc_image::apply_crack_dir(Path::new(crack_dir.trim()), Path::new(target_path.trim()))
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}
