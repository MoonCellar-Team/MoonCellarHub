//! Steam Non-Steam shortcut integration (`shortcuts.vdf` + `config/grid/` artwork).
//!
//! Supports both native Steam and Flatpak Steam installations, lossless binary VDF
//! round-tripping so existing Non-Steam shortcuts are preserved, and installing all
//! five SteamGridDB artwork slots (`poster`, `banner`, `hero`, `logo`, `icon`).

use crate::launcher_ops::{self, ArtworkKind};
use crate::model::Launcher;
use crate::paths::HubPaths;
use crate::sgdb::IconFetcher;
use crate::Reporter;
use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

const STEAM_ID64_BASE: u64 = 76561197960265728;
const GRID_EXTENSIONS: [&str; 5] = ["png", "jpg", "jpeg", "webp", "ico"];
const SELF_APP_NAME: &str = "MoonCellarHub";

const BRAND_POSTER_PNG: &[u8] = include_bytes!("../../../assets/steam-grid/poster.png");
const BRAND_BANNER_PNG: &[u8] = include_bytes!("../../../assets/steam-grid/banner.png");
const BRAND_HERO_PNG: &[u8] = include_bytes!("../../../assets/steam-grid/hero.png");
const BRAND_LOGO_PNG: &[u8] = include_bytes!("../../../assets/logo-full.png");
const BRAND_ICON_PNG: &[u8] = include_bytes!("../../../assets/app-icon.png");

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SteamAccount {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub persona_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_name: Option<String>,
    pub most_recent: bool,
    pub userdata_dir: String,
    pub is_flatpak: bool,
}

impl SteamAccount {
    pub fn display_label(&self) -> String {
        if let Some(persona) = self.persona_name.as_deref().filter(|s| !s.is_empty()) {
            format!("{} ({})", persona, self.id)
        } else if let Some(acc) = self.account_name.as_deref().filter(|s| !s.is_empty()) {
            format!("{} ({})", acc, self.id)
        } else {
            self.id.clone()
        }
    }

    pub fn shortcuts_vdf_path(&self) -> PathBuf {
        PathBuf::from(&self.userdata_dir).join("config/shortcuts.vdf")
    }

    pub fn grid_dir(&self) -> PathBuf {
        PathBuf::from(&self.userdata_dir).join("config/grid")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SteamShortcutStatus {
    pub account_id: String,
    pub app_id: u32,
    pub present: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddToSteamOptions {
    #[serde(default)]
    pub account_id: Option<String>,
    #[serde(default = "default_true")]
    pub download_sgdb: bool,
    #[serde(default)]
    pub overwrite_artwork: bool,
    #[serde(default)]
    pub sgdb_game_id: Option<u64>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AddToSteamResult {
    pub account_id: String,
    pub account_label: String,
    pub app_id: u32,
    pub updated_existing: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sgdb_game_id: Option<u64>,
    pub installed_artworks: Vec<ArtworkKind>,
    pub downloaded_artworks: Vec<ArtworkKind>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddAllToSteamOptions {
    #[serde(default)]
    pub account_id: Option<String>,
    #[serde(default = "default_true")]
    pub download_sgdb: bool,
    #[serde(default)]
    pub overwrite_artwork: bool,
    #[serde(default = "default_true")]
    pub skip_steam_launchers: bool,
}

impl Default for AddAllToSteamOptions {
    fn default() -> Self {
        Self {
            account_id: None,
            download_sgdb: true,
            overwrite_artwork: false,
            skip_steam_launchers: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AddAllToSteamResult {
    pub account_id: String,
    pub account_label: String,
    pub added: usize,
    pub updated: usize,
    pub skipped: usize,
    pub artworks_installed: usize,
    pub failed: Vec<String>,
    #[serde(skip)]
    pub updated_sgdb_ids: Vec<(String, u64)>,
}

/// Computes the Steam Non-Steam shortcut AppID (unsigned 32-bit) used for both
/// `shortcuts.vdf` (`appid`) and `config/grid/<appid>*` artwork filenames.
pub fn shortcut_app_id(exe: &str, app_name: &str) -> u32 {
    let mut input = Vec::with_capacity(exe.len() + app_name.len());
    input.extend_from_slice(exe.as_bytes());
    input.extend_from_slice(app_name.as_bytes());
    crc32_ieee(&input) | 0x8000_0000
}

fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &byte in bytes {
        crc ^= byte as u32;
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

#[derive(Debug, Clone, Default)]
struct LoginUserMeta {
    persona_name: Option<String>,
    account_name: Option<String>,
    most_recent: bool,
}

/// Parses `<steam_root>/config/loginusers.vdf` to extract account display names.
fn parse_loginusers_vdf(path: &Path) -> HashMap<String, LoginUserMeta> {
    let mut out = HashMap::new();
    let Ok(text) = fs::read_to_string(path) else {
        return out;
    };

    let mut depth = 0usize;
    let mut current_id64: Option<String> = None;
    let mut current_meta = LoginUserMeta::default();

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        if line == "{" {
            depth += 1;
            continue;
        }
        if line == "}" {
            if depth == 2 {
                if let Some(id64) = current_id64.take() {
                    if let Ok(parsed) = id64.parse::<u64>() {
                        if let Some(acc_id) = parsed.checked_sub(STEAM_ID64_BASE) {
                            out.insert(acc_id.to_string(), std::mem::take(&mut current_meta));
                        }
                    }
                }
            }
            depth = depth.saturating_sub(1);
            continue;
        }

        let tokens = extract_quoted_tokens(line);
        if depth == 1 && tokens.len() == 1 {
            current_id64 = Some(tokens[0].clone());
            current_meta = LoginUserMeta::default();
        } else if depth == 2 && tokens.len() >= 2 {
            let key = tokens[0].as_str();
            let val = tokens[1].as_str();
            if key.eq_ignore_ascii_case("PersonaName") && !val.is_empty() {
                current_meta.persona_name = Some(val.to_string());
            } else if key.eq_ignore_ascii_case("AccountName") && !val.is_empty() {
                current_meta.account_name = Some(val.to_string());
            } else if key.eq_ignore_ascii_case("MostRecent") {
                current_meta.most_recent = val == "1";
            }
        }
    }

    out
}

fn extract_quoted_tokens(line: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' {
            let mut buf = String::new();
            while let Some(ch) = chars.next() {
                if ch == '\\' {
                    if let Some(escaped) = chars.next() {
                        buf.push(escaped);
                    }
                } else if ch == '"' {
                    break;
                } else {
                    buf.push(ch);
                }
            }
            tokens.push(buf);
        }
    }
    tokens
}

/// Discovers local Steam user accounts from native and Flatpak Steam `userdata` directories.
pub fn list_steam_accounts(paths: &HubPaths) -> Vec<SteamAccount> {
    let mut accounts = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for userdata_root in paths.steam_userdata_dirs() {
        if !userdata_root.is_dir() {
            continue;
        }
        let is_flatpak = userdata_root
            .to_string_lossy()
            .contains("com.valvesoftware.Steam");
        let login_meta = userdata_root
            .parent()
            .map(|steam_root| parse_loginusers_vdf(&steam_root.join("config/loginusers.vdf")))
            .unwrap_or_default();

        let Ok(entries) = fs::read_dir(&userdata_root) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let Some(id) = entry.file_name().to_str().map(str::to_string) else {
                continue;
            };
            if id == "0" || !id.chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            let canon = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
            if !seen.insert(canon) {
                continue;
            }
            let meta = login_meta.get(&id);
            accounts.push(SteamAccount {
                id: id.clone(),
                persona_name: meta.and_then(|m| m.persona_name.clone()),
                account_name: meta.and_then(|m| m.account_name.clone()),
                most_recent: meta.map(|m| m.most_recent).unwrap_or(false),
                userdata_dir: path.to_string_lossy().into_owned(),
                is_flatpak,
            });
        }
    }

    accounts.sort_by(|a, b| {
        b.most_recent
            .cmp(&a.most_recent)
            .then_with(|| a.is_flatpak.cmp(&b.is_flatpak))
            .then_with(|| a.id.cmp(&b.id))
    });
    accounts
}

// ---------------------------------------------------------------------------
// Lossless Binary VDF parser & writer for Steam shortcuts.vdf
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum VdfValue {
    Map(Vec<(String, VdfValue)>),
    String(String),
    Int32(i32),
    Float32(f32),
    Ptr(u32),
    WString(Vec<u8>),
    Color(u32),
    Uint64(u64),
}

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn read_u8(&mut self) -> Result<u8> {
        if self.pos >= self.data.len() {
            bail!("unexpected EOF in binary VDF at offset {}", self.pos);
        }
        let b = self.data[self.pos];
        self.pos += 1;
        Ok(b)
    }

    fn read_u32_le(&mut self) -> Result<u32> {
        if self.pos + 4 > self.data.len() {
            bail!("unexpected EOF reading u32 in binary VDF at offset {}", self.pos);
        }
        let bytes: [u8; 4] = self.data[self.pos..self.pos + 4].try_into().unwrap();
        self.pos += 4;
        Ok(u32::from_le_bytes(bytes))
    }

    fn read_u64_le(&mut self) -> Result<u64> {
        if self.pos + 8 > self.data.len() {
            bail!("unexpected EOF reading u64 in binary VDF at offset {}", self.pos);
        }
        let bytes: [u8; 8] = self.data[self.pos..self.pos + 8].try_into().unwrap();
        self.pos += 8;
        Ok(u64::from_le_bytes(bytes))
    }

    fn read_cstr(&mut self) -> Result<String> {
        let start = self.pos;
        while self.pos < self.data.len() && self.data[self.pos] != 0 {
            self.pos += 1;
        }
        if self.pos >= self.data.len() {
            bail!("unterminated string in binary VDF starting at offset {}", start);
        }
        let slice = &self.data[start..self.pos];
        self.pos += 1; // skip NUL
        Ok(String::from_utf8_lossy(slice).into_owned())
    }

    fn read_wstring(&mut self) -> Result<Vec<u8>> {
        let start = self.pos;
        while self.pos + 1 < self.data.len() {
            if self.data[self.pos] == 0 && self.data[self.pos + 1] == 0 {
                let bytes = self.data[start..self.pos].to_vec();
                self.pos += 2;
                return Ok(bytes);
            }
            self.pos += 2;
        }
        bail!("unterminated wstring in binary VDF starting at offset {}", start);
    }

    fn read_map(&mut self) -> Result<Vec<(String, VdfValue)>> {
        let mut entries = Vec::new();
        while self.pos < self.data.len() {
            let tag = self.read_u8()?;
            if tag == 0x08 {
                break;
            }
            let key = self.read_cstr()?;
            let val = match tag {
                0x00 => VdfValue::Map(self.read_map()?),
                0x01 => VdfValue::String(self.read_cstr()?),
                0x02 => VdfValue::Int32(self.read_u32_le()? as i32),
                0x03 => VdfValue::Float32(f32::from_bits(self.read_u32_le()?)),
                0x04 => VdfValue::Ptr(self.read_u32_le()?),
                0x05 => VdfValue::WString(self.read_wstring()?),
                0x06 => VdfValue::Color(self.read_u32_le()?),
                0x07 => VdfValue::Uint64(self.read_u64_le()?),
                other => bail!("unsupported binary VDF type byte 0x{other:02X} for key '{key}'"),
            };
            entries.push((key, val));
        }
        Ok(entries)
    }
}

fn parse_binary_vdf(data: &[u8]) -> Result<Vec<(String, VdfValue)>> {
    if data.is_empty() {
        return Ok(Vec::new());
    }
    let mut cursor = Cursor::new(data);
    cursor.read_map()
}

fn write_map(out: &mut Vec<u8>, entries: &[(String, VdfValue)]) {
    for (key, val) in entries {
        match val {
            VdfValue::Map(children) => {
                out.push(0x00);
                out.extend_from_slice(key.as_bytes());
                out.push(0x00);
                write_map(out, children);
            }
            VdfValue::String(s) => {
                out.push(0x01);
                out.extend_from_slice(key.as_bytes());
                out.push(0x00);
                out.extend_from_slice(s.as_bytes());
                out.push(0x00);
            }
            VdfValue::Int32(n) => {
                out.push(0x02);
                out.extend_from_slice(key.as_bytes());
                out.push(0x00);
                out.extend_from_slice(&n.to_le_bytes());
            }
            VdfValue::Float32(f) => {
                out.push(0x03);
                out.extend_from_slice(key.as_bytes());
                out.push(0x00);
                out.extend_from_slice(&f.to_bits().to_le_bytes());
            }
            VdfValue::Ptr(p) => {
                out.push(0x04);
                out.extend_from_slice(key.as_bytes());
                out.push(0x00);
                out.extend_from_slice(&p.to_le_bytes());
            }
            VdfValue::WString(bytes) => {
                out.push(0x05);
                out.extend_from_slice(key.as_bytes());
                out.push(0x00);
                out.extend_from_slice(bytes);
                out.extend_from_slice(&[0x00, 0x00]);
            }
            VdfValue::Color(c) => {
                out.push(0x06);
                out.extend_from_slice(key.as_bytes());
                out.push(0x00);
                out.extend_from_slice(&c.to_le_bytes());
            }
            VdfValue::Uint64(u) => {
                out.push(0x07);
                out.extend_from_slice(key.as_bytes());
                out.push(0x00);
                out.extend_from_slice(&u.to_le_bytes());
            }
        }
    }
    out.push(0x08);
}

fn serialize_binary_vdf(entries: &[(String, VdfValue)]) -> Vec<u8> {
    let mut out = Vec::new();
    write_map(&mut out, entries);
    out
}

fn map_get_str<'a>(map: &'a [(String, VdfValue)], key: &str) -> Option<&'a str> {
    map.iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .and_then(|(_, v)| match v {
            VdfValue::String(s) => Some(s.as_str()),
            _ => None,
        })
}

fn map_get_i32(map: &[(String, VdfValue)], key: &str) -> Option<i32> {
    map.iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .and_then(|(_, v)| match v {
            VdfValue::Int32(n) => Some(*n),
            _ => None,
        })
}

fn map_has_tag(map: &[(String, VdfValue)], tag: &str) -> bool {
    map.iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("tags"))
        .and_then(|(_, v)| match v {
            VdfValue::Map(tags) => Some(tags),
            _ => None,
        })
        .map(|tags| {
            tags.iter().any(|(_, tv)| match tv {
                VdfValue::String(s) => s.eq_ignore_ascii_case(tag),
                _ => false,
            })
        })
        .unwrap_or(false)
}

fn map_set(map: &mut Vec<(String, VdfValue)>, key: &str, value: VdfValue) {
    if let Some(entry) = map.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(key)) {
        entry.1 = value;
    } else {
        map.push((key.to_string(), value));
    }
}

fn unquote(s: &str) -> &str {
    s.trim().trim_matches('"')
}

fn entry_matches_launcher(entry: &[(String, VdfValue)], script_path: &Path, launcher_name: &str) -> bool {
    let script_str = script_path.to_string_lossy();
    if let Some(exe) = map_get_str(entry, "Exe") {
        if unquote(exe) == script_str.as_ref() {
            return true;
        }
    }
    if let Some(name) = map_get_str(entry, "AppName") {
        if name == launcher_name && map_has_tag(entry, "MoonCellarHub") {
            return true;
        }
    }
    false
}

fn load_shortcuts_entries(vdf_path: &Path) -> Result<Vec<(String, VdfValue)>> {
    if !vdf_path.is_file() {
        return Ok(vec![("shortcuts".to_string(), VdfValue::Map(Vec::new()))]);
    }
    let bytes = fs::read(vdf_path)
        .with_context(|| format!("cannot read {}", vdf_path.display()))?;
    let mut root = parse_binary_vdf(&bytes)
        .with_context(|| format!("cannot parse {}", vdf_path.display()))?;
    if !root.iter().any(|(k, _)| k.eq_ignore_ascii_case("shortcuts")) {
        root.push(("shortcuts".to_string(), VdfValue::Map(Vec::new())));
    }
    Ok(root)
}

fn save_shortcuts_entries(vdf_path: &Path, root: &[(String, VdfValue)]) -> Result<()> {
    if let Some(parent) = vdf_path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("cannot create {}", parent.display()))?;
    }
    if vdf_path.is_file() {
        let bak = vdf_path.with_extension("vdf.bak");
        if !bak.exists() {
            let _ = fs::copy(vdf_path, &bak);
        }
    }
    let bytes = serialize_binary_vdf(root);
    let tmp = vdf_path.with_extension("vdf.tmp");
    fs::write(&tmp, &bytes).with_context(|| format!("cannot write {}", tmp.display()))?;
    fs::rename(&tmp, vdf_path)
        .with_context(|| format!("cannot replace {}", vdf_path.display()))?;
    Ok(())
}

fn shortcuts_map_mut(root: &mut Vec<(String, VdfValue)>) -> &mut Vec<(String, VdfValue)> {
    let idx = root
        .iter()
        .position(|(k, _)| k.eq_ignore_ascii_case("shortcuts"))
        .unwrap_or_else(|| {
            root.push(("shortcuts".to_string(), VdfValue::Map(Vec::new())));
            root.len() - 1
        });
    if !matches!(root[idx].1, VdfValue::Map(_)) {
        root[idx].1 = VdfValue::Map(Vec::new());
    }
    match &mut root[idx].1 {
        VdfValue::Map(m) => m,
        _ => unreachable!(),
    }
}

fn grid_filename_stem(app_id: u32, kind: ArtworkKind) -> String {
    match kind {
        ArtworkKind::Poster => format!("{}p", app_id),
        ArtworkKind::Banner => format!("{}", app_id),
        ArtworkKind::Hero => format!("{}_hero", app_id),
        ArtworkKind::Logo => format!("{}_logo", app_id),
        ArtworkKind::Icon => format!("{}_icon", app_id),
    }
}

fn remove_grid_slot(grid_dir: &Path, app_id: u32, kind: ArtworkKind) {
    let stem = grid_filename_stem(app_id, kind);
    for ext in GRID_EXTENSIONS {
        let p = grid_dir.join(format!("{}.{}", stem, ext));
        if p.is_file() {
            let _ = fs::remove_file(p);
        }
    }
}

fn install_grid_artwork(
    paths: &HubPaths,
    launcher_name: &str,
    grid_dir: &Path,
    app_id: u32,
) -> Result<Vec<ArtworkKind>> {
    fs::create_dir_all(grid_dir)
        .with_context(|| format!("cannot create {}", grid_dir.display()))?;
    let mut installed = Vec::new();
    for kind in ArtworkKind::ALL {
        let Some(src) = launcher_ops::find_artwork(paths, launcher_name, kind) else {
            continue;
        };
        let Some(ext) = src
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_lowercase())
            .filter(|e| GRID_EXTENSIONS.contains(&e.as_str()))
        else {
            continue;
        };
        remove_grid_slot(grid_dir, app_id, kind);
        let stem = grid_filename_stem(app_id, kind);
        let dest = grid_dir.join(format!("{}.{}", stem, ext));
        fs::copy(&src, &dest)
            .with_context(|| format!("cannot copy {} to {}", src.display(), dest.display()))?;
        installed.push(kind);
    }
    Ok(installed)
}

fn build_shortcut_entry(
    app_id: u32,
    launcher: &Launcher,
    exe: &str,
    start_dir: &str,
    icon_path: &str,
    existing: Option<&[(String, VdfValue)]>,
) -> Vec<(String, VdfValue)> {
    let mut map = existing.map(|e| e.to_vec()).unwrap_or_default();
    let last_play = existing
        .and_then(|e| map_get_i32(e, "LastPlayTime"))
        .unwrap_or(0);

    map_set(&mut map, "appid", VdfValue::Int32(app_id as i32));
    map_set(&mut map, "AppName", VdfValue::String(launcher.name.clone()));
    map_set(&mut map, "Exe", VdfValue::String(exe.to_string()));
    map_set(&mut map, "StartDir", VdfValue::String(start_dir.to_string()));
    map_set(&mut map, "icon", VdfValue::String(icon_path.to_string()));
    if map_get_str(&map, "ShortcutPath").is_none() {
        map_set(&mut map, "ShortcutPath", VdfValue::String(String::new()));
    }
    if map_get_str(&map, "LaunchOptions").is_none() {
        map_set(&mut map, "LaunchOptions", VdfValue::String(String::new()));
    }
    if map_get_i32(&map, "IsHidden").is_none() {
        map_set(&mut map, "IsHidden", VdfValue::Int32(0));
    }
    if map_get_i32(&map, "AllowDesktopConfig").is_none() {
        map_set(&mut map, "AllowDesktopConfig", VdfValue::Int32(1));
    }
    if map_get_i32(&map, "AllowOverlay").is_none() {
        map_set(&mut map, "AllowOverlay", VdfValue::Int32(1));
    }
    if map_get_i32(&map, "OpenVR").is_none() {
        map_set(&mut map, "OpenVR", VdfValue::Int32(0));
    }
    if map_get_i32(&map, "Devkit").is_none() {
        map_set(&mut map, "Devkit", VdfValue::Int32(0));
    }
    if map_get_str(&map, "DevkitGameID").is_none() {
        map_set(&mut map, "DevkitGameID", VdfValue::String(String::new()));
    }
    if map_get_i32(&map, "DevkitOverrideAppID").is_none() {
        map_set(&mut map, "DevkitOverrideAppID", VdfValue::Int32(0));
    }
    map_set(&mut map, "LastPlayTime", VdfValue::Int32(last_play));
    if map_get_str(&map, "FlatpakAppID").is_none() {
        map_set(&mut map, "FlatpakAppID", VdfValue::String(String::new()));
    }

    let mut tag_values: Vec<String> = existing
        .and_then(|e| {
            e.iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("tags"))
                .and_then(|(_, v)| match v {
                    VdfValue::Map(m) => Some(m),
                    _ => None,
                })
        })
        .map(|m| {
            m.iter()
                .filter_map(|(_, v)| match v {
                    VdfValue::String(s) if !s.trim().is_empty() => Some(s.clone()),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    if !tag_values
        .iter()
        .any(|t| t.eq_ignore_ascii_case("MoonCellarHub"))
    {
        tag_values.push("MoonCellarHub".to_string());
    }
    let cat = launcher_ops::category(launcher);
    if !cat.is_empty()
        && !cat.eq_ignore_ascii_case("General")
        && !tag_values.iter().any(|t| t.eq_ignore_ascii_case(&cat))
    {
        tag_values.push(cat);
    }
    let tags: Vec<(String, VdfValue)> = tag_values
        .into_iter()
        .enumerate()
        .map(|(i, t)| (i.to_string(), VdfValue::String(t)))
        .collect();
    map_set(&mut map, "tags", VdfValue::Map(tags));
    map
}

fn resolve_account(paths: &HubPaths, account_id: Option<&str>) -> Result<SteamAccount> {
    let accounts = list_steam_accounts(paths);
    if accounts.is_empty() {
        bail!("No Steam user account found in Steam userdata directory");
    }
    if let Some(wanted) = account_id.filter(|s| !s.trim().is_empty()) {
        accounts
            .into_iter()
            .find(|a| a.id == wanted.trim())
            .ok_or_else(|| anyhow!("Steam account {} not found", wanted))
    } else {
        Ok(accounts.into_iter().next().unwrap())
    }
}

/// Checks which Steam accounts currently contain a shortcut for `launcher`.
pub fn check_launcher_in_steam(paths: &HubPaths, launcher: &Launcher) -> Vec<SteamShortcutStatus> {
    let script = launcher_ops::script_path(paths, launcher);
    let mut out = Vec::new();
    for acc in list_steam_accounts(paths) {
        let vdf_path = acc.shortcuts_vdf_path();
        let Ok(root) = load_shortcuts_entries(&vdf_path) else {
            continue;
        };
        let shortcuts = root
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("shortcuts"))
            .and_then(|(_, v)| match v {
                VdfValue::Map(m) => Some(m),
                _ => None,
            });
        let found_app_id = shortcuts.and_then(|list| {
            list.iter().find_map(|(_, entry)| match entry {
                VdfValue::Map(fields) if entry_matches_launcher(fields, &script, &launcher.name) => {
                    let existing_id = map_get_i32(fields, "appid").map(|n| n as u32).unwrap_or(0);
                    let app_id = if existing_id != 0 {
                        existing_id
                    } else {
                        let exe = map_get_str(fields, "Exe").unwrap_or_default();
                        shortcut_app_id(exe, &launcher.name)
                    };
                    Some(app_id)
                }
                _ => None,
            })
        });
        out.push(SteamShortcutStatus {
            account_id: acc.id,
            app_id: found_app_id.unwrap_or(0),
            present: found_app_id.is_some(),
        });
    }
    out
}

/// Returns the set of launcher names that currently have a shortcut in any Steam account.
pub fn list_launchers_in_steam(paths: &HubPaths, launchers: &[Launcher]) -> HashSet<String> {
    let mut present = HashSet::new();
    if launchers.is_empty() {
        return present;
    }
    let launcher_scripts: Vec<(&str, PathBuf)> = launchers
        .iter()
        .map(|l| (l.name.as_str(), launcher_ops::script_path(paths, l)))
        .collect();

    for acc in list_steam_accounts(paths) {
        let vdf_path = acc.shortcuts_vdf_path();
        let Ok(root) = load_shortcuts_entries(&vdf_path) else {
            continue;
        };
        let Some(shortcuts) = root
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("shortcuts"))
            .and_then(|(_, v)| match v {
                VdfValue::Map(m) => Some(m),
                _ => None,
            })
        else {
            continue;
        };
        for (name, script) in &launcher_scripts {
            if present.contains(*name) {
                continue;
            }
            let found = shortcuts.iter().any(|(_, entry)| match entry {
                VdfValue::Map(fields) => entry_matches_launcher(fields, script, name),
                _ => false,
            });
            if found {
                present.insert((*name).to_string());
            }
        }
    }
    present
}

/// Adds or updates `launcher` as a Non-Steam game in Steam, optionally downloading
/// all SteamGridDB artworks (`icon`, `poster`, `banner`, `hero`, `logo`) and installing
/// them into Steam's `config/grid/` directory.
pub fn add_launcher_to_steam(
    paths: &HubPaths,
    launcher: &Launcher,
    options: &AddToSteamOptions,
    sgdb: &IconFetcher,
    reporter: &dyn Reporter,
) -> Result<AddToSteamResult> {
    let account = resolve_account(paths, options.account_id.as_deref())?;
    reporter.progress(0.1, "Generating launcher script");
    let script = launcher_ops::write_script(paths, launcher)?;
    reporter.log(&format!("script: {}", script.display()));

    let mut resolved_sgdb_id = options.sgdb_game_id.or(launcher.info.sgdb_id);
    let mut downloaded_artworks = Vec::new();
    if options.download_sgdb {
        reporter.progress(0.25, "Searching SteamGridDB");
        if resolved_sgdb_id.is_none() {
            resolved_sgdb_id = sgdb.search_game_id(&launcher.name).unwrap_or(None);
        }
        if let Some(game_id) = resolved_sgdb_id {
            reporter.progress(0.45, "Downloading SteamGridDB artworks");
            downloaded_artworks = sgdb.download_all_artwork(
                paths,
                &launcher.name,
                game_id,
                options.overwrite_artwork,
                &ArtworkKind::ALL,
            )?;
            for kind in &downloaded_artworks {
                reporter.log(&format!(
                    "downloaded SteamGridDB {} for {}",
                    kind.as_str(),
                    launcher.name
                ));
            }
        } else {
            reporter.log(&format!("no SteamGridDB match for {}", launcher.name));
        }
    }

    let exe = format!("\"{}\"", script.display());
    let start_dir_path = script
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| paths.scripts());
    let start_dir = format!("\"{}\"", start_dir_path.display());
    let icon_path = launcher_ops::find_artwork(paths, &launcher.name, ArtworkKind::Icon)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();

    reporter.progress(0.75, "Updating Steam shortcuts.vdf");
    let vdf_path = account.shortcuts_vdf_path();
    let mut root = load_shortcuts_entries(&vdf_path)?;
    let shortcuts = shortcuts_map_mut(&mut root);

    let existing_pos = shortcuts.iter().position(|(_, val)| match val {
        VdfValue::Map(fields) => entry_matches_launcher(fields, &script, &launcher.name),
        _ => false,
    });

    let (app_id, updated_existing) = if let Some(pos) = existing_pos {
        let existing_fields = match &shortcuts[pos].1 {
            VdfValue::Map(fields) => fields.clone(),
            _ => Vec::new(),
        };
        let prev_id = map_get_i32(&existing_fields, "appid")
            .map(|n| n as u32)
            .filter(|&id| id != 0)
            .unwrap_or_else(|| shortcut_app_id(&exe, &launcher.name));
        let updated = build_shortcut_entry(
            prev_id,
            launcher,
            &exe,
            &start_dir,
            &icon_path,
            Some(&existing_fields),
        );
        shortcuts[pos].1 = VdfValue::Map(updated);
        (prev_id, true)
    } else {
        let app_id = shortcut_app_id(&exe, &launcher.name);
        let new_entry = build_shortcut_entry(app_id, launcher, &exe, &start_dir, &icon_path, None);
        let next_idx = shortcuts.len().to_string();
        shortcuts.push((next_idx, VdfValue::Map(new_entry)));
        (app_id, false)
    };

    save_shortcuts_entries(&vdf_path, &root)?;
    reporter.log(&format!(
        "{} Steam shortcut '{}' (AppID {}) in {}",
        if updated_existing { "updated" } else { "added" },
        launcher.name,
        app_id,
        vdf_path.display()
    ));

    reporter.progress(0.9, "Installing Steam grid artworks");
    let installed_artworks =
        install_grid_artwork(paths, &launcher.name, &account.grid_dir(), app_id)?;
    reporter.progress(1.0, "Added to Steam");

    Ok(AddToSteamResult {
        account_id: account.id.clone(),
        account_label: account.display_label(),
        app_id,
        updated_existing,
        sgdb_game_id: resolved_sgdb_id,
        installed_artworks,
        downloaded_artworks,
    })
}

/// Adds or updates all eligible `launchers` as Non-Steam shortcuts in Steam, tagging
/// every shortcut with the `MoonCellarHub` Steam category/collection, and installs
/// their artwork into `config/grid/`.
pub fn add_all_launchers_to_steam(
    paths: &HubPaths,
    launchers: &[Launcher],
    options: &AddAllToSteamOptions,
    sgdb: &IconFetcher,
    reporter: &dyn Reporter,
) -> Result<AddAllToSteamResult> {
    let account = resolve_account(paths, options.account_id.as_deref())?;
    let vdf_path = account.shortcuts_vdf_path();
    let grid_dir = account.grid_dir();
    let mut root = load_shortcuts_entries(&vdf_path)?;

    let mut added = 0usize;
    let mut updated = 0usize;
    let mut skipped = 0usize;
    let mut artworks_installed = 0usize;
    let mut failed = Vec::new();
    let mut updated_sgdb_ids = Vec::new();

    let total = launchers.len().max(1);
    for (idx, launcher) in launchers.iter().enumerate() {
        let frac = (idx as f32) / (total as f32);
        reporter.progress(frac, &format!("Exporting '{}' to Steam", launcher.name));

        if options.skip_steam_launchers && launcher.info.kind.eq_ignore_ascii_case("steam") {
            skipped += 1;
            continue;
        }

        let script = match launcher_ops::write_script(paths, launcher) {
            Ok(s) => s,
            Err(err) => {
                let msg = format!("{}: {}", launcher.name, err);
                reporter.log(&format!("failed to generate script for {msg}"));
                failed.push(msg);
                continue;
            }
        };

        if options.download_sgdb {
            let all_local = ArtworkKind::ALL
                .iter()
                .all(|&k| launcher_ops::find_artwork(paths, &launcher.name, k).is_some());
            if options.overwrite_artwork || !all_local {
                let mut resolved_sgdb_id = launcher.info.sgdb_id;
                if resolved_sgdb_id.is_none() {
                    resolved_sgdb_id = sgdb.search_game_id(&launcher.name).unwrap_or(None);
                }
                if let Some(game_id) = resolved_sgdb_id {
                    if launcher.info.sgdb_id != Some(game_id) {
                        updated_sgdb_ids.push((launcher.name.clone(), game_id));
                    }
                    if let Err(err) = sgdb.download_all_artwork(
                        paths,
                        &launcher.name,
                        game_id,
                        options.overwrite_artwork,
                        &ArtworkKind::ALL,
                    ) {
                        reporter.log(&format!(
                            "SteamGridDB artwork download failed for '{}': {}",
                            launcher.name, err
                        ));
                    }
                }
            }
        }

        let exe = format!("\"{}\"", script.display());
        let start_dir_path = script
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| paths.scripts());
        let start_dir = format!("\"{}\"", start_dir_path.display());
        let icon_path = launcher_ops::find_artwork(paths, &launcher.name, ArtworkKind::Icon)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();

        let shortcuts = shortcuts_map_mut(&mut root);
        let existing_pos = shortcuts.iter().position(|(_, val)| match val {
            VdfValue::Map(fields) => entry_matches_launcher(fields, &script, &launcher.name),
            _ => false,
        });

        let app_id = if let Some(pos) = existing_pos {
            let existing_fields = match &shortcuts[pos].1 {
                VdfValue::Map(fields) => fields.clone(),
                _ => Vec::new(),
            };
            let prev_id = map_get_i32(&existing_fields, "appid")
                .map(|n| n as u32)
                .filter(|&id| id != 0)
                .unwrap_or_else(|| shortcut_app_id(&exe, &launcher.name));
            let entry = build_shortcut_entry(
                prev_id,
                launcher,
                &exe,
                &start_dir,
                &icon_path,
                Some(&existing_fields),
            );
            shortcuts[pos].1 = VdfValue::Map(entry);
            updated += 1;
            prev_id
        } else {
            let app_id = shortcut_app_id(&exe, &launcher.name);
            let entry = build_shortcut_entry(app_id, launcher, &exe, &start_dir, &icon_path, None);
            let next_idx = shortcuts.len().to_string();
            shortcuts.push((next_idx, VdfValue::Map(entry)));
            added += 1;
            app_id
        };

        match install_grid_artwork(paths, &launcher.name, &grid_dir, app_id) {
            Ok(installed) => artworks_installed += installed.len(),
            Err(err) => reporter.log(&format!(
                "failed to install grid artwork for '{}': {}",
                launcher.name, err
            )),
        }
    }

    if added > 0 || updated > 0 {
        save_shortcuts_entries(&vdf_path, &root)?;
        reporter.log(&format!(
            "Exported launchers to Steam ({}): {} added, {} updated, {} skipped",
            vdf_path.display(),
            added,
            updated,
            skipped
        ));
    }
    reporter.progress(1.0, "Exported launchers to Steam");

    Ok(AddAllToSteamResult {
        account_id: account.id.clone(),
        account_label: account.display_label(),
        added,
        updated,
        skipped,
        artworks_installed,
        failed,
        updated_sgdb_ids,
    })
}

/// Removes `launcher` from Steam's `shortcuts.vdf` and deletes its grid artwork files.
pub fn remove_launcher_from_steam(
    paths: &HubPaths,
    launcher: &Launcher,
    account_id: Option<&str>,
) -> Result<bool> {
    let account = resolve_account(paths, account_id)?;
    let vdf_path = account.shortcuts_vdf_path();
    if !vdf_path.is_file() {
        return Ok(false);
    }
    let script = launcher_ops::script_path(paths, launcher);
    let mut root = load_shortcuts_entries(&vdf_path)?;
    let shortcuts = shortcuts_map_mut(&mut root);

    let Some(pos) = shortcuts.iter().position(|(_, val)| match val {
        VdfValue::Map(fields) => entry_matches_launcher(fields, &script, &launcher.name),
        _ => false,
    }) else {
        return Ok(false);
    };

    let removed_app_id = match &shortcuts[pos].1 {
        VdfValue::Map(fields) => map_get_i32(fields, "appid")
            .map(|n| n as u32)
            .filter(|&id| id != 0)
            .unwrap_or_else(|| {
                let exe = map_get_str(fields, "Exe").unwrap_or_default();
                shortcut_app_id(exe, &launcher.name)
            }),
        _ => 0,
    };

    shortcuts.remove(pos);
    // Re-index shortcut keys sequentially ("0", "1", "2", ...)
    for (idx, (key, _)) in shortcuts.iter_mut().enumerate() {
        *key = idx.to_string();
    }
    save_shortcuts_entries(&vdf_path, &root)?;

    if removed_app_id != 0 {
        let grid_dir = account.grid_dir();
        for kind in ArtworkKind::ALL {
            remove_grid_slot(&grid_dir, removed_app_id, kind);
        }
    }

    Ok(true)
}

/// Removes `launcher` from all Steam accounts where a matching shortcut exists.
pub fn remove_launcher_from_all_steam(paths: &HubPaths, launcher: &Launcher) -> Result<bool> {
    let mut removed_any = false;
    for acc in list_steam_accounts(paths) {
        if remove_launcher_from_steam(paths, launcher, Some(&acc.id))? {
            removed_any = true;
        }
    }
    Ok(removed_any)
}

/// Resolves the executable path to register in Steam for MoonCellarHub itself.
/// Prefers `$APPIMAGE` when running inside an AppImage bundle so the shortcut
/// points to the persistent `.AppImage` file rather than the ephemeral `/tmp/.mount_*` path.
pub fn resolve_self_executable() -> Result<PathBuf> {
    if let Some(appimage) = std::env::var_os("APPIMAGE") {
        let p = PathBuf::from(appimage);
        if p.is_file() {
            return Ok(p);
        }
    }
    std::env::current_exe().context("cannot determine MoonCellarHub executable path")
}

fn entry_matches_self(entry: &[(String, VdfValue)], exe_path: Option<&Path>) -> bool {
    if let Some(name) = map_get_str(entry, "AppName") {
        if name.eq_ignore_ascii_case(SELF_APP_NAME) {
            return true;
        }
    }
    if let Some(p) = exe_path {
        let exe_str = p.to_string_lossy();
        if let Some(exe) = map_get_str(entry, "Exe") {
            if unquote(exe) == exe_str.as_ref() {
                return true;
            }
        }
    }
    false
}

fn install_self_brand_artwork(grid_dir: &Path, app_id: u32) -> Result<(Vec<ArtworkKind>, PathBuf)> {
    fs::create_dir_all(grid_dir)
        .with_context(|| format!("cannot create {}", grid_dir.display()))?;
    let slots: [(ArtworkKind, &[u8]); 5] = [
        (ArtworkKind::Poster, BRAND_POSTER_PNG),
        (ArtworkKind::Banner, BRAND_BANNER_PNG),
        (ArtworkKind::Hero, BRAND_HERO_PNG),
        (ArtworkKind::Logo, BRAND_LOGO_PNG),
        (ArtworkKind::Icon, BRAND_ICON_PNG),
    ];
    let mut installed = Vec::with_capacity(slots.len());
    let mut icon_dest = PathBuf::new();
    for (kind, bytes) in slots {
        remove_grid_slot(grid_dir, app_id, kind);
        let stem = grid_filename_stem(app_id, kind);
        let dest = grid_dir.join(format!("{}.png", stem));
        fs::write(&dest, bytes).with_context(|| format!("cannot write {}", dest.display()))?;
        if kind == ArtworkKind::Icon {
            icon_dest = dest;
        }
        installed.push(kind);
    }
    Ok((installed, icon_dest))
}

fn build_self_shortcut_entry(
    app_id: u32,
    exe: &str,
    start_dir: &str,
    icon_path: &str,
    existing: Option<&[(String, VdfValue)]>,
) -> Vec<(String, VdfValue)> {
    let mut map = existing.map(|e| e.to_vec()).unwrap_or_default();
    let last_play = existing
        .and_then(|e| map_get_i32(e, "LastPlayTime"))
        .unwrap_or(0);

    map_set(&mut map, "appid", VdfValue::Int32(app_id as i32));
    map_set(&mut map, "AppName", VdfValue::String(SELF_APP_NAME.to_string()));
    map_set(&mut map, "Exe", VdfValue::String(exe.to_string()));
    map_set(&mut map, "StartDir", VdfValue::String(start_dir.to_string()));
    map_set(&mut map, "icon", VdfValue::String(icon_path.to_string()));
    if map_get_str(&map, "ShortcutPath").is_none() {
        map_set(&mut map, "ShortcutPath", VdfValue::String(String::new()));
    }
    if map_get_str(&map, "LaunchOptions").is_none() {
        map_set(&mut map, "LaunchOptions", VdfValue::String(String::new()));
    }
    if map_get_i32(&map, "IsHidden").is_none() {
        map_set(&mut map, "IsHidden", VdfValue::Int32(0));
    }
    if map_get_i32(&map, "AllowDesktopConfig").is_none() {
        map_set(&mut map, "AllowDesktopConfig", VdfValue::Int32(1));
    }
    if map_get_i32(&map, "AllowOverlay").is_none() {
        map_set(&mut map, "AllowOverlay", VdfValue::Int32(1));
    }
    if map_get_i32(&map, "OpenVR").is_none() {
        map_set(&mut map, "OpenVR", VdfValue::Int32(0));
    }
    if map_get_i32(&map, "Devkit").is_none() {
        map_set(&mut map, "Devkit", VdfValue::Int32(0));
    }
    if map_get_str(&map, "DevkitGameID").is_none() {
        map_set(&mut map, "DevkitGameID", VdfValue::String(String::new()));
    }
    if map_get_i32(&map, "DevkitOverrideAppID").is_none() {
        map_set(&mut map, "DevkitOverrideAppID", VdfValue::Int32(0));
    }
    map_set(&mut map, "LastPlayTime", VdfValue::Int32(last_play));
    if map_get_str(&map, "FlatpakAppID").is_none() {
        map_set(&mut map, "FlatpakAppID", VdfValue::String(String::new()));
    }
    if !map.iter().any(|(k, _)| k.eq_ignore_ascii_case("tags")) {
        map_set(&mut map, "tags", VdfValue::Map(Vec::new()));
    }
    map
}

/// Checks which Steam accounts currently contain a Non-Steam shortcut for MoonCellarHub itself.
pub fn check_self_in_steam(paths: &HubPaths) -> Vec<SteamShortcutStatus> {
    let self_exe = resolve_self_executable().ok();
    let mut out = Vec::new();
    for acc in list_steam_accounts(paths) {
        let vdf_path = acc.shortcuts_vdf_path();
        let Ok(root) = load_shortcuts_entries(&vdf_path) else {
            continue;
        };
        let shortcuts = root
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("shortcuts"))
            .and_then(|(_, v)| match v {
                VdfValue::Map(m) => Some(m),
                _ => None,
            });
        let found_app_id = shortcuts.and_then(|list| {
            list.iter().find_map(|(_, entry)| match entry {
                VdfValue::Map(fields) if entry_matches_self(fields, self_exe.as_deref()) => {
                    let existing_id = map_get_i32(fields, "appid").map(|n| n as u32).unwrap_or(0);
                    let app_id = if existing_id != 0 {
                        existing_id
                    } else {
                        let exe = map_get_str(fields, "Exe").unwrap_or_default();
                        shortcut_app_id(exe, SELF_APP_NAME)
                    };
                    Some(app_id)
                }
                _ => None,
            })
        });
        out.push(SteamShortcutStatus {
            account_id: acc.id,
            app_id: found_app_id.unwrap_or(0),
            present: found_app_id.is_some(),
        });
    }
    out
}

/// Adds or updates MoonCellarHub itself as a Non-Steam game in Steam with official
/// brand artworks (`poster`, `banner`, `hero`, `logo`, `icon`).
pub fn add_self_to_steam(
    paths: &HubPaths,
    account_id: Option<&str>,
    reporter: &dyn Reporter,
) -> Result<AddToSteamResult> {
    let exe_path = resolve_self_executable()?;
    add_self_to_steam_with_exe(paths, &exe_path, account_id, reporter)
}

/// Same as [`add_self_to_steam`], using an explicit executable path.
pub fn add_self_to_steam_with_exe(
    paths: &HubPaths,
    exe_path: &Path,
    account_id: Option<&str>,
    reporter: &dyn Reporter,
) -> Result<AddToSteamResult> {
    let account = resolve_account(paths, account_id)?;
    let exe = format!("\"{}\"", exe_path.display());
    let start_dir_path = exe_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| paths.root().to_path_buf());
    let start_dir = format!("\"{}\"", start_dir_path.display());

    reporter.progress(0.25, "Reading Steam shortcuts.vdf");
    let vdf_path = account.shortcuts_vdf_path();
    let mut root = load_shortcuts_entries(&vdf_path)?;
    let shortcuts = shortcuts_map_mut(&mut root);

    let existing_pos = shortcuts.iter().position(|(_, val)| match val {
        VdfValue::Map(fields) => entry_matches_self(fields, Some(exe_path)),
        _ => false,
    });

    let (app_id, existing_fields, updated_existing) = if let Some(pos) = existing_pos {
        let fields = match &shortcuts[pos].1 {
            VdfValue::Map(fields) => fields.clone(),
            _ => Vec::new(),
        };
        let prev_id = map_get_i32(&fields, "appid")
            .map(|n| n as u32)
            .filter(|&id| id != 0)
            .unwrap_or_else(|| shortcut_app_id(&exe, SELF_APP_NAME));
        (prev_id, Some(fields), true)
    } else {
        (shortcut_app_id(&exe, SELF_APP_NAME), None, false)
    };

    reporter.progress(0.55, "Installing MoonCellarHub brand artworks");
    let (installed_artworks, icon_dest) = install_self_brand_artwork(&account.grid_dir(), app_id)?;
    let icon_path = icon_dest.to_string_lossy().into_owned();

    reporter.progress(0.85, "Updating Steam shortcuts.vdf");
    let entry = build_self_shortcut_entry(
        app_id,
        &exe,
        &start_dir,
        &icon_path,
        existing_fields.as_deref(),
    );
    if let Some(pos) = existing_pos {
        shortcuts[pos].1 = VdfValue::Map(entry);
    } else {
        let next_idx = shortcuts.len().to_string();
        shortcuts.push((next_idx, VdfValue::Map(entry)));
    }

    save_shortcuts_entries(&vdf_path, &root)?;
    reporter.log(&format!(
        "{} Steam shortcut '{}' (AppID {}) in {}",
        if updated_existing { "updated" } else { "added" },
        SELF_APP_NAME,
        app_id,
        vdf_path.display()
    ));
    reporter.progress(1.0, "Added MoonCellarHub to Steam");

    Ok(AddToSteamResult {
        account_id: account.id.clone(),
        account_label: account.display_label(),
        app_id,
        updated_existing,
        sgdb_game_id: None,
        installed_artworks,
        downloaded_artworks: Vec::new(),
    })
}

/// Removes MoonCellarHub's own shortcut from Steam's `shortcuts.vdf` and deletes its grid artwork.
pub fn remove_self_from_steam(paths: &HubPaths, account_id: Option<&str>) -> Result<bool> {
    let account = resolve_account(paths, account_id)?;
    let vdf_path = account.shortcuts_vdf_path();
    if !vdf_path.is_file() {
        return Ok(false);
    }
    let self_exe = resolve_self_executable().ok();
    let mut root = load_shortcuts_entries(&vdf_path)?;
    let shortcuts = shortcuts_map_mut(&mut root);

    let Some(pos) = shortcuts.iter().position(|(_, val)| match val {
        VdfValue::Map(fields) => entry_matches_self(fields, self_exe.as_deref()),
        _ => false,
    }) else {
        return Ok(false);
    };

    let removed_app_id = match &shortcuts[pos].1 {
        VdfValue::Map(fields) => map_get_i32(fields, "appid")
            .map(|n| n as u32)
            .filter(|&id| id != 0)
            .unwrap_or_else(|| {
                let exe = map_get_str(fields, "Exe").unwrap_or_default();
                shortcut_app_id(exe, SELF_APP_NAME)
            }),
        _ => 0,
    };

    shortcuts.remove(pos);
    for (idx, (key, _)) in shortcuts.iter_mut().enumerate() {
        *key = idx.to_string();
    }
    save_shortcuts_entries(&vdf_path, &root)?;

    if removed_app_id != 0 {
        let grid_dir = account.grid_dir();
        for kind in ArtworkKind::ALL {
            remove_grid_slot(&grid_dir, removed_app_id, kind);
        }
    }

    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::LauncherInfo;
    use crate::SilentReporter;

    fn temp_hub(name: &str) -> HubPaths {
        let dir = std::env::temp_dir().join(format!(
            "mooncellarhub-steam-test-{}-{}",
            name,
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        HubPaths::with_root(dir)
    }

    #[test]
    fn crc32_matches_ieee_standard() {
        assert_eq!(crc32_ieee(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn shortcut_app_id_sets_high_bit() {
        let id = shortcut_app_id("\"/home/deck/game.sh\"", "Test Game");
        assert_ne!(id & 0x8000_0000, 0);
        // Deterministic across runs
        assert_eq!(id, shortcut_app_id("\"/home/deck/game.sh\"", "Test Game"));
    }

    #[test]
    fn binary_vdf_roundtrip_preserves_existing_shortcuts() {
        let original = vec![(
            "shortcuts".to_string(),
            VdfValue::Map(vec![(
                "0".to_string(),
                VdfValue::Map(vec![
                    ("appid".to_string(), VdfValue::Int32(-123456789)),
                    ("AppName".to_string(), VdfValue::String("Existing App".into())),
                    ("Exe".to_string(), VdfValue::String("\"/usr/bin/foo\"".into())),
                    ("AllowOverlay".to_string(), VdfValue::Int32(1)),
                    (
                        "tags".to_string(),
                        VdfValue::Map(vec![("0".to_string(), VdfValue::String("Favorites".into()))]),
                    ),
                ]),
            )]),
        )];

        let bytes = serialize_binary_vdf(&original);
        let parsed = parse_binary_vdf(&bytes).unwrap();
        assert_eq!(parsed, original);
    }

    #[test]
    fn add_update_and_remove_launcher_in_steam_with_artworks() {
        let paths = temp_hub("full");
        let acc_dir = paths.root().join("steam/userdata/123456");
        fs::create_dir_all(acc_dir.join("config")).unwrap();

        // Write a loginusers.vdf so persona_name is resolved
        let steam_config = paths.root().join("steam/config");
        fs::create_dir_all(&steam_config).unwrap();
        let steam_id64 = STEAM_ID64_BASE + 123456;
        fs::write(
            steam_config.join("loginusers.vdf"),
            format!(
                "\"users\"\n{{\n\t\"{steam_id64}\"\n\t{{\n\t\t\"AccountName\"\t\t\"deckuser\"\n\t\t\"PersonaName\"\t\t\"Deck Player\"\n\t\t\"MostRecent\"\t\t\"1\"\n\t}}\n}}\n"
            ),
        )
        .unwrap();

        let accounts = list_steam_accounts(&paths);
        assert_eq!(accounts.len(), 1);
        assert_eq!(accounts[0].id, "123456");
        assert_eq!(accounts[0].persona_name.as_deref(), Some("Deck Player"));
        assert!(accounts[0].most_recent);

        // Seed fake artworks for all 5 slots
        let png_bytes = b"\x89PNG\r\n\x1a\nfake";
        for kind in ArtworkKind::ALL {
            let dir = launcher_ops::artwork_dir(&paths, kind);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("Hollow Knight.png"), png_bytes).unwrap();
        }

        let launcher = Launcher {
            name: "Hollow Knight".into(),
            info: LauncherInfo {
                kind: "linux".into(),
                exec: Some("/games/hk/hollow_knight".into()),
                category: Some("Metroidvania".into()),
                ..Default::default()
            },
            settings: vec![],
        };

        let opts = AddToSteamOptions {
            account_id: Some("123456".into()),
            download_sgdb: false,
            overwrite_artwork: false,
            sgdb_game_id: None,
        };
        let sgdb = IconFetcher::new();
        let res = add_launcher_to_steam(&paths, &launcher, &opts, &sgdb, &SilentReporter).unwrap();
        assert!(!res.updated_existing);
        assert_eq!(res.installed_artworks.len(), 5);

        let grid = acc_dir.join("config/grid");
        assert!(grid.join(format!("{}p.png", res.app_id)).is_file());
        assert!(grid.join(format!("{}.png", res.app_id)).is_file());
        assert!(grid.join(format!("{}_hero.png", res.app_id)).is_file());
        assert!(grid.join(format!("{}_logo.png", res.app_id)).is_file());
        assert!(grid.join(format!("{}_icon.png", res.app_id)).is_file());

        // Re-adding updates in place and keeps same app_id
        let res2 = add_launcher_to_steam(&paths, &launcher, &opts, &sgdb, &SilentReporter).unwrap();
        assert!(res2.updated_existing);
        assert_eq!(res2.app_id, res.app_id);

        let status = check_launcher_in_steam(&paths, &launcher);
        assert_eq!(status.len(), 1);
        assert!(status[0].present);
        assert_eq!(status[0].app_id, res.app_id);

        // Removing cleans shortcut and all grid files
        assert!(remove_launcher_from_steam(&paths, &launcher, Some("123456")).unwrap());
        assert!(!grid.join(format!("{}p.png", res.app_id)).exists());
        assert!(!grid.join(format!("{}.png", res.app_id)).exists());
        assert!(!grid.join(format!("{}_hero.png", res.app_id)).exists());
        assert!(!grid.join(format!("{}_logo.png", res.app_id)).exists());
        assert!(!grid.join(format!("{}_icon.png", res.app_id)).exists());

        let status_after = check_launcher_in_steam(&paths, &launcher);
        assert!(!status_after[0].present);

        let _ = fs::remove_dir_all(paths.root());
    }

    #[test]
    fn add_all_launchers_tags_mooncellarhub_and_skips_steam_launchers() {
        let paths = temp_hub("bulk");
        let acc_dir = paths.root().join("steam/userdata/654321");
        fs::create_dir_all(acc_dir.join("config")).unwrap();

        let launchers = vec![
            Launcher {
                name: "Celeste".into(),
                info: LauncherInfo {
                    kind: "linux".into(),
                    exec: Some("/games/celeste/Celeste".into()),
                    category: Some("Platformer".into()),
                    ..Default::default()
                },
                settings: vec![],
            },
            Launcher {
                name: "Hades".into(),
                info: LauncherInfo {
                    kind: "umu".into(),
                    exec: Some("/games/hades/Hades.exe".into()),
                    category: Some("General".into()),
                    ..Default::default()
                },
                settings: vec![],
            },
            Launcher {
                name: "Counter-Strike 2".into(),
                info: LauncherInfo {
                    kind: "steam".into(),
                    id: Some("730".into()),
                    ..Default::default()
                },
                settings: vec![],
            },
        ];

        let opts = AddAllToSteamOptions {
            account_id: Some("654321".into()),
            download_sgdb: false,
            overwrite_artwork: false,
            skip_steam_launchers: true,
        };
        let sgdb = IconFetcher::new();
        let res =
            add_all_launchers_to_steam(&paths, &launchers, &opts, &sgdb, &SilentReporter).unwrap();
        assert_eq!(res.added, 2);
        assert_eq!(res.updated, 0);
        assert_eq!(res.skipped, 1);
        assert!(res.failed.is_empty());

        // Verify every exported shortcut has the MoonCellarHub tag in shortcuts.vdf
        let vdf = load_shortcuts_entries(&acc_dir.join("config/shortcuts.vdf")).unwrap();
        let shortcuts = vdf
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("shortcuts"))
            .and_then(|(_, v)| match v {
                VdfValue::Map(m) => Some(m),
                _ => None,
            })
            .unwrap();
        assert_eq!(shortcuts.len(), 2);
        for (_, entry) in shortcuts {
            let VdfValue::Map(fields) = entry else {
                panic!("expected map entry");
            };
            assert!(
                map_has_tag(fields, "MoonCellarHub"),
                "shortcut {:?} missing MoonCellarHub tag",
                map_get_str(fields, "AppName")
            );
        }

        // Re-running updates in place without duplicating entries
        let res2 =
            add_all_launchers_to_steam(&paths, &launchers, &opts, &sgdb, &SilentReporter).unwrap();
        assert_eq!(res2.added, 0);
        assert_eq!(res2.updated, 2);
        assert_eq!(res2.skipped, 1);

        let in_steam = list_launchers_in_steam(&paths, &launchers);
        assert!(in_steam.contains("Celeste"));
        assert!(in_steam.contains("Hades"));
        assert!(!in_steam.contains("Counter-Strike 2"));

        assert!(remove_launcher_from_all_steam(&paths, &launchers[0]).unwrap());
        let in_steam_after = list_launchers_in_steam(&paths, &launchers);
        assert!(!in_steam_after.contains("Celeste"));
        assert!(in_steam_after.contains("Hades"));

        let _ = fs::remove_dir_all(paths.root());
    }

    #[test]
    fn add_update_and_remove_self_in_steam_with_brand_artworks() {
        let paths = temp_hub("self");
        let acc_dir = paths.root().join("steam/userdata/987654");
        fs::create_dir_all(acc_dir.join("config")).unwrap();

        let fake_exe = paths.root().join("MoonCellarHub.AppImage");
        fs::write(&fake_exe, b"fake-appimage").unwrap();

        let res = add_self_to_steam_with_exe(&paths, &fake_exe, Some("987654"), &SilentReporter)
            .unwrap();
        assert!(!res.updated_existing);
        assert_eq!(res.account_id, "987654");
        assert_eq!(res.installed_artworks.len(), 5);

        let grid = acc_dir.join("config/grid");
        for kind in ArtworkKind::ALL {
            let p = grid.join(format!("{}.png", grid_filename_stem(res.app_id, kind)));
            assert!(p.is_file(), "missing brand artwork {}", p.display());
            let data = fs::read(&p).unwrap();
            assert!(data.starts_with(b"\x89PNG\r\n\x1a\n"));
        }

        let status = check_self_in_steam(&paths);
        assert_eq!(status.len(), 1);
        assert!(status[0].present);
        assert_eq!(status[0].app_id, res.app_id);

        // Updating in place preserves AppID and does not duplicate
        let res2 = add_self_to_steam_with_exe(&paths, &fake_exe, Some("987654"), &SilentReporter)
            .unwrap();
        assert!(res2.updated_existing);
        assert_eq!(res2.app_id, res.app_id);

        // Removing cleans up shortcut and all 5 brand grid files
        assert!(remove_self_from_steam(&paths, Some("987654")).unwrap());
        let status_after = check_self_in_steam(&paths);
        assert!(!status_after[0].present);
        for kind in ArtworkKind::ALL {
            let p = grid.join(format!("{}.png", grid_filename_stem(res.app_id, kind)));
            assert!(!p.exists(), "brand artwork not cleaned up: {}", p.display());
        }

        let _ = fs::remove_dir_all(paths.root());
    }
}
