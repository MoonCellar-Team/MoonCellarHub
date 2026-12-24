//! Small MoonCellar-flavoured widgets shared by all pages.

use crate::theme::*;
use egui::text::LayoutJob;
use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Layout, Margin, Rect, Response, RichText, Sense,
    Stroke, StrokeKind, Ui, Vec2,
};
use mooncellarhub_core::settings::{parse_markup, MarkupColor, Span};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Danger,
    DangerQuiet,
    Ghost,
}

impl ButtonKind {
    fn colors(self, hovered: bool) -> (Color32, Option<Color32>, Color32) {
        match self {
            ButtonKind::Primary => (if hovered { ACCENT_SOFT } else { ACCENT }, None, TEXT),
            ButtonKind::Secondary => (
                if hovered { BG_ACTIVE } else { BG_RAISED },
                Some(BORDER),
                TEXT,
            ),
            ButtonKind::Danger => (
                if hovered {
                    NEGATIVE.gamma_multiply(0.9)
                } else {
                    NEGATIVE.gamma_multiply(0.75)
                },
                None,
                TEXT,
            ),
            ButtonKind::DangerQuiet => (
                if hovered {
                    NEGATIVE.gamma_multiply(0.30)
                } else {
                    BG_RAISED
                },
                Some(if hovered { NEGATIVE } else { BORDER }),
                if hovered { TEXT } else { TEXT_SECONDARY },
            ),
            ButtonKind::Ghost => (
                if hovered {
                    BG_ACTIVE.gamma_multiply(0.8)
                } else {
                    Color32::TRANSPARENT
                },
                None,
                if hovered { TEXT } else { TEXT_MUTED },
            ),
        }
    }
}

/// A button with consistent geometry and hover feedback.
pub fn button(ui: &mut Ui, text: &str, kind: ButtonKind) -> Response {
    let font = FontId::new(14.0, egui::FontFamily::Proportional);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, TEXT);
    let padding = Vec2::new(16.0, 8.0);
    let size = Vec2::new(
        galley.size().x + padding.x * 2.0,
        (galley.size().y + padding.y * 2.0).max(32.0),
    );
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let hovered = response.hovered();
    let (fill, border, text_color) = kind.colors(hovered);
    let radius = CornerRadius::same(10);
    if fill != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, radius, fill);
    }
    if let Some(border) = border {
        ui.painter()
            .rect_stroke(rect, radius, Stroke::new(1.0, border), StrokeKind::Inside);
    }
    let text_pos = rect.center() - galley.size() * 0.5;
    ui.painter().galley(text_pos, galley, text_color);
    response
}

pub fn primary(ui: &mut Ui, text: &str) -> Response {
    button(ui, text, ButtonKind::Primary)
}

pub fn secondary(ui: &mut Ui, text: &str) -> Response {
    button(ui, text, ButtonKind::Secondary)
}

pub fn danger(ui: &mut Ui, text: &str) -> Response {
    button(ui, text, ButtonKind::Danger)
}

/// Quiet destructive action for list rows; the solid red variant is
/// reserved for confirmation dialogs.
pub fn danger_quiet(ui: &mut Ui, text: &str) -> Response {
    button(ui, text, ButtonKind::DangerQuiet)
}

pub fn ghost(ui: &mut Ui, text: &str) -> Response {
    button(ui, text, ButtonKind::Ghost)
}

/// Window/sidebar heading.
pub fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(26.0).color(TEXT).strong());
    ui.add_space(2.0);
}

pub fn subtitle(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(13.5).color(TEXT_MUTED));
}

/// Small uppercase group label.
pub fn section(ui: &mut Ui, text: &str) {
    ui.add_space(6.0);
    ui.label(
        RichText::new(text.to_uppercase())
            .size(11.0)
            .color(TEXT_MUTED)
            .strong(),
    );
    ui.add_space(2.0);
}

pub fn card(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    egui::Frame::NONE
        .fill(BG_SOFT)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}

/// Vertical field with a caption above the text box.
pub fn field(ui: &mut Ui, label: &str, value: &mut String, hint: &str) {
    ui.label(RichText::new(label).size(12.5).color(TEXT_MUTED));
    ui.add(
        egui::TextEdit::singleline(value)
            .hint_text(hint)
            .desired_width(f32::INFINITY)
            .margin(Margin::symmetric(10, 7)),
    );
}

/// Single-line text input without a caption.
pub fn input(ui: &mut Ui, value: &mut String, hint: &str) -> Response {
    ui.add(
        egui::TextEdit::singleline(value)
            .hint_text(hint)
            .desired_width(f32::INFINITY)
            .margin(Margin::symmetric(10, 7)),
    )
}

/// Input that gives up space to its neighbours, for use in `ui.horizontal`.
pub fn input_width(ui: &mut Ui, value: &mut String, hint: &str, width: f32) -> Response {
    ui.add(
        egui::TextEdit::singleline(value)
            .hint_text(hint)
            .desired_width(width.max(80.0))
            .margin(Margin::symmetric(10, 7)),
    )
}

pub fn search(ui: &mut Ui, value: &mut String, hint: &str) -> Response {
    ui.add(
        egui::TextEdit::singleline(value)
            .hint_text(hint)
            .desired_width(260.0)
            .margin(Margin::symmetric(10, 7)),
    )
}

/// Label + value pair used in summary blocks.
pub fn kv(ui: &mut Ui, key: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(key).size(12.5).color(TEXT_MUTED));
        ui.label(RichText::new(value).size(12.5).color(TEXT_SECONDARY));
    });
}

/// A small coloured chip.
pub fn pill(ui: &mut Ui, text: &str, color: Color32) {
    let font = FontId::new(11.5, egui::FontFamily::Proportional);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    let size = Vec2::new(galley.size().x + 16.0, galley.size().y + 7.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(9), color.gamma_multiply(0.16));
    ui.painter()
        .galley(rect.center() - galley.size() * 0.5, galley, color);
}

/// Rounded switch; click toggles the value.
pub fn toggle(ui: &mut Ui, on: &mut bool) -> Response {
    let size = Vec2::new(40.0, 22.0);
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let t = ui.ctx().animate_bool(response.id, *on);
    let track = if *on { ACCENT } else { BG_ACTIVE };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(11), track);
    let x = egui::lerp((rect.left() + 11.0)..=(rect.right() - 11.0), t);
    ui.painter()
        .circle_filled(egui::pos2(x, rect.center().y), 7.5, Color32::WHITE);
    response
}

/// Renders `cyan_…_end` / `green_…_end` markup from settings.json.
pub fn markup(ui: &mut Ui, text: &str, size: f32) {
    let spans: Vec<Span> = parse_markup(text);
    if spans.is_empty() {
        return;
    }
    let mut job = LayoutJob::default();
    let font = FontId::new(size, egui::FontFamily::Proportional);
    for span in spans {
        let color = match span.color {
            Some(MarkupColor::Cyan) => CYAN,
            Some(MarkupColor::Green) => POSITIVE,
            None => TEXT_SECONDARY,
        };
        job.append(
            &span.text,
            0.0,
            egui::TextFormat {
                font_id: font.clone(),
                color,
                ..Default::default()
            },
        );
    }
    ui.label(job);
}

/// Terminal-ish output block with the newest line at the bottom.
pub fn console(ui: &mut Ui, lines: &[String]) {
    let height = 132.0;
    egui::Frame::NONE
        .fill(BG_INPUT)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_min_height(height);
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .stick_to_bottom(true)
                .max_height(height)
                .show(ui, |ui| {
                    if lines.is_empty() {
                        ui.label(
                            RichText::new("no output yet")
                                .size(12.0)
                                .color(TEXT_MUTED)
                                .monospace(),
                        );
                    }
                    for line in lines {
                        ui.label(
                            RichText::new(line)
                                .size(12.0)
                                .color(TEXT_SECONDARY)
                                .monospace(),
                        );
                    }
                });
        });
}

pub fn progress(ui: &mut Ui, fraction: f32, label: &str) {
    ui.add(
        egui::ProgressBar::new(fraction.clamp(0.0, 1.0))
            .desired_height(6.0)
            .text(RichText::new(label).size(11.0).color(TEXT_MUTED)),
    );
}

pub fn empty_state(ui: &mut Ui, title_text: &str, hint: &str) {
    ui.add_space(18.0);
    ui.vertical_centered(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(56.0, 56.0), Sense::hover());
        crescent(ui.painter(), rect.center(), 44.0, BG_ACTIVE, BG);
        ui.add_space(10.0);
        ui.label(RichText::new(title_text).size(16.0).color(TEXT_SECONDARY));
        ui.label(RichText::new(hint).size(12.5).color(TEXT_MUTED));
    });
    ui.add_space(18.0);
}

/// Sidebar mark + wordmark.
pub fn brand(ui: &mut Ui) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(34.0, 34.0), Sense::hover());
        crescent(ui.painter(), rect.center(), 30.0, ACCENT, BG_SOFT);
        ui.add_space(4.0);
        ui.vertical(|ui| {
            ui.label(RichText::new("MoonCellarHub").size(16.0).color(TEXT).strong());
            ui.label(RichText::new("MoonCellar").size(10.5).color(TEXT_MUTED));
        });
    });
}

/// Left navigation entry with the MoonCellar active indicator.
pub fn nav_item(ui: &mut Ui, label: &str, selected: bool) -> Response {
    let desired = Vec2::new(ui.available_width(), 38.0);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if selected || response.hovered() {
        let fill = if selected {
            BG_RAISED
        } else {
            BG_RAISED.gamma_multiply(0.55)
        };
        ui.painter().rect_filled(rect, CornerRadius::same(10), fill);
    }
    if selected {
        let bar = Rect::from_min_size(
            egui::pos2(rect.left() + 3.0, rect.top() + 9.0),
            Vec2::new(3.0, rect.height() - 18.0),
        );
        ui.painter().rect_filled(bar, CornerRadius::same(2), ACCENT);
    }
    ui.painter().text(
        egui::pos2(rect.left() + 16.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::new(14.0, egui::FontFamily::Proportional),
        if selected { TEXT } else { TEXT_MUTED },
    );
    response
}

/// Horizontal row: label on the left (fixed width), content on the right.
pub fn labeled<R>(ui: &mut Ui, label: &str, width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            Vec2::new(width, 20.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.label(RichText::new(label).size(12.5).color(TEXT_MUTED));
            },
        );
        add(ui)
    })
    .inner
}

/// Scrollable page body with consistent padding.
pub fn page<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let width = ui.available_width();
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_max_width(width);
            add(ui)
        })
        .inner
}
