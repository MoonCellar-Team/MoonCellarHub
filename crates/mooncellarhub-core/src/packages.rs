//! Package management: git builds (DXVK, vkd3d-proton, mf-install) and
//! release archives (DXVK binaries, GE-Proton, GE-Wine, Luxtorpeda).

use crate::http;
use crate::model::{GitPackage, PackagesFile, ReleaseAsset, ReleasePackage};
use crate::paths::HubPaths;
use crate::shell::{self, Output};
use crate::Reporter;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LuxtorpedaStatus {
    pub installed: bool,
    pub path: Option<String>,
    pub compatibility_dir: String,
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

fn package_dir_name(url: &str) -> String {
    url.rsplit('/')
        .next()
        .unwrap_or(url)
        .trim_end_matches(".git")
        .to_string()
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
        let _ = shell::run(&format!(
            "cd \"{}\" && git submodule--helper update --recursive",
            dir_str
        ));
        let pull = shell::run(&format!(
            "cd \"{}\" && git pull \"{}\"",
            dir_str, package.url
        ));
        if !pull.ok() {
            bail!("git pull failed: {}", pull.error_line());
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

    if package.flags.iter().any(|flag| flag == "install") {
        install_release_folders(paths, name, package, &package_path)
            .with_context(|| format!("installing {}", name))?;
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
    }
    reporter.progress(1.0, &format!("{} installed", name));
    Ok(())
}

fn install_release_folders(
    paths: &HubPaths,
    name: &str,
    package: &ReleasePackage,
    package_path: &Path,
) -> Result<()> {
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
    Ok(())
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
                return LuxtorpedaStatus {
                    installed: true,
                    path: Some(path.to_string_lossy().into_owned()),
                    compatibility_dir,
                };
            }
        }
    }
    LuxtorpedaStatus {
        installed: false,
        path: None,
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

/// GE-Wine installs into `Packages/GE-Wine`, so the runner list needs the
/// path after the release has been unpacked.
pub fn ge_wine_runner(paths: &HubPaths) -> PathBuf {
    paths.packages().join("GE-Wine/bin/wine")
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
}
