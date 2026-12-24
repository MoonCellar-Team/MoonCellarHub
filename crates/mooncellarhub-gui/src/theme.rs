//! MoonCellar visual language for the whole application.

use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle,
    Visuals,
};
use std::sync::Arc;

/// MoonCellar palette (from the MoonCellar site theme).
pub const BG: Color32 = Color32::from_rgb(0x19, 0x1d, 0x24);
pub const BG_SOFT: Color32 = Color32::from_rgb(0x21, 0x27, 0x31);
pub const BG_RAISED: Color32 = Color32::from_rgb(0x2c, 0x33, 0x40);
pub const BG_ACTIVE: Color32 = Color32::from_rgb(0x37, 0x41, 0x51);
pub const BG_INPUT: Color32 = Color32::from_rgb(0x15, 0x19, 0x1f);
pub const ACCENT: Color32 = Color32::from_rgb(0x69, 0x51, 0xee);
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(0x88, 0x77, 0xf2);
pub const POSITIVE: Color32 = Color32::from_rgb(0x00, 0xc2, 0x92);
pub const NEGATIVE: Color32 = Color32::from_rgb(0xd0, 0x27, 0x29);
pub const ATTENTION: Color32 = Color32::from_rgb(0xff, 0xc4, 0x51);
/// Terminal cyan used by the settings catalog markup.
pub const CYAN: Color32 = Color32::from_rgb(0x5c, 0xc8, 0xd7);
pub const TEXT: Color32 = Color32::from_rgb(0xff, 0xff, 0xff);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(0xd9, 0xd9, 0xd9);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0xb0, 0xb2, 0xbc);
pub const BORDER: Color32 = Color32::from_rgb(0x26, 0x2d, 0x2f);

/// Monospace + proportional faces, taken from the system when available.
const FONT_CANDIDATES: [&str; 10] = [
    "/usr/share/fonts/inter/Inter-Regular.ttf",
    "/usr/share/fonts/TTF/Inter-Regular.ttf",
    "/usr/share/fonts/truetype/inter/Inter-Regular.ttf",
    "/usr/share/fonts/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    "/usr/share/fonts/Adwaita/AdwaitaSans-Regular.ttf",
    "/usr/share/fonts/TTF/OpenSans-Regular.ttf",
];

const MONO_CANDIDATES: [&str; 6] = [
    "/usr/share/fonts/TTF/JetBrainsMono-Regular.ttf",
    "/usr/share/fonts/jetbrains-mono/JetBrainsMono-Regular.ttf",
    "/usr/share/fonts/noto/NotoSansMono-Regular.ttf",
    "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    "/usr/share/fonts/liberation/LiberationMono-Regular.ttf",
];

fn first_existing(candidates: &[&str]) -> Option<Vec<u8>> {
    candidates
        .iter()
        .find_map(|path| std::fs::read(path).ok())
        .or_else(|| {
            // Last resort: scan the font directories for any TrueType file.
            for dir in [
                "/usr/share/fonts",
                "/usr/local/share/fonts",
                "/home/deck/.local/share/fonts",
            ] {
                for entry in walkdir::WalkDir::new(dir)
                    .max_depth(4)
                    .into_iter()
                    .flatten()
                {
                    let path = entry.path();
                    if !path.is_file() {
                        continue;
                    }
                    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
                    if !matches!(ext, "ttf" | "otf") {
                        continue;
                    }
                    if let Ok(bytes) = std::fs::read(path) {
                        return Some(bytes);
                    }
                }
            }
            None
        })
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    if let Some(bytes) = first_existing(&FONT_CANDIDATES) {
        fonts
            .font_data
            .insert("inter".to_owned(), Arc::new(FontData::from_owned(bytes)));
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts
                .families
                .entry(family)
                .or_default()
                .insert(0, "inter".to_owned());
        }
    }
    if let Some(bytes) = first_existing(&MONO_CANDIDATES) {
        fonts
            .font_data
            .insert("mono".to_owned(), Arc::new(FontData::from_owned(bytes)));
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, "mono".to_owned());
    }
    ctx.set_fonts(fonts);
}

fn install_style(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    let mut visuals = Visuals::dark();
    visuals.panel_fill = BG;
    visuals.window_fill = BG_SOFT;
    visuals.extreme_bg_color = BG_INPUT;
    visuals.faint_bg_color = BG_SOFT;
    visuals.override_text_color = Some(TEXT_SECONDARY);
    visuals.hyperlink_color = ACCENT_SOFT;
    visuals.selection.bg_fill = ACCENT.gamma_multiply(0.45);
    visuals.selection.stroke = Stroke::new(1.0, TEXT);
    visuals.window_stroke = Stroke::new(1.0, BORDER);

    let rounded = CornerRadius::same(10);
    visuals.widgets.noninteractive.bg_fill = BG_SOFT;
    visuals.widgets.noninteractive.weak_bg_fill = BG_SOFT;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_SECONDARY);
    visuals.widgets.noninteractive.corner_radius = rounded;

    visuals.widgets.inactive.bg_fill = BG_RAISED;
    visuals.widgets.inactive.weak_bg_fill = BG_RAISED;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    visuals.widgets.inactive.corner_radius = rounded;

    visuals.widgets.hovered.bg_fill = BG_ACTIVE;
    visuals.widgets.hovered.weak_bg_fill = BG_ACTIVE;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT.gamma_multiply(0.7));
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT);
    visuals.widgets.hovered.corner_radius = rounded;

    visuals.widgets.active.bg_fill = ACCENT.gamma_multiply(0.85);
    visuals.widgets.active.weak_bg_fill = ACCENT.gamma_multiply(0.85);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, TEXT);
    visuals.widgets.active.corner_radius = rounded;

    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(10.0, 9.0);
    style.spacing.button_padding = egui::vec2(14.0, 8.0);
    style.spacing.interact_size = egui::vec2(40.0, 34.0);
    style.spacing.menu_margin = egui::Margin::same(8);
    style.spacing.indent = 18.0;

    use TextStyle as T;
    style.text_styles = [
        (T::Heading, FontId::new(26.0, FontFamily::Proportional)),
        (T::Body, FontId::new(15.0, FontFamily::Proportional)),
        (T::Button, FontId::new(14.0, FontFamily::Proportional)),
        (T::Small, FontId::new(12.0, FontFamily::Proportional)),
        (T::Monospace, FontId::new(13.0, FontFamily::Monospace)),
    ]
    .into();
    ctx.set_style_of(egui::Theme::Dark, style.clone());
    ctx.set_style_of(egui::Theme::Light, style);
}

pub fn install(ctx: &egui::Context) {
    install_fonts(ctx);
    install_style(ctx);
}

/// Draws the MoonCellar crescent mark at `size` points.
pub fn crescent(painter: &egui::Painter, center: egui::Pos2, size: f32, fg: Color32, bg: Color32) {
    let r = size * 0.5;
    painter.circle_filled(center, r, fg);
    // Carve a second circle out of the right side to get the crescent.
    painter.circle_filled(center + egui::vec2(r * 0.44, -r * 0.12), r * 0.84, bg);
}
