//! MoonCellarHub core — data model, launcher engine and system integration, without the UI.
//!
//! The crate is UI agnostic: long running operations take a [`Reporter`] so a
//! terminal, a GUI or a test can all show progress.

pub mod app_update;
pub mod command;
pub mod ddl;
pub mod detect;
pub mod disc_image;
pub mod faugus_import;
pub mod http;
pub mod http_index;
pub mod init;
pub mod internet_archive;
pub mod jackett;
pub mod launcher_ops;
pub mod legacy_import;
pub mod legendary;
pub mod lutris_import;
pub mod model;
pub mod mooncellar;
pub mod package_updates;
pub mod packages;
pub mod paths;
pub mod retroarch;
pub mod settings;
pub mod sgdb;
pub mod shell;
pub mod site_auth;
pub mod sources;
pub mod steam_shortcuts;
pub mod store;
pub mod torrent_api;
pub mod umu;
pub mod update;
pub mod util;
pub mod wine;
pub mod wlib_import;
pub mod xenforo;

pub use paths::HubPaths;

/// Progress sink for long operations.
pub trait Reporter: Send + Sync {
    fn log(&self, line: &str);
    fn progress(&self, fraction: f32, label: &str);
}

/// Discards all progress (tests, background maintenance).
pub struct SilentReporter;

impl Reporter for SilentReporter {
    fn log(&self, _line: &str) {}
    fn progress(&self, _fraction: f32, _label: &str) {}
}

/// Detects the data directory and makes sure the layout exists.
pub fn bootstrap() -> anyhow::Result<HubPaths> {
    let paths = HubPaths::detect();
    init::ensure_layout(&paths)?;
    Ok(paths)
}
