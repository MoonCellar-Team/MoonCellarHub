//! Background download manager for MoonCellar catalog releases.
//!
//! Tracks active and completed downloads (HTTP via `curl` + archive extraction,
//! BitTorrent/magnet via `aria2c` or system `xdg-open`), streams live progress
//! (percent, bytes, speed, ETA, connections) to the frontend via
//! `mooncellarhub-downloads` events, and supports cancellation.

use mooncellarhub_core::ddl;
use mooncellarhub_core::http;
use mooncellarhub_core::site_auth;
use mooncellarhub_core::sources::{self, TorrentHandler};
use mooncellarhub_core::{shell, HubPaths};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};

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
