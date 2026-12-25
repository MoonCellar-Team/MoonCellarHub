//! Read-only importer and compatibility layer for the legacy `hlu-js` script (`~/.local/share/Hist`).
//!
//! Imports launchers, prefixes, runners, icons, and optionally `settings.json` /
//! `packages.json` without modifying the original `Hist` directory.

use crate::faugus_import::ImportReport;
use crate::launcher_ops::{self, GenerateKind};
use crate::model::{Launcher, PrefixLists};
use crate::paths::HubPaths;
use crate::sgdb::IconFetcher;
use crate::store;
use crate::Reporter;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LegacyHluSource {
    pub data_dir: String,
    pub launchers_count: usize,
    pub wine_prefixes_count: usize,
    pub proton_prefixes_count: usize,
    pub wine_runners_count: usize,
    pub proton_runners_count: usize,
    pub icons_count: usize,
    pub has_settings: bool,
    pub has_packages: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LegacyLauncherPreview {
    pub name: String,
    pub kind: String,
    pub category: String,
    pub exec: String,
    pub settings_count: usize,
    pub has_icon: bool,
    pub already_exists: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LegacyImportPreview {
    pub source: LegacyHluSource,
    pub launchers: Vec<LegacyLauncherPreview>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LegacyImportOptions {
    pub source_dir: String,
    /// When `Some`, only launchers whose `name` is in this list are imported
    /// (so `Some(vec![])` imports 0 launchers). When `None`, all launchers are imported.
    #[serde(default)]
    pub selected_names: Option<Vec<String>>,
    #[serde(default)]
    pub overwrite: bool,
    #[serde(default = "default_true")]
    pub import_prefixes: bool,
    #[serde(default = "default_true")]
    pub import_runners: bool,
    #[serde(default = "default_true")]
    pub import_icons: bool,
    #[serde(default = "default_true")]
    pub import_catalog: bool,
    #[serde(default)]
    pub generate_files: bool,
}

fn default_true() -> bool {
    true
}

fn expand_tilde(path: &Path, home: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    let trimmed = raw.trim();
    if trimmed == "~" {
        home.to_path_buf()
    } else if let Some(rest) = trimmed.strip_prefix("~/") {
        home.join(rest)
    } else {
        PathBuf::from(trimmed)
    }
}

/// Auto-detects an existing `~/.local/share/Hist` installation from `hlu-js`.
pub fn detect_legacy_hlu(paths: &HubPaths) -> Option<LegacyHluSource> {
    if paths.is_sandboxed() {
        return None;
    }
    let dir = paths.legacy_hlu_dir();
    inspect_dir(&dir).ok()
}

pub fn inspect_dir(dir: &Path) -> Result<LegacyHluSource> {
    if !dir.is_dir() {
        bail!("legacy HLU directory does not exist: {}", dir.display());
    }
    let launchers = load_legacy_launchers(dir)?;
    let prefixes: PrefixLists = store::read_json(&dir.join("prefixes.json")).unwrap_or_default();
    let runners: PrefixLists = store::read_json(&dir.join("runners.json")).unwrap_or_default();
    let icons_count = count_icons(&dir.join("Icons"));

    Ok(LegacyHluSource {
        data_dir: dir.to_string_lossy().into_owned(),
        launchers_count: launchers.len(),
        wine_prefixes_count: prefixes.wine.len(),
        proton_prefixes_count: prefixes.proton.len(),
        wine_runners_count: runners.wine.len(),
        proton_runners_count: runners.proton.len(),
        icons_count,
        has_settings: dir.join("settings.json").is_file(),
        has_packages: dir.join("packages.json").is_file(),
    })
}

fn count_icons(icons_dir: &Path) -> usize {
    let Ok(entries) = fs::read_dir(icons_dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|e| e.path().is_file())
        .count()
}

fn find_legacy_icon(source_dir: &Path, name: &str) -> Option<PathBuf> {
    let icons_dir = source_dir.join("Icons");
    for ext in launcher_ops::ICON_EXTENSIONS {
        let cand = icons_dir.join(format!("{}.{}", name, ext));
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

/// Loads `launchers.json` from a legacy `hlu-js` directory, filtering out empty entries
/// and normalizing legacy quirks (such as `"undefined"` categories and pre-2024 snake_case fields).
pub fn load_legacy_launchers(source_dir: &Path) -> Result<Vec<Launcher>> {
    let file = source_dir.join("launchers.json");
    if !file.is_file() {
        return Ok(Vec::new());
    }
    let mut launchers: Vec<Launcher> = store::read_json(&file)
        .with_context(|| format!("cannot read legacy {}", file.display()))?;
    launchers.retain(|l| !l.name.trim().is_empty());
    for launcher in &mut launchers {
        normalize_legacy_launcher(launcher, source_dir);
    }
    store::sort_launchers(&mut launchers);
    Ok(launchers)
}

fn normalize_legacy_launcher(launcher: &mut Launcher, _source_dir: &Path) {
    if let Some(cat) = launcher.info.category.as_deref() {
        if cat.trim().is_empty() || cat.trim().eq_ignore_ascii_case("undefined") {
            launcher.info.category = Some("General".to_string());
        }
    }
    if launcher.info.kind.trim().is_empty() {
        launcher.info.kind = "linux".to_string();
    }
}

/// Produces a preview of everything that can be imported from `source_dir`.
pub fn preview_legacy_import(paths: &HubPaths, source_dir: &Path) -> Result<LegacyImportPreview> {
    let resolved_dir = expand_tilde(source_dir, paths.home());
    let source = inspect_dir(&resolved_dir)?;
    let legacy_launchers = load_legacy_launchers(&resolved_dir)?;
    let existing: HashSet<String> = store::load_launchers(paths)
        .unwrap_or_default()
        .into_iter()
        .map(|l| l.name.to_lowercase())
        .collect();

    let launchers = legacy_launchers
        .into_iter()
        .map(|l| {
            let exec = l
                .info
                .exec
                .clone()
                .or_else(|| l.info.rom.clone())
                .or_else(|| l.info.id.clone())
                .or_else(|| l.info.executable.clone())
                .unwrap_or_default();
            let category = launcher_ops::category(&l);
            let has_icon = find_legacy_icon(&resolved_dir, &l.name).is_some();
            let already_exists = existing.contains(&l.name.to_lowercase());
            LegacyLauncherPreview {
                name: l.name,
                kind: l.info.kind,
                category,
                exec,
                settings_count: l.settings.len(),
                has_icon,
                already_exists,
            }
        })
        .collect();

    Ok(LegacyImportPreview { source, launchers })
}

/// Imports launchers, prefixes, runners, icons and catalog files from a legacy `hlu-js` folder.
///
/// The source folder (`~/.local/share/Hist`) is never modified. If a launcher references
/// an existing non-empty `~/.local/share/Hist/.proton` prefix, that path is preserved so
/// installed games keep their saves and DLLs intact.
pub fn import_legacy_hlu(
    paths: &HubPaths,
    options: &LegacyImportOptions,
    reporter: &dyn Reporter,
) -> Result<ImportReport> {
    let source_dir = expand_tilde(Path::new(&options.source_dir), paths.home());
    if !source_dir.is_dir() {
        bail!("legacy HLU directory not found: {}", source_dir.display());
    }

    let legacy_launchers = load_legacy_launchers(&source_dir)?;
    let legacy_prefixes: PrefixLists =
        store::read_json(&source_dir.join("prefixes.json")).unwrap_or_default();
    let legacy_runners: PrefixLists =
        store::read_json(&source_dir.join("runners.json")).unwrap_or_default();

    let selected: Option<HashSet<String>> = options.selected_names.as_ref().map(|names| {
        names
            .iter()
            .map(|n| n.to_lowercase())
            .collect::<HashSet<String>>()
    });

    let mut launchers = store::load_launchers(paths)?;
    let mut prefixes = store::load_prefixes(paths)?;
    let mut runners = store::load_runners(paths)?;
    let mut report = ImportReport::default();
    let mut imported_names: Vec<String> = Vec::new();

    let legacy_default_proton = source_dir.join(".proton");
    let legacy_proton_has_data = legacy_default_proton.join("pfx").exists()
        || legacy_default_proton.join("drive_c").exists();

    let total = legacy_launchers.len().max(1);
    for (idx, mut launcher) in legacy_launchers.into_iter().enumerate() {
        reporter.progress(idx as f32 / total as f32, &launcher.name);
        if let Some(ref filter) = selected {
            if !filter.contains(&launcher.name.to_lowercase()) {
                continue;
            }
        }

        // Redirect an empty legacy `.proton` prefix to MoonCellarHub's `.proton`,
        // but preserve a populated legacy prefix so existing games don't lose data.
        if let Some(pfx) = launcher.info.prefix.as_deref() {
            if Path::new(pfx) == legacy_default_proton && !legacy_proton_has_data {
                launcher.info.prefix = Some(paths.proton().to_string_lossy().into_owned());
            }
        }

        if let Some(pos) = launchers
            .iter()
            .position(|l| l.name.eq_ignore_ascii_case(&launcher.name))
        {
            if options.overwrite {
                launchers[pos] = launcher.clone();
                report.updated += 1;
                imported_names.push(launcher.name.clone());
                reporter.log(&format!("Updated from legacy HLU: {}", launcher.name));
            } else {
                report.skipped += 1;
                reporter.log(&format!("Skipped existing: {}", launcher.name));
                continue;
            }
        } else {
            launchers.push(launcher.clone());
            report.imported += 1;
            imported_names.push(launcher.name.clone());
            reporter.log(&format!("Imported from legacy HLU: {}", launcher.name));
        }

        if options.import_icons {
            if let Some(icon_src) = find_legacy_icon(&source_dir, &launcher.name) {
                let ext = icon_src
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.to_lowercase())
                    .unwrap_or_else(|| "ico".to_string());
                let dest = paths.icons().join(format!("{}.{}", launcher.name, ext));
                if options.overwrite || launcher_ops::find_icon(paths, &launcher.name).is_none() {
                    if let Some(parent) = dest.parent() {
                        fs::create_dir_all(parent).ok();
                    }
                    launcher_ops::remove_icons_for(paths, &launcher.name);
                    if fs::copy(&icon_src, &dest).is_ok() {
                        report.icons_copied += 1;
                    }
                }
            }
        }
    }

    if options.import_prefixes {
        for item in legacy_prefixes.wine {
            if !item.path.is_empty() && !prefixes.wine.iter().any(|p| p.path == item.path) {
                prefixes.wine.push(item);
                report.prefixes_added += 1;
            }
        }
        for mut item in legacy_prefixes.proton {
            if item.path.is_empty() {
                continue;
            }
            if Path::new(&item.path) == legacy_default_proton && !legacy_proton_has_data {
                continue;
            }
            if !prefixes.proton.iter().any(|p| p.path == item.path) {
                if item.name.eq_ignore_ascii_case("Default")
                    && prefixes
                        .proton
                        .iter()
                        .any(|p| p.name.eq_ignore_ascii_case("Default"))
                {
                    item.name = "Legacy HLU Proton".to_string();
                }
                prefixes.proton.push(item);
                report.prefixes_added += 1;
            }
        }
    }

    if options.import_runners {
        for item in legacy_runners.wine {
            if item.path.is_empty() {
                continue;
            }
            let is_default_dup = item.path == "wine"
                && runners
                    .wine
                    .iter()
                    .any(|r| r.path == "/usr/bin/wine" || r.path == "wine");
            if !is_default_dup && !runners.wine.iter().any(|r| r.path == item.path) {
                runners.wine.push(item);
                report.runners_added += 1;
            }
        }
        for item in legacy_runners.proton {
            if !item.path.is_empty() && !runners.proton.iter().any(|r| r.path == item.path) {
                runners.proton.push(item);
                report.runners_added += 1;
            }
        }
    }

    if options.import_catalog {
        for file_name in ["settings.json", "packages.json"] {
            let src = source_dir.join(file_name);
            let dst = paths.root().join(file_name);
            if src.is_file() && (!dst.is_file() || options.overwrite) {
                if let Err(err) = fs::copy(&src, &dst) {
                    report
                        .warnings
                        .push(format!("cannot copy {}: {}", file_name, err));
                } else {
                    reporter.log(&format!("Copied legacy {}", file_name));
                }
            }
        }
    }

    store::sort_launchers(&mut launchers);
    store::save_launchers(paths, &launchers)?;
    if report.prefixes_added > 0 {
        store::save_prefixes(paths, &prefixes)?;
    }
    if report.runners_added > 0 {
        store::save_runners(paths, &runners)?;
    }

    if options.generate_files && !imported_names.is_empty() {
        let icons = IconFetcher::new();
        for name in &imported_names {
            if let Some(launcher) = launchers.iter().find(|l| &l.name == name) {
                if let Err(err) =
                    launcher_ops::generate(paths, launcher, GenerateKind::All, &icons, reporter)
                {
                    report
                        .warnings
                        .push(format!("failed to generate files for {}: {}", name, err));
                }
            }
        }
        launcher_ops::update_desktop_database(paths);
    }

    reporter.progress(
        1.0,
        &format!(
            "Legacy HLU import: {} imported, {} updated, {} skipped",
            report.imported, report.updated, report.skipped
        ),
    );
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SilentReporter;

    #[test]
    fn imports_legacy_hlu_with_snake_case_and_icons() {
        let root = std::env::temp_dir().join(format!("mooncellarhub-legacy-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let hub_root = root.join("hub");
        let hist = root.join("Hist");
        fs::create_dir_all(hist.join("Icons")).unwrap();

        let paths = HubPaths::with_root(&hub_root);
        crate::init::ensure_layout(&paths).unwrap();

        fs::write(hist.join("Icons/Old Epic Game.ico"), b"ICO").unwrap();
        fs::write(
            hist.join("launchers.json"),
            r#"[
              {
                "name": "Old Epic Game",
                "info": {
                  "type": "legendary",
                  "id": "abc123",
                  "category": "undefined",
                  "prefix": "/prefixes/epic",
                  "runner": "/usr/bin/wine",
                  "runner_type": "wine",
                  "save_path": "/prefixes/epic/drive_c/users/deck/Saved Games"
                },
                "settings": [
                  { "name": "Enable MangoHud", "value": "mangohud" }
                ]
              },
              {
                "name": "",
                "info": { "type": "linux" },
                "settings": null
              }
            ]"#,
        )
        .unwrap();
        fs::write(
            hist.join("prefixes.json"),
            r#"{"wine":[{"name":"Epic","path":"/prefixes/epic"}],"proton":[]}"#,
        )
        .unwrap();
        fs::write(
            hist.join("runners.json"),
            r#"{"wine":[{"name":"Default","path":"wine"},{"name":"GE","path":"/opt/ge/bin/wine"}],"proton":[]}"#,
        )
        .unwrap();

        let preview = preview_legacy_import(&paths, &hist).unwrap();
        assert_eq!(preview.launchers.len(), 1);
        assert_eq!(preview.launchers[0].category, "General");
        assert!(preview.launchers[0].has_icon);

        let report = import_legacy_hlu(
            &paths,
            &LegacyImportOptions {
                source_dir: hist.to_string_lossy().into_owned(),
                selected_names: None,
                overwrite: false,
                import_prefixes: true,
                import_runners: true,
                import_icons: true,
                import_catalog: true,
                generate_files: false,
            },
            &SilentReporter,
        )
        .unwrap();

        assert_eq!(report.imported, 1);
        assert_eq!(report.prefixes_added, 1);
        assert_eq!(report.runners_added, 1);
        assert_eq!(report.icons_copied, 1);

        let launchers = store::load_launchers(&paths).unwrap();
        let game = launchers.iter().find(|l| l.name == "Old Epic Game").unwrap();
        assert_eq!(game.info.category.as_deref(), Some("General"));
        assert_eq!(game.info.runner_type.as_deref(), Some("wine"));
        assert_eq!(
            game.info.save_path.as_deref(),
            Some("/prefixes/epic/drive_c/users/deck/Saved Games")
        );
        assert!(launcher_ops::find_icon(&paths, "Old Epic Game").is_some());

        // Explicit empty selection must import 0 launchers even with overwrite=true.
        let empty_report = import_legacy_hlu(
            &paths,
            &LegacyImportOptions {
                source_dir: hist.to_string_lossy().into_owned(),
                selected_names: Some(Vec::new()),
                overwrite: true,
                import_prefixes: false,
                import_runners: false,
                import_icons: false,
                import_catalog: false,
                generate_files: false,
            },
            &SilentReporter,
        )
        .unwrap();
        assert_eq!(empty_report.imported, 0);
        assert_eq!(empty_report.updated, 0);

        let _ = fs::remove_dir_all(&root);
    }
}
