use mooncellarhub_core::{
    model::{
        WindowSize, DEFAULT_WINDOW_HEIGHT, DEFAULT_WINDOW_WIDTH, MIN_WINDOW_HEIGHT,
        MIN_WINDOW_WIDTH,
    },
    store, HubPaths,
};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{App, AppHandle, LogicalSize, Manager, PhysicalSize, Size, WebviewWindow, Window, WindowEvent};

const SAVE_DEBOUNCE: Duration = Duration::from_millis(400);

#[derive(Debug, Default)]
struct Inner {
    normal_size: Option<(u32, u32)>,
    maximized: bool,
    pending_maximize: bool,
    last_saved: Option<WindowSize>,
    ready: bool,
}

impl Inner {
    fn snapshot(&self) -> Option<WindowSize> {
        let (width, height) = match self.normal_size {
            Some(size) => size,
            None if self.maximized => (DEFAULT_WINDOW_WIDTH, DEFAULT_WINDOW_HEIGHT),
            None => return None,
        };
        Some(WindowSize {
            width,
            height,
            maximized: self.maximized,
        })
    }

    fn record_resize(&mut self, logical: Option<(u32, u32)>, maximized: bool) -> bool {
        if !self.ready {
            return false;
        }
        if maximized {
            if self.normal_size.is_none() {
                self.normal_size = Some((DEFAULT_WINDOW_WIDTH, DEFAULT_WINDOW_HEIGHT));
            }
            self.maximized = true;
            self.pending_maximize = false;
        } else {
            if self.pending_maximize {
                return false;
            }
            let Some((width, height)) = logical else {
                return false;
            };
            self.normal_size = Some((width, height));
            self.maximized = false;
        }
        self.snapshot() != self.last_saved
    }
}

#[derive(Default)]
pub struct WindowState {
    inner: Mutex<Inner>,
    io_lock: Mutex<()>,
    debouncer: OnceLock<Arc<(Mutex<Option<Instant>>, Condvar)>>,
}

impl WindowState {
    fn schedule_save(&self, app: &AppHandle) {
        let signal = self.debouncer.get_or_init(|| {
            let pair = Arc::new((Mutex::new(None::<Instant>), Condvar::new()));
            let bg = Arc::clone(&pair);
            let handle = app.clone();
            std::thread::spawn(move || {
                let (lock, cvar) = &*bg;
                let mut guard = match lock.lock() {
                    Ok(g) => g,
                    Err(_) => return,
                };
                loop {
                    while guard.is_none() {
                        guard = match cvar.wait(guard) {
                            Ok(g) => g,
                            Err(_) => return,
                        };
                    }
                    let deadline = guard.unwrap();
                    let now = Instant::now();
                    if deadline > now {
                        let (g, _) = match cvar.wait_timeout(guard, deadline - now) {
                            Ok(res) => res,
                            Err(_) => return,
                        };
                        guard = g;
                        continue;
                    }
                    *guard = None;
                    drop(guard);
                    handle
                        .state::<WindowState>()
                        .flush_to_paths(&HubPaths::detect());
                    guard = match lock.lock() {
                        Ok(g) => g,
                        Err(_) => return,
                    };
                }
            });
            pair
        });
        let (lock, cvar) = &**signal;
        if let Ok(mut deadline) = lock.lock() {
            *deadline = Some(Instant::now() + SAVE_DEBOUNCE);
            cvar.notify_one();
        }
    }

    fn flush_to_paths(&self, paths: &HubPaths) {
        let _io_guard = match self.io_lock.lock() {
            Ok(guard) => guard,
            Err(_) => return,
        };
        let _cfg_guard = store::app_config_io_lock()
            .lock()
            .unwrap_or_else(|e| e.into_inner());

        let target = {
            let Ok(guard) = self.inner.lock() else {
                return;
            };
            if !guard.ready {
                return;
            }
            let Some(current) = guard.snapshot() else {
                return;
            };
            if guard.last_saved == Some(current) {
                return;
            }
            current
        };

        let mut cfg = match store::load_app_config(paths) {
            Ok(cfg) => cfg,
            Err(err) => {
                eprintln!("MoonCellarHub: failed to load app_config.json for window size: {err}");
                return;
            }
        };

        if cfg.window_size == Some(target) {
            if let Ok(mut guard) = self.inner.lock() {
                guard.last_saved = Some(target);
            }
            return;
        }

        cfg.window_size = Some(target);
        if let Err(err) = store::save_app_config(paths, &cfg) {
            eprintln!("MoonCellarHub: failed to save window size to app_config.json: {err}");
            return;
        }

        if let Ok(mut guard) = self.inner.lock() {
            guard.last_saved = Some(target);
        }
    }
}

fn physical_to_valid_logical(size: PhysicalSize<u32>, scale_factor: f64) -> Option<(u32, u32)> {
    if size.width == 0 || size.height == 0 {
        return None;
    }
    let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        1.0
    };
    let logical: LogicalSize<f64> = size.to_logical(scale);
    let width = logical.width.round() as u32;
    let height = logical.height.round() as u32;
    if width < MIN_WINDOW_WIDTH || height < MIN_WINDOW_HEIGHT {
        return None;
    }
    Some((width, height))
}

fn monitor_logical_bounds(window: &WebviewWindow) -> Option<(u32, u32)> {
    let monitor = window
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| window.primary_monitor().ok().flatten())?;
    let scale = monitor.scale_factor();
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let logical: LogicalSize<f64> = monitor.size().to_logical(scale);
    let width = logical.width.round() as u32;
    let height = logical.height.round() as u32;
    if width == 0 || height == 0 {
        return None;
    }
    Some((width, height))
}

/// Restores the persisted main window dimensions before the window is shown.
pub fn restore(app: &App) {
    let state = app.state::<WindowState>();
    let paths = HubPaths::detect();
    let saved = match store::load_app_config(&paths) {
        Ok(cfg) => cfg.window_size,
        Err(err) => {
            eprintln!("MoonCellarHub: failed to load app_config.json for window restore: {err}");
            None
        }
    };

    if let (Some(window), Some(saved)) = (
        app.get_webview_window(crate::tray::MAIN_WINDOW_LABEL),
        saved,
    ) {
        let bounds = monitor_logical_bounds(&window);
        if let Some(size) = saved.sanitized(bounds) {
            let _ = window.set_size(Size::Logical(LogicalSize::new(
                f64::from(size.width),
                f64::from(size.height),
            )));
            if let Ok(mut guard) = state.inner.lock() {
                guard.normal_size = Some((size.width, size.height));
                guard.maximized = size.maximized;
                guard.pending_maximize = size.maximized;
                guard.last_saved = Some(saved);
            }
        }
    }

    if let Ok(mut guard) = state.inner.lock() {
        guard.ready = true;
    };
}

/// Applies the restored maximized state the first time the window becomes visible.
pub fn apply_pending_maximize(window: &WebviewWindow) {
    let should_maximize = {
        let state = window.app_handle().state::<WindowState>();
        let Ok(mut guard) = state.inner.lock() else {
            return;
        };
        if guard.pending_maximize {
            guard.pending_maximize = false;
            true
        } else {
            false
        }
    };
    if should_maximize {
        let _ = window.maximize();
    }
}

/// Synchronously persists any pending window size changes.
pub fn flush(app: &AppHandle) {
    let state = app.state::<WindowState>();
    if let Some(signal) = state.debouncer.get() {
        let (lock, _) = &**signal;
        if let Ok(mut guard) = lock.lock() {
            *guard = None;
        }
    }
    state.flush_to_paths(&HubPaths::detect());
}

pub fn handle_window_event(window: &Window, event: &WindowEvent) {
    if window.label() != crate::tray::MAIN_WINDOW_LABEL {
        return;
    }
    match event {
        WindowEvent::Resized(physical) => {
            if window.is_minimized().unwrap_or(false) || window.is_fullscreen().unwrap_or(false) {
                return;
            }
            let maximized = window.is_maximized().unwrap_or(false);
            let scale = window.scale_factor().unwrap_or(1.0);
            let logical = physical_to_valid_logical(*physical, scale);
            let app = window.app_handle();
            let state = app.state::<WindowState>();
            let changed = state
                .inner
                .lock()
                .map(|mut guard| guard.record_resize(logical, maximized))
                .unwrap_or(false);
            if changed {
                state.schedule_save(app);
            }
        }
        WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed => {
            flush(window.app_handle());
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mooncellarhub_core::model::AppConfig;

    #[test]
    fn physical_to_logical_scales_and_filters_invalid_sizes() {
        assert_eq!(
            physical_to_valid_logical(PhysicalSize::new(2240, 1520), 2.0),
            Some((1120, 760))
        );
        assert_eq!(
            physical_to_valid_logical(PhysicalSize::new(1500, 1000), 1.25),
            Some((1200, 800))
        );
        assert_eq!(
            physical_to_valid_logical(PhysicalSize::new(0, 760), 1.0),
            None
        );
        assert_eq!(
            physical_to_valid_logical(PhysicalSize::new(400, 300), 1.0),
            None
        );
        assert_eq!(
            physical_to_valid_logical(PhysicalSize::new(1280, 800), 0.0),
            Some((1280, 800))
        );
    }

    #[test]
    fn maximize_preserves_last_normal_size() {
        let mut inner = Inner {
            ready: true,
            ..Default::default()
        };

        assert!(inner.record_resize(Some((1280, 800)), false));
        assert_eq!(
            inner.snapshot(),
            Some(WindowSize {
                width: 1280,
                height: 800,
                maximized: false,
            })
        );

        assert!(inner.record_resize(Some((1920, 1080)), true));
        assert_eq!(
            inner.snapshot(),
            Some(WindowSize {
                width: 1280,
                height: 800,
                maximized: true,
            })
        );

        assert!(inner.record_resize(Some((1300, 820)), false));
        assert_eq!(
            inner.snapshot(),
            Some(WindowSize {
                width: 1300,
                height: 820,
                maximized: false,
            })
        );
    }

    #[test]
    fn flush_preserves_other_app_config_fields() {
        let root = std::env::temp_dir().join(format!(
            "mooncellarhub-window-state-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let paths = HubPaths::with_root(&root);

        let initial = AppConfig {
            close_to_tray: false,
            language: "ru".to_string(),
            recent_launchers: vec!["Hades II".to_string()],
            window_size: None,
            launcher_playtime: std::collections::BTreeMap::new(),
            default_launcher_executables: std::collections::BTreeMap::new(),
        };
        store::save_app_config(&paths, &initial).unwrap();

        let state = WindowState::default();
        {
            let mut guard = state.inner.lock().unwrap();
            guard.ready = true;
            assert!(guard.record_resize(Some((1366, 768)), false));
        }

        state.flush_to_paths(&paths);

        let loaded = store::load_app_config(&paths).unwrap();
        assert!(!loaded.close_to_tray);
        assert_eq!(loaded.language, "ru");
        assert_eq!(loaded.recent_launchers, vec!["Hades II".to_string()]);
        assert_eq!(
            loaded.window_size,
            Some(WindowSize {
                width: 1366,
                height: 768,
                maximized: false,
            })
        );

        let _ = std::fs::remove_dir_all(&root);
    }
}
