use egui::{Color32, CornerRadius, Stroke, Style, Visuals};

pub const BG_COLOR: Color32 = Color32::WHITE;
pub const PANEL_COLOR: Color32 = Color32::WHITE;
pub const SUBTLE_BG: Color32 = Color32::from_rgb(248, 250, 252);
pub const ACCENT_COLOR: Color32 = Color32::from_rgb(37, 99, 235);
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(239, 246, 255);
pub const SUCCESS_COLOR: Color32 = Color32::from_rgb(22, 163, 74);
pub const SUCCESS_SOFT: Color32 = Color32::from_rgb(240, 253, 244);
pub const DANGER_COLOR: Color32 = Color32::from_rgb(220, 38, 38);
pub const DANGER_SOFT: Color32 = Color32::from_rgb(254, 242, 242);
pub const WARNING_COLOR: Color32 = Color32::from_rgb(217, 119, 6);
pub const TEXT_COLOR: Color32 = Color32::from_rgb(15, 23, 42);
pub const MUTED_TEXT: Color32 = Color32::from_rgb(100, 116, 139);
pub const BORDER_COLOR: Color32 = Color32::from_rgb(226, 232, 240);
pub const CONSOLE_BG: Color32 = Color32::from_rgb(248, 250, 252);

pub fn apply_light_theme(ctx: &egui::Context) {
    let mut style = Style::default();
    let mut visuals = Visuals::light();

    visuals.window_fill = BG_COLOR;
    visuals.panel_fill = BG_COLOR;
    visuals.extreme_bg_color = SUBTLE_BG;
    visuals.faint_bg_color = SUBTLE_BG;
    visuals.override_text_color = Some(TEXT_COLOR);
    visuals.window_corner_radius = CornerRadius::same(8);
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER_COLOR);

    visuals.widgets.noninteractive.bg_fill = PANEL_COLOR;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_COLOR);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_COLOR);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(6);

    visuals.widgets.inactive.bg_fill = SUBTLE_BG;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_COLOR);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_COLOR);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);

    visuals.widgets.hovered.bg_fill = ACCENT_SOFT;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, ACCENT_COLOR);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT_COLOR);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);

    visuals.widgets.active.bg_fill = ACCENT_SOFT;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, ACCENT_COLOR);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT_COLOR);
    visuals.widgets.active.corner_radius = CornerRadius::same(6);

    visuals.selection.bg_fill = ACCENT_COLOR;
    visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);

    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.window_margin = egui::Margin::same(14);
    ctx.set_style(style);
}
