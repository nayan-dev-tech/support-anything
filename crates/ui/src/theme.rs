//! Sleek dark gaming theme tokens for Support Anything.

use egui::{Color32, CornerRadius, Stroke, Style, Visuals};
use support_anything_core::Severity;

pub const BG_OBSIDIAN: Color32 = Color32::from_rgb(10, 13, 19);
pub const BG_PANEL: Color32 = Color32::from_rgb(15, 20, 29);
pub const BG_CARD: Color32 = Color32::from_rgb(20, 26, 38);
pub const BG_CARD_HOVER: Color32 = Color32::from_rgb(27, 36, 52);
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(42, 53, 74);

pub const ACCENT_CYAN: Color32 = Color32::from_rgb(0, 224, 255);
pub const ACCENT_VIOLET: Color32 = Color32::from_rgb(130, 96, 255);
pub const STATUS_OK: Color32 = Color32::from_rgb(31, 224, 138);
pub const STATUS_WARN: Color32 = Color32::from_rgb(255, 180, 40);
pub const STATUS_BAD: Color32 = Color32::from_rgb(255, 78, 108);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(142, 156, 182);

pub fn apply_gaming_theme(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();
    visuals.panel_fill = BG_PANEL;
    visuals.window_fill = BG_CARD;
    visuals.extreme_bg_color = BG_OBSIDIAN;
    visuals.faint_bg_color = Color32::from_rgb(17, 22, 32);

    visuals.widgets.noninteractive.bg_fill = BG_CARD;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(8);

    visuals.widgets.inactive.bg_fill = Color32::from_rgb(28, 36, 52);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);

    visuals.widgets.hovered.bg_fill = BG_CARD_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT_CYAN);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);

    visuals.widgets.active.bg_fill = Color32::from_rgb(0, 128, 160);
    visuals.widgets.active.bg_stroke = Stroke::new(1.5, ACCENT_CYAN);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);

    visuals.selection.bg_fill = Color32::from_rgb(0, 140, 175);
    visuals.selection.stroke = Stroke::new(1.0, ACCENT_CYAN);
    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.menu_corner_radius = CornerRadius::same(10);

    ctx.set_visuals(visuals);

    let mut style: Style = (*ctx.global_style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 6.0);
    ctx.set_global_style(style);
}

pub fn severity_color(sev: Severity) -> Color32 {
    match sev {
        Severity::Ok => STATUS_OK,
        Severity::Info => ACCENT_CYAN,
        Severity::Warning => STATUS_WARN,
        Severity::Missing | Severity::Blocked => STATUS_BAD,
    }
}

pub fn draw_pill(ui: &mut egui::Ui, text: &str, color: Color32) {
    let fill = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 34);
    egui::Frame::NONE
        .fill(fill)
        .stroke(Stroke::new(1.0, color))
        .corner_radius(CornerRadius::same(99))
        .inner_margin(egui::Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).color(color).size(10.5).strong());
        });
}
