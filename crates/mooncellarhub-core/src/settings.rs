//! Settings catalog: availability rules, the enable/toggle semantics of the
//! original editor and the terminal colour markup used in descriptions.

use crate::model::{LauncherSetting, SettingDef, SettingGroup};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkupColor {
    Cyan,
    Green,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub color: Option<MarkupColor>,
}

/// Splits `plain cyan_coloured_end plain green_hint_end` into styled spans.
/// Unterminated markers are emitted literally, exactly like the terminal did.
pub fn parse_markup(text: &str) -> Vec<Span> {
    let mut spans = Vec::new();
    let mut rest = text;
    loop {
        let cyan = rest.find("cyan_");
        let green = rest.find("green_");
        let next = match (cyan, green) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        let Some(index) = next else {
            if !rest.is_empty() {
                spans.push(Span {
                    text: rest.to_string(),
                    color: None,
                });
            }
            break;
        };
        if index > 0 {
            spans.push(Span {
                text: rest[..index].to_string(),
                color: None,
            });
        }
        let after = &rest[index..];
        let (marker, color) = if after.starts_with("cyan_") {
            ("cyan_", MarkupColor::Cyan)
        } else {
            ("green_", MarkupColor::Green)
        };
        let body = &after[marker.len()..];
        match body.find("_end") {
            Some(end) => {
                spans.push(Span {
                    text: body[..end].to_string(),
                    color: Some(color),
                });
                rest = &body[end + 4..];
            }
            None => {
                // An unterminated marker stays as literal text, including the
                // marker itself and anything already emitted before it.
                spans.push(Span {
                    text: rest[index..].to_string(),
                    color: None,
                });
                break;
            }
        }
    }
    spans
}

pub fn plain_text(text: &str) -> String {
    parse_markup(text).into_iter().map(|s| s.text).collect()
}

#[derive(Debug, Clone, Copy, Default)]
pub struct AvailabilityCtx<'a> {
    pub launcher_type: Option<&'a str>,
    pub runner_type: Option<&'a str>,
    pub runtime: Option<&'a str>,
    pub runner: Option<&'a str>,
    pub gpu: &'a str,
}

fn file_requirement_met(path: &str) -> bool {
    if Path::new(path).exists() {
        return true;
    }
    if (path.starts_with("/usr/bin/") || path.starts_with("/usr/local/bin/"))
        && !path.ends_with(".so")
    {
        if let Some(bin) = Path::new(path).file_name().and_then(|n| n.to_str()) {
            return crate::shell::which(bin).is_some();
        }
    }
    false
}

/// A setting is available when every limitation it declares matches the
/// current launcher and machine.
pub fn available(def: &SettingDef, ctx: &AvailabilityCtx) -> bool {
    unavailable_reasons(def, ctx).is_empty()
}

pub fn unavailable_reasons(def: &SettingDef, ctx: &AvailabilityCtx) -> Vec<String> {
    let mut reasons = Vec::new();

    let is_umu_native = ctx.launcher_type == Some("umu")
        && ctx
            .runtime
            .map(|r| !r.trim().is_empty())
            .unwrap_or(false);
    let is_umu_runner = ctx.launcher_type == Some("umu") || ctx.runner_type == Some("umu");
    let is_wineland = is_umu_runner
        && !is_umu_native
        && ctx
            .runner
            .map(|r| r.to_ascii_lowercase().contains("wineland"))
            .unwrap_or(false);

    if is_wineland && def.name == "Enable Wayland" {
        reasons.push("not supported by Wineland".to_string());
    }
    if def.name == "Enable virtual desktop" && ctx.launcher_type != Some("wine") {
        reasons.push("only for wine".to_string());
    }
    if def.name == "Enable EasyAntiCheat" && is_umu_runner {
        reasons.push("handled automatically by UMU".to_string());
    }

    let Some(limitation) = &def.limitation else {
        return reasons;
    };

    if !limitation.file.is_empty() && !limitation.file.iter().any(|path| file_requirement_met(path))
    {
        reasons.push(format!("{} not installed", limitation.file.join(" or ")));
    }

    if !limitation.launcher.is_empty() {
        let mut current: Vec<&str> = Vec::new();
        if is_umu_native {
            current.push("umu-native");
        } else {
            if let Some(lt) = ctx.launcher_type.filter(|s| !s.is_empty()) {
                current.push(lt);
            }
            if let Some(rt) = ctx.runner_type.filter(|s| !s.is_empty()) {
                if !current.contains(&rt) {
                    current.push(rt);
                }
            }
            if current.contains(&"umu") && !current.contains(&"proton") {
                current.push("proton");
            }
        }
        if !limitation
            .launcher
            .iter()
            .any(|item| current.iter().any(|c| *c == item.as_str()))
        {
            reasons.push(format!("only for {}", limitation.launcher.join(",")));
        }
    }

    if !limitation.video.is_empty() {
        let gpu_lower = ctx.gpu.to_ascii_lowercase();
        if !limitation
            .video
            .iter()
            .any(|item| gpu_lower.contains(&item.to_ascii_lowercase()))
        {
            reasons.push(format!("only for {}", limitation.video.join(",")));
        }
    }

    reasons
}

pub fn is_input_based(def: &SettingDef) -> bool {
    def.example_value
        .as_deref()
        .map(|value| value.contains("input_value"))
        .unwrap_or(false)
}

pub fn default_input(def: &SettingDef) -> String {
    def.default_value.clone().unwrap_or_default()
}

/// The exact toggle semantics of the original editor:
/// input based settings substitute `input_value` / `launcher_name`, plain
/// settings just take `exampleValue`, and turning an enabled setting off
/// clears the value.
pub fn toggle(def: &SettingDef, was_enabled: bool, input: &str, launcher_name: &str) -> String {
    if was_enabled {
        return String::new();
    }
    let example = def.example_value.clone().unwrap_or_default();
    if is_input_based(def) {
        let value = if input.trim().is_empty() {
            default_input(def)
        } else {
            input.trim().to_string()
        };
        if value.is_empty() {
            return String::new();
        }
        example
            .replace("input_value", &value)
            .replace("launcher_name", &launcher_name.replace(' ', "_"))
    } else {
        example
    }
}

/// Merge previously saved values into a freshly loaded catalog.
pub fn merge(catalog: &[SettingGroup], saved: &[LauncherSetting]) -> Vec<SettingGroup> {
    let mut groups = catalog.to_vec();
    for group in &mut groups {
        for def in &mut group.settings {
            def.value = saved
                .iter()
                .find(|s| s.name == def.name && !s.value.is_empty())
                .map(|s| s.value.clone());
        }
    }
    groups
}

/// Only enabled settings are written back, in catalog order.
pub fn collect(groups: &[SettingGroup]) -> Vec<LauncherSetting> {
    let mut out = Vec::new();
    for group in groups {
        for def in &group.settings {
            if let Some(value) = def.value.as_ref().filter(|v| !v.trim().is_empty()) {
                out.push(LauncherSetting {
                    name: def.name.clone(),
                    value: value.clone(),
                });
            }
        }
    }
    out
}

pub fn find_def<'a>(groups: &'a [SettingGroup], name: &str) -> Option<&'a SettingDef> {
    groups
        .iter()
        .flat_map(|g| g.settings.iter())
        .find(|s| s.name == name)
}

pub fn count_enabled(groups: &[SettingGroup]) -> usize {
    groups
        .iter()
        .flat_map(|g| g.settings.iter())
        .filter(|s| {
            s.value
                .as_ref()
                .map(|v| !v.trim().is_empty())
                .unwrap_or(false)
        })
        .count()
}

fn append_to_group(
    groups: &mut Vec<SettingGroup>,
    group_name: &str,
    defs: Vec<SettingDef>,
    existing: &mut std::collections::HashSet<String>,
) {
    let missing: Vec<SettingDef> = defs
        .into_iter()
        .filter(|d| existing.insert(d.name.clone()))
        .collect();
    if missing.is_empty() {
        return;
    }
    if let Some(group) = groups
        .iter_mut()
        .find(|g| g.name.eq_ignore_ascii_case(group_name))
    {
        group.settings.extend(missing);
    } else {
        groups.push(SettingGroup {
            name: group_name.to_string(),
            settings: missing,
        });
    }
}

fn limitation(
    file: &[&str],
    launcher: &[&str],
    video: &[&str],
) -> Option<crate::model::Limitation> {
    Some(crate::model::Limitation {
        file: file.iter().map(|s| (*s).to_string()).collect(),
        launcher: launcher.iter().map(|s| (*s).to_string()).collect(),
        video: video.iter().map(|s| (*s).to_string()).collect(),
    })
}

/// Built-in UMU / modern Proton environment toggles matching Faugus Launcher.
/// Appended to the loaded settings catalog without duplicating existing entries.
pub fn augment_with_umu_defaults(mut groups: Vec<SettingGroup>) -> Vec<SettingGroup> {
    // Drop obsolete legacy groups (abandoned libstrangle, legacy Wine FSR hack).
    groups.retain(|g| {
        !g.name.eq_ignore_ascii_case("Strangle settings")
            && !g.name.eq_ignore_ascii_case("Wine FSR Settings")
    });

    // Clean up broken / obsolete entries from legacy settings.json catalogs.
    const OBSOLETE_VALUES: &[&str] = &[
        "RADV_PERFTEST=aco",
        "PROTON_USE_SECCOMP=1",
        "PROTON_NO_FUTEX2=0",
        "PROTON_NO_FUTEX2=1",
        "PROTON_NO_D3D9=1",
        "PROTON_FORCE_LARGE_ADDRESS_AWARE=1",
        "DXVK_ASYNC=1",
    ];
    for group in &mut groups {
        group.settings.retain(|s| {
            !s.example_value
                .as_deref()
                .map(|v| OBSOLETE_VALUES.contains(&v))
                .unwrap_or(false)
        });
        for def in &mut group.settings {
            if def.name == "Enable gamescope" {
                let needs_file_limit = def
                    .limitation
                    .as_ref()
                    .map(|l| l.file.is_empty())
                    .unwrap_or(true);
                if needs_file_limit {
                    let lim = def.limitation.get_or_insert_with(Default::default);
                    lim.file = vec![
                        "/usr/bin/gamescope".to_string(),
                        "/usr/local/bin/gamescope".to_string(),
                    ];
                }
                if def
                    .default_value
                    .as_deref()
                    .map(|v| v.contains("-U"))
                    .unwrap_or(true)
                {
                    def.default_value = Some("-f -F fsr -h 720 -H 1080".to_string());
                }
                if def
                    .additional_text
                    .as_deref()
                    .map(|t| t.contains("cyan_-U_end") || t.contains("cyan_-Y_end"))
                    .unwrap_or(false)
                {
                    def.additional_text = Some(
                        "\ncyan_-W_end, cyan_-H_end - set the output resolution used by gamescope.\n\
cyan_-w_end, cyan_-h_end - set the internal game resolution.\n\
cyan_-r_end - set the nested display refresh rate.\n\
cyan_--framerate-limit_end - cap the game frame rate.\n\
cyan_-F fsr_end - use AMD FidelityFX Super Resolution 1.0 upscaling (tune with cyan_--fsr-sharpness_end 0..20).\n\
cyan_-F nis_end - use NVIDIA Image Scaling upscaling.\n\
cyan_-S integer_end - use integer scaling.\n\
cyan_-b_end - create a borderless window.\n\
cyan_-f_end - create a fullscreen window.\n"
                            .to_string(),
                    );
                }
            }
        }
    }
    groups.retain(|g| !g.settings.is_empty());

    let mut existing: std::collections::HashSet<String> = groups
        .iter()
        .flat_map(|g| g.settings.iter().map(|s| s.name.clone()))
        .collect();

    let umu_proton = || limitation(&[], &["umu", "proton"], &[]);
    let wine_proton_umu = || limitation(&[], &["wine", "proton", "umu"], &[]);
    let umu_only = || limitation(&[], &["umu"], &[]);

    let umu_proton_defs = vec![
        SettingDef {
            name: "Enable Wayland".to_string(),
            example_value: Some("PROTON_ENABLE_WAYLAND=1".to_string()),
            text: "Use native Wayland driver in Proton (cyan_PROTON_ENABLE_WAYLAND=1_end)".to_string(),
            limitation: umu_proton(),
            ..Default::default()
        },
        SettingDef {
            name: "Enable HDR".to_string(),
            example_value: Some("PROTON_ENABLE_HDR=1".to_string()),
            text: "Enable HDR output in Proton (cyan_PROTON_ENABLE_HDR=1_end)".to_string(),
            limitation: umu_proton(),
            ..Default::default()
        },
        SettingDef {
            name: "Enable WoW64".to_string(),
            example_value: Some("PROTON_USE_WOW64=1".to_string()),
            text: "Run 32-bit Windows apps through 64-bit WoW64 (cyan_PROTON_USE_WOW64=1_end)".to_string(),
            limitation: umu_proton(),
            ..Default::default()
        },
        SettingDef {
            name: "Prefer SDL".to_string(),
            example_value: Some("PROTON_PREFER_SDL=1".to_string()),
            text: "Prefer SDL controller backend in Proton (cyan_PROTON_PREFER_SDL=1_end)".to_string(),
            limitation: umu_proton(),
            ..Default::default()
        },
        SettingDef {
            name: "Disable Protonfixes".to_string(),
            example_value: Some("PROTONFIXES_DISABLE=1".to_string()),
            text: "Skip automatic umu-protonfixes for this game (cyan_PROTONFIXES_DISABLE=1_end)".to_string(),
            limitation: umu_only(),
            ..Default::default()
        },
        SettingDef {
            name: "Disable UMU runtime updates".to_string(),
            example_value: Some("UMU_RUNTIME_UPDATE=0".to_string()),
            text: "Prevent umu-run from checking for Steam Runtime updates on launch".to_string(),
            limitation: limitation(&[], &["umu", "umu-native"], &[]),
            ..Default::default()
        },
        SettingDef {
            name: "Set Wine DLL overrides".to_string(),
            example_value: Some("WINEDLLOVERRIDES=\"input_value\"".to_string()),
            default_value: Some("dinput8=n,b".to_string()),
            text: "Override Wine DLL loading order (Example: cyan_dinput8=n,b;version=n,b_end)".to_string(),
            limitation: wine_proton_umu(),
            ..Default::default()
        },
        SettingDef {
            name: "Set locale (HOST_LC_ALL)".to_string(),
            example_value: Some("HOST_LC_ALL=input_value".to_string()),
            default_value: Some("ja_JP.UTF-8".to_string()),
            text: "Override locale in Proton without breaking Steam Runtime (Examples: cyan_ja_JP.UTF-8_end, cyan_ru_RU.UTF-8_end)".to_string(),
            limitation: umu_proton(),
            ..Default::default()
        },
        SettingDef {
            name: "Set locale (LC_ALL)".to_string(),
            example_value: Some("LC_ALL=input_value".to_string()),
            default_value: Some("ja_JP.UTF-8".to_string()),
            text: "Override locale for non-Unicode Wine games (Examples: cyan_ja_JP.UTF-8_end, cyan_ru_RU.UTF-8_end)".to_string(),
            limitation: limitation(&[], &["wine"], &[]),
            ..Default::default()
        },
        SettingDef {
            name: "Enable NTSYNC".to_string(),
            example_value: Some("PROTON_USE_NTSYNC=1".to_string()),
            text: "Opt in to Linux kernel NTSYNC on builds where it is off by default (cyan_PROTON_USE_NTSYNC=1_end)".to_string(),
            limitation: umu_proton(),
            ..Default::default()
        },
        SettingDef {
            name: "Disable NTSYNC".to_string(),
            example_value: Some("PROTON_NO_NTSYNC=1".to_string()),
            text: "Disable Linux kernel NTSYNC on builds where it is enabled by default (cyan_PROTON_NO_NTSYNC=1_end)".to_string(),
            limitation: umu_proton(),
            ..Default::default()
        },
        SettingDef {
            name: "Disable NVIDIA NVAPI".to_string(),
            example_value: Some("PROTON_DISABLE_NVAPI=1".to_string()),
            text: "Disable Proton's default NVIDIA NVAPI support library (cyan_PROTON_DISABLE_NVAPI=1_end)".to_string(),
            limitation: limitation(&[], &["umu", "proton"], &["NVIDIA"]),
            ..Default::default()
        },
        SettingDef {
            name: "Enable DLSS upgrade".to_string(),
            example_value: Some("PROTON_DLSS_UPGRADE=1".to_string()),
            text: "Automatically upgrade DLSS DLLs to the latest version (cyan_PROTON_DLSS_UPGRADE=1_end)".to_string(),
            limitation: limitation(&[], &["umu", "proton"], &["NVIDIA"]),
            ..Default::default()
        },
        SettingDef {
            name: "Enable FSR 4 upgrade".to_string(),
            example_value: Some("PROTON_FSR4_UPGRADE=1".to_string()),
            text: "Automatically upgrade FSR 3.1 to FSR 4 on supported AMD GPUs (cyan_PROTON_FSR4_UPGRADE=1_end)".to_string(),
            limitation: limitation(&[], &["umu", "proton"], &["AMD"]),
            ..Default::default()
        },
        SettingDef {
            name: "Hide NVIDIA GPU".to_string(),
            example_value: Some("PROTON_HIDE_NVIDIA_GPU=1".to_string()),
            text: "Report an AMD GPU instead of NVIDIA to work around game bugs (cyan_PROTON_HIDE_NVIDIA_GPU=1_end)".to_string(),
            limitation: limitation(&[], &["umu", "proton"], &["NVIDIA"]),
            ..Default::default()
        },
        SettingDef {
            name: "Disable XIM".to_string(),
            example_value: Some("PROTON_NO_XIM=1".to_string()),
            text: "Disable X Input Method to fix keyboard/focus issues (cyan_PROTON_NO_XIM=1_end)".to_string(),
            limitation: umu_proton(),
            ..Default::default()
        },
    ];

    let dxvk_defs = vec![
        SettingDef {
            name: "Set DXVK frame rate limit".to_string(),
            example_value: Some("DXVK_FRAME_RATE=input_value".to_string()),
            default_value: Some("60".to_string()),
            text: "Cap frame rate in Direct3D 8/9/10/11 via DXVK (cyan_DXVK_FRAME_RATE_end, Example: cyan_60_end)".to_string(),
            limitation: wine_proton_umu(),
            ..Default::default()
        },
        SettingDef {
            name: "Enable DXVK HDR".to_string(),
            example_value: Some("DXVK_HDR=1".to_string()),
            text: "Expose HDR10 color spaces in DXVK (cyan_DXVK_HDR=1_end)".to_string(),
            limitation: wine_proton_umu(),
            ..Default::default()
        },
    ];

    let vkd3d_defs = vec![
        SettingDef {
            name: "Set VKD3D config".to_string(),
            example_value: Some("VKD3D_CONFIG=input_value".to_string()),
            default_value: Some("dxr".to_string()),
            text: "Comma-separated VKD3D-Proton flags (Examples: cyan_dxr_end, cyan_dxr11_end, cyan_no_upload_hvv_end)".to_string(),
            limitation: wine_proton_umu(),
            ..Default::default()
        },
        SettingDef {
            name: "Set VKD3D feature level".to_string(),
            example_value: Some("VKD3D_FEATURE_LEVEL=input_value".to_string()),
            default_value: Some("12_1".to_string()),
            text: "Override Direct3D 12 feature level reported by VKD3D-Proton (Examples: cyan_12_0_end, cyan_12_1_end, cyan_12_2_end)".to_string(),
            limitation: wine_proton_umu(),
            ..Default::default()
        },
        SettingDef {
            name: "Set VKD3D frame rate limit".to_string(),
            example_value: Some("VKD3D_FRAME_RATE=input_value".to_string()),
            default_value: Some("60".to_string()),
            text: "Cap frame rate in Direct3D 12 via VKD3D-Proton (cyan_VKD3D_FRAME_RATE_end, Example: cyan_60_end)".to_string(),
            limitation: wine_proton_umu(),
            ..Default::default()
        },
    ];

    let general_defs = vec![
        SettingDef {
            name: "Set MangoHud config".to_string(),
            example_value: Some("MANGOHUD_CONFIG=input_value".to_string()),
            default_value: Some("fps_limit=60".to_string()),
            text: "Inline MangoHud options (Examples: cyan_fps_only_end, cyan_fps_limit=60,no_display_end)".to_string(),
            limitation: limitation(&["/usr/bin/mangohud", "/usr/local/bin/mangohud"], &[], &[]),
            ..Default::default()
        },
        SettingDef {
            name: "Set SteamDeck mode".to_string(),
            example_value: Some("SteamDeck=input_value".to_string()),
            default_value: Some("0".to_string()),
            text: "Spoof or disable Steam Deck detection (cyan_1_end = enable, cyan_0_end = disable)".to_string(),
            limitation: None,
            ..Default::default()
        },
        SettingDef {
            name: "Set DRI_PRIME GPU".to_string(),
            example_value: Some("DRI_PRIME=input_value".to_string()),
            default_value: Some("1".to_string()),
            text: "Select GPU index for Mesa PRIME render offload (cyan_DRI_PRIME=1_end)".to_string(),
            limitation: limitation(&[], &[], &["AMD", "Intel"]),
            ..Default::default()
        },
        SettingDef {
            name: "Disable VSync".to_string(),
            example_value: Some("vblank_mode=0 __GL_SYNC_TO_VBLANK=0".to_string()),
            text: "Disable OpenGL VSync on Mesa and NVIDIA (cyan_vblank_mode=0 __GL_SYNC_TO_VBLANK=0_end)".to_string(),
            limitation: None,
            ..Default::default()
        },
        SettingDef {
            name: "Enable OBS Game Capture".to_string(),
            example_value: Some("obs-gamecapture".to_string()),
            text: "Wrap launch with obs-vkcapture (cyan_obs-gamecapture_end)".to_string(),
            limitation: limitation(
                &["/usr/bin/obs-gamecapture", "/usr/local/bin/obs-gamecapture"],
                &[],
                &[],
            ),
            ..Default::default()
        },
    ];

    let nvidia_defs = vec![SettingDef {
        name: "Enable NVIDIA PRIME offload".to_string(),
        example_value: Some(
            "__NV_PRIME_RENDER_OFFLOAD=1 __GLX_VENDOR_LIBRARY_NAME=nvidia __VK_LAYER_NV_optimus=NVIDIA_only"
                .to_string(),
        ),
        text: "Render on discrete NVIDIA GPU on hybrid laptops (cyan___NV_PRIME_RENDER_OFFLOAD=1_end)"
            .to_string(),
        limitation: limitation(&[], &[], &["NVIDIA"]),
        ..Default::default()
    }];

    let native_emu_defs = vec![
        SettingDef {
            name: "Set SDL video driver".to_string(),
            example_value: Some("SDL_VIDEODRIVER=input_value".to_string()),
            default_value: Some("wayland".to_string()),
            text: "Select SDL display backend (Examples: cyan_wayland_end, cyan_x11_end)".to_string(),
            limitation: limitation(&[], &["linux", "umu-native", "retroarch", "eden"], &[]),
            ..Default::default()
        },
        SettingDef {
            name: "Set Qt platform".to_string(),
            example_value: Some("QT_QPA_PLATFORM=input_value".to_string()),
            default_value: Some("wayland".to_string()),
            text: "Select Qt display platform for emulator UI (Examples: cyan_wayland_end, cyan_xcb_end)".to_string(),
            limitation: limitation(&[], &["pcsx2", "dolphin", "eden", "rpcs3"], &[]),
            ..Default::default()
        },
    ];

    append_to_group(&mut groups, "Main settings", general_defs, &mut existing);
    append_to_group(&mut groups, "DXVK Settings", dxvk_defs, &mut existing);
    append_to_group(&mut groups, "VKD3D Settings", vkd3d_defs, &mut existing);
    append_to_group(&mut groups, "Nvidia GPU Settings", nvidia_defs, &mut existing);
    append_to_group(&mut groups, "UMU & Proton Extras", umu_proton_defs, &mut existing);
    append_to_group(
        &mut groups,
        "Native & Emulator Settings",
        native_emu_defs,
        &mut existing,
    );
    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Limitation;

    fn def(name: &str, example: &str) -> SettingDef {
        SettingDef {
            name: name.into(),
            example_value: Some(example.into()),
            ..Default::default()
        }
    }

    #[test]
    fn markup_splits_colours() {
        let spans = parse_markup("use cyan_FSR_end now green_tip_end");
        assert_eq!(spans.len(), 4);
        assert_eq!(spans[1].text, "FSR");
        assert_eq!(spans[1].color, Some(MarkupColor::Cyan));
        assert_eq!(spans[3].text, "tip");
    }

    #[test]
    fn markup_keeps_unterminated_marker() {
        let spans = parse_markup("broken cyan_marker");
        let text: String = spans.iter().map(|span| span.text.as_str()).collect();
        assert_eq!(text, "broken cyan_marker");
        assert!(spans.iter().all(|span| span.color.is_none()));
    }

    #[test]
    fn input_setting_substitutes_values() {
        let d = def("Enable gamemode", "PULSE=input_value");
        assert_eq!(toggle(&d, false, "60", "My Game"), "PULSE=60");
        assert_eq!(toggle(&d, true, "60", "My Game"), "");
    }

    #[test]
    fn input_setting_uses_default_when_empty() {
        let mut d = def("Enable gamemode", "PULSE=input_value");
        d.default_value = Some("60".into());
        assert_eq!(toggle(&d, false, "  ", "g"), "PULSE=60");
    }

    #[test]
    fn virtual_desktop_uses_launcher_name() {
        let d = def(
            "Enable virtual desktop",
            "explorer /desktop='launcher_name',input_value",
        );
        assert_eq!(
            toggle(&d, false, "1920x1080", "My Game"),
            "explorer /desktop='My_Game',1920x1080"
        );
    }

    #[test]
    fn plain_setting_uses_example() {
        let d = def("Enable MangoHud", "mangohud");
        assert_eq!(toggle(&d, false, "", "g"), "mangohud");
    }

    #[test]
    fn file_limitation_gates_setting() {
        let mut d = def("Enable gamemode", "gamemoderun");
        d.limitation = Some(Limitation {
            file: vec!["/definitely/not/here".into()],
            ..Default::default()
        });
        assert!(!available(&d, &AvailabilityCtx::default()));
        assert!(unavailable_reasons(&d, &AvailabilityCtx::default())[0].contains("not installed"));
    }

    #[test]
    fn launcher_limitation_matches_runner_type() {
        let mut d = def("WineD3D", "WINEDLLOVERRIDES=d3d11=n");
        d.limitation = Some(Limitation {
            launcher: vec!["wine".into()],
            ..Default::default()
        });
        let ctx = AvailabilityCtx {
            launcher_type: Some("legendary"),
            runner_type: Some("wine"),
            gpu: "",
            ..Default::default()
        };
        assert!(available(&d, &ctx));
    }

    #[test]
    fn collect_skips_disabled_and_keeps_order() {
        let mut a = def("A", "a");
        a.value = Some("a".into());
        let b = def("B", "b");
        let groups = vec![SettingGroup {
            name: "g".into(),
            settings: vec![a, b],
        }];
        let out = collect(&groups);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].name, "A");
    }

    #[test]
    fn umu_native_runtime_hides_proton_and_keeps_runtime_update_and_sdl() {
        let groups = augment_with_umu_defaults(vec![]);
        let ctx = AvailabilityCtx {
            launcher_type: Some("umu"),
            runtime: Some("umu-sniper"),
            gpu: "AMD Radeon",
            ..Default::default()
        };
        for hidden in [
            "Enable Wayland",
            "Enable HDR",
            "Enable WoW64",
            "Prefer SDL",
            "Disable Protonfixes",
            "Set Wine DLL overrides",
            "Set DXVK frame rate limit",
            "Set VKD3D config",
        ] {
            let d = find_def(&groups, hidden).unwrap_or_else(|| panic!("missing {hidden}"));
            assert!(!available(d, &ctx), "{hidden} should be hidden for umu-native");
        }
        for kept in ["Disable UMU runtime updates", "Set SDL video driver"] {
            let d = find_def(&groups, kept).unwrap_or_else(|| panic!("missing {kept}"));
            assert!(available(d, &ctx), "{kept} should remain visible for umu-native");
        }
    }

    #[test]
    fn wineland_umu_hides_enable_wayland() {
        let groups = augment_with_umu_defaults(vec![]);
        let wayland = find_def(&groups, "Enable Wayland").unwrap();
        let wineland_ctx = AvailabilityCtx {
            launcher_type: Some("umu"),
            runner: Some("/home/deck/.local/share/Steam/compatibilitytools.d/Wineland-10"),
            ..Default::default()
        };
        assert!(!available(wayland, &wineland_ctx));

        let ge_ctx = AvailabilityCtx {
            launcher_type: Some("umu"),
            runner: Some("/home/deck/.local/share/Steam/compatibilitytools.d/GE-Proton10-1"),
            ..Default::default()
        };
        assert!(available(wayland, &ge_ctx));
    }

    #[test]
    fn virtual_desktop_restricted_strictly_to_wine() {
        let mut d = def(
            "Enable virtual desktop",
            "explorer /desktop='launcher_name',input_value",
        );
        d.limitation = Some(Limitation {
            launcher: vec!["wine".into()],
            ..Default::default()
        });
        assert!(available(
            &d,
            &AvailabilityCtx {
                launcher_type: Some("wine"),
                ..Default::default()
            }
        ));
        assert!(!available(
            &d,
            &AvailabilityCtx {
                launcher_type: Some("legendary"),
                runner_type: Some("wine"),
                ..Default::default()
            }
        ));
    }

    #[test]
    fn easyanticheat_hidden_on_umu_and_legendary_umu() {
        let mut d = def("Enable EasyAntiCheat", "PROTON_EAC_RUNTIME=\"input_value\"");
        d.limitation = Some(Limitation {
            launcher: vec!["proton".into()],
            ..Default::default()
        });
        assert!(available(
            &d,
            &AvailabilityCtx {
                launcher_type: Some("proton"),
                ..Default::default()
            }
        ));
        assert!(!available(
            &d,
            &AvailabilityCtx {
                launcher_type: Some("umu"),
                ..Default::default()
            }
        ));
        assert!(!available(
            &d,
            &AvailabilityCtx {
                launcher_type: Some("legendary"),
                runner_type: Some("umu"),
                ..Default::default()
            }
        ));
    }

    #[test]
    fn video_limitation_filters_gpu_case_insensitively() {
        let groups = augment_with_umu_defaults(vec![]);
        let nvapi = find_def(&groups, "Disable NVIDIA NVAPI").unwrap();
        let fsr4 = find_def(&groups, "Enable FSR 4 upgrade").unwrap();
        let dri_prime = find_def(&groups, "Set DRI_PRIME GPU").unwrap();

        let nv_ctx = AvailabilityCtx {
            launcher_type: Some("umu"),
            gpu: "VGA compatible controller: NVIDIA Corporation RTX 4080",
            ..Default::default()
        };
        let amd_ctx = AvailabilityCtx {
            launcher_type: Some("umu"),
            gpu: "VGA compatible controller: Advanced Micro Devices [AMD/ATI]",
            ..Default::default()
        };
        let intel_ctx = AvailabilityCtx {
            launcher_type: Some("umu"),
            gpu: "VGA compatible controller: Intel Corporation Arc",
            ..Default::default()
        };

        assert!(available(nvapi, &nv_ctx));
        assert!(!available(nvapi, &amd_ctx));
        assert!(available(fsr4, &amd_ctx));
        assert!(!available(fsr4, &nv_ctx));
        assert!(available(dri_prime, &amd_ctx));
        assert!(available(dri_prime, &intel_ctx));
        assert!(!available(dri_prime, &nv_ctx));
    }

    #[test]
    fn augment_cleans_legacy_entries_and_adds_new_builtin_options() {
        let mut legacy_gamescope = def("Enable gamescope", "gamescope input_value --");
        legacy_gamescope.default_value = Some("-f -U -h 720 -H 1080".into());
        legacy_gamescope.additional_text = Some("cyan_-U_end - old FSR flag".into());
        let legacy = vec![
            SettingGroup {
                name: "Main settings".into(),
                settings: vec![legacy_gamescope],
            },
            SettingGroup {
                name: "Wine FSR Settings".into(),
                settings: vec![def("Enable Wine FSR", "WINE_FULLSCREEN_FSR=1")],
            },
            SettingGroup {
                name: "Strangle settings".into(),
                settings: vec![def("Enable libstrangle", "strangle")],
            },
            SettingGroup {
                name: "Proton Settings".into(),
                settings: vec![
                    def("Enable Seccomp", "PROTON_USE_SECCOMP=1"),
                    def("Disable FUTEX2", "PROTON_NO_FUTEX2=0"),
                    def("Disable D3D9", "PROTON_NO_D3D9=1"),
                    def("Enable large address aware", "PROTON_FORCE_LARGE_ADDRESS_AWARE=1"),
                ],
            },
            SettingGroup {
                name: "DXVK Settings".into(),
                settings: vec![def("Enable Dxvk async", "DXVK_ASYNC=1")],
            },
            SettingGroup {
                name: "AMD GPU Settings".into(),
                settings: vec![def(
                    "Enable radeon ACO vulkan compiler",
                    "RADV_PERFTEST=aco",
                )],
            },
        ];

        let groups = augment_with_umu_defaults(legacy);
        for removed in [
            "Enable Seccomp",
            "Disable FUTEX2",
            "Disable D3D9",
            "Enable large address aware",
            "Enable Dxvk async",
            "Enable radeon ACO vulkan compiler",
            "Enable Wine FSR",
            "Enable libstrangle",
        ] {
            assert!(
                find_def(&groups, removed).is_none(),
                "obsolete setting should be removed: {removed}"
            );
        }

        let gamescope = find_def(&groups, "Enable gamescope").unwrap();
        assert!(!gamescope.limitation.as_ref().unwrap().file.is_empty());
        assert_eq!(
            gamescope.default_value.as_deref(),
            Some("-f -F fsr -h 720 -H 1080")
        );
        assert!(
            gamescope
                .additional_text
                .as_deref()
                .unwrap()
                .contains("cyan_-F fsr_end")
        );

        let wayland = find_def(&groups, "Enable Wayland").unwrap();
        assert!(
            !wayland
                .limitation
                .as_ref()
                .unwrap()
                .launcher
                .iter()
                .any(|l| l == "steam")
        );

        let host_lc = find_def(&groups, "Set locale (HOST_LC_ALL)").unwrap();
        let wine_lc = find_def(&groups, "Set locale (LC_ALL)").unwrap();
        assert!(available(
            host_lc,
            &AvailabilityCtx {
                launcher_type: Some("umu"),
                ..Default::default()
            }
        ));
        assert!(!available(
            host_lc,
            &AvailabilityCtx {
                launcher_type: Some("wine"),
                ..Default::default()
            }
        ));
        assert!(available(
            wine_lc,
            &AvailabilityCtx {
                launcher_type: Some("wine"),
                ..Default::default()
            }
        ));
        assert!(!available(
            wine_lc,
            &AvailabilityCtx {
                launcher_type: Some("umu"),
                ..Default::default()
            }
        ));

        for expected in [
            "Set Wine DLL overrides",
            "Set locale (HOST_LC_ALL)",
            "Set locale (LC_ALL)",
            "Enable NTSYNC",
            "Disable NTSYNC",
            "Disable NVIDIA NVAPI",
            "Enable DLSS upgrade",
            "Enable FSR 4 upgrade",
            "Hide NVIDIA GPU",
            "Disable XIM",
            "Set DXVK frame rate limit",
            "Enable DXVK HDR",
            "Set VKD3D config",
            "Set VKD3D feature level",
            "Set VKD3D frame rate limit",
            "Set MangoHud config",
            "Set SteamDeck mode",
            "Enable NVIDIA PRIME offload",
            "Set DRI_PRIME GPU",
            "Disable VSync",
            "Enable OBS Game Capture",
            "Set SDL video driver",
            "Set Qt platform",
        ] {
            assert!(
                find_def(&groups, expected).is_some(),
                "missing built-in setting: {expected}"
            );
        }
    }
}
