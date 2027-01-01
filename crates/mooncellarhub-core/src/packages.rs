//! Package management: git builds (DXVK, vkd3d-proton) and
//! release archives (DXVK binaries, vkd3d-proton binaries, Luxtorpeda).

use crate::http;
use crate::legendary;
use crate::model::{GitPackage, PackagesFile, ReleaseAsset, ReleasePackage};
use crate::paths::HubPaths;
use crate::shell::{self, Output};
use crate::Reporter;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const WINETRICKS_LATEST_API: &str =
    "https://api.github.com/repos/Winetricks/winetricks/releases/latest";
pub const WINETRICKS_RAW_BASE: &str =
    "https://raw.githubusercontent.com/Winetricks/winetricks";
pub const ARIA2_STATIC_LATEST_API: &str =
    "https://api.github.com/repos/abcfy2/aria2-static-build/releases/latest";

/// Legacy git packages that are no longer needed on modern Wine/Proton/UMU
/// (Media Foundation works out of the box and upstream repos are archived).
pub const OBSOLETE_GIT_PACKAGES: [&str; 2] = ["MF", "MF-Cab"];

/// Legacy release packages discontinued upstream in favor of UMU + Proton.
pub const OBSOLETE_RELEASE_PACKAGES: [&str; 1] = ["GE-Wine"];

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LuxtorpedaStatus {
    pub installed: bool,
    pub path: Option<String>,
    pub version: Option<String>,
    pub compatibility_dir: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WinetricksStatus {
    pub installed: bool,
    pub binary_path: Option<String>,
    pub version: Option<String>,
    pub in_path: bool,
    pub install_dir: String,
    pub install_dir_in_path: bool,
    pub path_hint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WinetricksInstallResult {
    pub version: String,
    pub binary_path: String,
    pub install_dir: String,
    pub in_path: bool,
    pub path_hint: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Aria2cStatus {
    pub installed: bool,
    pub binary_path: Option<String>,
    pub version: Option<String>,
    pub in_path: bool,
    pub install_dir: String,
    pub install_dir_in_path: bool,
    pub path_hint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Aria2cInstallResult {
    pub version: String,
    pub binary_path: String,
    pub install_dir: String,
    pub in_path: bool,
    pub path_hint: Option<String>,
}

/// Resolves the `winetricks` executable and whether it is reachable via `PATH`.
pub fn resolve_winetricks(paths: &HubPaths) -> Option<(PathBuf, bool)> {
    legendary::resolve_user_binary(paths, "winetricks")
}

/// True when `winetricks` is available either in `PATH` or in a managed user bin directory.
pub fn winetricks_available(paths: &HubPaths) -> bool {
    resolve_winetricks(paths).is_some()
}

/// Shell-ready command for invoking `winetricks` (bare name when in `PATH`,
/// quoted absolute path otherwise).
pub fn winetricks_command_path(paths: &HubPaths) -> String {
    match resolve_winetricks(paths) {
        Some((_, true)) | None => "winetricks".to_string(),
        Some((path, false)) => format!("\"{}\"", path.display()),
    }
}

pub fn winetricks_status(paths: &HubPaths) -> WinetricksStatus {
    let (install_dir, install_dir_in_path) = legendary::resolve_install_dir(paths);
    let resolved = resolve_winetricks(paths);
    let version = fs::read_to_string(paths.root().join(".winetricks-version"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    match resolved {
        Some((bin, in_path)) => {
            let path_hint = if !in_path {
                bin.parent()
                    .map(|dir| legendary::path_export_hint(dir, paths.home()))
            } else {
                None
            };
            WinetricksStatus {
                installed: true,
                binary_path: Some(bin.to_string_lossy().into_owned()),
                version,
                in_path,
                install_dir: install_dir.to_string_lossy().into_owned(),
                install_dir_in_path,
                path_hint,
            }
        }
        None => {
            let path_hint = if !install_dir_in_path {
                Some(legendary::path_export_hint(&install_dir, paths.home()))
            } else {
                None
            };
            WinetricksStatus {
                installed: false,
                binary_path: None,
                version: None,
                in_path: false,
                install_dir: install_dir.to_string_lossy().into_owned(),
                install_dir_in_path,
                path_hint,
            }
        }
    }
}

/// Downloads the latest `winetricks` script from `Winetricks/winetricks` into
/// a user bin directory on `PATH` (or `~/.local/bin` by default).
pub fn install_winetricks(
    paths: &HubPaths,
    reporter: &dyn Reporter,
) -> Result<WinetricksInstallResult> {
    reporter.log("Checking latest winetricks release from Winetricks/winetricks...");
    let (version, download_url) = match http::get_json(WINETRICKS_LATEST_API, None) {
        Ok(json) => {
            if let Some(tag) = json["tag_name"].as_str().filter(|s| !s.trim().is_empty()) {
                let tag = tag.trim().to_string();
                let url = format!("{WINETRICKS_RAW_BASE}/{tag}/src/winetricks");
                (tag, url)
            } else {
                (
                    "master".to_string(),
                    format!("{WINETRICKS_RAW_BASE}/master/src/winetricks"),
                )
            }
        }
        Err(err) => {
            reporter.log(&format!(
                "Failed to query winetricks releases ({err}); falling back to master branch"
            ));
            (
                "master".to_string(),
                format!("{WINETRICKS_RAW_BASE}/master/src/winetricks"),
            )
        }
    };

    let (install_dir, in_path) = legendary::resolve_install_dir(paths);
    fs::create_dir_all(&install_dir)
        .with_context(|| format!("failed to create directory {}", install_dir.display()))?;

    let dest_path = install_dir.join("winetricks");
    let tmp_path = crate::util::unique_temp_path(&dest_path, "download");

    reporter.log(&format!(
        "Downloading winetricks ({version}) into {}...",
        install_dir.display()
    ));
    http::download(&download_url, &tmp_path, reporter)?;

    let head = crate::util::read_file_head(&tmp_path, 16)
        .with_context(|| format!("failed to verify downloaded {}", tmp_path.display()))?;
    if !head.starts_with(b"#!") {
        let _ = fs::remove_file(&tmp_path);
        bail!("downloaded winetricks file is not a valid shell script");
    }

    fs::set_permissions(&tmp_path, fs::Permissions::from_mode(0o755))
        .with_context(|| format!("failed to chmod {}", tmp_path.display()))?;
    fs::rename(&tmp_path, &dest_path)
        .with_context(|| format!("failed to save {}", dest_path.display()))?;

    let _ = fs::create_dir_all(paths.root());
    let _ = fs::write(paths.root().join(".winetricks-version"), format!("{version}\n"));

    let path_hint = if !in_path {
        let hint = legendary::path_export_hint(&install_dir, paths.home());
        reporter.log(&format!(
            "Directory {} is not in PATH. Add it to your shell config: {}",
            install_dir.display(),
            hint
        ));
        Some(hint)
    } else {
        reporter.log(&format!(
            "winetricks {version} installed to {} (directory is already in PATH)",
            dest_path.display()
        ));
        None
    };

    Ok(WinetricksInstallResult {
        version,
        binary_path: dest_path.to_string_lossy().into_owned(),
        install_dir: install_dir.to_string_lossy().into_owned(),
        in_path,
        path_hint,
    })
}

/// Resolves the `aria2c` executable and whether it is reachable via `PATH`.
pub fn resolve_aria2c(paths: &HubPaths) -> Option<(PathBuf, bool)> {
    legendary::resolve_user_binary(paths, "aria2c")
}

/// True when `aria2c` is available either in `PATH` or in a managed user bin directory.
pub fn aria2c_available(paths: &HubPaths) -> bool {
    resolve_aria2c(paths).is_some()
}

/// Parses `aria2c --version` stdout (e.g. `"aria2 version 1.37.0\n..."` -> `"1.37.0"`).
pub fn parse_aria2c_version(output: &str) -> Option<String> {
    let first_line = output.lines().next()?.trim();
    if let Some(rest) = first_line.strip_prefix("aria2 version ") {
        let ver = rest.split_whitespace().next()?.trim();
        if !ver.is_empty() {
            return Some(ver.to_string());
        }
    }
    first_line
        .split_whitespace()
        .find(|tok| tok.chars().next().is_some_and(|c| c.is_ascii_digit()))
        .map(str::to_string)
}

/// Runs `<bin> --version` and extracts the reported aria2 version.
pub fn detect_aria2c_cli_version(bin: &Path) -> Option<String> {
    let mut cmd = Command::new(bin);
    cmd.arg("--version");
    shell::clean_host_command(&mut cmd);
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    parse_aria2c_version(&stdout)
}

pub fn aria2c_status(paths: &HubPaths) -> Aria2cStatus {
    let (install_dir, install_dir_in_path) = legendary::resolve_install_dir(paths);
    let resolved = resolve_aria2c(paths);
    let marker_version = fs::read_to_string(paths.root().join(".aria2c-version"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    match resolved {
        Some((bin, in_path)) => {
            let version = detect_aria2c_cli_version(&bin).or(marker_version);
            let path_hint = if !in_path {
                bin.parent()
                    .map(|dir| legendary::path_export_hint(dir, paths.home()))
            } else {
                None
            };
            Aria2cStatus {
                installed: true,
                binary_path: Some(bin.to_string_lossy().into_owned()),
                version,
                in_path,
                install_dir: install_dir.to_string_lossy().into_owned(),
                install_dir_in_path,
                path_hint,
            }
        }
        None => {
            let path_hint = if !install_dir_in_path {
                Some(legendary::path_export_hint(&install_dir, paths.home()))
            } else {
                None
            };
            Aria2cStatus {
                installed: false,
                binary_path: None,
                version: None,
                in_path: false,
                install_dir: install_dir.to_string_lossy().into_owned(),
                install_dir_in_path,
                path_hint,
            }
        }
    }
}

fn aria2c_static_asset_pattern() -> Result<&'static str> {
    match std::env::consts::ARCH {
        "x86_64" => Ok("x86_64-linux-musl_static.zip"),
        "aarch64" => Ok("aarch64-linux-musl_static.zip"),
        other => bail!("unsupported CPU architecture for static aria2c: {other}"),
    }
}

fn find_extracted_aria2c(dir: &Path) -> Option<PathBuf> {
    let direct = dir.join("aria2c");
    if direct.is_file() {
        return Some(direct);
    }
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            if let Some(found) = find_extracted_aria2c(&p) {
                return Some(found);
            }
        } else if p.file_name().and_then(|n| n.to_str()) == Some("aria2c") && p.is_file() {
            return Some(p);
        }
    }
    None
}

/// Downloads the latest static Linux musl `aria2c` build from `abcfy2/aria2-static-build`
/// into a user bin directory on `PATH` (or `~/.local/bin` by default).
pub fn install_aria2c(
    paths: &HubPaths,
    reporter: &dyn Reporter,
) -> Result<Aria2cInstallResult> {
    let asset_suffix = aria2c_static_asset_pattern()?;
    reporter.log("Checking latest static aria2c release from abcfy2/aria2-static-build...");
    let json = http::get_json(ARIA2_STATIC_LATEST_API, None)
        .context("failed to query abcfy2/aria2-static-build latest release")?;
    let version = json["tag_name"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .context("missing tag_name in aria2c release metadata")?
        .to_string();

    let assets = json["assets"]
        .as_array()
        .context("missing assets array in aria2c release metadata")?;
    let download_url = assets
        .iter()
        .find_map(|a| {
            let name = a["name"].as_str()?;
            if name.ends_with(asset_suffix) {
                a["browser_download_url"].as_str().map(str::to_string)
            } else {
                None
            }
        })
        .with_context(|| format!("no {asset_suffix} asset found in aria2c release {version}"))?;

    let (install_dir, in_path) = legendary::resolve_install_dir(paths);
    fs::create_dir_all(&install_dir)
        .with_context(|| format!("failed to create directory {}", install_dir.display()))?;

    let work_dir = std::env::temp_dir().join(format!(
        "mooncellarhub-aria2c-install-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&work_dir);
    fs::create_dir_all(&work_dir)
        .with_context(|| format!("failed to create temp dir {}", work_dir.display()))?;
    let zip_path = work_dir.join("aria2c.zip");
    let extract_dir = work_dir.join("extracted");
    fs::create_dir_all(&extract_dir)?;

    reporter.log(&format!(
        "Downloading static aria2c ({version}) into {}...",
        install_dir.display()
    ));
    if let Err(err) = http::download(&download_url, &zip_path, reporter) {
        let _ = fs::remove_dir_all(&work_dir);
        return Err(err);
    }

    reporter.progress(0.95, "extracting aria2c...");
    let mut unzip_cmd = Command::new("unzip");
    unzip_cmd
        .arg("-o")
        .arg(&zip_path)
        .arg("-d")
        .arg(&extract_dir);
    shell::clean_host_command(&mut unzip_cmd);
    let unzip_out = unzip_cmd
        .output()
        .context("failed to run unzip (is unzip installed?)")?;
    if !unzip_out.status.success() {
        let _ = fs::remove_dir_all(&work_dir);
        let stderr = String::from_utf8_lossy(&unzip_out.stderr);
        bail!("failed to extract aria2c archive: {}", stderr.trim());
    }

    let Some(extracted_bin) = find_extracted_aria2c(&extract_dir) else {
        let _ = fs::remove_dir_all(&work_dir);
        bail!("aria2c binary not found inside downloaded archive");
    };

    let head = crate::util::read_file_head(&extracted_bin, 16)
        .with_context(|| format!("failed to read {}", extracted_bin.display()))?;
    if !head.starts_with(b"\x7fELF") {
        let _ = fs::remove_dir_all(&work_dir);
        bail!("downloaded aria2c file is not a valid Linux ELF executable");
    }

    let dest_path = install_dir.join("aria2c");
    let tmp_dest = crate::util::unique_temp_path(&dest_path, "download");
    fs::copy(&extracted_bin, &tmp_dest)
        .with_context(|| format!("failed to copy {} to {}", extracted_bin.display(), tmp_dest.display()))?;
    fs::set_permissions(&tmp_dest, fs::Permissions::from_mode(0o755))
        .with_context(|| format!("failed to chmod {}", tmp_dest.display()))?;
    fs::rename(&tmp_dest, &dest_path)
        .with_context(|| format!("failed to save {}", dest_path.display()))?;
    let _ = fs::remove_dir_all(&work_dir);

    let reported_version = detect_aria2c_cli_version(&dest_path).unwrap_or(version);
    let _ = fs::create_dir_all(paths.root());
    let _ = fs::write(
        paths.root().join(".aria2c-version"),
        format!("{reported_version}\n"),
    );

    let path_hint = if !in_path {
        let hint = legendary::path_export_hint(&install_dir, paths.home());
        reporter.log(&format!(
            "Directory {} is not in PATH. Add it to your shell config: {}",
            install_dir.display(),
            hint
        ));
        Some(hint)
    } else {
        reporter.log(&format!(
            "aria2c {reported_version} installed to {} (directory is already in PATH)",
            dest_path.display()
        ));
        None
    };

    Ok(Aria2cInstallResult {
        version: reported_version,
        binary_path: dest_path.to_string_lossy().into_owned(),
        install_dir: install_dir.to_string_lossy().into_owned(),
        in_path,
        path_hint,
    })
}

/// The 10 most recent releases of a repository, filtered by asset extension.
pub fn fetch_releases(
    author: &str,
    repository: &str,
    extension: &str,
) -> Result<Vec<ReleaseAsset>> {
    let url = format!(
        "https://api.github.com/repos/{}/{}/releases",
        author, repository
    );
    let json = http::get_json(&url, None).with_context(|| {
        format!(
            "GitHub API request failed for {} (rate limit or network?)",
            repository
        )
    })?;
    let Some(releases) = json.as_array() else {
        bail!("no releases for {}", repository);
    };
    let suffix = format!(".{}", extension);
    let mut assets = Vec::new();
    for release in releases.iter().take(10) {
        let Some(files) = release["assets"].as_array() else {
            continue;
        };
        for file in files {
            let Some(download) = file["browser_download_url"].as_str() else {
                continue;
            };
            if !download.ends_with(&suffix) {
                continue;
            }
            let name = download.rsplit('/').next().unwrap_or(download).to_string();
            assets.push(ReleaseAsset {
                name,
                url: download.to_string(),
            });
        }
    }
    Ok(assets)
}

/// Downloads a file through the shared HTTP layer.
pub fn download(url: &str, dest: &Path, reporter: &dyn Reporter) -> Result<()> {
    http::download(url, dest, reporter)
}

fn run_step(command: &str, reporter: &dyn Reporter) -> Result<Output> {
    reporter.log(&format!("$ {}", command));
    Ok(shell::run_streaming(command, &mut |line| {
        reporter.log(line)
    }))
}

fn ensure_ok(out: Output, what: &str) -> Result<()> {
    if out.ok() {
        Ok(())
    } else {
        bail!("{} failed: {}", what, out.error_line())
    }
}

pub fn package_dir_name(url: &str) -> String {
    url.rsplit('/')
        .next()
        .unwrap_or(url)
        .trim_end_matches(".git")
        .to_string()
}

/// Extracts the release tag from a standard GitHub release download URL:
/// `.../releases/download/<tag>/<asset>`.
pub fn extract_tag_from_release_url(url: &str) -> Option<String> {
    let marker = "/releases/download/";
    let idx = url.find(marker)?;
    let rest = &url[idx + marker.len()..];
    let tag = rest.split('/').next()?.trim();
    if tag.is_empty() {
        None
    } else {
        Some(tag.to_string())
    }
}

pub fn read_version_marker(dir: &Path) -> Option<String> {
    fs::read_to_string(dir.join(".mooncellarhub-version"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Resolves where a release package is installed on disk (whether or not it currently exists).
pub fn resolve_release_install_path(
    paths: &HubPaths,
    name: &str,
    package: &ReleasePackage,
) -> Option<PathBuf> {
    if !package.flags.iter().any(|flag| flag == "install") {
        return Some(paths.releases().join(&package.git_name));
    }
    let relative = package
        .path
        .clone()
        .unwrap_or_else(|| "name".to_string())
        .replace("name", name);
    if let Some(folders) = &package.folders {
        for folder in folders {
            let expanded = folder
                .replace("hlu_packspath", &paths.packages().to_string_lossy())
                .replace("home_dir", &paths.home().to_string_lossy());
            let expanded_path = PathBuf::from(&expanded);
            if expanded_path.exists() {
                return Some(expanded_path.join(&relative));
            }
        }
    }
    if relative.starts_with("compatibilitytools.d/") {
        let tool_name = relative
            .strip_prefix("compatibilitytools.d/")
            .unwrap_or(name);
        return Some(paths.primary_compatibility_dir().join(tool_name));
    }
    None
}

/// Clones (or pulls) a git package and runs its build command.
pub fn install_git(
    paths: &HubPaths,
    name: &str,
    package: &GitPackage,
    reporter: &dyn Reporter,
) -> Result<()> {
    let dir = paths.packages().join(package_dir_name(&package.url));
    reporter.log(&format!("installing {}", name));
    if dir.exists() {
        reporter.log("package already exists, updating");
        let dir_str = dir.display();
        let reset = shell::run(&format!("cd \"{}\" && git reset --hard", dir_str));
        if !reset.ok() {
            bail!("git reset failed: {}", reset.error_line());
        }
        let pull = shell::run(&format!(
            "cd \"{}\" && git pull \"{}\"",
            dir_str, package.url
        ));
        if !pull.ok() {
            bail!("git pull failed: {}", pull.error_line());
        }
        let has_submodules = package
            .url_args
            .as_deref()
            .map(|args| args.contains("recursive"))
            .unwrap_or(false)
            || dir.join(".gitmodules").is_file();
        if has_submodules {
            let sub = run_step(
                &format!("cd \"{}\" && git submodule update --init --recursive", dir_str),
                reporter,
            )?;
            ensure_ok(sub, "git submodule update")?;
        }
    } else {
        let recursive = package
            .url_args
            .as_deref()
            .map(|args| args.contains("recursive"))
            .unwrap_or(false);
        let mut command = "git clone".to_string();
        if recursive {
            command.push_str(" --recursive");
        }
        command.push_str(&format!(" \"{}\" \"{}\"", package.url, dir.display()));
        let out = run_step(&command, reporter)?;
        ensure_ok(out, "git clone")?;
    }

    if let Some(folders) = &package.delete_folders {
        for folder in folders {
            let target = dir.join(folder);
            if target.exists() {
                fs::remove_dir_all(&target)
                    .with_context(|| format!("cannot remove {}", target.display()))?;
            }
        }
    }

    if let Some(build) = &package.build_command {
        reporter.log(&format!("building {}", name));
        let out = run_step(&format!("cd \"{}\" && {}", dir.display(), build), reporter)?;
        ensure_ok(out, &format!("build of {}", name))?;
    }
    reporter.progress(1.0, &format!("{} installed", name));
    Ok(())
}

/// Downloads a release asset, unpacks it and installs it where the package
/// descriptor asks.
pub fn install_release(
    paths: &HubPaths,
    name: &str,
    package: &ReleasePackage,
    asset: &ReleaseAsset,
    reporter: &dyn Reporter,
) -> Result<()> {
    let releases = paths.releases();
    fs::create_dir_all(&releases)?;
    let archive = releases.join(&asset.name);
    reporter.log(&format!("downloading {}", asset.name));
    if archive.exists() {
        reporter.log("archive already present, reusing");
    } else {
        download(&asset.url, &archive, reporter)?;
    }

    let package_name = asset
        .name
        .trim_end_matches(&format!(".{}", package.extension))
        .to_string();
    let package_path = releases.join(&package_name);
    if package_path.exists() {
        fs::remove_dir_all(&package_path).ok();
    }
    fs::create_dir_all(&package_path)?;

    let out = run_step(
        &format!(
            "tar -xf \"{}\" -C \"{}\" --strip-components 1",
            archive.display(),
            package_path.display()
        ),
        reporter,
    )?;
    ensure_ok(out, "tar extract")?;
    fs::remove_file(&archive).ok();

    let installed_version = extract_tag_from_release_url(&asset.url)
        .unwrap_or_else(|| package_name.clone());

    if package.flags.iter().any(|flag| flag == "install") {
        let target = install_release_folders(paths, name, package, &package_path)
            .with_context(|| format!("installing {}", name))?;
        let _ = fs::write(
            target.join(".mooncellarhub-version"),
            format!("{installed_version}\n"),
        );
    } else {
        let target = releases.join(&package.git_name);
        if target.exists() {
            fs::remove_dir_all(&target).ok();
        }
        fs::rename(&package_path, &target).with_context(|| {
            format!(
                "cannot move {} to {}",
                package_path.display(),
                target.display()
            )
        })?;
        let _ = fs::write(
            target.join(".mooncellarhub-version"),
            format!("{installed_version}\n"),
        );
    }
    reporter.progress(1.0, &format!("{} installed", name));
    Ok(())
}

fn install_release_folders(
    paths: &HubPaths,
    name: &str,
    package: &ReleasePackage,
    package_path: &Path,
) -> Result<PathBuf> {
    let Some(folders) = &package.folders else {
        bail!("package has no install folders");
    };
    let relative = package
        .path
        .clone()
        .unwrap_or_else(|| "name".to_string())
        .replace("name", name);
    let mut target: Option<PathBuf> = None;
    for folder in folders {
        let expanded = folder
            .replace("hlu_packspath", &paths.packages().to_string_lossy())
            .replace("home_dir", &paths.home().to_string_lossy());
        let expanded_path = PathBuf::from(&expanded);
        if expanded_path.exists() {
            target = Some(expanded_path.join(&relative));
            break;
        }
    }
    if target.is_none() && relative.starts_with("compatibilitytools.d/") {
        let tool_name = relative
            .strip_prefix("compatibilitytools.d/")
            .unwrap_or(name);
        target = Some(paths.primary_compatibility_dir().join(tool_name));
    }
    let Some(target) = target else {
        bail!("none of the install folders exist: {}", folders.join(", "));
    };

    if target.exists() {
        fs::remove_dir_all(&target).ok();
    }
    copy_dir(package_path, &target)?;
    patch_compatibility_tool(&target, name)?;
    fs::remove_dir_all(package_path).ok();
    Ok(target)
}

fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let src = entry.path();
        let dst = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&src, &dst)?;
        } else {
            fs::copy(&src, &dst).with_context(|| format!("cannot copy {}", src.display()))?;
        }
    }
    Ok(())
}

/// Proton-style `compatibilitytool.vdf` must announce the folder name, otherwise
/// Steam does not list the installed tool.
fn patch_compatibility_tool(dir: &Path, name: &str) -> Result<()> {
    let vdf = dir.join("compatibilitytool.vdf");
    let Ok(text) = fs::read_to_string(&vdf) else {
        return Ok(());
    };
    let mut lines = Vec::new();
    for line in text.lines() {
        if line.contains("Internal name") {
            lines.push(format!("    \"{}\"", name));
        } else if line.contains("display_name") {
            lines.push(format!("      \"display_name\" \"{}\"", name));
        } else {
            lines.push(line.to_string());
        }
    }
    fs::write(&vdf, lines.join("\n") + "\n")?;
    Ok(())
}

/// Built-in descriptor for Luxtorpeda so it can be installed even before
/// `packages.json` has been downloaded from upstream.
pub fn luxtorpeda_package(packages: &PackagesFile) -> ReleasePackage {
    if let Some(pkg) = packages.release.get("Luxtorpeda") {
        return pkg.clone();
    }
    ReleasePackage {
        author: "luxtorpeda-dev".to_string(),
        git_name: "luxtorpeda".to_string(),
        extension: "tar.xz".to_string(),
        flags: vec!["archive".to_string(), "install".to_string()],
        path: Some("compatibilitytools.d/name".to_string()),
        folders: Some(vec![
            "home_dir/.steam/root".to_string(),
            "home_dir/.var/app/com.valvesoftware.Steam/.steam/root".to_string(),
        ]),
    }
}

pub fn luxtorpeda_status(paths: &HubPaths) -> LuxtorpedaStatus {
    let compatibility_dir = paths
        .primary_compatibility_dir()
        .to_string_lossy()
        .into_owned();
    for dir in paths.steam_compatibility_dirs() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            let path = entry.path();
            if name.contains("luxtorpeda") && path.is_dir() && path.join("compatibilitytool.vdf").is_file() {
                let version = read_version_marker(&path);
                return LuxtorpedaStatus {
                    installed: true,
                    path: Some(path.to_string_lossy().into_owned()),
                    version,
                    compatibility_dir,
                };
            }
        }
    }
    LuxtorpedaStatus {
        installed: false,
        path: None,
        version: None,
        compatibility_dir,
    }
}

/// Installs a release package into the configured Steam/compatibilitytools.d.
pub fn install_named_release(
    paths: &HubPaths,
    packages: &PackagesFile,
    name: &str,
    asset: &ReleaseAsset,
    reporter: &dyn Reporter,
) -> Result<()> {
    let package = packages
        .release
        .get(name)
        .with_context(|| format!("unknown release package: {}", name))?;
    install_release(paths, name, package, asset, reporter)
}

/// Installs a git package by name from `packages.json`.
pub fn install_named_git(
    paths: &HubPaths,
    packages: &PackagesFile,
    name: &str,
    reporter: &dyn Reporter,
) -> Result<()> {
    let package = packages
        .git
        .get(name)
        .with_context(|| format!("unknown git package: {}", name))?;
    install_git(paths, name, package, reporter)
}

/// Destination of an installed release folder (used by the UI to explain
/// where a package went).
pub fn expected_install_path(
    paths: &HubPaths,
    name: &str,
    package: &ReleasePackage,
) -> Option<PathBuf> {
    let folders = package.folders.as_ref()?;
    let relative = package
        .path
        .clone()
        .unwrap_or_else(|| "name".to_string())
        .replace("name", name);
    for folder in folders {
        let expanded = folder
            .replace("hlu_packspath", &paths.packages().to_string_lossy())
            .replace("home_dir", &paths.home().to_string_lossy());
        if Path::new(&expanded).exists() {
            return Some(PathBuf::from(expanded).join(relative));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_dir_name_strips_dot_git() {
        assert_eq!(
            package_dir_name("https://github.com/doitsujin/dxvk.git"),
            "dxvk"
        );
    }

    #[test]
    fn winetricks_status_detects_sandboxed_binary_and_command_path() {
        let root = std::env::temp_dir().join(format!(
            "mooncellarhub-winetricks-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        let paths = HubPaths::with_root(&root);

        assert!(!winetricks_available(&paths));
        assert_eq!(winetricks_command_path(&paths), "winetricks");

        let bin_dir = root.join("bin");
        fs::create_dir_all(&bin_dir).unwrap();
        let bin = bin_dir.join("winetricks");
        fs::write(&bin, "#!/bin/sh\necho ok\n").unwrap();
        fs::write(root.join(".winetricks-version"), "20250102\n").unwrap();

        assert!(winetricks_available(&paths));
        assert_eq!(
            winetricks_command_path(&paths),
            format!("\"{}\"", bin.display())
        );
        let status = winetricks_status(&paths);
        assert!(status.installed);
        assert_eq!(status.version.as_deref(), Some("20250102"));
        assert_eq!(
            status.binary_path.as_deref(),
            Some(bin.to_string_lossy().as_ref())
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn parses_aria2c_version_output() {
        assert_eq!(
            parse_aria2c_version("aria2 version 1.37.0\nCopyright (C) 2006, 2019 Tatsuhiro Tsujikawa\n"),
            Some("1.37.0".to_string())
        );
        assert_eq!(parse_aria2c_version(""), None);
    }

    #[test]
    fn aria2c_status_detects_sandboxed_binary() {
        let root = std::env::temp_dir().join(format!(
            "mooncellarhub-aria2c-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        let paths = HubPaths::with_root(&root);

        let bin_dir = root.join("bin");
        fs::create_dir_all(&bin_dir).unwrap();
        let bin = bin_dir.join("aria2c");
        fs::write(&bin, "#!/bin/sh\necho 'aria2 version 1.37.0'\n").unwrap();
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();

        assert!(aria2c_available(&paths));
        let status = aria2c_status(&paths);
        assert!(status.installed);
        assert_eq!(status.version.as_deref(), Some("1.37.0"));
        assert_eq!(
            status.binary_path.as_deref(),
            Some(bin.to_string_lossy().as_ref())
        );

        let _ = fs::remove_dir_all(&root);
    }
}
