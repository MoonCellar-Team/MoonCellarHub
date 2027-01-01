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
use mooncellarhub_core::packages;
use mooncellarhub_core::site_auth;
use mooncellarhub_core::sources::{self, TorrentHandler};
use mooncellarhub_core::{shell, HubPaths, Reporter};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};

const LOG_BATCH_INTERVAL: Duration = Duration::from_millis(120);
const LOG_BATCH_MAX_LINES: usize = 64;
const LOG_BUFFER_MAX_LINES: usize = 2048;
const MAX_SEGMENT_BYTES: usize = 64 * 1024;
const MAX_FINISHED_TASKS: usize = 50;

#[cfg(unix)]
extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

fn is_terminal_status(status: &str) -> bool {
    matches!(status, "completed" | "handedOff" | "cancelled" | "failed")
}

/// Inserts a new task at the front and trims old finished tasks beyond `MAX_FINISHED_TASKS`
/// so long-lived sessions cannot grow the download history unboundedly.
fn push_task_bounded(list: &mut Vec<DownloadTask>, task: DownloadTask) {
    list.insert(0, task);
    let mut finished_seen = 0usize;
    list.retain(|t| {
        if !is_terminal_status(&t.status) {
            return true;
        }
        finished_seen += 1;
        finished_seen <= MAX_FINISHED_TASKS
    });
}

/// Batches high-frequency subprocess log lines before emitting `mooncellarhub-log`
/// so verbose installers cannot flood the WebKitGTK IPC bridge.
fn emit_log(app: &AppHandle, line: String) {
    static BATCHER: OnceLock<Arc<(Mutex<Vec<String>>, Condvar)>> = OnceLock::new();
    let pair = BATCHER.get_or_init(|| {
        let shared = Arc::new((Mutex::new(Vec::<String>::new()), Condvar::new()));
        let bg = Arc::clone(&shared);
        let handle = app.clone();
        std::thread::spawn(move || {
            let (lock, cvar) = &*bg;
            let mut guard = match lock.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            loop {
                while guard.is_empty() {
                    guard = match cvar.wait(guard) {
                        Ok(g) => g,
                        Err(_) => return,
                    };
                }
                let (g, _) = match cvar.wait_timeout(guard, LOG_BATCH_INTERVAL) {
                    Ok(res) => res,
                    Err(_) => return,
                };
                guard = g;
                if guard.is_empty() {
                    continue;
                }
                let batch = std::mem::take(&mut *guard);
                drop(guard);
                let _ = handle.emit("mooncellarhub-log", batch.join("\n"));
                guard = match lock.lock() {
                    Ok(g) => g,
                    Err(_) => return,
                };
            }
        });
        shared
    });
    let (lock, cvar) = &**pair;
    if let Ok(mut buf) = lock.lock() {
        if buf.len() >= LOG_BUFFER_MAX_LINES {
            let drop_count = buf.len() + 1 - LOG_BUFFER_MAX_LINES;
            buf.drain(0..drop_count);
        }
        buf.push(line);
        if buf.len() == 1 || buf.len() >= LOG_BATCH_MAX_LINES {
            cvar.notify_one();
        }
    }
}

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
    pub speed_limit_kbps: Option<u64>,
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
        emit_log(&self.app, line.to_string());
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
            mooncellarhub_core::util::open_external_detached(&uri)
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
                push_task_bounded(&mut list, task.clone());
            }
            emit_snapshot(&app, &self.tasks);
            return Ok(task);
        }

        let aria2c_bin = if is_torrent {
            let paths = HubPaths::detect();
            match packages::resolve_aria2c(&paths) {
                Some((bin, _)) => Some(bin),
                None => {
                    return Err(
                        "aria2c is not installed. Install aria2c in Packages -> Tools or switch torrent handler to System client in Settings.".to_string(),
                    );
                }
            }
        } else {
            None
        };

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
            push_task_bounded(&mut list, task.clone());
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
        let speed_limit_kbps = params.speed_limit_kbps.filter(|&v| v > 0);
        let task_id = id.clone();

        std::thread::spawn(move || {
            let result = if kind == "aria2c" {
                run_aria2c_download(
                    &app,
                    &tasks_arc,
                    &task_id,
                    aria2c_bin
                        .as_deref()
                        .unwrap_or_else(|| std::path::Path::new("aria2c")),
                    &uri,
                    &target_dir,
                    speed_limit_kbps,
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
                    speed_limit_kbps,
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
        let lookup = {
            let list = self.tasks.lock().map_err(|_| "Download manager lock poisoned".to_string())?;
            list.iter()
                .find(|t| t.id == id)
                .map(|t| (PathBuf::from(&t.install_dir), t.executable_hint.clone()))
        };
        let Some((install_dir, executable_hint)) = lookup else {
            return Err("Download task not found".to_string());
        };

        let executables = sources::find_candidate_executables(&install_dir, executable_hint.as_deref());

        let mut updated: Option<DownloadTask> = None;
        if let Ok(mut list) = self.tasks.lock() {
            if let Some(t) = list.iter_mut().find(|t| t.id == id) {
                t.executables = executables;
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
            push_task_bounded(&mut list, task.clone());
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
            push_task_bounded(&mut list, task.clone());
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
            emit_log(&app_c, trimmed.to_string());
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
    aria2c_bin: &std::path::Path,
    uri: &str,
    dest_dir: &PathBuf,
    speed_limit_kbps: Option<u64>,
    cancelled: &Arc<AtomicBool>,
    pid_slot: &Arc<Mutex<Option<u32>>>,
) -> Result<(), String> {
    let dir_str = dest_dir.to_string_lossy().into_owned();
    let _ = app.emit(
        "mooncellarhub-log",
        format!("Downloading via aria2c into {}", dir_str),
    );

    let mut cmd = Command::new(aria2c_bin);
    cmd.args([
        "--dir",
        &dir_str,
        "--seed-time=0",
        "--summary-interval=1",
        "--console-log-level=notice",
    ]);
    if let Some(kbps) = speed_limit_kbps.filter(|&v| v > 0) {
        cmd.arg(format!("--max-overall-download-limit={kbps}K"));
    }
    cmd.arg(uri)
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
                    emit_log(&app_c, trimmed.to_string());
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
                emit_log(app, trimmed.to_string());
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
    speed_limit_kbps: Option<u64>,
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
    let part_path = PathBuf::from(format!("{}.part", archive_path.to_string_lossy()));
    let used_resume = part_path.is_file()
        && part_path
            .metadata()
            .map(|m| m.len() > 0)
            .unwrap_or(false);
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
    ]);
    if used_resume {
        cmd.args(["-C", "-"]);
    }
    if let Some(kbps) = speed_limit_kbps.filter(|&v| v > 0) {
        cmd.args(["--limit-rate", &format!("{kbps}k")]);
    }
    cmd.args([
        "-o",
        &part_path.to_string_lossy(),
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
                emit_log(app, trimmed.to_string());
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
        let _ = fs::remove_file(&part_path);
        return Ok(());
    }
    if !status.success() {
        // Drop stale/incompatible partial file if the server rejected byte-range resume
        // (curl exit 33 or HTTP 416); otherwise retain `.part` for resume on retry.
        let range_rejected = used_resume
            && (status.code() == Some(33) || last_error_line.contains("416"));
        let part_empty = part_path
            .metadata()
            .map(|m| m.len() == 0)
            .unwrap_or(true);
        if range_rejected || part_empty {
            let _ = fs::remove_file(&part_path);
        }
        let reason = if !last_error_line.is_empty() {
            last_error_line
        } else {
            format!("curl exited with status {}", status)
        };
        return Err(reason);
    }

    if let Err(e) = fs::rename(&part_path, &archive_path) {
        let _ = fs::remove_file(&part_path);
        return Err(format!("Failed to finalize downloaded file: {}", e));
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
                        if pending.len() < MAX_SEGMENT_BYTES {
                            pending.push(b);
                        }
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
    #[cfg(unix)]
    {
        let pid_i32 = pid as i32;
        if pid_i32 <= 1 {
            return;
        }
        unsafe {
            // Signal both the direct process and its process group if it leads one.
            let _ = kill(-pid_i32, 15); // SIGTERM
            let _ = kill(pid_i32, 15); // SIGTERM
        }
        let _ = std::thread::Builder::new()
            .name("mch-dl-sigkill".to_string())
            .spawn(move || {
                std::thread::sleep(Duration::from_millis(1500));
                unsafe {
                    // If still alive (kill(pid, 0) == 0), escalate to SIGKILL.
                    if kill(pid_i32, 0) == 0 {
                        let _ = kill(-pid_i32, 9);
                        let _ = kill(pid_i32, 9);
                    }
                }
            });
    }
    #[cfg(not(unix))]
    {
        let mut cmd = Command::new("kill");
        cmd.args(["-TERM", &pid.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        shell::clean_host_command(&mut cmd);
        let _ = cmd.status();
    }
}

fn unix_now() -> u64 {
    mooncellarhub_core::util::unix_now()
}

fn unix_now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}
