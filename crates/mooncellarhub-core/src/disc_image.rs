//! PC disc image helpers (`.mdf`, `.iso`, `.bin`/`.cue`, `.nrg`, `.img`)
//! and Crack/NoCD post-install utilities.
//!
//! SteamOS and many Linux distros do not ship `mdf2iso`, `iat`, or `cdemu` by
//! default, so raw sector stripping (Mode1/2352, Mode2/2352, 2448-byte
//! subchannel MDF, 2336-byte Mode2, and Nero NRG) is implemented directly in
//! Rust with zero external dependencies. Extraction uses `7z` or `bsdtar`.

use crate::shell;
use crate::Reporter;
use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use walkdir::WalkDir;

const ISO_SECTOR_SIZE: usize = 2048;
const PVD_SECTOR: u64 = 16;
const ISO9660_MAGIC: &[u8; 7] = b"\x01CD001\x01";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IsoGeometry {
    pub header_skip: u64,
    pub sector_size: usize,
    pub data_offset: usize,
    /// Logical 2048-byte sector count from the ISO 9660 Primary Volume Descriptor, if valid.
    pub volume_sectors: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscImageInfo {
    pub path: String,
    pub name: String,
    pub relative_path: String,
    pub ext: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CrackDirInfo {
    pub path: String,
    pub relative_path: String,
    pub files: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscReleaseInspection {
    pub disc_images: Vec<DiscImageInfo>,
    pub crack_dirs: Vec<CrackDirInfo>,
    pub crack_executables: Vec<String>,
    pub has_non_crack_exe: bool,
    pub needs_disc_install: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreparedDiscInstaller {
    pub iso_path: String,
    pub extract_dir: String,
    pub installer_candidates: Vec<String>,
    pub prefix_exes_before: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyCrackResult {
    pub copied_files: Vec<String>,
    pub backed_up_files: Vec<String>,
    pub target_dir: String,
}

/// Returns `true` if a path component looks like a Crack / NoCD / NoDVD folder.
pub fn is_crack_dir_name(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    const EXACT: &[&str] = &[
        "crack",
        "cracks",
        "nocd",
        "no-cd",
        "no_cd",
        "nodvd",
        "no-dvd",
        "no_dvd",
        "nodrm",
        "tabletka",
        "таблетка",
        "кряк",
        "лекарство",
        "crackfix",
        "codex",
        "skidrow",
        "hoodlum",
        "razor1911",
        "reloaded",
        "plaza",
        "rune",
        "tenoke",
        "fairlight",
        "flt",
        "goldberg",
        "empress",
        "fitgirl-crack",
    ];
    if EXACT.contains(&lower.as_str()) {
        return true;
    }
    // Also match compound folder names like "Crack_NoCD", "NoCD Patch", "Crack (v1.2)"
    for token in lower.split(|c: char| !c.is_alphanumeric()) {
        if matches!(
            token,
            "crack" | "nocd" | "nodvd" | "tabletka" | "таблетка" | "кряк" | "crackfix"
        ) {
            return true;
        }
    }
    false
}

/// Returns `true` if any parent directory of `rel_path` is a crack folder.
pub fn is_inside_crack_dir(rel_path: &Path) -> bool {
    rel_path
        .parent()
        .map(|p| {
            p.components().any(|c| {
                c.as_os_str()
                    .to_str()
                    .map(is_crack_dir_name)
                    .unwrap_or(false)
            })
        })
        .unwrap_or(false)
}

/// Detects the ISO 9660 sector geometry of a disc image (`.iso`, `.mdf`, `.bin`, `.img`, `.nrg`).
pub fn detect_iso_geometry(path: &Path) -> Result<IsoGeometry> {
    let mut file =
        File::open(path).with_context(|| format!("failed to open disc image {}", path.display()))?;
    let file_len = file.metadata()?.len();

    // Known (header_skip, sector_size, data_offset) layouts.
    const CANDIDATES: &[(u64, usize, usize)] = &[
        (0, 2048, 0),        // Standard ISO 9660 / Mode1-2048 MDF
        (0, 2352, 16),       // RAW Mode1/2352 (MDF / BIN / IMG)
        (0, 2352, 24),       // RAW Mode2/2352 XA Form 1 (MDF / BIN / IMG)
        (0, 2448, 16),       // Alcohol 120% MDF Mode1/2352 + 96 subchannel
        (0, 2448, 24),       // Alcohol 120% MDF Mode2/2352 + 96 subchannel
        (0, 2336, 8),        // Mode2/2336
        (307_200, 2048, 0),  // Nero NRG DAO (150-sector header)
        (307_200, 2352, 16), // Nero NRG RAW Mode1
        (307_200, 2352, 24), // Nero NRG RAW Mode2
    ];

    let mut pvd_buf = [0u8; 96];
    for &(header_skip, sector_size, data_offset) in CANDIDATES {
        let pos = header_skip + PVD_SECTOR * (sector_size as u64) + (data_offset as u64);
        if pos + (pvd_buf.len() as u64) > file_len {
            continue;
        }
        file.seek(SeekFrom::Start(pos))?;
        if file.read_exact(&mut pvd_buf).is_ok() && &pvd_buf[..7] == ISO9660_MAGIC {
            let vol_sectors = parse_pvd_volume_sectors(&pvd_buf, file_len, header_skip, sector_size);
            return Ok(IsoGeometry {
                header_skip,
                sector_size,
                data_offset,
                volume_sectors: vol_sectors,
            });
        }
    }

    // Fallback: scan the first 512 KiB for `\x01CD001\x01` in case of a non-standard header offset.
    let scan_len = file_len.min(512 * 1024) as usize;
    let mut head = vec![0u8; scan_len];
    file.seek(SeekFrom::Start(0))?;
    file.read_exact(&mut head)?;
    if let Some(idx) = head.windows(ISO9660_MAGIC.len()).position(|w| w == ISO9660_MAGIC) {
        for &(sector_size, data_offset) in &[
            (2048usize, 0usize),
            (2352, 16),
            (2352, 24),
            (2448, 16),
            (2448, 24),
            (2336, 8),
        ] {
            let expected = (PVD_SECTOR as usize) * sector_size + data_offset;
            if idx >= expected {
                let header_skip = (idx - expected) as u64;
                let vol_sectors = if idx + 84 <= head.len() {
                    parse_pvd_volume_sectors(&head[idx..idx + 84], file_len, header_skip, sector_size)
                } else {
                    None
                };
                return Ok(IsoGeometry {
                    header_skip,
                    sector_size,
                    data_offset,
                    volume_sectors: vol_sectors,
                });
            }
        }
    }

    bail!(
        "Could not detect ISO 9660 filesystem inside {} (unsupported disc image format or UDF-only raw image)",
        path.display()
    );
}

fn parse_pvd_volume_sectors(
    pvd_prefix: &[u8],
    file_len: u64,
    header_skip: u64,
    sector_size: usize,
) -> Option<u64> {
    if pvd_prefix.len() < 84 {
        return None;
    }
    let le = u32::from_le_bytes([pvd_prefix[80], pvd_prefix[81], pvd_prefix[82], pvd_prefix[83]]) as u64;
    let max_sectors = file_len.saturating_sub(header_skip) / (sector_size as u64);
    if le >= 16 && le <= max_sectors {
        Some(le)
    } else {
        None
    }
}

/// Converts a raw disc image (`.mdf`, `.bin`, `.img`, `.nrg`) into a standard
/// 2048-byte `.iso` file at `dest_iso`.
///
/// If the input is already a standard 2048-byte `.iso`, returns `src` directly
/// without copying.
pub fn convert_disc_image_to_iso(
    src: &Path,
    dest_iso: &Path,
    reporter: &dyn Reporter,
) -> Result<PathBuf> {
    let ext = src
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();

    let geom = match detect_iso_geometry(src) {
        Ok(g) => g,
        Err(err) => {
            // Standard `.iso` files might be UDF-only (no `CD001` PVD) — `7z` handles them directly.
            if ext == "iso" {
                return Ok(src.to_path_buf());
            }
            return Err(err);
        }
    };

    // Already a plain 2048-byte ISO 9660 file.
    if geom.header_skip == 0 && geom.sector_size == ISO_SECTOR_SIZE && geom.data_offset == 0 {
        if ext == "iso" {
            return Ok(src.to_path_buf());
        }
        // For a 2048-byte `.mdf`/`.img`, a symlink (or copy on filesystems without symlinks)
        // gives `7z`/`bsdtar` an `.iso` path instantly without duplicating gigabytes.
        if let Some(parent) = dest_iso.parent() {
            fs::create_dir_all(parent)?;
        }
        if dest_iso.exists() || dest_iso.symlink_metadata().is_ok() {
            let _ = fs::remove_file(dest_iso);
        }
        #[cfg(unix)]
        {
            if std::os::unix::fs::symlink(src, dest_iso).is_ok() {
                reporter.log(&format!(
                    "Disc image is already 2048-byte ISO 9660; linked {}",
                    dest_iso.display()
                ));
                return Ok(dest_iso.to_path_buf());
            }
        }
    }

    if let Some(parent) = dest_iso.parent() {
        fs::create_dir_all(parent)?;
    }

    let mut input = BufReader::with_capacity(
        geom.sector_size * 256,
        File::open(src).with_context(|| format!("failed to open {}", src.display()))?,
    );
    let file_len = input.get_ref().metadata()?.len();
    let total_file_sectors = file_len.saturating_sub(geom.header_skip) / (geom.sector_size as u64);
    let total_sectors = geom
        .volume_sectors
        .unwrap_or(total_file_sectors)
        .min(total_file_sectors);

    if total_sectors == 0 {
        bail!("Disc image {} contains no readable sectors", src.display());
    }

    let tmp_iso = dest_iso.with_extension("iso.part");
    let mut output = BufWriter::with_capacity(
        ISO_SECTOR_SIZE * 256,
        File::create(&tmp_iso).with_context(|| format!("failed to create {}", tmp_iso.display()))?,
    );

    input.seek(SeekFrom::Start(geom.header_skip))?;
    reporter.log(&format!(
        "Converting {} ({} B/sector, offset {}, {} sectors) -> {}",
        src.display(),
        geom.sector_size,
        geom.data_offset,
        total_sectors,
        dest_iso.display()
    ));

    const BATCH_SECTORS: usize = 256;
    let mut read_buf = vec![0u8; geom.sector_size * BATCH_SECTORS];
    let mut done_sectors: u64 = 0;
    let mut last_pct: u64 = 0;

    while done_sectors < total_sectors {
        let count = ((total_sectors - done_sectors) as usize).min(BATCH_SECTORS);
        let bytes_to_read = count * geom.sector_size;
        input.read_exact(&mut read_buf[..bytes_to_read])?;

        for i in 0..count {
            let base = i * geom.sector_size + geom.data_offset;
            output.write_all(&read_buf[base..base + ISO_SECTOR_SIZE])?;
        }

        done_sectors += count as u64;
        let pct = (done_sectors * 100) / total_sectors;
        if pct >= last_pct + 5 || done_sectors == total_sectors {
            last_pct = pct;
            reporter.progress(
                (done_sectors as f32 / total_sectors as f32) * 0.5,
                &format!("Converting disc image to ISO ({pct}%)..."),
            );
        }
    }

    output.flush()?;
    drop(output);
    fs::rename(&tmp_iso, dest_iso)?;
    Ok(dest_iso.to_path_buf())
}

fn has_host_bin(name: &str) -> bool {
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let cand = dir.join(name);
            if cand.is_file() {
                return true;
            }
        }
    }
    false
}

/// Extracts an `.iso` file into `dest_dir` using `7z` (preferred) or `bsdtar`.
pub fn extract_iso(iso_path: &Path, dest_dir: &Path, reporter: &dyn Reporter) -> Result<()> {
    fs::create_dir_all(dest_dir)
        .with_context(|| format!("failed to create {}", dest_dir.display()))?;

    let (program, args): (&str, Vec<String>) = if has_host_bin("7z") {
        (
            "7z",
            vec![
                "x".into(),
                "-y".into(),
                format!("-o{}", dest_dir.display()),
                iso_path.to_string_lossy().into_owned(),
            ],
        )
    } else if has_host_bin("7zz") {
        (
            "7zz",
            vec![
                "x".into(),
                "-y".into(),
                format!("-o{}", dest_dir.display()),
                iso_path.to_string_lossy().into_owned(),
            ],
        )
    } else if has_host_bin("bsdtar") {
        (
            "bsdtar",
            vec![
                "-xf".into(),
                iso_path.to_string_lossy().into_owned(),
                "-C".into(),
                dest_dir.to_string_lossy().into_owned(),
            ],
        )
    } else {
        bail!("Neither 7z nor bsdtar was found in PATH to extract ISO image");
    };

    reporter.progress(0.6, &format!("Extracting ISO with {program}..."));
    reporter.log(&format!("Running {program} to unpack {}", iso_path.display()));

    let mut cmd = Command::new(program);
    cmd.args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    shell::clean_host_command(&mut cmd);
    let out = cmd
        .output()
        .with_context(|| format!("failed to spawn {program}"))?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let stdout = String::from_utf8_lossy(&out.stdout);
        let detail = if !stderr.trim().is_empty() {
            stderr.trim().to_string()
        } else {
            stdout.trim().to_string()
        };
        bail!("{program} failed to extract {}: {}", iso_path.display(), detail);
    }

    // Ensure extracted files are user-writable/readable (ISO files often have mode 0444/0555).
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for entry in WalkDir::new(dest_dir)
            .max_depth(16)
            .into_iter()
            .filter_map(Result::ok)
        {
            if let Ok(meta) = entry.metadata() {
                let mode = meta.permissions().mode();
                let desired = if meta.is_dir() {
                    mode | 0o700
                } else {
                    mode | 0o600
                };
                if desired != mode {
                    let _ = fs::set_permissions(entry.path(), fs::Permissions::from_mode(desired));
                }
            }
        }
    }

    reporter.progress(1.0, "Disc image extracted");
    Ok(())
}

/// Scans a downloaded/game directory for PC disc images (`.mdf`, `.iso`, `.bin`, `.nrg`, `.img`)
/// and Crack/NoCD folders.
pub fn inspect_release_dir(dir: &Path) -> DiscReleaseInspection {
    let mut disc_images = Vec::new();
    let mut crack_dirs = Vec::new();
    let mut crack_executables = Vec::new();
    let mut has_non_crack_exe = false;

    if !dir.is_dir() {
        return DiscReleaseInspection {
            disc_images,
            crack_dirs,
            crack_executables,
            has_non_crack_exe,
            needs_disc_install: false,
        };
    }

    let mut seen_crack_dirs = BTreeSet::new();

    for entry in WalkDir::new(dir)
        .max_depth(5)
        .into_iter()
        .filter_map(Result::ok)
    {
        let path = entry.path();
        if path == dir {
            continue;
        }
        let rel = path.strip_prefix(dir).unwrap_or(path);
        // Skip our own extraction cache folder.
        if rel.components().any(|c| {
            c.as_os_str()
                .to_str()
                .map(|s| s == ".mch-disc" || s == ".git" || s == "__MACOSX")
                .unwrap_or(false)
        }) {
            continue;
        }

        if entry.file_type().is_dir() {
            if let Some(name) = path.file_name().and_then(|s| s.to_str()) {
                if is_crack_dir_name(name) && seen_crack_dirs.insert(path.to_path_buf()) {
                    let files = collect_relative_files(path, 3);
                    if !files.is_empty() {
                        crack_dirs.push(CrackDirInfo {
                            path: path.to_string_lossy().into_owned(),
                            relative_path: rel.to_string_lossy().into_owned(),
                            files,
                        });
                    }
                }
            }
            continue;
        }

        if !entry.file_type().is_file() {
            continue;
        }

        let name = entry.file_name().to_string_lossy().into_owned();
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);

        if ext == "exe" {
            if is_inside_crack_dir(rel) {
                crack_executables.push(path.to_string_lossy().into_owned());
            } else {
                has_non_crack_exe = true;
            }
            continue;
        }

        let is_disc = match ext.as_str() {
            "mdf" | "iso" | "nrg" => size_bytes >= 64 * 1024,
            "bin" => {
                let has_cue = path.with_extension("cue").is_file()
                    || path.with_extension("CUE").is_file();
                has_cue || (size_bytes >= 10 * 1024 * 1024 && detect_iso_geometry(path).is_ok())
            }
            "img" => {
                let has_ccd = path.with_extension("ccd").is_file()
                    || path.with_extension("CCD").is_file();
                has_ccd || (size_bytes >= 10 * 1024 * 1024 && detect_iso_geometry(path).is_ok())
            }
            _ => false,
        };

        if is_disc {
            disc_images.push(DiscImageInfo {
                path: path.to_string_lossy().into_owned(),
                name,
                relative_path: rel.to_string_lossy().into_owned(),
                ext,
                size_bytes,
            });
        }
    }

    disc_images.sort_by(|a, b| {
        a.relative_path
            .to_lowercase()
            .cmp(&b.relative_path.to_lowercase())
    });
    crack_dirs.sort_by(|a, b| {
        a.relative_path
            .to_lowercase()
            .cmp(&b.relative_path.to_lowercase())
    });

    let needs_disc_install = !disc_images.is_empty() && !has_non_crack_exe;

    DiscReleaseInspection {
        disc_images,
        crack_dirs,
        crack_executables,
        has_non_crack_exe,
        needs_disc_install,
    }
}

fn collect_relative_files(dir: &Path, max_depth: usize) -> Vec<String> {
    let mut out = Vec::new();
    for entry in WalkDir::new(dir)
        .max_depth(max_depth)
        .into_iter()
        .filter_map(Result::ok)
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let rel = entry.path().strip_prefix(dir).unwrap_or(entry.path());
        out.push(rel.to_string_lossy().into_owned());
    }
    out.sort();
    out
}

/// Finds and ranks installer executables (`setup.exe`, `install.exe`, `autorun.exe`, `.msi`, etc.)
/// inside an unpacked disc directory.
pub fn find_disc_installers(extract_dir: &Path) -> Vec<String> {
    let mut scored: Vec<(i32, String)> = Vec::new();
    for entry in WalkDir::new(extract_dir)
        .max_depth(4)
        .into_iter()
        .filter_map(Result::ok)
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let lower = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if !lower.ends_with(".exe") && !lower.ends_with(".msi") {
            continue;
        }
        let mut score = 40 - (entry.depth() as i32) * 10;
        if lower == "setup.exe" {
            score += 100;
        } else if lower == "install.exe" || lower == "installer.exe" {
            score += 90;
        } else if lower == "autorun.exe" || lower == "start.exe" {
            score += 75;
        } else if lower.contains("setup") || lower.contains("install") {
            score += 60;
        } else if lower.ends_with(".msi") {
            score += 55;
        }

        let rel_lower = path
            .strip_prefix(extract_dir)
            .unwrap_or(path)
            .to_string_lossy()
            .to_ascii_lowercase();
        for noise in [
            "directx",
            "dxsetup",
            "vcredist",
            "redist",
            "dotnet",
            "acrobat",
            "adobe",
            "quicktime",
            "unins",
            "uninstall",
            "gamespy",
            "adobe",
            "physx",
            "openal",
            "support",
        ] {
            if rel_lower.contains(noise) {
                score -= 70;
            }
        }
        scored.push((score, path.to_string_lossy().into_owned()));
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    scored.into_iter().take(15).map(|(_, p)| p).collect()
}

/// Resolves the `drive_c` directory of a Wine, Proton, or UMU prefix.
pub fn resolve_prefix_drive_c(prefix: &Path) -> Option<PathBuf> {
    let pfx_c = prefix.join("pfx").join("drive_c");
    if pfx_c.is_dir() {
        return Some(pfx_c);
    }
    let direct_c = prefix.join("drive_c");
    if direct_c.is_dir() {
        return Some(direct_c);
    }
    None
}

/// Links the extracted disc directory as a virtual CD-ROM drive (`d:` or first free letter)
/// inside the prefix's `dosdevices` so installers expecting a drive letter work cleanly.
pub fn link_disc_in_prefix_dosdevices(prefix: &Path, extract_dir: &Path) -> Option<char> {
    #[cfg(unix)]
    {
        let dosdevices = if prefix.join("pfx").join("dosdevices").is_dir() {
            prefix.join("pfx").join("dosdevices")
        } else if prefix.join("dosdevices").is_dir() {
            prefix.join("dosdevices")
        } else {
            return None;
        };
        for letter in ['d', 'e', 'f', 'g', 'h'] {
            let link_path = dosdevices.join(format!("{letter}:"));
            if let Ok(meta) = link_path.symlink_metadata() {
                if meta.file_type().is_symlink() {
                    if let Ok(target) = fs::read_link(&link_path) {
                        if target.to_string_lossy().contains(".mch-disc") || !target.exists() {
                            let _ = fs::remove_file(&link_path);
                        } else {
                            continue;
                        }
                    }
                } else {
                    continue;
                }
            }
            if std::os::unix::fs::symlink(extract_dir, &link_path).is_ok() {
                return Some(letter);
            }
        }
        None
    }
    #[cfg(not(unix))]
    {
        let _ = (prefix, extract_dir);
        None
    }
}

/// Scans `drive_c` inside `prefix` for installed game `.exe` files (excluding Windows system dirs).
pub fn scan_prefix_executables(prefix: &Path) -> Vec<String> {
    let Some(drive_c) = resolve_prefix_drive_c(prefix) else {
        return Vec::new();
    };

    let mut scored: Vec<(i32, String)> = Vec::new();
    let skip_top: &[&str] = &["windows", "programdata", "users", "$recycle.bin"];

    let Ok(rd) = fs::read_dir(&drive_c) else {
        return Vec::new();
    };
    for top in rd.flatten() {
        let top_path = top.path();
        if !top_path.is_dir() {
            continue;
        }
        let top_lower = top.file_name().to_string_lossy().to_ascii_lowercase();
        if skip_top.contains(&top_lower.as_str()) {
            continue;
        }
        for entry in WalkDir::new(&top_path)
            .max_depth(5)
            .into_iter()
            .filter_map(Result::ok)
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let lower = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if !lower.ends_with(".exe") {
                continue;
            }
            let path = entry.path();
            let rel_lower = path
                .strip_prefix(&drive_c)
                .unwrap_or(path)
                .to_string_lossy()
                .to_ascii_lowercase();

            if rel_lower.contains("common files/")
                || rel_lower.contains("internet explorer/")
                || rel_lower.contains("windows media player/")
                || rel_lower.contains("windows nt/")
            {
                continue;
            }

            let mut score = 60 - (entry.depth() as i32) * 5;
            for noise in [
                "unins",
                "uninstall",
                "setup",
                "install",
                "dxsetup",
                "vcredist",
                "redist",
                "dotnet",
                "crash",
                "updater",
                "config",
                "register",
                "readme",
            ] {
                if lower.contains(noise) {
                    score -= 40;
                }
            }
            scored.push((score, path.to_string_lossy().into_owned()));
        }
    }

    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    scored.into_iter().take(40).map(|(_, p)| p).collect()
}

/// Returns newly installed `.exe` files in `prefix` compared to a `before` snapshot,
/// followed by other candidates if `before` is empty.
pub fn diff_prefix_executables(prefix: &Path, before: &[String]) -> Vec<String> {
    let current = scan_prefix_executables(prefix);
    if before.is_empty() {
        return current;
    }
    let before_set: BTreeSet<&str> = before.iter().map(String::as_str).collect();
    let mut newly_added: Vec<String> = current
        .iter()
        .filter(|p| !before_set.contains(p.as_str()))
        .cloned()
        .collect();
    if newly_added.is_empty() {
        return current;
    }
    for p in current {
        if !newly_added.contains(&p) {
            newly_added.push(p);
        }
    }
    newly_added
}

/// Copies all files from `crack_dir` into `target` (if `target` is a file, copies into its parent dir),
/// creating a `.mch.bak` backup of any overwritten file (unless a backup already exists).
pub fn apply_crack_dir(crack_dir: &Path, target: &Path) -> Result<ApplyCrackResult> {
    if !crack_dir.is_dir() {
        bail!("Crack directory does not exist: {}", crack_dir.display());
    }
    let target_dir = if target.is_file() {
        target
            .parent()
            .ok_or_else(|| anyhow!("Target file has no parent directory: {}", target.display()))?
            .to_path_buf()
    } else if target.is_dir() {
        target.to_path_buf()
    } else {
        bail!("Target game directory does not exist: {}", target.display());
    };

    let mut copied_files = Vec::new();
    let mut backed_up_files = Vec::new();

    for entry in WalkDir::new(crack_dir)
        .max_depth(5)
        .into_iter()
        .filter_map(Result::ok)
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let src_file = entry.path();
        let rel = src_file.strip_prefix(crack_dir).unwrap_or(src_file);
        let dest_file = target_dir.join(rel);

        if let Some(parent) = dest_file.parent() {
            fs::create_dir_all(parent)?;
        }

        if dest_file.is_file() {
            let bak_path = PathBuf::from(format!("{}.mch.bak", dest_file.display()));
            if !bak_path.exists() {
                fs::copy(&dest_file, &bak_path).with_context(|| {
                    format!(
                        "failed to back up {} to {}",
                        dest_file.display(),
                        bak_path.display()
                    )
                })?;
                backed_up_files.push(rel.to_string_lossy().into_owned());
            }
        }

        fs::copy(src_file, &dest_file).with_context(|| {
            format!(
                "failed to copy {} to {}",
                src_file.display(),
                dest_file.display()
            )
        })?;
        copied_files.push(rel.to_string_lossy().into_owned());
    }

    Ok(ApplyCrackResult {
        copied_files,
        backed_up_files,
        target_dir: target_dir.to_string_lossy().into_owned(),
    })
}

/// Prepares a disc image for installation: converts `.mdf`/`.bin`/`.nrg`/`.img` to `.iso`
/// inside `<disc_dir>/.mch-disc/`, unpacks it with `7z`/`bsdtar`, optionally links it in the
/// prefix's `dosdevices`, and snapshots prefix `.exe` files before install.
pub fn prepare_disc_installer(
    disc_path: &Path,
    prefix: Option<&Path>,
    reporter: &dyn Reporter,
) -> Result<PreparedDiscInstaller> {
    if !disc_path.is_file() {
        bail!("Disc image not found: {}", disc_path.display());
    }
    let parent = disc_path
        .parent()
        .ok_or_else(|| anyhow!("Disc image has no parent directory"))?;
    let stem = disc_path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("disc");
    let safe_stem: String = stem
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();

    let cache_root = parent.join(".mch-disc");
    let dest_iso = cache_root.join(format!("{safe_stem}.iso"));
    let extract_dir = cache_root.join(&safe_stem);

    let iso_path = convert_disc_image_to_iso(disc_path, &dest_iso, reporter)?;

    // Reuse previously extracted directory if it already has files; otherwise extract fresh.
    let already_extracted = extract_dir.is_dir()
        && fs::read_dir(&extract_dir)
            .ok()
            .and_then(|mut rd| rd.next())
            .is_some();
    if !already_extracted {
        extract_iso(&iso_path, &extract_dir, reporter)?;
    } else {
        reporter.log(&format!(
            "Reusing previously unpacked disc at {}",
            extract_dir.display()
        ));
    }

    if let Some(pfx) = prefix {
        if let Some(drive) = link_disc_in_prefix_dosdevices(pfx, &extract_dir) {
            reporter.log(&format!(
                "Mapped unpacked disc to virtual drive {}:",
                drive.to_ascii_uppercase()
            ));
        }
    }

    let installer_candidates = find_disc_installers(&extract_dir);
    let prefix_exes_before = prefix
        .map(scan_prefix_executables)
        .unwrap_or_default();

    Ok(PreparedDiscInstaller {
        iso_path: iso_path.to_string_lossy().into_owned(),
        extract_dir: extract_dir.to_string_lossy().into_owned(),
        installer_candidates,
        prefix_exes_before,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SilentReporter;

    fn make_synthetic_disc(
        sector_size: usize,
        data_offset: usize,
        iso_sectors: usize,
        trailing_audio_sectors: usize,
    ) -> Vec<u8> {
        let total = iso_sectors + trailing_audio_sectors;
        let mut raw = vec![0u8; total * sector_size];
        // Write ISO 9660 Primary Volume Descriptor in logical sector 16.
        let pvd_base = 16 * sector_size + data_offset;
        raw[pvd_base..pvd_base + 7].copy_from_slice(ISO9660_MAGIC);
        let vol_bytes = (iso_sectors as u32).to_le_bytes();
        raw[pvd_base + 80..pvd_base + 84].copy_from_slice(&vol_bytes);
        // Put a distinctive marker in sector 17 so we can verify payload integrity.
        let s17_base = 17 * sector_size + data_offset;
        raw[s17_base..s17_base + 8].copy_from_slice(b"MCH_TEST");
        raw
    }

    #[test]
    fn detects_and_converts_mode1_2352_and_2448_mdf_with_audio_truncation() {
        let root = std::env::temp_dir().join(format!("mch-disc-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();

        for (name, sector_size, data_offset) in [
            ("mode1_2352.mdf", 2352usize, 16usize),
            ("mode1_2448.mdf", 2448usize, 16usize),
            ("mode2_2352.bin", 2352usize, 24usize),
        ] {
            let src = root.join(name);
            let dst = root.join(format!("{name}.iso"));
            let data = make_synthetic_disc(sector_size, data_offset, 20, 5);
            fs::write(&src, &data).unwrap();

            let geom = detect_iso_geometry(&src).unwrap();
            assert_eq!(geom.sector_size, sector_size);
            assert_eq!(geom.data_offset, data_offset);
            assert_eq!(geom.volume_sectors, Some(20));

            let out_iso = convert_disc_image_to_iso(&src, &dst, &SilentReporter).unwrap();
            let converted = fs::read(&out_iso).unwrap();
            assert_eq!(converted.len(), 20 * ISO_SECTOR_SIZE);
            assert_eq!(&converted[16 * 2048..16 * 2048 + 7], ISO9660_MAGIC);
            assert_eq!(&converted[17 * 2048..17 * 2048 + 8], b"MCH_TEST");
        }

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn inspects_mdf_plus_crack_directory() {
        let root = std::env::temp_dir().join(format!("mch-inspect-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("Crack")).unwrap();
        fs::write(root.join("Game.mdf"), vec![0u8; 128 * 1024]).unwrap();
        fs::write(root.join("Game.mds"), b"mds").unwrap();
        fs::write(root.join("Crack/Game.exe"), b"MZ").unwrap();

        let info = inspect_release_dir(&root);
        assert_eq!(info.disc_images.len(), 1);
        assert_eq!(info.disc_images[0].ext, "mdf");
        assert_eq!(info.crack_dirs.len(), 1);
        assert_eq!(info.crack_executables.len(), 1);
        assert!(!info.has_non_crack_exe);
        assert!(info.needs_disc_install);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn apply_crack_copies_files_and_preserves_original_backup() {
        let root = std::env::temp_dir().join(format!("mch-crack-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let crack = root.join("Crack");
        let game = root.join("InstalledGame");
        fs::create_dir_all(&crack).unwrap();
        fs::create_dir_all(&game).unwrap();

        fs::write(game.join("Game.exe"), b"ORIGINAL").unwrap();
        fs::write(crack.join("Game.exe"), b"CRACKED_V1").unwrap();
        fs::write(crack.join("nocd.dll"), b"DLL").unwrap();

        let res1 = apply_crack_dir(&crack, &game.join("Game.exe")).unwrap();
        assert_eq!(res1.copied_files.len(), 2);
        assert_eq!(res1.backed_up_files, vec!["Game.exe"]);
        assert_eq!(fs::read(game.join("Game.exe")).unwrap(), b"CRACKED_V1");
        assert_eq!(fs::read(game.join("Game.exe.mch.bak")).unwrap(), b"ORIGINAL");
        assert_eq!(fs::read(game.join("nocd.dll")).unwrap(), b"DLL");

        // Second apply should NOT overwrite the original `.mch.bak`.
        fs::write(crack.join("Game.exe"), b"CRACKED_V2").unwrap();
        let res2 = apply_crack_dir(&crack, &game).unwrap();
        assert!(!res2.backed_up_files.iter().any(|f| f == "Game.exe"));
        assert_eq!(fs::read(game.join("Game.exe")).unwrap(), b"CRACKED_V2");
        assert_eq!(fs::read(game.join("Game.exe.mch.bak")).unwrap(), b"ORIGINAL");

        let _ = fs::remove_dir_all(&root);
    }
}
