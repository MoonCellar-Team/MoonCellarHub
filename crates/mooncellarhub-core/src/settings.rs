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
    pub gpu: &'a str,
}

/// A setting is available when every limitation it declares matches the
/// current launcher and machine.
pub fn available(def: &SettingDef, ctx: &AvailabilityCtx) -> bool {
    unavailable_reasons(def, ctx).is_empty()
}

pub fn unavailable_reasons(def: &SettingDef, ctx: &AvailabilityCtx) -> Vec<String> {
    let Some(limitation) = &def.limitation else {
        return Vec::new();
    };
    let mut reasons = Vec::new();

    if !limitation.file.is_empty() && !limitation.file.iter().any(|path| Path::new(path).exists()) {
        reasons.push(format!("{} not installed", limitation.file.join(" or ")));
    }

    if !limitation.launcher.is_empty() {
        let mut current = [ctx.launcher_type, ctx.runner_type]
            .into_iter()
            .flatten()
            .map(|s| s.to_string())
            .collect::<Vec<_>>();
        if current.iter().any(|c| c == "umu") && !current.iter().any(|c| c == "proton") {
            current.push("proton".to_string());
        }
        if !limitation
            .launcher
            .iter()
            .any(|item| current.iter().any(|c| c == item))
        {
            reasons.push(format!("only for {}", limitation.launcher.join(",")));
        }
    }

    if !limitation.video.is_empty()
        && !limitation
            .video
            .iter()
            .any(|item| ctx.gpu.contains(item.as_str()))
    {
        reasons.push(format!("only for {}", limitation.video.join(",")));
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

/// Built-in UMU / modern Proton environment toggles matching Faugus Launcher.
/// Appended to the loaded settings catalog without duplicating existing entries.
pub fn augment_with_umu_defaults(mut groups: Vec<SettingGroup>) -> Vec<SettingGroup> {
    let existing: std::collections::HashSet<String> = groups
        .iter()
        .flat_map(|g| g.settings.iter().map(|s| s.name.clone()))
        .collect();

    let umu_limitation = || {
        Some(crate::model::Limitation {
            file: Vec::new(),
            launcher: vec!["umu".to_string(), "proton".to_string(), "steam".to_string()],
            video: Vec::new(),
        })
    };
    let umu_only_limitation = || {
        Some(crate::model::Limitation {
            file: Vec::new(),
            launcher: vec!["umu".to_string()],
            video: Vec::new(),
        })
    };

    let defs = vec![
        SettingDef {
            name: "Enable Wayland".to_string(),
            example_value: Some("PROTON_ENABLE_WAYLAND=1".to_string()),
            text: "Use native Wayland driver in Proton (cyan_PROTON_ENABLE_WAYLAND=1_end)".to_string(),
            limitation: umu_limitation(),
            ..Default::default()
        },
        SettingDef {
            name: "Enable HDR".to_string(),
            example_value: Some("PROTON_ENABLE_HDR=1".to_string()),
            text: "Enable HDR output in Proton (cyan_PROTON_ENABLE_HDR=1_end)".to_string(),
            limitation: umu_limitation(),
            ..Default::default()
        },
        SettingDef {
            name: "Enable WoW64".to_string(),
            example_value: Some("PROTON_USE_WOW64=1".to_string()),
            text: "Run 32-bit Windows apps through 64-bit WoW64 (cyan_PROTON_USE_WOW64=1_end)".to_string(),
            limitation: umu_limitation(),
            ..Default::default()
        },
        SettingDef {
            name: "Prefer SDL".to_string(),
            example_value: Some("PROTON_PREFER_SDL=1".to_string()),
            text: "Prefer SDL controller backend in Proton (cyan_PROTON_PREFER_SDL=1_end)".to_string(),
            limitation: umu_limitation(),
            ..Default::default()
        },
        SettingDef {
            name: "Disable Protonfixes".to_string(),
            example_value: Some("PROTONFIXES_DISABLE=1".to_string()),
            text: "Skip automatic umu-protonfixes for this game (cyan_PROTONFIXES_DISABLE=1_end)".to_string(),
            limitation: umu_only_limitation(),
            ..Default::default()
        },
        SettingDef {
            name: "Disable UMU runtime updates".to_string(),
            example_value: Some("UMU_RUNTIME_UPDATE=0".to_string()),
            text: "Prevent umu-run from checking for Steam Runtime updates on launch".to_string(),
            limitation: umu_only_limitation(),
            ..Default::default()
        },
    ];

    let missing: Vec<SettingDef> = defs
        .into_iter()
        .filter(|d| !existing.contains(&d.name))
        .collect();
    if !missing.is_empty() {
        groups.push(SettingGroup {
            name: "UMU & Proton Extras".to_string(),
            settings: missing,
        });
    }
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
}
