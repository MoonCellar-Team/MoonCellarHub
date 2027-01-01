use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex,
};
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    App, AppHandle, Manager, Window, WindowEvent,
};

pub const MAIN_WINDOW_LABEL: &str = "main";
pub const TRAY_ID: &str = "mooncellarhub-tray";

const MENU_SHOW_ID: &str = "tray-show";
const MENU_HIDE_ID: &str = "tray-hide";
const MENU_QUIT_ID: &str = "tray-quit";
const MENU_LAUNCHERS_HEADER_ID: &str = "tray-launchers-header";
const MENU_LAUNCHERS_EMPTY_ID: &str = "tray-launchers-empty";
const MENU_LAUNCHER_PREFIX: &str = "tray-launch:";

static CURRENT_LANG_IS_RU: AtomicBool = AtomicBool::new(false);

pub fn is_ru() -> bool {
    CURRENT_LANG_IS_RU.load(Ordering::Acquire)
}

pub struct TrayState {
    available: AtomicBool,
    close_to_tray: AtomicBool,
    exiting: AtomicBool,
    launchers: Mutex<Vec<String>>,
    language: Mutex<String>,
}

impl Default for TrayState {
    fn default() -> Self {
        Self {
            available: AtomicBool::new(false),
            close_to_tray: AtomicBool::new(true),
            exiting: AtomicBool::new(false),
            launchers: Mutex::new(Vec::new()),
            language: Mutex::new("en".to_string()),
        }
    }
}

impl TrayState {
    pub fn is_available(&self) -> bool {
        self.available.load(Ordering::Acquire)
    }

    pub fn set_available(&self, value: bool) {
        self.available.store(value, Ordering::Release);
    }

    pub fn close_to_tray(&self) -> bool {
        self.close_to_tray.load(Ordering::Acquire)
    }

    pub fn set_close_to_tray(&self, value: bool) {
        self.close_to_tray.store(value, Ordering::Release);
    }

    pub fn language(&self) -> String {
        self.language
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_else(|_| "en".to_string())
    }

    pub fn set_language(&self, raw: &str) -> &'static str {
        let normalized = mooncellarhub_core::model::normalize_language(raw);
        if let Ok(mut guard) = self.language.lock() {
            *guard = normalized.to_string();
        }
        CURRENT_LANG_IS_RU.store(normalized == "ru", Ordering::Release);
        normalized
    }

    pub fn is_ru(&self) -> bool {
        self.language() == "ru"
    }

    pub fn mark_exiting(&self) {
        self.exiting.store(true, Ordering::Release);
    }

    pub fn should_hide_on_close(&self) -> bool {
        !self.exiting.load(Ordering::Acquire)
            && self.available.load(Ordering::Acquire)
            && self.close_to_tray.load(Ordering::Acquire)
    }

    pub fn set_launchers(&self, mut names: Vec<String>) {
        names.truncate(mooncellarhub_core::model::MAX_RECENT_LAUNCHERS);
        if let Ok(mut guard) = self.launchers.lock() {
            *guard = names;
        }
    }

    pub fn launcher_at(&self, index: usize) -> Option<String> {
        self.launchers
            .lock()
            .ok()
            .and_then(|guard| guard.get(index).cloned())
    }

    pub fn launchers_snapshot(&self) -> Vec<String> {
        self.launchers
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }
}

fn menu_id_for_launcher(index: usize) -> String {
    format!("{MENU_LAUNCHER_PREFIX}{index}")
}

fn launcher_index_from_menu_id(id: &str) -> Option<usize> {
    id.strip_prefix(MENU_LAUNCHER_PREFIX)?.parse().ok()
}

pub fn has_background_flag<I, S>(args: I) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    args.into_iter().any(|arg| {
        matches!(
            arg.as_ref(),
            "--background" | "--minimized" | "--tray" | "-m"
        )
    })
}

pub fn start_in_background() -> bool {
    has_background_flag(std::env::args().skip(1))
}

pub fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        let _ = window.unminimize();
        let _ = window.show();
        crate::window_state::apply_pending_maximize(&window);
        let _ = window.set_focus();
    }
}

pub fn hide_main_window(app: &AppHandle) -> bool {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        crate::window_state::flush(app);
        return window.hide().is_ok();
    }
    false
}

pub fn toggle_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        let visible = window.is_visible().unwrap_or(false);
        let minimized = window.is_minimized().unwrap_or(false);
        if visible && !minimized {
            crate::window_state::flush(app);
            let _ = window.hide();
        } else {
            let _ = window.unminimize();
            let _ = window.show();
            crate::window_state::apply_pending_maximize(&window);
            let _ = window.set_focus();
        }
    }
}

pub fn request_quit(app: &AppHandle) {
    crate::window_state::flush(app);
    crate::flush_running_playtime(app);
    app.state::<crate::download_manager::DownloadManager>()
        .cancel_all();
    app.state::<TrayState>().mark_exiting();
    app.exit(0);
}

fn build_menu(app: &AppHandle, launchers: &[String], ru: bool) -> tauri::Result<Menu<tauri::Wry>> {
    let menu = Menu::new(app)?;

    let header = MenuItem::with_id(
        app,
        MENU_LAUNCHERS_HEADER_ID,
        if ru {
            "Недавние лаунчеры"
        } else {
            "Recent launchers"
        },
        false,
        None::<&str>,
    )?;
    menu.append(&header)?;

    if launchers.is_empty() {
        let empty = MenuItem::with_id(
            app,
            MENU_LAUNCHERS_EMPTY_ID,
            if ru {
                "Нет недавних лаунчеров"
            } else {
                "No recent launchers"
            },
            false,
            None::<&str>,
        )?;
        menu.append(&empty)?;
    } else {
        for (index, name) in launchers.iter().enumerate() {
            let item = MenuItem::with_id(
                app,
                menu_id_for_launcher(index),
                name,
                true,
                None::<&str>,
            )?;
            menu.append(&item)?;
        }
    }

    let sep_launchers = PredefinedMenuItem::separator(app)?;
    let show_item = MenuItem::with_id(
        app,
        MENU_SHOW_ID,
        if ru { "Показать окно" } else { "Show window" },
        true,
        None::<&str>,
    )?;
    let hide_item = MenuItem::with_id(
        app,
        MENU_HIDE_ID,
        if ru { "Свернуть в трей" } else { "Hide to tray" },
        true,
        None::<&str>,
    )?;
    let sep_quit = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(
        app,
        MENU_QUIT_ID,
        if ru { "Выход" } else { "Quit" },
        true,
        None::<&str>,
    )?;

    menu.append(&sep_launchers)?;
    menu.append(&show_item)?;
    menu.append(&hide_item)?;
    menu.append(&sep_quit)?;
    menu.append(&quit_item)?;

    Ok(menu)
}

pub fn refresh_menu(app: &AppHandle, mut launchers: Vec<String>) {
    launchers.truncate(mooncellarhub_core::model::MAX_RECENT_LAUNCHERS);
    let state = app.state::<TrayState>();
    state.set_launchers(launchers.clone());
    if !state.is_available() {
        return;
    }
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        match build_menu(app, &launchers, state.is_ru()) {
            Ok(menu) => {
                if let Err(err) = tray.set_menu(Some(menu)) {
                    eprintln!("MoonCellarHub: failed to update tray menu: {err}");
                }
            }
            Err(err) => {
                eprintln!("MoonCellarHub: failed to build tray menu: {err}");
            }
        }
    }
}

pub fn refresh_language(app: &AppHandle, raw_lang: &str) -> &'static str {
    let state = app.state::<TrayState>();
    let normalized = state.set_language(raw_lang);
    let launchers = state.launchers_snapshot();
    refresh_menu(app, launchers);
    normalized
}

fn build_tray(app: &App, launchers: &[String], ru: bool) -> tauri::Result<()> {
    let menu = build_menu(app.handle(), launchers, ru)?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("MoonCellarHub")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            let id = event.id().as_ref();
            match id {
                MENU_SHOW_ID => show_main_window(app),
                MENU_HIDE_ID => {
                    let _ = hide_main_window(app);
                }
                MENU_QUIT_ID => request_quit(app),
                _ => {
                    if let Some(index) = launcher_index_from_menu_id(id) {
                        if let Some(name) = app.state::<TrayState>().launcher_at(index) {
                            let handle = app.clone();
                            tauri::async_runtime::spawn_blocking(move || {
                                if let Err(err) = crate::spawn_launcher_by_name(&handle, &name) {
                                    eprintln!(
                                        "MoonCellarHub: failed to launch '{name}' from tray: {err}"
                                    );
                                }
                            });
                        }
                    }
                }
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_main_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app)?;
    Ok(())
}

/// Initializes the system tray icon (AppIndicator on Linux, Shell_NotifyIcon on Windows,
/// NSStatusItem on macOS). If the desktop environment lacks tray support, logs a warning
/// and keeps normal window close behavior instead of panicking.
pub fn setup(app: &App) -> bool {
    let state = app.state::<TrayState>();
    let paths = mooncellarhub_core::HubPaths::detect();
    match mooncellarhub_core::store::load_app_config(&paths) {
        Ok(cfg) => {
            state.set_close_to_tray(cfg.close_to_tray);
            state.set_language(&cfg.language);
        }
        Err(err) => eprintln!("MoonCellarHub: failed to load app_config.json: {err}"),
    }
    let launchers = crate::load_launcher_names();
    state.set_launchers(launchers.clone());
    match build_tray(app, &launchers, state.is_ru()) {
        Ok(()) => {
            state.set_available(true);
            if !start_in_background() {
                show_main_window(app.handle());
            } else {
                let _ = hide_main_window(app.handle());
            }
            true
        }
        Err(err) => {
            eprintln!("MoonCellarHub: system tray unavailable: {err}");
            state.set_available(false);
            show_main_window(app.handle());
            false
        }
    }
}

pub fn handle_window_event(window: &Window, event: &WindowEvent) {
    if window.label() != MAIN_WINDOW_LABEL {
        return;
    }
    match event {
        WindowEvent::CloseRequested { api, .. } => {
            let state = window.app_handle().state::<TrayState>();
            if state.should_hide_on_close() {
                api.prevent_close();
                let _ = window.hide();
            } else {
                state.mark_exiting();
            }
        }
        WindowEvent::Destroyed => {
            let state = window.app_handle().state::<TrayState>();
            if !state.should_hide_on_close() {
                crate::flush_running_playtime(window.app_handle());
                window
                    .app_handle()
                    .state::<crate::download_manager::DownloadManager>()
                    .cancel_all();
                state.mark_exiting();
                window.app_handle().exit(0);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hide_on_close_requires_available_enabled_and_not_exiting() {
        let state = TrayState::default();
        assert!(!state.should_hide_on_close());

        state.set_available(true);
        assert!(state.should_hide_on_close());

        state.set_close_to_tray(false);
        assert!(!state.should_hide_on_close());

        state.set_close_to_tray(true);
        assert!(state.should_hide_on_close());

        state.mark_exiting();
        assert!(!state.should_hide_on_close());
    }

    #[test]
    fn recognizes_background_cli_flags() {
        assert!(has_background_flag(["--background"]));
        assert!(has_background_flag(["--minimized"]));
        assert!(has_background_flag(["--tray"]));
        assert!(has_background_flag(["-m"]));
        assert!(has_background_flag(["--foo", "--tray"]));
        assert!(!has_background_flag(["--help", "other"]));
        assert!(!has_background_flag(Vec::<&str>::new()));
    }

    #[test]
    fn launcher_menu_id_roundtrip() {
        assert_eq!(menu_id_for_launcher(0), "tray-launch:0");
        assert_eq!(menu_id_for_launcher(42), "tray-launch:42");
        assert_eq!(launcher_index_from_menu_id("tray-launch:0"), Some(0));
        assert_eq!(launcher_index_from_menu_id("tray-launch:42"), Some(42));
        assert_eq!(launcher_index_from_menu_id(MENU_SHOW_ID), None);
        assert_eq!(launcher_index_from_menu_id("tray-launch:abc"), None);
    }

    #[test]
    fn tray_state_stores_and_looks_up_launchers() {
        let state = TrayState::default();
        assert_eq!(state.launcher_at(0), None);

        state.set_launchers(vec!["Cyberpunk 2077".to_string(), "Hades II".to_string()]);
        assert_eq!(state.launcher_at(0).as_deref(), Some("Cyberpunk 2077"));
        assert_eq!(state.launcher_at(1).as_deref(), Some("Hades II"));
        assert_eq!(state.launcher_at(2), None);
    }

    #[test]
    fn tray_state_language_defaults_to_en_and_normalizes() {
        let state = TrayState::default();
        assert_eq!(state.language(), "en");
        assert!(!state.is_ru());

        assert_eq!(state.set_language("ru"), "ru");
        assert_eq!(state.language(), "ru");
        assert!(state.is_ru());

        assert_eq!(state.set_language("de"), "en");
        assert_eq!(state.language(), "en");
        assert!(!state.is_ru());
    }
}
