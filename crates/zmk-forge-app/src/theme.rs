//! Theme palettes (Catppuccin Mocha dark & clean light) and semantic keycap colors.

use egui::{Color32, CornerRadius, Stroke, Visuals};
use zmk_core::keycodes::BehaviorCategory;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ThemeKind {
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy)]
pub struct AppPalette {
    pub bg_canvas: Color32,
    pub bg_panel: Color32,
    pub bg_surface: Color32,
    pub bg_hover: Color32,
    pub border: Color32,
    pub text_primary: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub error: Color32,
    pub keycap_fill: Color32,
    pub keycap_fill_selected: Color32,
    pub keycap_border: Color32,
    pub keycap_border_selected: Color32,
    pub keycap_shadow: Color32,
}

impl AppPalette {
    pub fn for_kind(kind: ThemeKind) -> Self {
        match kind {
            ThemeKind::Dark => Self {
                bg_canvas: Color32::from_rgb(24, 24, 37),
                bg_panel: Color32::from_rgb(30, 30, 46),
                bg_surface: Color32::from_rgb(49, 50, 68),
                bg_hover: Color32::from_rgb(69, 71, 90),
                border: Color32::from_rgb(88, 91, 112),
                text_primary: Color32::from_rgb(205, 214, 244),
                text_muted: Color32::from_rgb(147, 153, 178),
                accent: Color32::from_rgb(137, 180, 250),
                accent_soft: Color32::from_rgb(45, 58, 92),
                success: Color32::from_rgb(166, 227, 161),
                warning: Color32::from_rgb(249, 226, 175),
                error: Color32::from_rgb(243, 139, 168),
                keycap_fill: Color32::from_rgb(43, 45, 62),
                keycap_fill_selected: Color32::from_rgb(56, 68, 108),
                keycap_border: Color32::from_rgb(88, 91, 112),
                keycap_border_selected: Color32::from_rgb(137, 180, 250),
                keycap_shadow: Color32::from_rgba_unmultiplied(0, 0, 0, 110),
            },
            ThemeKind::Light => Self {
                bg_canvas: Color32::from_rgb(239, 241, 245),
                bg_panel: Color32::from_rgb(248, 249, 251),
                bg_surface: Color32::from_rgb(220, 224, 232),
                bg_hover: Color32::from_rgb(204, 208, 218),
                border: Color32::from_rgb(172, 176, 190),
                text_primary: Color32::from_rgb(76, 79, 105),
                text_muted: Color32::from_rgb(108, 111, 133),
                accent: Color32::from_rgb(30, 102, 245),
                accent_soft: Color32::from_rgb(212, 224, 252),
                success: Color32::from_rgb(64, 160, 43),
                warning: Color32::from_rgb(223, 142, 29),
                error: Color32::from_rgb(210, 15, 57),
                keycap_fill: Color32::from_rgb(255, 255, 255),
                keycap_fill_selected: Color32::from_rgb(226, 236, 255),
                keycap_border: Color32::from_rgb(188, 192, 204),
                keycap_border_selected: Color32::from_rgb(30, 102, 245),
                keycap_shadow: Color32::from_rgba_unmultiplied(30, 35, 50, 45),
            },
        }
    }

    pub fn behavior_accent(&self, cat: BehaviorCategory, kind: ThemeKind) -> Color32 {
        match (cat, kind) {
            (BehaviorCategory::KeyPress, ThemeKind::Dark) => Color32::from_rgb(137, 180, 250),
            (BehaviorCategory::Layer, ThemeKind::Dark) => Color32::from_rgb(203, 166, 247),
            (BehaviorCategory::HoldTap, ThemeKind::Dark) => Color32::from_rgb(148, 226, 213),
            (BehaviorCategory::Bluetooth, ThemeKind::Dark) => Color32::from_rgb(116, 199, 236),
            (BehaviorCategory::Output, ThemeKind::Dark) => Color32::from_rgb(116, 199, 236),
            (BehaviorCategory::RgbMedia, ThemeKind::Dark) => Color32::from_rgb(249, 226, 175),
            (BehaviorCategory::System, ThemeKind::Dark) => Color32::from_rgb(243, 139, 168),
            (BehaviorCategory::Mouse, ThemeKind::Dark) => Color32::from_rgb(166, 227, 161),
            (BehaviorCategory::Custom, ThemeKind::Dark) => Color32::from_rgb(250, 179, 135),

            (BehaviorCategory::KeyPress, ThemeKind::Light) => Color32::from_rgb(30, 102, 245),
            (BehaviorCategory::Layer, ThemeKind::Light) => Color32::from_rgb(136, 57, 239),
            (BehaviorCategory::HoldTap, ThemeKind::Light) => Color32::from_rgb(23, 146, 153),
            (BehaviorCategory::Bluetooth, ThemeKind::Light) => Color32::from_rgb(32, 159, 181),
            (BehaviorCategory::Output, ThemeKind::Light) => Color32::from_rgb(32, 159, 181),
            (BehaviorCategory::RgbMedia, ThemeKind::Light) => Color32::from_rgb(223, 142, 29),
            (BehaviorCategory::System, ThemeKind::Light) => Color32::from_rgb(210, 15, 57),
            (BehaviorCategory::Mouse, ThemeKind::Light) => Color32::from_rgb(64, 160, 43),
            (BehaviorCategory::Custom, ThemeKind::Light) => Color32::from_rgb(254, 100, 11),
        }
    }
}

pub fn apply_theme(ctx: &egui::Context, kind: ThemeKind) {
    let p = AppPalette::for_kind(kind);
    let mut visuals = match kind {
        ThemeKind::Dark => Visuals::dark(),
        ThemeKind::Light => Visuals::light(),
    };
    visuals.panel_fill = p.bg_panel;
    visuals.window_fill = p.bg_panel;
    visuals.extreme_bg_color = p.bg_canvas;
    visuals.faint_bg_color = p.bg_surface;
    visuals.selection.bg_fill = p.accent_soft;
    visuals.selection.stroke = Stroke::new(1.0, p.accent);
    visuals.widgets.noninteractive.bg_fill = p.bg_panel;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    visuals.widgets.inactive.bg_fill = p.bg_surface;
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);
    visuals.widgets.hovered.bg_fill = p.bg_hover;
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);
    visuals.widgets.active.bg_fill = p.accent_soft;
    visuals.widgets.active.corner_radius = CornerRadius::same(6);
    ctx.set_visuals(visuals);
}
