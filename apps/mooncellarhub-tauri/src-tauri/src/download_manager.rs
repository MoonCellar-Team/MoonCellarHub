//! Unified background download and update manager for MoonCellarHub.
//!
//! Tracks active and completed downloads (HTTP via `curl` + archive extraction,
//! BitTorrent/magnet via `aria2c` or system `xdg-open`, Legendary CLI installs,
//! and managed component/core/package installs & updates via `Reporter`),
//! streams live progress to the frontend via `mooncellarhub-downloads` events,
//! emits `mooncellarhub-state-changed` on completion, and supports cancellation.

use mooncellarhub_core::ddl;
use mooncellarhub_core::http;
use mooncellarhub_core::legendary;
use mooncellarhub_core::site_auth;
use mooncellarhub_core::sources::{self, TorrentHandler};
use mooncellarhub_core::{shell, steam, HubPaths, Reporter};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};

static JOB_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadTask {
    pub id: String,
    pub game_id: Option<String>,
    pub game_slug: String,
    pub game_name: String,
    pub game_cover: Option<String>,
    pub release_title: String,
    pub uri: String,
    /// `"http"` | `"aria2c"` | `"system"`
    pub kind: String,
    /// `"queued"` | `"downloading"` | `"extracting"` | `"completed"` | `"handedOff"` | `"cancelled"` | `"failed"`
    pub status: String,
    pub install_dir: String,
    pub executable_hint: Option<String>,
    pub executables: Vec<String>,
    pub progress: f32,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub speed_bps: u64,
    pub eta_secs: Option<u64>,
    pub connections: Option<u32>,
    pub message: Option<String>,
    pub started_at: u64,
    pub finished_at: Option<u64>,
}

#[derive(Clone, Debug)]
pub struct StartDownloadParams {
    pub game_id: Option<String>,
    pub game_slug: String,
    pub game_name: String,
    pub game_cover: Option<String>,
    pub release_title: String,
    pub uri: String,
    pub target_dir: PathBuf,
    pub torrent_handler: TorrentHandler,
    pub executable_hint: Option<String>,
    pub headers: BTreeMap<String, String>,
    pub archive_password: Option<String>,
}

#[derive(Clone, Debug)]
pub struct StartLegendaryDownloadParams {
    /// `"install"` | `"update"` | `"verify"` | `"repair"`
    pub action: String,
    pub app_name: String,
    pub app_title: String,
    pub cover: Option<String>,
    pub base_path: Option<String>,
}

#[derive(Clone, Debug)]
pub struct StartManagedJobParams {
    /// Category badge in Downloads UI: `"retroarch"`, `"proton"`, `"umu"`, `"package"`, `"tool"`, `"wine"`.
    pub kind: String,
    /// Deduplication slug within `kind`.
    pub slug: String,
    /// Display title shown in DownloadsPage.
    pub title: String,
    /// Subtitle shown below the title (e.g. `"RetroArch · Update"`).
    pub subtitle: String,
    /// Informational URI.
    pub uri: String,
    /// Target directory on disk (used by "Open folder" when non-empty).
    pub install_dir: String,
}

struct DownloadTaskReporter {
    app: AppHandle,
    tasks: Arc<Mutex<Vec<DownloadTask>>>,
    task_id: String,
    last_emit: Mutex<Instant>,
}

impl DownloadTaskReporter {
    fn new(app: AppHandle, tasks: Arc<Mutex<Vec<DownloadTask>>>, task_id: String) -> Self {
        Self {
            app,
            tasks,
            task_id,
            last_emit: Mutex::new(Instant::now() - Duration::from_secs(1)),
        }
    }
}

impl Reporter for DownloadTaskReporter {
    fn log(&self, line: &str) {
        let _ = self.app.emit("mooncellarhub-log", line.to_string());
    }

    fn progress(&self, fraction: f32, label: &str) {
        let clamped = fraction.clamp(0.0, 1.0);
        let trimmed = label.trim();
        let lower = trimmed.to_ascii_lowercase();
        let is_extracting = lower.contains("extract")
            || lower.contains("unpack")
            || lower.contains("распаков");
        let should_emit = if clamped >= 1.0 {
            true
        } else if let Ok(mut last) = self.last_emit.lock() {
            if last.elapsed() >= Duration::from_millis(150) {
                *last = Instant::now();
                true
            } else {
                false
            }
        } else {
            true
        };
        update_task(&self.app, &self.tasks, &self.task_id, should_emit, |t| {
            if matches!(t.status.as_str(), "queued" | "downloading" | "extracting") {
                t.progress = clamped;
                t.status = if is_extracting {
                    "extracting".to_string()
                } else {
                    "downloading".to_string()
                };
                if !trimmed.is_empty() {
                    t.message = Some(trimmed.to_string());
                }
            }
        });
    }
}

struct ActiveControl {
    cancelled: Arc<AtomicBool>,
    pid: Arc<Mutex<Option<u32>>>,
}

#[derive(Default)]
pub struct DownloadManager {
    tasks: Arc<Mutex<Vec<DownloadTask>>>,
    controls: Arc<Mutex<HashMap<String, ActiveControl>>>,
}

impl DownloadManager {
    pub fn list(&self) -> Vec<DownloadTask> {
        self.tasks
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn get(&self, id: &str) -> Option<DownloadTask> {
        self.tasks
            .lock()
            .ok()
            .and_then(|g| g.iter().find(|t| t.id == id).cloned())
    }

    pub fn start(&self, app: AppHandle, params: StartDownloadParams) -> Result<DownloadTask, String> {
        let uri = params.uri.trim().to_string();
        if uri.is_empty() {
            return Err("Download URI is empty".to_string());
        }

        fs::create_dir_all(&params.target_dir).map_err(|e| {
            format!(
                "Cannot create download directory {}: {}",
                params.target_dir.display(),
                e
            )
        })?;

        let now_ms = unix_now_ms();
        let id = format!("dl-{}", now_ms);
        let install_dir = params.target_dir.to_string_lossy().into_owned();
        let is_torrent = sources::is_torrent_uri(&uri);

        if is_torrent && params.torrent_handler == TorrentHandler::System {
            let mut cmd = Command::new("xdg-open");
            cmd.arg(&uri)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            shell::clean_host_command(&mut cmd);
            cmd.spawn()
                .map_err(|e| format!("Failed to launch system torrent handler (xdg-open): {}", e))?;

            let task = DownloadTask {
                id,
                game_id: params.game_id,
                game_slug: params.game_slug,
                game_name: params.game_name,
                game_cover: params.game_cover,
                release_title: params.release_title,
                uri,
                kind: "system".to_string(),
                status: "handedOff".to_string(),
                install_dir,
                executable_hint: params.executable_hint,
                executables: Vec::new(),
                progress: 0.0,
                downloaded_bytes: 0,
                total_bytes: 0,
                speed_bps: 0,
                eta_secs: None,
                connections: None,
                message: Some(
                    "Opened in your system torrent client. Once finished, select the folder or executable to create the launcher.".to_string(),
                ),
                started_at: unix_now(),
                finished_at: Some(unix_now()),
            };
            if let Ok(mut list) = self.tasks.lock() {
                list.insert(0, task.clone());
            }
            emit_snapshot(&app, &self.tasks);
            return Ok(task);
        }

        if is_torrent && !sources::has_aria2c() {
            return Err(
                "aria2c is not installed on this system. Install aria2 or switch torrent handler to System client in Settings.".to_string(),
            );
        }

        let kind = if is_torrent { "aria2c" } else { "http" }.to_string();
        let task = DownloadTask {
            id: id.clone(),
            game_id: params.game_id,
            game_slug: params.game_slug,
            game_name: params.game_name,
            game_cover: params.game_cover,
            release_title: params.release_title,
            uri: uri.clone(),
            kind: kind.clone(),
            status: "downloading".to_string(),
            install_dir: install_dir.clone(),
            executable_hint: params.executable_hint.clone(),
            executables: Vec::new(),
            progress: 0.0,
            downloaded_bytes: 0,
            total_bytes: 0,
            speed_bps: 0,
            eta_secs: None,
            connections: None,
            message: None,
            started_at: unix_now(),
            finished_at: None,
        };

        let cancelled = Arc::new(AtomicBool::new(false));
        let pid_slot = Arc::new(Mutex::new(None));

        if let Ok(mut list) = self.tasks.lock() {
            list.insert(0, task.clone());
        }
        if let Ok(mut ctrls) = self.controls.lock() {
            ctrls.insert(
                id.clone(),
                ActiveControl {
                    cancelled: cancelled.clone(),
                    pid: pid_slot.clone(),
                },
            );
        }
        emit_snapshot(&app, &self.tasks);

        let tasks_arc = self.tasks.clone();
        let controls_arc = self.controls.clone();
        let target_dir = params.target_dir;
        let hint = params.executable_hint;
        let headers = params.headers;
        let archive_password = params.archive_password;
        let task_id = id.clone();

        std::thread::spawn(move || {
            let result = if kind == "aria2c" {
                run_aria2c_download(
                    &app,
                    &tasks_arc,
                    &task_id,
                    &uri,
                    &target_dir,
                    &cancelled,
                    &pid_slot,
                )
            } else {
                run_http_download(
                    &app,
                    &tasks_arc,
                    &task_id,
                    &uri,
                    &target_dir,
                    &headers,
                    archive_password.as_deref(),
                    &cancelled,
                    &pid_slot,
                )
            };

            if let Ok(mut ctrls) = controls_arc.lock() {
                ctrls.remove(&task_id);
            }

            if cancelled.load(Ordering::SeqCst) {
                update_task(&app, &tasks_arc, &task_id, true, |t| {
                    t.status = "cancelled".to_string();
                    t.speed_bps = 0;
                    t.eta_secs = None;
                    t.finished_at = Some(unix_now());
                    t.message = Some("Cancelled".to_string());
                });
                return;
            }

            match result {
                Ok(()) => {
                    let executables =
                        sources::find_candidate_executables(&target_dir, hint.as_deref());
                    update_task(&app, &tasks_arc, &task_id, true, |t| {
                        t.status = "completed".to_string();
                        t.progress = 1.0;
                        t.speed_bps = 0;
                        t.eta_secs = Some(0);
                        t.executables = executables;
                        t.finished_at = Some(unix_now());
                        t.message = None;
                    });
                }
                Err(err) => {
                    update_task(&app, &tasks_arc, &task_id, true, |t| {
                        t.status = "failed".to_string();
                        t.speed_bps = 0;
                        t.eta_secs = None;
                        t.finished_at = Some(unix_now());
                        t.message = Some(err);
                    });
                }
            }
        });

        Ok(task)
    }

    pub fn cancel(&self, app: &AppHandle, id: &str) -> Result<(), String> {
        let maybe_pid = if let Ok(ctrls) = self.controls.lock() {
            if let Some(ctrl) = ctrls.get(id) {
                ctrl.cancelled.store(true, Ordering::SeqCst);
                ctrl.pid.lock().ok().and_then(|g| *g)
            } else {
                None
            }
        } else {
            None
        };

        if let Some(pid) = maybe_pid {
            kill_pid(pid);
        }

        update_task(app, &self.tasks, id, true, |t| {
            if matches!(t.status.as_str(), "queued" | "downloading" | "extracting") {
                t.status = "cancelled".to_string();
                t.speed_bps = 0;
                t.eta_secs = None;
                t.finished_at = Some(unix_now());
                t.message = Some("Cancelled".to_string());
            }
        });
        Ok(())
    }

    pub fn cancel_all(&self) {
        if let Ok(ctrls) = self.controls.lock() {
            for ctrl in ctrls.values() {
                ctrl.cancelled.store(true, Ordering::SeqCst);
                if let Some(pid) = ctrl.pid.lock().ok().and_then(|g| *g) {
                    kill_pid(pid);
                }
            }
        }
    }

    pub fn remove(&self, app: &AppHandle, id: &str) -> Vec<DownloadTask> {
        if let Ok(mut list) = self.tasks.lock() {
            list.retain(|t| {
                if t.id != id {
                    return true;
                }
                // Keep active tasks until cancelled
                matches!(t.status.as_str(), "queued" | "downloading" | "extracting")
            });
        }
        emit_snapshot(app, &self.tasks);
        self.list()
    }

    pub fn remove_by_install_dir(
        &self,
        app: &AppHandle,
        target_dir: &std::path::Path,
    ) -> Vec<DownloadTask> {
        let target_canon = fs::canonicalize(target_dir).unwrap_or_else(|_| target_dir.to_path_buf());
        if let Ok(mut list) = self.tasks.lock() {
            list.retain(|t| {
                if matches!(t.status.as_str(), "queued" | "downloading" | "extracting") {
                    return true;
                }
                let dir = t.install_dir.trim();
                if dir.is_empty() {
                    return true;
                }
                let p = PathBuf::from(dir);
                let p_canon = fs::canonicalize(&p).unwrap_or_else(|_| p.clone());
                p != target_dir && p_canon != target_canon
            });
        }
        emit_snapshot(app, &self.tasks);
        self.list()
    }

    pub fn clear_finished(&self, app: &AppHandle) -> Vec<DownloadTask> {
        if let Ok(mut list) = self.tasks.lock() {
            list.retain(|t| matches!(t.status.as_str(), "queued" | "downloading" | "extracting"));
        }
        emit_snapshot(app, &self.tasks);
        self.list()
    }

    pub fn rescan_task(&self, app: &AppHandle, id: &str) -> Result<DownloadTask, String> {
        let mut updated: Option<DownloadTask> = None;
        if let Ok(mut list) = self.tasks.lock() {
            if let Some(t) = list.iter_mut().find(|t| t.id == id) {
                t.executables = sources::find_candidate_executables(
                    &PathBuf::from(&t.install_dir),
                    t.executable_hint.as_deref(),
                );
                updated = Some(t.clone());
            }
        }
        if let Some(task) = updated {
            emit_snapshot(app, &self.tasks);
            Ok(task)
        } else {
            Err("Download task not found".to_string())
        }
    }

    pub fn start_legendary(
        &self,
        app: AppHandle,
        params: StartLegendaryDownloadParams,
    ) -> Result<DownloadTask, String> {
        let app_name = params.app_name.trim().to_string();
        if app_name.is_empty() {
            return Err("Legendary app name is empty".to_string());
        }
        let action = params.action.trim().to_ascii_lowercase();
        if !matches!(action.as_str(), "install" | "update" | "verify" | "repair") {
            return Err(format!("Unsupported legendary download action: {}", action));
        }

        // Return existing active task for this game if already running.
        if let Ok(list) = self.tasks.lock() {
            if let Some(existing) = list.iter().find(|t| {
                t.kind == "legendary"
                    && t.game_slug == app_name
                    && matches!(t.status.as_str(), "queued" | "downloading" | "extracting")
            }) {
                return Ok(existing.clone());
            }
        }

        let paths = HubPaths::detect();
        let program = match legendary::resolve_binary(&paths) {
            Some((_, true)) => "legendary".to_string(),
            Some((path, false)) => path.display().to_string(),
            None => return Err("legendary is not installed".to_string()),
        };

        let base_path = params
            .base_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        let existing_install_dir = legendary::info_in(&paths, &app_name)
            .ok()
            .and_then(|v| v["install"]["install_path"].as_str().map(str::to_string))
            .filter(|s| !s.is_empty());

        let initial_dir = existing_install_dir
            .or_else(|| base_path.clone())
            .unwrap_or_else(|| legendary::default_install_base(&paths));

        let action_label = match action.as_str() {
            "install" => "Install",
            "update" => "Update",
            "verify" => "Verify",
            "repair" => "Repair",
            _ => "Download",
        };

        let now_ms = unix_now_ms();
        let id = format!("leg-{}", now_ms);
        let title = if params.app_title.trim().is_empty() {
            app_name.clone()
        } else {
            params.app_title.trim().to_string()
        };

        let task = DownloadTask {
            id: id.clone(),
            game_id: Some(app_name.clone()),
            game_slug: app_name.clone(),
            game_name: title,
            game_cover: params.cover,
            release_title: format!("Legendary · {}", action_label),
            uri: format!("legendary://{}/{}", action, app_name),
            kind: "legendary".to_string(),
            status: "downloading".to_string(),
            install_dir: initial_dir,
            executable_hint: None,
            executables: Vec::new(),
            progress: 0.0,
            downloaded_bytes: 0,
            total_bytes: 0,
            speed_bps: 0,
            eta_secs: None,
            connections: None,
            message: None,
            started_at: unix_now(),
            finished_at: None,
        };

        let cancelled = Arc::new(AtomicBool::new(false));
        let pid_slot = Arc::new(Mutex::new(None));

        if let Ok(mut list) = self.tasks.lock() {
            list.insert(0, task.clone());
        }
        if let Ok(mut ctrls) = self.controls.lock() {
            ctrls.insert(
                id.clone(),
                ActiveControl {
                    cancelled: cancelled.clone(),
                    pid: pid_slot.clone(),
                },
            );
        }
        emit_snapshot(&app, &self.tasks);

        let tasks_arc = self.tasks.clone();
        let controls_arc = self.controls.clone();
        let task_id = id.clone();

        std::thread::spawn(move || {
            let result = run_legendary_download(
                &app,
                &tasks_arc,
                &task_id,
                &program,
                &action,
                &app_name,
                base_path.as_deref(),
                &cancelled,
                &pid_slot,
            );

            if let Ok(mut ctrls) = controls_arc.lock() {
                ctrls.remove(&task_id);
            }

            if cancelled.load(Ordering::SeqCst) {
                update_task(&app, &tasks_arc, &task_id, true, |t| {
                    t.status = "cancelled".to_string();
                    t.speed_bps = 0;
                    t.eta_secs = None;
                    t.finished_at = Some(unix_now());
                    t.message = Some("Cancelled".to_string());
                });
                return;
            }

            match result {
                Ok(()) => {
                    let paths = HubPaths::detect();
                    let resolved_dir = legendary::info_in(&paths, &app_name)
                        .ok()
                        .and_then(|v| v["install"]["install_path"].as_str().map(str::to_string))
                        .filter(|s| !s.is_empty());
                    update_task(&app, &tasks_arc, &task_id, true, |t| {
                        t.status = "completed".to_string();
                        t.progress = 1.0;
                        t.speed_bps = 0;
                        t.eta_secs = Some(0);
                        if let Some(dir) = resolved_dir {
                            t.install_dir = dir;
                        }
                        t.finished_at = Some(unix_now());
                        t.message = None;
                    });
                    let _ = app.emit("mooncellarhub-state-changed", "legendary");
                }
                Err(err) => {
                    update_task(&app, &tasks_arc, &task_id, true, |t| {
                        t.status = "failed".to_string();
                        t.speed_bps = 0;
                        t.eta_secs = None;
                        t.finished_at = Some(unix_now());
                        t.message = Some(err);
                    });
                }
            }
        });

        Ok(task)
    }

    /// Runs any `Reporter`-driven download, installation, or update in the background
    /// as a tracked [`DownloadTask`], surviving page/tab switches and emitting
    /// `mooncellarhub-state-changed` on completion.
    pub fn start_managed_job<F>(
        &self,
        app: AppHandle,
        params: StartManagedJobParams,
        work: F,
    ) -> Result<DownloadTask, String>
    where
        F: FnOnce(&dyn Reporter, &AtomicBool) -> Result<Option<String>, String> + Send + 'static,
    {
        let kind = params.kind.trim().to_string();
        let slug = params.slug.trim().to_string();
        if kind.is_empty() || slug.is_empty() {
            return Err("Managed download job requires non-empty kind and slug".to_string());
        }

        if let Ok(list) = self.tasks.lock() {
            if let Some(existing) = list.iter().find(|t| {
                t.kind == kind
                    && t.game_slug == slug
                    && matches!(t.status.as_str(), "queued" | "downloading" | "extracting")
            }) {
                return Ok(existing.clone());
            }
        }

        let seq = JOB_SEQ.fetch_add(1, Ordering::Relaxed);
        let id = format!("job-{}-{}", unix_now_ms(), seq);
        let task = DownloadTask {
            id: id.clone(),
            game_id: Some(slug.clone()),
            game_slug: slug,
            game_name: params.title,
            game_cover: None,
            release_title: params.subtitle,
            uri: params.uri,
            kind: kind.clone(),
            status: "downloading".to_string(),
            install_dir: params.install_dir,
            executable_hint: None,
            executables: Vec::new(),
            progress: 0.0,
            downloaded_bytes: 0,
            total_bytes: 0,
            speed_bps: 0,
            eta_secs: None,
            connections: None,
            message: None,
            started_at: unix_now(),
            finished_at: None,
        };

        let cancelled = Arc::new(AtomicBool::new(false));
        let pid_slot = Arc::new(Mutex::new(None));

        if let Ok(mut list) = self.tasks.lock() {
            list.insert(0, task.clone());
        }
        if let Ok(mut ctrls) = self.controls.lock() {
            ctrls.insert(
                id.clone(),
                ActiveControl {
                    cancelled: cancelled.clone(),
                    pid: pid_slot,
                },
            );
        }
        emit_snapshot(&app, &self.tasks);

        let tasks_arc = self.tasks.clone();
        let controls_arc = self.controls.clone();
        let task_id = id.clone();

        std::thread::spawn(move || {
            let reporter = DownloadTaskReporter::new(app.clone(), tasks_arc.clone(), task_id.clone());
            let result = work(&reporter, &cancelled);

            if let Ok(mut ctrls) = controls_arc.lock() {
                ctrls.remove(&task_id);
            }

            if cancelled.load(Ordering::SeqCst) {
                update_task(&app, &tasks_arc, &task_id, true, |t| {
                    t.status = "cancelled".to_string();
                    t.speed_bps = 0;
                    t.eta_secs = None;
                    t.finished_at = Some(unix_now());
                    t.message = Some("Cancelled".to_string());
                });
                let _ = app.emit("mooncellarhub-state-changed", &kind);
                return;
            }

            match result {
                Ok(summary) => {
                    update_task(&app, &tasks_arc, &task_id, true, |t| {
                        t.status = "completed".to_string();
                        t.progress = 1.0;
                        t.speed_bps = 0;
                        t.eta_secs = Some(0);
                        t.finished_at = Some(unix_now());
                        if summary.is_some() {
                            t.message = summary;
                        }
                    });
                    let _ = app.emit("mooncellarhub-state-changed", &kind);
                }
                Err(err) => {
                    update_task(&app, &tasks_arc, &task_id, true, |t| {
                        t.status = "failed".to_string();
                        t.speed_bps = 0;
                        t.eta_secs = None;
                        t.finished_at = Some(unix_now());
                        t.message = Some(err);
                    });
                }
            }
        });

        Ok(task)
    }

    /// Watches Steam `appmanifest_*.acf` files in the background and mirrors active
    /// Steam downloads, updates, and patching jobs into `DownloadManager`.
    pub fn start_steam_watcher(&self, app: AppHandle, paths: HubPaths) {
        let tasks_arc = Arc::clone(&self.tasks);
        std::thread::spawn(move || {
            let mut prev_samples: HashMap<u64, (u64, Instant, u64)> = HashMap::new();
            loop {
                std::thread::sleep(Duration::from_millis(1500));
                let manifests = steam::scan_steam_manifests(&paths);
                let mut active_by_id: HashMap<u64, steam::SteamManifestInfo> = HashMap::new();
                let mut installed_by_id: HashMap<u64, steam::SteamManifestInfo> = HashMap::new();
                for m in manifests {
                    if m.is_active_download() {
                        active_by_id.insert(m.app_id, m);
                    } else if m.is_installed() {
                        installed_by_id.insert(m.app_id, m);
                    }
                }

                let content_log_speed = if !active_by_id.is_empty() {
                    steam::read_content_log_speed_bps(&paths)
                } else {
                    None
                };

                let now_inst = Instant::now();
                let now_unix = unix_now();
                let mut changed = false;
                let mut state_changed = false;

                if let Ok(mut list) = tasks_arc.lock() {
                    // 1. Upsert active Steam downloads.
                    for (app_id, m) in &active_by_id {
                        let task_id = format!("steam-{app_id}");
                        let staging = m.is_staging();
                        let paused = m.is_paused();
                        let status = if paused {
                            "queued"
                        } else if staging {
                            "extracting"
                        } else {
                            "downloading"
                        };
                        let (done_bytes, total_bytes) = if staging && m.bytes_to_stage > 0 {
                            (m.bytes_staged, m.bytes_to_stage)
                        } else if m.bytes_to_download > 0 {
                            (m.bytes_downloaded, m.bytes_to_download)
                        } else {
                            (m.bytes_staged, m.bytes_to_stage)
                        };
                        let progress = m.progress();

                        let speed_bps = if paused {
                            0
                        } else {
                            let computed = match prev_samples.get(app_id) {
                                Some(&(prev_b, prev_t, prev_speed)) => {
                                    let dt = now_inst.duration_since(prev_t).as_secs_f64();
                                    if done_bytes > prev_b && dt > 0.2 {
                                        ((done_bytes - prev_b) as f64 / dt).round() as u64
                                    } else if !staging {
                                        content_log_speed.unwrap_or(prev_speed)
                                    } else {
                                        prev_speed
                                    }
                                }
                                None => {
                                    if !staging {
                                        content_log_speed.unwrap_or(0)
                                    } else {
                                        0
                                    }
                                }
                            };
                            prev_samples.insert(*app_id, (done_bytes, now_inst, computed));
                            computed
                        };

                        let eta_secs = if !paused && speed_bps > 0 && total_bytes > done_bytes {
                            Some((total_bytes - done_bytes) / speed_bps)
                        } else {
                            None
                        };

                        let message = if paused {
                            Some("Paused in Steam".to_string())
                        } else if staging {
                            Some("Patching / staging files".to_string())
                        } else {
                            None
                        };

                        if let Some(existing) = list.iter_mut().find(|t| t.id == task_id) {
                            let needs_update = existing.status != status
                                || (existing.progress - progress).abs() >= 0.001
                                || existing.downloaded_bytes != done_bytes
                                || existing.total_bytes != total_bytes
                                || existing.speed_bps != speed_bps
                                || existing.eta_secs != eta_secs
                                || existing.message != message;
                            if needs_update {
                                existing.status = status.to_string();
                                existing.progress = progress;
                                existing.downloaded_bytes = done_bytes;
                                existing.total_bytes = total_bytes;
                                existing.speed_bps = speed_bps;
                                existing.eta_secs = eta_secs;
                                existing.message = message;
                                existing.finished_at = None;
                                if !m.install_path.is_empty() {
                                    existing.install_dir = m.install_path.clone();
                                }
                                changed = true;
                            }
                        } else {
                            let task = DownloadTask {
                                id: task_id,
                                game_id: Some(app_id.to_string()),
                                game_slug: app_id.to_string(),
                                game_name: m.name.clone(),
                                game_cover: Some(steam::steam_cover_url(*app_id)),
                                release_title: format!("Steam · AppID {app_id}"),
                                uri: format!("steam://install/{app_id}"),
                                kind: "steam".to_string(),
                                status: status.to_string(),
                                install_dir: m.install_path.clone(),
                                executable_hint: None,
                                executables: Vec::new(),
                                progress,
                                downloaded_bytes: done_bytes,
                                total_bytes,
                                speed_bps,
                                eta_secs,
                                connections: None,
                                message,
                                started_at: now_unix,
                                finished_at: None,
                            };
                            list.insert(0, task);
                            changed = true;
                        }
                    }

                    // 2. Finalize Steam tasks that are no longer actively downloading.
                    for task in list.iter_mut() {
                        if task.kind != "steam"
                            || !matches!(task.status.as_str(), "queued" | "downloading" | "extracting")
                        {
                            continue;
                        }
                        let Ok(app_id) = task.game_slug.parse::<u64>() else {
                            continue;
                        };
                        if active_by_id.contains_key(&app_id) {
                            continue;
                        }
                        prev_samples.remove(&app_id);
                        if let Some(m) = installed_by_id.get(&app_id) {
                            task.status = "completed".to_string();
                            task.progress = 1.0;
                            task.speed_bps = 0;
                            task.eta_secs = Some(0);
                            task.finished_at = Some(now_unix);
                            task.message = None;
                            if !m.install_path.is_empty() {
                                task.install_dir = m.install_path.clone();
                            }
                            if m.size_on_disk > 0 {
                                task.total_bytes = m.size_on_disk;
                                task.downloaded_bytes = m.size_on_disk;
                            }
                        } else {
                            task.status = "cancelled".to_string();
                            task.speed_bps = 0;
                            task.eta_secs = None;
                            task.finished_at = Some(now_unix);
                            task.message = Some("Cancelled in Steam".to_string());
                        }
                        changed = true;
                        state_changed = true;
                    }
                }

                if changed {
                    emit_snapshot(&app, &tasks_arc);
                }
                if state_changed {
                    let _ = app.emit("mooncellarhub-state-changed", "steam");
                }
            }
        });
    }
}

fn run_legendary_download(
    app: &AppHandle,
    tasks: &Arc<Mutex<Vec<DownloadTask>>>,
    task_id: &str,
    program: &str,
    action: &str,
    app_name: &str,
    base_path: Option<&str>,
    cancelled: &Arc<AtomicBool>,
    pid_slot: &Arc<Mutex<Option<u32>>>,
) -> Result<(), String> {
    let mut args: Vec<String> = vec!["-y".to_string()];
    match action {
        "install" => {
            args.push("install".to_string());
            if let Some(dir) = base_path {
                args.push("--base-path".to_string());
                args.push(dir.to_string());
            }
            args.push("--skip-sdl".to_string());
            args.push(app_name.to_string());
        }
        "update" => {
            args.push("update".to_string());
            args.push("--skip-sdl".to_string());
            args.push(app_name.to_string());
        }
        "repair" => {
            args.push("repair".to_string());
            args.push("--skip-sdl".to_string());
            args.push(app_name.to_string());
        }
        "verify" => {
            args.push("verify".to_string());
            args.push(app_name.to_string());
        }
        _ => return Err(format!("Unsupported legendary action: {}", action)),
    }

    let _ = app.emit(
        "mooncellarhub-log",
        format!("$ {} {}", program, args.join(" ")),
    );

    let mut cmd = Command::new(program);
    cmd.args(&args)
        .env("PYTHONUNBUFFERED", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    shell::clean_host_command(&mut cmd);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to start legendary: {}", e))?;

    if let Ok(mut slot) = pid_slot.lock() {
        *slot = Some(child.id());
    }

    let last_emit = Arc::new(Mutex::new(Instant::now() - Duration::from_secs(1)));
    let last_error = Arc::new(Mutex::new(String::new()));

    let make_handler = |app_c: AppHandle,
                        tasks_c: Arc<Mutex<Vec<DownloadTask>>>,
                        task_id_c: String,
                        cancelled_c: Arc<AtomicBool>,
                        last_emit_c: Arc<Mutex<Instant>>,
                        last_error_c: Arc<Mutex<String>>| {
        move |line: &str| {
            if cancelled_c.load(Ordering::SeqCst) {
                return;
            }
            let trimmed = line.trim();
            if trimmed.is_empty() {
                return;
            }
            let _ = app_c.emit("mooncellarhub-log", trimmed.to_string());
            if trimmed.contains("ERROR:") || trimmed.contains("CRITICAL:") {
                if let Ok(mut err) = last_error_c.lock() {
                    *err = trimmed.to_string();
                }
            }
            if let Some(upd) = legendary::parse_dl_line(trimmed) {
                let should_emit = if let Ok(mut guard) = last_emit_c.lock() {
                    if guard.elapsed() >= Duration::from_millis(250) {
                        *guard = Instant::now();
                        true
                    } else {
                        false
                    }
                } else {
                    true
                };
                update_task(&app_c, &tasks_c, &task_id_c, should_emit, |t| {
                    if let Some(p) = upd.progress {
                        t.progress = p;
                    }
                    if let Some(total) = upd.total_bytes {
                        // Prefer the first/largest non-zero total size reported
                        if t.total_bytes == 0 {
                            t.total_bytes = total;
                        }
                    }
                    if let Some(dl) = upd.downloaded_bytes {
                        t.downloaded_bytes = dl;
                    } else if let Some(p) = upd.progress {
                        if t.total_bytes > 0 && t.downloaded_bytes == 0 {
                            t.downloaded_bytes = ((t.total_bytes as f64) * (p as f64)) as u64;
                        }
                    }
                    if let Some(bps) = upd.speed_bps {
                        t.speed_bps = bps;
                    }
                    if let Some(eta) = upd.eta_secs {
                        t.eta_secs = Some(eta);
                    }
                    if let Some(msg) = upd.message {
                        t.message = Some(msg);
                    }
                });
            }
        }
    };

    let stdout_handle = child.stdout.take().map(|pipe| {
        let handler = make_handler(
            app.clone(),
            tasks.clone(),
            task_id.to_string(),
            cancelled.clone(),
            last_emit.clone(),
            last_error.clone(),
        );
        std::thread::spawn(move || {
            read_stream_segments(pipe, |line| handler(line));
        })
    });

    let stderr_handle = child.stderr.take().map(|pipe| {
        let handler = make_handler(
            app.clone(),
            tasks.clone(),
            task_id.to_string(),
            cancelled.clone(),
            last_emit.clone(),
            last_error.clone(),
        );
        std::thread::spawn(move || {
            read_stream_segments(pipe, |line| handler(line));
        })
    });

    let status = child
        .wait()
        .map_err(|e| format!("Failed waiting for legendary: {}", e))?;

    if let Some(h) = stdout_handle {
        let _ = h.join();
    }
    if let Some(h) = stderr_handle {
        let _ = h.join();
    }
    if let Ok(mut slot) = pid_slot.lock() {
        *slot = None;
    }

    if cancelled.load(Ordering::SeqCst) {
        return Ok(());
    }
    if !status.success() {
        let err = last_error
            .lock()
            .ok()
            .map(|s| s.clone())
            .unwrap_or_default();
        if !err.is_empty() {
            return Err(err);
        }
        return Err(format!("legendary {} exited with status {}", action, status));
    }
    Ok(())
}

fn run_aria2c_download(
    app: &AppHandle,
    tasks: &Arc<Mutex<Vec<DownloadTask>>>,
    task_id: &str,
    uri: &str,
    dest_dir: &PathBuf,
    cancelled: &Arc<AtomicBool>,
    pid_slot: &Arc<Mutex<Option<u32>>>,
) -> Result<(), String> {
    let dir_str = dest_dir.to_string_lossy().into_owned();
    let _ = app.emit(
        "mooncellarhub-log",
        format!("Downloading via aria2c into {}", dir_str),
    );

    let mut cmd = Command::new("aria2c");
    cmd.args([
        "--dir",
        &dir_str,
        "--seed-time=0",
        "--summary-interval=1",
        "--console-log-level=notice",
        uri,
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    shell::clean_host_command(&mut cmd);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to start aria2c: {}", e))?;

    if let Ok(mut slot) = pid_slot.lock() {
        *slot = Some(child.id());
    }

    let stderr_handle = child.stderr.take().map(|err_pipe| {
        let app_c = app.clone();
        std::thread::spawn(move || {
            let mut last_err = String::new();
            read_stream_segments(err_pipe, |line| {
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    last_err = trimmed.to_string();
                    let _ = app_c.emit("mooncellarhub-log", trimmed.to_string());
                }
            });
            last_err
        })
    });

    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let mut last_line = String::new();

    if let Some(stdout) = child.stdout.take() {
        read_stream_segments(stdout, |line| {
            if cancelled.load(Ordering::SeqCst) {
                return;
            }
            let trimmed = line.trim();
            if trimmed.is_empty() {
                return;
            }
            if let Some(prog) = sources::parse_aria2_progress(trimmed) {
                let should_emit = last_emit.elapsed() >= Duration::from_millis(250);
                update_task(app, tasks, task_id, should_emit, |t| {
                    if let Some(f) = prog.fraction {
                        t.progress = f;
                    }
                    if let Some(dl) = prog.downloaded_bytes {
                        t.downloaded_bytes = dl;
                    }
                    if let Some(tot) = prog.total_bytes {
                        t.total_bytes = tot;
                    }
                    if let Some(sp) = prog.speed_bps {
                        t.speed_bps = sp;
                    }
                    t.eta_secs = prog.eta_secs;
                    if prog.connections.is_some() {
                        t.connections = prog.connections;
                    }
                });
                if should_emit {
                    last_emit = Instant::now();
                }
            } else {
                last_line = trimmed.to_string();
                let _ = app.emit("mooncellarhub-log", trimmed.to_string());
            }
        });
    }

    let status = child
        .wait()
        .map_err(|e| format!("Failed waiting for aria2c: {}", e))?;
    if let Ok(mut slot) = pid_slot.lock() {
        *slot = None;
    }

    let stderr_tail = stderr_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();

    if cancelled.load(Ordering::SeqCst) {
        return Ok(());
    }
    if !status.success() {
        let reason = if !stderr_tail.is_empty() {
            stderr_tail
        } else if !last_line.is_empty() {
            last_line
        } else {
            format!("aria2c exited with status {}", status)
        };
        return Err(reason);
    }
    Ok(())
}

fn run_http_download(
    app: &AppHandle,
    tasks: &Arc<Mutex<Vec<DownloadTask>>>,
    task_id: &str,
    uri: &str,
    dest_dir: &PathBuf,
    headers: &BTreeMap<String, String>,
    archive_password: Option<&str>,
    cancelled: &Arc<AtomicBool>,
    pid_slot: &Arc<Mutex<Option<u32>>>,
) -> Result<(), String> {
    let paths = HubPaths::detect();
    let merged_headers = site_auth::merge_headers_for_url(&paths, uri, headers);
    let resolved = ddl::resolve_ddl_url(uri, &merged_headers).map_err(|e| e.to_string())?;
    let effective_uri = resolved.url;
    let effective_headers = resolved.headers;
    let filename = resolved
        .filename_hint
        .filter(|s| !s.trim().is_empty() && !s.contains(['/', '\\']))
        .unwrap_or_else(|| sources::infer_filename_from_url(&effective_uri));
    let archive_path = dest_dir.join(&filename);
    let _ = app.emit(
        "mooncellarhub-log",
        format!("Downloading {} -> {}", effective_uri, archive_path.display()),
    );

    let config = http::format_curl_config(&effective_headers);
    let mut cmd = Command::new("curl");
    cmd.args([
        "-L",
        "--fail",
        "--retry",
        "2",
        "--connect-timeout",
        "20",
        "-K",
        "-",
        "-o",
        &archive_path.to_string_lossy(),
        &effective_uri,
    ])
    .stdin(Stdio::piped())
    .stdout(Stdio::null())
    .stderr(Stdio::piped());
    shell::clean_host_command(&mut cmd);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to start curl: {}", e))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(config.as_bytes());
    }

    if let Ok(mut slot) = pid_slot.lock() {
        *slot = Some(child.id());
    }

    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let mut last_error_line = String::new();

    if let Some(stderr) = child.stderr.take() {
        read_stream_segments(stderr, |line| {
            if cancelled.load(Ordering::SeqCst) {
                return;
            }
            let trimmed = line.trim();
            if trimmed.is_empty() {
                return;
            }
            if let Some(prog) = sources::parse_curl_progress(trimmed) {
                let should_emit = last_emit.elapsed() >= Duration::from_millis(250);
                update_task(app, tasks, task_id, should_emit, |t| {
                    if let Some(f) = prog.fraction {
                        // Reserve last 5% for extraction if archive
                        let capped = if sources::is_archive_path(&archive_path) {
                            (f * 0.95).clamp(0.0, 0.95)
                        } else {
                            f
                        };
                        t.progress = capped;
                    }
                    if let Some(dl) = prog.downloaded_bytes {
                        t.downloaded_bytes = dl;
                    }
                    if let Some(tot) = prog.total_bytes {
                        t.total_bytes = tot;
                    }
                    if let Some(sp) = prog.speed_bps {
                        t.speed_bps = sp;
                    }
                    t.eta_secs = prog.eta_secs;
                });
                if should_emit {
                    last_emit = Instant::now();
                }
            } else if trimmed.starts_with("curl:") {
                last_error_line = trimmed.to_string();
                let _ = app.emit("mooncellarhub-log", trimmed.to_string());
            }
        });
    }

    let status = child
        .wait()
        .map_err(|e| format!("Failed waiting for curl: {}", e))?;
    if let Ok(mut slot) = pid_slot.lock() {
        *slot = None;
    }

    if cancelled.load(Ordering::SeqCst) {
        let _ = fs::remove_file(&archive_path);
        return Ok(());
    }
    if !status.success() {
        let _ = fs::remove_file(&archive_path);
        let reason = if !last_error_line.is_empty() {
            last_error_line
        } else {
            format!("curl exited with status {}", status)
        };
        return Err(reason);
    }

    if sources::is_archive_path(&archive_path) {
        update_task(app, tasks, task_id, true, |t| {
            t.status = "extracting".to_string();
            t.progress = 0.95;
            t.speed_bps = 0;
            t.eta_secs = None;
            t.message = Some(format!("Extracting {}", filename));
        });
        let _ = app.emit(
            "mooncellarhub-log",
            format!("Extracting {}", archive_path.display()),
        );
        sources::extract_archive_with_password(&archive_path, dest_dir, archive_password)
            .map_err(|e| e.to_string())?;
    }

    Ok(())
}

/// Reads chunks from a stream and invokes `on_segment` for every `\r`- or `\n`-delimited line.
fn read_stream_segments<R: Read, F: FnMut(&str)>(mut reader: R, mut on_segment: F) {
    let mut buf = [0u8; 4096];
    let mut pending = Vec::<u8>::with_capacity(512);
    loop {
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                for &b in &buf[..n] {
                    if b == b'\r' || b == b'\n' {
                        if !pending.is_empty() {
                            let s = String::from_utf8_lossy(&pending);
                            on_segment(&s);
                            pending.clear();
                        }
                    } else {
                        pending.push(b);
                    }
                }
            }
            Err(_) => break,
        }
    }
    if !pending.is_empty() {
        let s = String::from_utf8_lossy(&pending);
        on_segment(&s);
    }
}

fn update_task<F: FnOnce(&mut DownloadTask)>(
    app: &AppHandle,
    tasks: &Arc<Mutex<Vec<DownloadTask>>>,
    id: &str,
    emit: bool,
    mutate: F,
) {
    let snapshot = if let Ok(mut list) = tasks.lock() {
        if let Some(t) = list.iter_mut().find(|t| t.id == id) {
            mutate(t);
        }
        if emit { Some(list.clone()) } else { None }
    } else {
        None
    };
    if let Some(snap) = snapshot {
        let _ = app.emit("mooncellarhub-downloads", snap);
    }
}

fn emit_snapshot(app: &AppHandle, tasks: &Arc<Mutex<Vec<DownloadTask>>>) {
    if let Ok(list) = tasks.lock() {
        let _ = app.emit("mooncellarhub-downloads", list.clone());
    }
}

fn kill_pid(pid: u32) {
    let mut cmd = Command::new("kill");
    cmd.args(["-TERM", &pid.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    shell::clean_host_command(&mut cmd);
    let _ = cmd.status();
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn unix_now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}
