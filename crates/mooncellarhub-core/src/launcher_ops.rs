//! Launcher lifecycle: script/desktop generation, icons, executable discovery.

use crate::command;
use crate::model::Launcher;
use crate::paths::HubPaths;
use crate::sgdb::IconFetcher;
use crate::Reporter;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GenerateKind {
    All,
    Scripts,
    Desktop,
}

impl GenerateKind {
    pub fn label(self) -> &'static str {
        match self {
            GenerateKind::All => "launchers",
            GenerateKind::Scripts => "scripts",
            GenerateKind::Desktop => "desktop files",
        }
    }
}

pub fn category(launcher: &Launcher) -> String {
    launcher
        .info
        .category
        .clone()
        .filter(|c| {
            let t = c.trim();
            !t.is_empty() && !t.eq_ignore_ascii_case("undefined")
        })
        .unwrap_or_else(|| "General".to_string())
}

pub fn script_path(paths: &HubPaths, launcher: &Launcher) -> PathBuf {
    paths
        .scripts()
        .join(category(launcher))
        .join(format!("{}.sh", launcher.name))
}

pub fn desktop_path(paths: &HubPaths, launcher: &Launcher) -> PathBuf {
    paths.apps().join(format!("{}.desktop", launcher.name))
}

pub fn icon_path(paths: &HubPaths, launcher: &Launcher) -> PathBuf {
    paths.icons().join(format!("{}.ico", launcher.name))
}

pub const ICON_EXTENSIONS: [&str; 6] = ["ico", "png", "svg", "jpg", "jpeg", "webp"];
pub const ARTWORK_EXTENSIONS: [&str; 6] = ["png", "jpg", "jpeg", "webp", "ico", "svg"];

/// Supported launcher artwork slots (local cache + SteamGridDB + Steam grid).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArtworkKind {
    Icon,
    Poster,
    Banner,
    Hero,
    Logo,
}

impl ArtworkKind {
    pub const ALL: [ArtworkKind; 5] = [
        ArtworkKind::Icon,
        ArtworkKind::Poster,
        ArtworkKind::Banner,
        ArtworkKind::Hero,
        ArtworkKind::Logo,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            ArtworkKind::Icon => "icon",
            ArtworkKind::Poster => "poster",
            ArtworkKind::Banner => "banner",
            ArtworkKind::Hero => "hero",
            ArtworkKind::Logo => "logo",
        }
    }

    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            ArtworkKind::Icon => &ICON_EXTENSIONS,
            _ => &ARTWORK_EXTENSIONS,
        }
    }
}

/// Directory where a given artwork kind is stored.
pub fn artwork_dir(paths: &HubPaths, kind: ArtworkKind) -> PathBuf {
    match kind {
        ArtworkKind::Icon => paths.icons(),
        ArtworkKind::Poster => paths.posters(),
        ArtworkKind::Banner => paths.banners(),
        ArtworkKind::Hero => paths.heroes(),
        ArtworkKind::Logo => paths.logos(),
    }
}

/// Finds an existing cached artwork file for `launcher_name` and `kind`.
pub fn find_artwork(paths: &HubPaths, launcher_name: &str, kind: ArtworkKind) -> Option<PathBuf> {
    let dir = artwork_dir(paths, kind);
    for ext in kind.extensions() {
        let candidate = dir.join(format!("{}.{}", launcher_name, ext));
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Removes any cached artwork files for `launcher_name` and `kind`.
pub fn remove_artwork_for(paths: &HubPaths, launcher_name: &str, kind: ArtworkKind) {
    let dir = artwork_dir(paths, kind);
    for ext in kind.extensions() {
        let candidate = dir.join(format!("{}.{}", launcher_name, ext));
        if candidate.is_file() {
            fs::remove_file(candidate).ok();
        }
    }
}

/// Removes all artwork slots (icon, poster, banner, hero, logo) for `launcher_name`.
pub fn remove_all_artwork_for(paths: &HubPaths, launcher_name: &str) {
    for kind in ArtworkKind::ALL {
        remove_artwork_for(paths, launcher_name, kind);
    }
}

/// Renames all cached artwork files when a launcher is renamed.
pub fn rename_all_artwork(paths: &HubPaths, old_name: &str, new_name: &str) {
    if old_name.is_empty() || new_name.is_empty() || old_name == new_name {
        return;
    }
    for kind in ArtworkKind::ALL {
        if find_artwork(paths, new_name, kind).is_some() {
            remove_artwork_for(paths, old_name, kind);
            continue;
        }
        let dir = artwork_dir(paths, kind);
        for ext in kind.extensions() {
            let old_path = dir.join(format!("{}.{}", old_name, ext));
            if old_path.is_file() {
                let new_path = dir.join(format!("{}.{}", new_name, ext));
                let _ = fs::rename(old_path, new_path);
            }
        }
    }
}

/// Sniffs a file extension from image magic bytes.
pub fn sniff_image_extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG") {
        Some("png")
    } else if bytes.starts_with(b"\xff\xd8") {
        Some("jpg")
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else if bytes.starts_with(b"\x00\x00\x01\x00") {
        Some("ico")
    } else if bytes.starts_with(b"<svg") || bytes.starts_with(b"<?xml") {
        Some("svg")
    } else {
        None
    }
}

fn url_extension(url: &str) -> Option<String> {
    let clean = url.split('?').next().unwrap_or(url);
    let clean = clean.split('#').next().unwrap_or(clean);
    let ext = Path::new(clean)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())?;
    if ARTWORK_EXTENSIONS.contains(&ext.as_str()) {
        Some(ext)
    } else {
        None
    }
}

/// Copies a local image file into the launcher's artwork slot atomically.
pub fn save_artwork_from_file(
    paths: &HubPaths,
    launcher_name: &str,
    kind: ArtworkKind,
    src: &Path,
) -> Result<PathBuf> {
    let name = launcher_name.trim();
    if name.is_empty() {
        anyhow::bail!("launcher name is empty");
    }
    if !src.is_file() {
        anyhow::bail!("file not found: {}", src.display());
    }
    let dir = artwork_dir(paths, kind);
    fs::create_dir_all(&dir).with_context(|| format!("cannot create {}", dir.display()))?;

    let default_ext = if kind == ArtworkKind::Icon { "ico" } else { "png" };
    let ext = src
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())
        .filter(|e| ARTWORK_EXTENSIONS.contains(&e.as_str()))
        .or_else(|| {
            crate::util::read_file_head(src, 64)
                .ok()
                .and_then(|b| sniff_image_extension(&b).map(str::to_string))
        })
        .unwrap_or_else(|| default_ext.to_string());

    let dest = dir.join(format!("{}.{}", name, ext));
    let same_file =
        dest.exists() && fs::canonicalize(src).ok() == fs::canonicalize(&dest).ok();
    if !same_file {
        let tmp = crate::util::unique_temp_path(&dest, "art");
        fs::copy(src, &tmp).with_context(|| format!("cannot copy {}", src.display()))?;
        remove_artwork_for(paths, name, kind);
        if let Err(err) = fs::rename(&tmp, &dest) {
            let _ = fs::remove_file(&tmp);
            return Err(err).with_context(|| format!("cannot save {}", dest.display()));
        }
    }
    Ok(dest)
}

/// Downloads an image from `url` into the launcher's artwork slot atomically.
pub fn save_artwork_from_url(
    paths: &HubPaths,
    launcher_name: &str,
    kind: ArtworkKind,
    url: &str,
) -> Result<PathBuf> {
    let name = launcher_name.trim();
    if name.is_empty() {
        anyhow::bail!("launcher name is empty");
    }
    let dir = artwork_dir(paths, kind);
    fs::create_dir_all(&dir).with_context(|| format!("cannot create {}", dir.display()))?;

    let tmp = dir.join(format!(".{}.{}.dl.tmp", name, kind.as_str()));
    crate::http::download_file(url, &tmp)?;
    let bytes = fs::read(&tmp).with_context(|| format!("cannot read {}", tmp.display()))?;
    if bytes.is_empty() {
        let _ = fs::remove_file(&tmp);
        anyhow::bail!("downloaded artwork is empty");
    }
    let default_ext = if kind == ArtworkKind::Icon { "ico" } else { "png" };
    let ext = sniff_image_extension(&bytes)
        .map(str::to_string)
        .or_else(|| url_extension(url))
        .unwrap_or_else(|| default_ext.to_string());

    let dest = dir.join(format!("{}.{}", name, ext));
    remove_artwork_for(paths, name, kind);
    if let Err(err) = fs::rename(&tmp, &dest) {
        let _ = fs::remove_file(&tmp);
        return Err(err).with_context(|| format!("cannot save {}", dest.display()));
    }
    Ok(dest)
}

/// Finds an existing cached icon for `launcher_name` regardless of extension
/// (`.ico` first for backwards compatibility with `hlu-js`, then `.png`, `.svg`, etc.).
pub fn find_icon(paths: &HubPaths, launcher_name: &str) -> Option<PathBuf> {
    find_artwork(paths, launcher_name, ArtworkKind::Icon)
}

/// Removes any previously cached icons for `launcher_name` across all known extensions.
pub fn remove_icons_for(paths: &HubPaths, launcher_name: &str) {
    remove_artwork_for(paths, launcher_name, ArtworkKind::Icon);
}

pub fn script_text(paths: &HubPaths, launcher: &Launcher) -> String {
    command::script_body(&command::build(launcher, paths))
}

/// Writes `<userPath>/Scripts/<category>/<name>.sh` and makes it executable.
pub fn write_script(paths: &HubPaths, launcher: &Launcher) -> Result<PathBuf> {
    let path = script_path(paths, launcher);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    }
    fs::write(&path, script_text(paths, launcher))
        .with_context(|| format!("cannot write {}", path.display()))?;
    let mut perms = fs::metadata(&path)?.permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&path, perms)?;
    Ok(path)
}

fn resolve_icon(paths: &HubPaths, launcher: &Launcher, provided: Option<&str>) -> String {
    if let Some(icon) = provided.filter(|i| !i.trim().is_empty()) {
        return icon.to_string();
    }
    if let Some(cached) = find_icon(paths, &launcher.name) {
        return cached.to_string_lossy().into_owned();
    }
    paths.image().to_string_lossy().into_owned()
}

/// Writes the `.desktop` entry, generating the script first when needed.
pub fn write_desktop(
    paths: &HubPaths,
    launcher: &Launcher,
    provided_icon: Option<&str>,
    icons: &IconFetcher,
    reporter: &dyn Reporter,
) -> Result<PathBuf> {
    let script = write_script(paths, launcher)?;
    let mut icon = resolve_icon(paths, launcher, provided_icon);
    if provided_icon.is_none() && icon == paths.image().to_string_lossy() {
        let cached = icon_path(paths, launcher);
        if icons.fetch_icon(&launcher.name, &cached).unwrap_or(false) {
            reporter.log(&format!("icon found for {}", launcher.name));
            icon = cached.to_string_lossy().into_owned();
        } else {
            reporter.log(&format!(
                "no SteamGridDB icon for {}, using MoonCellarHub icon",
                launcher.name
            ));
        }
    }

    let desktop = desktop_path(paths, launcher);
    if let Some(dir) = desktop.parent() {
        fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    }
    let body = format!(
        "[Desktop Entry]\nName={}\nExec=\"{}\"\nType=Application\nIcon={}\nCategories=MoonCellarHub;Games;\nKeywords=MoonCellarHub;\n",
        launcher.name,
        script.display(),
        icon
    );
    fs::write(&desktop, body).with_context(|| format!("cannot write {}", desktop.display()))?;
    let _ = fs::set_permissions(&desktop, fs::Permissions::from_mode(0o644));
    Ok(desktop)
}

pub fn generate(
    paths: &HubPaths,
    launcher: &Launcher,
    kind: GenerateKind,
    icons: &IconFetcher,
    reporter: &dyn Reporter,
) -> Result<()> {
    if matches!(kind, GenerateKind::All | GenerateKind::Scripts) {
        let path = write_script(paths, launcher)?;
        reporter.log(&format!("script: {}", path.display()));
    }
    if matches!(kind, GenerateKind::All | GenerateKind::Desktop) {
        let path = write_desktop(paths, launcher, None, icons, reporter)?;
        reporter.log(&format!("desktop: {}", path.display()));
    }
    Ok(())
}

pub fn generate_all(
    paths: &HubPaths,
    launchers: &[Launcher],
    kind: GenerateKind,
    icons: &IconFetcher,
    reporter: &dyn Reporter,
) -> Result<usize> {
    if matches!(kind, GenerateKind::All | GenerateKind::Scripts) {
        fs::remove_dir_all(paths.scripts()).ok();
        fs::create_dir_all(paths.scripts())?;
    }
    if matches!(kind, GenerateKind::All | GenerateKind::Desktop) {
        fs::remove_dir_all(paths.apps()).ok();
        fs::create_dir_all(paths.apps())?;
    }
    let mut done = 0;
    for (index, launcher) in launchers.iter().enumerate() {
        reporter.progress(index as f32 / launchers.len().max(1) as f32, &launcher.name);
        generate(paths, launcher, kind, icons, reporter)?;
        done += 1;
    }
    reporter.progress(1.0, &format!("{} {}", done, kind.label()));
    update_desktop_database(paths);
    Ok(done)
}

/// Removes the generated files of one launcher.
pub fn remove_generated(paths: &HubPaths, launcher: &Launcher, scripts: bool, desktop: bool) {
    if scripts {
        fs::remove_file(script_path(paths, launcher)).ok();
    }
    if desktop {
        fs::remove_file(desktop_path(paths, launcher)).ok();
        update_desktop_database(paths);
    }
}

fn normalize_prefix_path(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed == "/" {
        "/".to_string()
    } else {
        trimmed.trim_end_matches('/').to_string()
    }
}

fn is_safe_prefix_dir_to_remove(paths: &HubPaths, dir: &Path) -> bool {
    let candidate = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    if candidate.parent().is_none() {
        return false;
    }
    let protected = [
        paths.home().to_path_buf(),
        paths.root().to_path_buf(),
        paths.prefixes_dir(),
    ];
    for p in protected {
        let p_canon = fs::canonicalize(&p).unwrap_or(p);
        if candidate == p_canon || p_canon.starts_with(&candidate) {
            return false;
        }
    }
    true
}

/// Removes a launcher's prefix directory (refusing protected root/home/data
/// directories) and unregisters matching entries from `prefixes.json`.
pub fn remove_prefix(paths: &HubPaths, prefix: &str) -> Result<()> {
    let norm = normalize_prefix_path(prefix);
    if norm.is_empty() {
        return Ok(());
    }
    let dir = Path::new(&norm);
    if dir.exists() {
        if !is_safe_prefix_dir_to_remove(paths, dir) {
            anyhow::bail!("Refusing to delete protected directory: {norm}");
        }
        if dir.is_dir() {
            fs::remove_dir_all(dir)
                .with_context(|| format!("Failed to delete prefix directory '{norm}'"))?;
        }
    }
    if let Ok(mut lists) = crate::store::load_prefixes(paths) {
        let before = lists.wine.len() + lists.proton.len() + lists.umu.len();
        lists
            .wine
            .retain(|item| normalize_prefix_path(&item.path) != norm);
        lists
            .proton
            .retain(|item| normalize_prefix_path(&item.path) != norm);
        lists
            .umu
            .retain(|item| normalize_prefix_path(&item.path) != norm);
        let after = lists.wine.len() + lists.proton.len() + lists.umu.len();
        if after != before {
            crate::store::save_prefixes(paths, &lists)?;
        }
    }
    Ok(())
}

pub fn update_desktop_database(paths: &HubPaths) {
    let _ = crate::shell::run(&format!(
        "update-desktop-database \"{}\"",
        paths.global_apps().display()
    ));
}

/// Executables next to the current one — the same "pick the right file"
/// helper the original script showed in the terminal.
pub fn executable_list(launcher: &Launcher) -> Vec<String> {
    let Some(dir) = launcher.info.exec_dir() else {
        return Vec::new();
    };
    let wine_like = launcher.info.is_wine_like();
    let mut files = Vec::new();
    let Ok(entries) = fs::read_dir(&dir) else {
        return files;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        if wine_like {
            let is_exe = path
                .extension()
                .map(|e| e.to_string_lossy().eq_ignore_ascii_case("exe"))
                .unwrap_or(false);
            if !is_exe {
                continue;
            }
        } else if meta.permissions().mode() & 0o111 == 0 {
            continue;
        }
        files.push(path.to_string_lossy().into_owned());
    }
    files.sort_by_key(|file| file.to_lowercase());
    files
}

/// Finds a launcher file inside a directory (used when the executable path has
/// no name yet, e.g. after dropping a folder).
pub fn first_executable(dir: &Path, wine_like: bool) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter(|path| {
            if wine_like {
                path.extension()
                    .map(|e| e.to_string_lossy().eq_ignore_ascii_case("exe"))
                    .unwrap_or(false)
            } else {
                true
            }
        })
        .collect();
    candidates.sort();
    candidates.into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{NamedPath, PrefixLists};
    use crate::store;

    fn temp_hub_paths(tag: &str) -> (PathBuf, HubPaths) {
        let unique = format!(
            "mooncellarhub-test-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        );
        let base = std::env::temp_dir().join(unique);
        let home = base.join("home");
        let root = base.join("data");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&root).unwrap();
        let paths = HubPaths::detect_with(home, Some(root));
        (base, paths)
    }

    #[test]
    fn remove_prefix_deletes_dir_and_unregisters_from_prefixes_json() {
        let (base, paths) = temp_hub_paths("remove-prefix");
        let target_dir = paths.prefixes_dir().join("cyberpunk-2077");
        let keep_dir = paths.prefixes_dir().join("hades-2");
        fs::create_dir_all(target_dir.join("drive_c")).unwrap();
        fs::create_dir_all(&keep_dir).unwrap();

        let mut lists = PrefixLists::default();
        lists.umu.push(NamedPath {
            name: "Cyberpunk 2077".into(),
            path: target_dir.to_string_lossy().into_owned(),
        });
        lists.umu.push(NamedPath {
            name: "Hades 2".into(),
            path: keep_dir.to_string_lossy().into_owned(),
        });
        store::save_prefixes(&paths, &lists).unwrap();

        let target_with_slash = format!("{}/", target_dir.display());
        remove_prefix(&paths, &target_with_slash).unwrap();

        assert!(!target_dir.exists());
        assert!(keep_dir.exists());
        let updated = store::load_prefixes(&paths).unwrap();
        assert_eq!(updated.umu.len(), 1);
        assert_eq!(updated.umu[0].name, "Hades 2");

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn remove_prefix_rejects_protected_directories() {
        let (base, paths) = temp_hub_paths("protected-prefix");
        fs::create_dir_all(paths.prefixes_dir()).unwrap();

        assert!(remove_prefix(&paths, &paths.home().to_string_lossy()).is_err());
        assert!(remove_prefix(&paths, &paths.root().to_string_lossy()).is_err());
        assert!(remove_prefix(&paths, &paths.prefixes_dir().to_string_lossy()).is_err());
        assert!(remove_prefix(&paths, "/").is_err());
        assert!(paths.prefixes_dir().exists());

        let _ = fs::remove_dir_all(&base);
    }
}
