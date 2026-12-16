//! How the windows of MapMaster look: the Studio's and the setup's.

use eframe::egui::{self, Color32, CornerRadius, FontId, Stroke, Vec2};

pub const ACCENT: Color32 = Color32::from_rgb(86, 186, 172);
pub const AMBER: Color32 = Color32::from_rgb(226, 170, 80);
pub const RED: Color32 = Color32::from_rgb(226, 104, 96);
pub const GREEN: Color32 = Color32::from_rgb(124, 196, 106);
pub const WEAK: Color32 = Color32::from_rgb(140, 146, 156);

pub fn apply_theme(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = Color32::from_rgb(30, 33, 39);
    v.window_fill = Color32::from_rgb(36, 40, 47);
    v.extreme_bg_color = Color32::from_rgb(21, 23, 27);
    v.faint_bg_color = Color32::from_rgb(37, 41, 48);
    v.selection.bg_fill = Color32::from_rgb(44, 104, 97);
    v.selection.stroke = Stroke::new(1.0, Color32::from_rgb(170, 230, 220));
    v.hyperlink_color = ACCENT;
    v.warn_fg_color = AMBER;
    v.error_fg_color = RED;
    v.window_corner_radius = CornerRadius::same(8);
    v.window_stroke = Stroke::new(1.0, Color32::from_rgb(56, 62, 72));
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(48, 53, 61));
    ctx.set_visuals_of(egui::Theme::Dark, v);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = Vec2::new(8.0, 6.0);
        s.spacing.button_padding = Vec2::new(8.0, 4.0);
        s.spacing.interact_size.y = 24.0;
        use egui::TextStyle::*;
        s.text_styles.insert(Body, FontId::proportional(14.0));
        s.text_styles.insert(Button, FontId::proportional(14.0));
        s.text_styles.insert(Heading, FontId::proportional(18.0));
        s.text_styles.insert(Small, FontId::proportional(11.5));
        s.text_styles.insert(Monospace, FontId::monospace(12.5));
    });
}
