//! Process lifecycle tracking, graceful stop, force-kill, and playtime accounting
//! for launched games/apps.
//!
//! Each launched command runs in its own Unix process group (`setpgid(0, 0)`) and
//! inherits unique `MOONCELLARHUB_RUN_ID` / `MOONCELLARHUB_LAUNCHER` environment
//! variables. This lets us reliably track and terminate even child processes that
//! fork into a new session (e.g. `wineserver`, `umu-run`, or sub-launchers).

use mooncellarhub_core::paths::HubPaths;
use mooncellarhub_core::{mooncellar, shell, steam, store};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};

pub const ENV_RUN_ID: &str = "MOONCELLARHUB_RUN_ID";
pub const ENV_LAUNCHER_NAME: &str = "MOONCELLARHUB_LAUNCHER";

pub const EVENT_RUNNING_LAUNCHERS: &str = "mooncellarhub-running-launchers";
pub const EVENT_PLAYTIME_UPDATED: &str = "mooncellarhub-playtime-updated";

const POLL_INTERVAL: Duration = Duration::from_millis(250);
const PLAYTIME_FLUSH_INTERVAL: Duration = Duration::from_secs(30);
const PRESENCE_HEARTBEAT_INTERVAL: Duration = Duration::from_secs(45);
const STOP_GRACE_PERIOD: Duration = Duration::from_secs(3);
const STEAM_LAUNCH_STARTUP_GRACE: Duration = Duration::from_secs(45);
const STEAM_POLL_INTERVAL: Duration = Duration::from_secs(1);
const STEAM_WATCHER_INTERVAL: Duration = Duration::from_secs(2);

static RUN_COUNTER: AtomicU64 = AtomicU64::new(1);

#[cfg(unix)]
const SIGTERM: i32 = 15;
#[cfg(unix)]
const SIGKILL: i32 = 9;

#[cfg(unix)]
extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RunningLauncherDto {
    pub name: String,
    pub pid: u32,
    pub started_at_unix: u64,
    pub base_playtime_seconds: u64,
    pub stopping: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PlaytimeUpdatedPayload {
    pub name: String,
    pub total_seconds: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ForceKillSummary {
    pub launchers_killed: usize,
    pub processes_signaled: usize,
}

struct RunningEntry {
    run_id: String,
    name: String,
    pid: u32,
    pgid: i32,
    steam_app_id: Option<u64>,
    started_at: Instant,
    started_at_unix: u64,
    base_playtime_seconds: u64,
    flushed_seconds: u64,
    stopping: bool,
}

impl RunningEntry {
    fn to_dto(&self) -> RunningLauncherDto {
        RunningLauncherDto {
            name: self.name.clone(),
            pid: self.pid,
            started_at_unix: self.started_at_unix,
            base_playtime_seconds: self.base_playtime_seconds,
            stopping: self.stopping,
        }
    }
}

#[derive(Default)]
pub struct ProcessManager {
    inner: Arc<Mutex<BTreeMap<String, RunningEntry>>>,
}

impl ProcessManager {
    pub fn snapshot(&self) -> Vec<RunningLauncherDto> {
        let Ok(guard) = self.inner.lock() else {
            return Vec::new();
        };
        guard.values().map(RunningEntry::to_dto).collect()
    }

    pub fn is_running(&self, name: &str) -> bool {
        self.inner
            .lock()
            .map(|guard| guard.contains_key(name))
            .unwrap_or(false)
    }

    pub fn rename_running(&self, previous: &str, current: &str) {
        if previous == current {
            return;
        }
        if let Ok(mut guard) = self.inner.lock() {
            if let Some(mut entry) = guard.remove(previous) {
                entry.name = current.to_string();
                guard.insert(current.to_string(), entry);
            }
        }
    }

    /// Flushes any un-persisted playtime for currently running launchers (e.g. before app exit).
    pub fn flush_all_playtime(&self, paths: &HubPaths) {
        let deltas: Vec<(String, u64)> = {
            let Ok(mut guard) = self.inner.lock() else {
                return;
            };
            let mut out = Vec::new();
            for entry in guard.values_mut() {
                let elapsed = entry.started_at.elapsed().as_secs();
                let delta = elapsed.saturating_sub(entry.flushed_seconds);
                if delta > 0 {
                    entry.flushed_seconds = elapsed;
                    out.push((entry.name.clone(), delta));
                }
            }
            out
        };
        if deltas.is_empty() {
            return;
        }
        let mut cfg = store::load_app_config(paths).unwrap_or_default();
        for (name, delta) in deltas {
            cfg.add_playtime(&name, delta);
        }
        let _ = store::save_app_config(paths, &cfg);
        clear_presence_sync(paths);
    }

    /// Re-evaluates MoonCellar presence based on currently running launchers,
    /// global scrobbling setting, and per-launcher private mode.
    pub fn refresh_presence(&self, paths: HubPaths) {
        let inner = Arc::clone(&self.inner);
        std::thread::spawn(move || {
            sync_presence_for_running(&inner, &paths);
        });
    }

    pub fn spawn_launcher(
        &self,
        app: &AppHandle,
        paths: HubPaths,
        launcher_name: &str,
        command_line: &str,
    ) -> Result<RunningLauncherDto, String> {
        if self.is_running(launcher_name) {
            return Err(if crate::tray::is_ru() {
                format!("Лаунчер {launcher_name} уже запущен")
            } else {
                format!("Launcher {launcher_name} is already running")
            });
        }

        let started_at = Instant::now();
        let started_at_unix = unix_now_secs();
        let seq = RUN_COUNTER.fetch_add(1, Ordering::Relaxed);
        let run_id = format!("{}-{}-{}", std::process::id(), started_at_unix, seq);

        let mut child_cmd = Command::new("bash");
        child_cmd
            .arg("-c")
            .arg(command_line)
            .stdin(Stdio::null())
            .env(ENV_RUN_ID, &run_id)
            .env(ENV_LAUNCHER_NAME, launcher_name);
        shell::clean_host_command(&mut child_cmd);

        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            child_cmd.process_group(0);
        }

        let child = child_cmd.spawn().map_err(|e| {
            if crate::tray::is_ru() {
                format!("Не удалось запустить {launcher_name}: {e}")
            } else {
                format!("Failed to launch {launcher_name}: {e}")
            }
        })?;

        let pid = child.id();
        let pgid = pid as i32;
        let base_playtime_seconds = store::load_app_config(&paths)
            .unwrap_or_default()
            .playtime_for(launcher_name);
        let entry = RunningEntry {
            run_id: run_id.clone(),
            name: launcher_name.to_string(),
            pid,
            pgid,
            steam_app_id: None,
            started_at,
            started_at_unix,
            base_playtime_seconds,
            flushed_seconds: 0,
            stopping: false,
        };
        let dto = entry.to_dto();

        {
            let mut guard = self.inner.lock().map_err(|e| e.to_string())?;
            guard.insert(launcher_name.to_string(), entry);
        }
        emit_running_snapshot(app, &self.inner);
        self.refresh_presence(paths.clone());

        let inner = Arc::clone(&self.inner);
        let app_handle = app.clone();
        let initial_name = launcher_name.to_string();
        std::thread::spawn(move || {
            monitor_process(inner, app_handle, paths, child, initial_name, run_id, pgid);
        });

        Ok(dto)
    }

    /// Launches a stored `type: "steam"` launcher via `steam://rungameid/<app_id>` and
    /// monitors the game process via `/proc` (`SteamAppId=<app_id>`).
    pub fn spawn_steam_launcher(
        &self,
        app: &AppHandle,
        paths: HubPaths,
        launcher_name: &str,
        app_id: u64,
        pre_launch: Option<&str>,
        post_launch: Option<&str>,
    ) -> Result<RunningLauncherDto, String> {
        if self.is_running(launcher_name) {
            return Err(format!("Launcher {launcher_name} is already running"));
        }

        if let Some(pre_cmd) = pre_launch.map(str::trim).filter(|s| !s.is_empty()) {
            let mut c = Command::new("bash");
            c.arg("-c").arg(pre_cmd).stdin(Stdio::null());
            shell::clean_host_command(&mut c);
            let _ = c.status();
        }

        let uri = format!("steam://rungameid/{app_id}");
        steam::open_steam_uri(&paths, &uri).map_err(|e| e.to_string())?;

        let dto = self.attach_steam_entry(
            app,
            paths,
            launcher_name,
            app_id,
            0,
            true,
            post_launch.map(str::to_string),
        )?;
        Ok(dto)
    }

    /// Starts a lightweight background watcher that attaches to any stored `type: "steam"`
    /// launcher started externally (e.g. directly from the Steam client).
    pub fn start_steam_watcher(&self, app: AppHandle, paths: HubPaths) {
        let inner = Arc::clone(&self.inner);
        std::thread::spawn(move || loop {
            std::thread::sleep(STEAM_WATCHER_INTERVAL);
            let launchers = match store::load_launchers(&paths) {
                Ok(list) => list,
                Err(_) => continue,
            };
            let steam_launchers: Vec<(String, u64)> = launchers
                .into_iter()
                .filter(|l| l.info.kind == "steam")
                .filter_map(|l| {
                    let app_id = l.info.id.as_deref()?.trim().parse::<u64>().ok()?;
                    Some((l.name, app_id))
                })
                .collect();
            if steam_launchers.is_empty() {
                continue;
            }
            let running_apps = scan_running_steam_app_ids();
            if running_apps.is_empty() {
                continue;
            }
            for (name, app_id) in steam_launchers {
                let Some(&pid) = running_apps.get(&app_id) else {
                    continue;
                };
                let already = inner
                    .lock()
                    .map(|g| {
                        g.contains_key(&name)
                            || g.values().any(|e| e.steam_app_id == Some(app_id))
                    })
                    .unwrap_or(true);
                if already {
                    continue;
                }
                let _ = attach_steam_entry_inner(
                    &inner,
                    &app,
                    paths.clone(),
                    &name,
                    app_id,
                    pid,
                    false,
                    None,
                );
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn attach_steam_entry(
        &self,
        app: &AppHandle,
        paths: HubPaths,
        launcher_name: &str,
        app_id: u64,
        initial_pid: u32,
        wait_for_startup: bool,
        post_launch: Option<String>,
    ) -> Result<RunningLauncherDto, String> {
        attach_steam_entry_inner(
            &self.inner,
            app,
            paths,
            launcher_name,
            app_id,
            initial_pid,
            wait_for_startup,
            post_launch,
        )
    }

    pub fn stop_launcher(&self, app: &AppHandle, name: &str) -> Result<bool, String> {
        let (pgid, run_id, steam_app_id, already_stopping) = {
            let mut guard = self.inner.lock().map_err(|e| e.to_string())?;
            let Some(entry) = guard.get_mut(name) else {
                return Ok(false);
            };
            let prev = entry.stopping;
            entry.stopping = true;
            (
                entry.pgid,
                entry.run_id.clone(),
                entry.steam_app_id,
                prev,
            )
        };

        emit_running_snapshot(app, &self.inner);

        if already_stopping {
            // Second click while stopping -> immediate SIGKILL.
            if let Some(app_id) = steam_app_id {
                signal_steam_app(app_id, SIGKILL);
            } else {
                signal_run(pgid, &run_id, SIGKILL);
            }
            return Ok(true);
        }

        if let Some(app_id) = steam_app_id {
            signal_steam_app(app_id, SIGTERM);
        } else {
            signal_run(pgid, &run_id, SIGTERM);
        }

        // Escalate to SIGKILL after grace period if processes ignore SIGTERM (common in Wine/Proton).
        let inner = Arc::clone(&self.inner);
        let target_run_id = run_id.clone();
        std::thread::spawn(move || {
            let deadline = Instant::now() + STOP_GRACE_PERIOD;
            while Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(150));
                let still_tracked = inner
                    .lock()
                    .map(|g| g.values().any(|e| e.run_id == target_run_id))
                    .unwrap_or(false);
                if !still_tracked {
                    return;
                }
            }
            let still_tracked = inner
                .lock()
                .map(|g| g.values().any(|e| e.run_id == target_run_id))
                .unwrap_or(false);
            if still_tracked {
                if let Some(app_id) = steam_app_id {
                    signal_steam_app(app_id, SIGKILL);
                } else {
                    signal_run(pgid, &target_run_id, SIGKILL);
                }
            }
        });

        Ok(true)
    }

    pub fn force_kill_all(&self, app: &AppHandle) -> Result<ForceKillSummary, String> {
        let tracked: Vec<(i32, String, Option<u64>)> = {
            let mut guard = self.inner.lock().map_err(|e| e.to_string())?;
            let mut list = Vec::with_capacity(guard.len());
            for entry in guard.values_mut() {
                entry.stopping = true;
                list.push((entry.pgid, entry.run_id.clone(), entry.steam_app_id));
            }
            list
        };

        if !tracked.is_empty() {
            emit_running_snapshot(app, &self.inner);
        }

        let mut signaled_pids: HashSet<i32> = HashSet::new();
        for (pgid, run_id, steam_app_id) in &tracked {
            if let Some(app_id) = steam_app_id {
                for pid in find_pids_for_steam_app(*app_id) {
                    signaled_pids.insert(pid);
                }
            } else {
                for pid in find_pids_for_run(*pgid, run_id) {
                    signaled_pids.insert(pid);
                }
                signal_process_group(*pgid, SIGKILL);
            }
        }

        // Also catch any orphaned processes tagged by MoonCellarHub (e.g. from a previous app session).
        for pid in find_all_tagged_pids() {
            signaled_pids.insert(pid);
        }

        for &pid in &signaled_pids {
            signal_pid(pid, SIGKILL);
        }

        Ok(ForceKillSummary {
            launchers_killed: tracked.len(),
            processes_signaled: signaled_pids.len(),
        })
    }
}

fn monitor_process(
    inner: Arc<Mutex<BTreeMap<String, RunningEntry>>>,
    app: AppHandle,
    paths: HubPaths,
    mut child: std::process::Child,
    initial_name: String,
    run_id: String,
    pgid: i32,
) {
    let mut child_exited = false;
    let mut last_flush = Instant::now();
    let mut last_presence = Instant::now();

    loop {
        if !child_exited {
            match child.try_wait() {
                Ok(Some(_)) | Err(_) => {
                    child_exited = true;
                }
                Ok(None) => {}
            }
        }

        if child_exited && find_pids_for_run(pgid, &run_id).is_empty() {
            break;
        }

        if last_flush.elapsed() >= PLAYTIME_FLUSH_INTERVAL {
            last_flush = Instant::now();
            flush_entry_playtime(&inner, &app, &paths, &run_id);
        }

        if last_presence.elapsed() >= PRESENCE_HEARTBEAT_INTERVAL {
            last_presence = Instant::now();
            let inner_bg = Arc::clone(&inner);
            let paths_bg = paths.clone();
            std::thread::spawn(move || {
                sync_presence_for_running(&inner_bg, &paths_bg);
            });
        }

        std::thread::sleep(POLL_INTERVAL);
    }

    // Finalize entry: remove from active map and persist remaining playtime.
    let removed = {
        if let Ok(mut guard) = inner.lock() {
            let key = guard
                .iter()
                .find(|(_, e)| e.run_id == run_id)
                .map(|(k, _)| k.clone());
            key.and_then(|k| guard.remove(&k))
        } else {
            None
        }
    };

    if let Some(entry) = removed {
        let elapsed = entry.started_at.elapsed().as_secs();
        let delta = elapsed.saturating_sub(entry.flushed_seconds);
        let total = persist_playtime_delta(&paths, &entry.name, delta);
        let _ = app.emit(
            EVENT_PLAYTIME_UPDATED,
            PlaytimeUpdatedPayload {
                name: entry.name.clone(),
                total_seconds: total,
            },
        );
        let _ = app.emit(
            "mooncellarhub-log",
            format!("[{}] exited after {}s", entry.name, elapsed),
        );
    } else {
        let _ = app.emit("mooncellarhub-log", format!("[{initial_name}] exited"));
    }

    emit_running_snapshot(&app, &inner);
    sync_presence_for_running(&inner, &paths);
}

#[allow(clippy::too_many_arguments)]
fn attach_steam_entry_inner(
    inner: &Arc<Mutex<BTreeMap<String, RunningEntry>>>,
    app: &AppHandle,
    paths: HubPaths,
    launcher_name: &str,
    app_id: u64,
    initial_pid: u32,
    wait_for_startup: bool,
    post_launch: Option<String>,
) -> Result<RunningLauncherDto, String> {
    let started_at = Instant::now();
    let started_at_unix = unix_now_secs();
    let seq = RUN_COUNTER.fetch_add(1, Ordering::Relaxed);
    let run_id = format!("steam-{app_id}-{started_at_unix}-{seq}");

    let local_steam_secs = steam::read_local_playtime(&paths)
        .get(&app_id)
        .map(|p| p.playtime_minutes.saturating_mul(60))
        .unwrap_or(0);
    let stored_secs = store::load_app_config(&paths)
        .unwrap_or_default()
        .playtime_for(launcher_name);
    let base_playtime_seconds = stored_secs.max(local_steam_secs);

    let entry = RunningEntry {
        run_id: run_id.clone(),
        name: launcher_name.to_string(),
        pid: initial_pid,
        pgid: 0,
        steam_app_id: Some(app_id),
        started_at,
        started_at_unix,
        base_playtime_seconds,
        flushed_seconds: 0,
        stopping: false,
    };
    let dto = entry.to_dto();

    {
        let mut guard = inner.lock().map_err(|e| e.to_string())?;
        guard.insert(launcher_name.to_string(), entry);
    }
    emit_running_snapshot(app, inner);
    {
        let inner_bg = Arc::clone(inner);
        let paths_bg = paths.clone();
        std::thread::spawn(move || {
            sync_presence_for_running(&inner_bg, &paths_bg);
        });
    }

    let inner_mon = Arc::clone(inner);
    let app_handle = app.clone();
    let initial_name = launcher_name.to_string();
    std::thread::spawn(move || {
        monitor_steam_process(
            inner_mon,
            app_handle,
            paths,
            initial_name,
            run_id,
            app_id,
            wait_for_startup,
            post_launch,
        );
    });

    Ok(dto)
}

#[allow(clippy::too_many_arguments)]
fn monitor_steam_process(
    inner: Arc<Mutex<BTreeMap<String, RunningEntry>>>,
    app: AppHandle,
    paths: HubPaths,
    initial_name: String,
    run_id: String,
    app_id: u64,
    wait_for_startup: bool,
    post_launch: Option<String>,
) {
    let startup_deadline = Instant::now() + STEAM_LAUNCH_STARTUP_GRACE;
    let mut ever_seen = !wait_for_startup;
    let mut last_flush = Instant::now();
    let mut last_presence = Instant::now();

    loop {
        let pids = find_pids_for_steam_app(app_id);
        if !pids.is_empty() {
            if !ever_seen {
                ever_seen = true;
                if let Ok(mut guard) = inner.lock() {
                    if let Some(entry) = guard.values_mut().find(|e| e.run_id == run_id) {
                        entry.pid = pids[0] as u32;
                    }
                }
                emit_running_snapshot(&app, &inner);
            }
        } else if ever_seen || Instant::now() >= startup_deadline {
            break;
        }

        if last_flush.elapsed() >= PLAYTIME_FLUSH_INTERVAL {
            last_flush = Instant::now();
            flush_entry_playtime(&inner, &app, &paths, &run_id);
        }

        if last_presence.elapsed() >= PRESENCE_HEARTBEAT_INTERVAL {
            last_presence = Instant::now();
            let inner_bg = Arc::clone(&inner);
            let paths_bg = paths.clone();
            std::thread::spawn(move || {
                sync_presence_for_running(&inner_bg, &paths_bg);
            });
        }

        std::thread::sleep(STEAM_POLL_INTERVAL);
    }

    if let Some(post_cmd) = post_launch.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let mut c = Command::new("bash");
        c.arg("-c").arg(post_cmd).stdin(Stdio::null());
        shell::clean_host_command(&mut c);
        let _ = c.status();
    }

    let removed = {
        let mut guard = inner.lock().ok();
        guard.as_mut().and_then(|map| {
            let key = map
                .iter()
                .find(|(_, e)| e.run_id == run_id)
                .map(|(k, _)| k.clone());
            key.and_then(|k| map.remove(&k))
        })
    };

    if let Some(entry) = removed {
        let elapsed = entry.started_at.elapsed().as_secs();
        let delta = elapsed.saturating_sub(entry.flushed_seconds);
        let total = persist_playtime_delta(&paths, &entry.name, delta);
        let _ = app.emit(
            EVENT_PLAYTIME_UPDATED,
            PlaytimeUpdatedPayload {
                name: entry.name.clone(),
                total_seconds: total,
            },
        );
        let _ = app.emit(
            "mooncellarhub-log",
            format!("[{}] exited after {}s (Steam AppID {app_id})", entry.name, elapsed),
        );
    } else {
        let _ = app.emit("mooncellarhub-log", format!("[{initial_name}] exited"));
    }

    emit_running_snapshot(&app, &inner);
    sync_presence_for_running(&inner, &paths);
}

fn sync_presence_for_running(
    inner: &Arc<Mutex<BTreeMap<String, RunningEntry>>>,
    paths: &HubPaths,
) {
    let cfg = mooncellar::load_config(paths).unwrap_or_default();
    let Some(token) = cfg.auth_token.as_deref().filter(|t| !t.trim().is_empty()) else {
        return;
    };
    let client = mooncellar::MoonCellarClient::from_config(&cfg);
    if !cfg.scrobbling_enabled {
        let _ = client.clear_presence(token);
        return;
    }

    // Pick the most recently started non-stopping running launcher that is linked
    // to MoonCellar and not in private mode.
    let mut active_names: Vec<(u64, String)> = inner
        .lock()
        .map(|guard| {
            guard
                .values()
                .filter(|e| !e.stopping)
                .map(|e| (e.started_at_unix, e.name.clone()))
                .collect()
        })
        .unwrap_or_default();
    active_names.sort_by(|a, b| b.0.cmp(&a.0));

    let launchers = store::load_launchers(paths).unwrap_or_default();
    for (_, name) in active_names {
        if let Some(launcher) = launchers.iter().find(|l| l.name == name) {
            if launcher.info.mooncellar_private {
                continue;
            }
            let game_id = launcher
                .info
                .mooncellar_id
                .as_deref()
                .filter(|s| !s.trim().is_empty());
            let slug = launcher
                .info
                .mooncellar_slug
                .as_deref()
                .filter(|s| !s.trim().is_empty());
            if game_id.is_some() || slug.is_some() {
                let _ = client.send_presence_heartbeat(token, game_id, slug);
                return;
            }
        }
    }

    let _ = client.clear_presence(token);
}

fn clear_presence_sync(paths: &HubPaths) {
    let cfg = mooncellar::load_config(paths).unwrap_or_default();
    let Some(token) = cfg.auth_token.as_deref().filter(|t| !t.trim().is_empty()) else {
        return;
    };
    let client = mooncellar::MoonCellarClient::from_config(&cfg);
    let _ = client.clear_presence(token);
}

fn flush_entry_playtime(
    inner: &Arc<Mutex<BTreeMap<String, RunningEntry>>>,
    app: &AppHandle,
    paths: &HubPaths,
    run_id: &str,
) {
    let update = {
        let Ok(mut guard) = inner.lock() else {
            return;
        };
        let Some(entry) = guard.values_mut().find(|e| e.run_id == run_id) else {
            return;
        };
        let elapsed = entry.started_at.elapsed().as_secs();
        let delta = elapsed.saturating_sub(entry.flushed_seconds);
        if delta == 0 {
            return;
        }
        entry.flushed_seconds = elapsed;
        (entry.name.clone(), delta)
    };

    let (name, delta) = update;
    let total = persist_playtime_delta(paths, &name, delta);
    let _ = app.emit(
        EVENT_PLAYTIME_UPDATED,
        PlaytimeUpdatedPayload {
            name,
            total_seconds: total,
        },
    );
}

fn persist_playtime_delta(paths: &HubPaths, name: &str, delta: u64) -> u64 {
    let mut cfg = store::load_app_config(paths).unwrap_or_default();
    if delta > 0 {
        cfg.add_playtime(name, delta);
        if let Err(err) = store::save_app_config(paths, &cfg) {
            eprintln!("MoonCellarHub: failed to save launcher playtime: {err}");
        }
    }
    cfg.playtime_for(name)
}

fn emit_running_snapshot(app: &AppHandle, inner: &Arc<Mutex<BTreeMap<String, RunningEntry>>>) {
    let snapshot: Vec<RunningLauncherDto> = inner
        .lock()
        .map(|guard| guard.values().map(RunningEntry::to_dto).collect())
        .unwrap_or_default();
    let _ = app.emit(EVENT_RUNNING_LAUNCHERS, snapshot);
}

fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(unix)]
fn signal_process_group(pgid: i32, sig: i32) {
    if pgid > 1 {
        unsafe {
            kill(-pgid, sig);
        }
    }
}

#[cfg(not(unix))]
fn signal_process_group(_pgid: i32, _sig: i32) {}

#[cfg(unix)]
fn signal_pid(pid: i32, sig: i32) {
    if pid > 1 {
        unsafe {
            kill(pid, sig);
        }
    }
}

#[cfg(not(unix))]
fn signal_pid(_pid: i32, _sig: i32) {}

fn signal_run(pgid: i32, run_id: &str, sig: i32) {
    let pids = find_pids_for_run(pgid, run_id);
    signal_process_group(pgid, sig);
    for pid in pids {
        signal_pid(pid, sig);
    }
}

fn signal_steam_app(app_id: u64, sig: i32) {
    for pid in find_pids_for_steam_app(app_id) {
        signal_pid(pid, sig);
    }
}

fn extract_steam_app_id_from_environ(raw: &[u8]) -> Option<u64> {
    for entry in raw.split(|&b| b == 0) {
        if let Some(rest) = entry
            .strip_prefix(b"SteamAppId=")
            .or_else(|| entry.strip_prefix(b"SteamGameId="))
        {
            if let Ok(s) = std::str::from_utf8(rest) {
                if let Ok(id) = s.trim().parse::<u64>() {
                    if id > 0 {
                        return Some(id);
                    }
                }
            }
        }
    }
    None
}

fn extract_steam_app_id_from_cmdline(raw: &[u8]) -> Option<u64> {
    for arg in raw.split(|&b| b == 0) {
        if let Some(rest) = arg.strip_prefix(b"AppId=") {
            if let Ok(s) = std::str::from_utf8(rest) {
                if let Ok(id) = s.trim().parse::<u64>() {
                    if id > 0 {
                        return Some(id);
                    }
                }
            }
        }
    }
    None
}

/// Finds all live (non-zombie) PIDs belonging to a Steam game with `app_id`.
fn find_pids_for_steam_app(app_id: u64) -> Vec<i32> {
    let self_pid = std::process::id() as i32;
    let mut result = Vec::new();
    let Ok(entries) = fs::read_dir("/proc") else {
        return result;
    };
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        let Ok(pid) = name.parse::<i32>() else {
            continue;
        };
        if pid <= 1 || pid == self_pid {
            continue;
        }
        let proc_dir = entry.path();
        let Ok(stat) = fs::read_to_string(proc_dir.join("stat")) else {
            continue;
        };
        let Some((state, _)) = parse_proc_stat_state_and_pgrp(&stat) else {
            continue;
        };
        if state == 'Z' || state == 'X' {
            continue;
        }
        if let Ok(cmdline) = fs::read(proc_dir.join("cmdline")) {
            if extract_steam_app_id_from_cmdline(&cmdline) == Some(app_id) {
                result.push(pid);
                continue;
            }
        }
        if let Ok(environ) = fs::read(proc_dir.join("environ")) {
            if extract_steam_app_id_from_environ(&environ) == Some(app_id) {
                result.push(pid);
            }
        }
    }
    result
}

/// Scans `/proc` for all currently running Steam games (`app_id -> representative pid`).
fn scan_running_steam_app_ids() -> HashMap<u64, u32> {
    let self_pid = std::process::id() as i32;
    let mut result = HashMap::new();
    let Ok(entries) = fs::read_dir("/proc") else {
        return result;
    };
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        let Ok(pid) = name.parse::<i32>() else {
            continue;
        };
        if pid <= 1 || pid == self_pid {
            continue;
        }
        let proc_dir = entry.path();
        let Ok(stat) = fs::read_to_string(proc_dir.join("stat")) else {
            continue;
        };
        let Some((state, _)) = parse_proc_stat_state_and_pgrp(&stat) else {
            continue;
        };
        if state == 'Z' || state == 'X' {
            continue;
        }
        if let Ok(cmdline) = fs::read(proc_dir.join("cmdline")) {
            if let Some(app_id) = extract_steam_app_id_from_cmdline(&cmdline) {
                result.entry(app_id).or_insert(pid as u32);
                continue;
            }
        }
        if let Ok(environ) = fs::read(proc_dir.join("environ")) {
            if let Some(app_id) = extract_steam_app_id_from_environ(&environ) {
                result.entry(app_id).or_insert(pid as u32);
            }
        }
    }
    result
}

/// Parses `(state_char, pgrp)` from Linux `/proc/<pid>/stat` content.
///
/// Format: `<pid> (<comm>) <state> <ppid> <pgrp> ...`
/// `<comm>` may contain spaces or parentheses, so we split at the last `)`.
fn parse_proc_stat_state_and_pgrp(stat: &str) -> Option<(char, i32)> {
    let close_paren = stat.rfind(')')?;
    let after = stat.get(close_paren + 1..)?.trim_start();
    let mut fields = after.split_whitespace();
    let state = fields.next()?.chars().next()?;
    let _ppid = fields.next()?;
    let pgrp = fields.next()?.parse::<i32>().ok()?;
    Some((state, pgrp))
}

fn environ_has_entry(raw: &[u8], expected: &[u8]) -> bool {
    raw.split(|&b| b == 0).any(|entry| entry == expected)
}

fn environ_has_prefix(raw: &[u8], prefix: &[u8]) -> bool {
    raw.split(|&b| b == 0)
        .any(|entry| entry.starts_with(prefix) && entry.len() > prefix.len())
}

/// Scans `/proc` for all live (non-zombie) processes belonging to `pgid`
/// or carrying `MOONCELLARHUB_RUN_ID=<run_id>` in their environment.
fn find_pids_for_run(pgid: i32, run_id: &str) -> Vec<i32> {
    let self_pid = std::process::id() as i32;
    let expected_env = format!("{ENV_RUN_ID}={run_id}");
    let expected_bytes = expected_env.as_bytes();
    let mut result = Vec::new();

    let Ok(entries) = fs::read_dir("/proc") else {
        return result;
    };

    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        let Ok(pid) = name.parse::<i32>() else {
            continue;
        };
        if pid <= 1 || pid == self_pid {
            continue;
        }
        let proc_dir = entry.path();
        let Ok(stat) = fs::read_to_string(proc_dir.join("stat")) else {
            continue;
        };
        let Some((state, proc_pgrp)) = parse_proc_stat_state_and_pgrp(&stat) else {
            continue;
        };
        if state == 'Z' || state == 'X' {
            continue;
        }
        if proc_pgrp == pgid {
            result.push(pid);
            continue;
        }
        if let Ok(environ) = fs::read(proc_dir.join("environ")) {
            if environ_has_entry(&environ, expected_bytes) {
                result.push(pid);
            }
        }
    }

    result
}

/// Scans `/proc` for any live (non-zombie) process tagged by MoonCellarHub.
fn find_all_tagged_pids() -> Vec<i32> {
    let self_pid = std::process::id() as i32;
    let run_id_prefix = format!("{ENV_RUN_ID}=");
    let name_prefix = format!("{ENV_LAUNCHER_NAME}=");
    let mut result = Vec::new();

    let Ok(entries) = fs::read_dir("/proc") else {
        return result;
    };

    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        let Ok(pid) = name.parse::<i32>() else {
            continue;
        };
        if pid <= 1 || pid == self_pid {
            continue;
        }
        let proc_dir = entry.path();
        let Ok(stat) = fs::read_to_string(proc_dir.join("stat")) else {
            continue;
        };
        let Some((state, _)) = parse_proc_stat_state_and_pgrp(&stat) else {
            continue;
        };
        if state == 'Z' || state == 'X' {
            continue;
        }
        if let Ok(environ) = fs::read(proc_dir.join("environ")) {
            if environ_has_prefix(&environ, run_id_prefix.as_bytes())
                || environ_has_prefix(&environ, name_prefix.as_bytes())
            {
                result.push(pid);
            }
        }
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_proc_stat_with_spaces_and_parens_in_comm() {
        let stat = "12345 (Game (x64) Main) S 1000 12340 12340 0 -1 4194304";
        assert_eq!(parse_proc_stat_state_and_pgrp(stat), Some(('S', 12340)));

        let zombie = "9999 (wine64-preloader) Z 1000 9999 9999 0 -1";
        assert_eq!(parse_proc_stat_state_and_pgrp(zombie), Some(('Z', 9999)));
    }

    #[test]
    fn matches_proc_environ_entries_and_prefixes() {
        let raw = b"PATH=/usr/bin\0MOONCELLARHUB_RUN_ID=42-100-1\0MOONCELLARHUB_LAUNCHER=Hades II\0";
        assert!(environ_has_entry(raw, b"MOONCELLARHUB_RUN_ID=42-100-1"));
        assert!(!environ_has_entry(raw, b"MOONCELLARHUB_RUN_ID=42-100-10"));
        assert!(environ_has_prefix(raw, b"MOONCELLARHUB_RUN_ID="));
        assert!(environ_has_prefix(raw, b"MOONCELLARHUB_LAUNCHER="));
        assert!(!environ_has_prefix(b"MOONCELLARHUB_RUN_ID=\0", b"MOONCELLARHUB_RUN_ID="));
    }

    #[test]
    fn finds_and_kills_tagged_child_process_group() {
        let run_id = format!("test-run-{}-{}", std::process::id(), unix_now_secs());
        let mut cmd = Command::new("bash");
        cmd.arg("-c")
            .arg("sleep 30")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .env(ENV_RUN_ID, &run_id);
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        let mut child = cmd.spawn().expect("spawn sleep");
        let pgid = child.id() as i32;

        // Give bash a moment to spawn sleep.
        std::thread::sleep(Duration::from_millis(100));
        let pids = find_pids_for_run(pgid, &run_id);
        assert!(!pids.is_empty(), "expected at least one process in run");

        signal_run(pgid, &run_id, SIGKILL);
        let _ = child.wait();

        // Wait briefly for processes to vanish from /proc.
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            if find_pids_for_run(pgid, &run_id).is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(find_pids_for_run(pgid, &run_id).is_empty());
    }
}
