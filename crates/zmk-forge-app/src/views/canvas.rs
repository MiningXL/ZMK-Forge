//! Custom `egui::Painter` interactive keyboard canvas supporting rotated keys,
//! exact inverse-rotation hit testing, pan/zoom/fit-to-view, combo dots, and key index badges.

use std::collections::HashSet;

use egui::epaint::{PathShape, Shape};
use egui::{Align2, FontId, Pos2, Rect, Sense, Stroke, Ui, vec2};
use zmk_core::dts::model::Binding;
use zmk_core::keycodes::{behavior_category, format_binding_legend};

use crate::app::ZmkForgeApp;
use crate::theme::AppPalette;

const KEY_UNIT_PX: f32 = 58.0;
const KEY_PAD: f32 = 2.5;

pub fn show(app: &mut ZmkForgeApp, ui: &mut Ui) {
    let pal = AppPalette::for_kind(app.theme);

    // Mini canvas toolbar
    ui.horizontal(|ui| {
        ui.strong(&app.layout.name);
        ui.label(format!("• {} keys", app.layout.keys.len()));
        if app.combo_pick_mode {
            ui.colored_label(pal.warning, "• COMBO PICK MODE (click keys)");
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button("Fit").clicked() {
                app.canvas_user_transformed = false;
                app.canvas_fit_pending_frames = 1;
            }
            if ui.small_button("+").clicked() {
                app.canvas_zoom = (app.canvas_zoom * 1.15).min(2.6);
                app.canvas_user_transformed = true;
                app.canvas_fit_pending_frames = 0;
            }
            ui.label(format!("{:.0}%", app.canvas_zoom * 100.0));
            if ui.small_button("−").clicked() {
                app.canvas_zoom = (app.canvas_zoom / 1.15).max(0.35);
                app.canvas_user_transformed = true;
                app.canvas_fit_pending_frames = 0;
            }
        });
    });

    let avail = ui.available_size();
    let (rect, response) = ui.allocate_exact_size(avail, Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, pal.bg_canvas);

    // Compute fit transform once viewport/panel dimensions have settled
    let (min_x, min_y, max_x, max_y) = app.layout.bounds();
    let layout_w = (max_x - min_x).max(1.0);
    let layout_h = (max_y - min_y).max(1.0);

    if rect.width() < 150.0 || rect.height() < 120.0 {
        ui.ctx().request_repaint();
    } else {
        let size_changed = (rect.size() - app.canvas_last_rect_size).length() > 4.0;
        let should_fit =
            app.canvas_fit_pending_frames > 0 || (!app.canvas_user_transformed && size_changed);
        if should_fit {
            let margin = 32.0;
            let zx = (rect.width() - margin) / (layout_w * KEY_UNIT_PX);
            let zy = (rect.height() - margin) / (layout_h * KEY_UNIT_PX);
            app.canvas_zoom = zx.min(zy).clamp(0.4, 1.8);
            app.canvas_pan = egui::Vec2::ZERO;
            app.canvas_last_rect_size = rect.size();
            app.canvas_fit_pending_frames = app.canvas_fit_pending_frames.saturating_sub(1);
            if app.canvas_fit_pending_frames > 0 {
                ui.ctx().request_repaint();
            }
        }
    }

    // Pan with middle-drag or right-drag
    if response.dragged_by(egui::PointerButton::Middle)
        || response.dragged_by(egui::PointerButton::Secondary)
    {
        app.canvas_pan += response.drag_delta();
        app.canvas_user_transformed = true;
        app.canvas_fit_pending_frames = 0;
    }

    // Zoom with scroll wheel when hovering canvas
    if response.hovered() {
        let scroll_y = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll_y.abs() > 0.5 {
            let factor = (1.0 + scroll_y * 0.002).clamp(0.8, 1.25);
            app.canvas_zoom = (app.canvas_zoom * factor).clamp(0.35, 2.6);
            app.canvas_user_transformed = true;
            app.canvas_fit_pending_frames = 0;
        }
    }

    let unit_px = KEY_UNIT_PX * app.canvas_zoom;
    let center_x = (min_x + max_x) * 0.5;
    let center_y = (min_y + max_y) * 0.5;
    let origin = rect.center() + app.canvas_pan;

    let to_screen = |kx: f32, ky: f32| -> Pos2 {
        Pos2::new(
            origin.x + (kx - center_x) * unit_px,
            origin.y + (ky - center_y) * unit_px,
        )
    };
    let to_key_units = |pos: Pos2| -> (f32, f32) {
        (
            (pos.x - origin.x) / unit_px + center_x,
            (pos.y - origin.y) / unit_px + center_y,
        )
    };

    // Determine combo participation set for badge dots
    let mut combo_keys: HashSet<usize> = HashSet::new();
    if let Some(doc) = app.repo.as_ref().and_then(|r| r.keymap.as_ref()) {
        for c in &doc.combos {
            for &pos in &c.key_positions {
                combo_keys.insert(pos as usize);
            }
        }
    }

    // Hit test hover
    let hovered_key = response.hover_pos().and_then(|hp| {
        let (kx, ky) = to_key_units(hp);
        app.layout
            .keys
            .iter()
            .rev()
            .find(|k| k.contains_point(kx, ky))
            .map(|k| k.index)
    });

    if response.clicked()
        && let Some(idx) = hovered_key
    {
        if app.combo_pick_mode {
            let u = idx as u32;
            if !app.combo_draft_positions.remove(&u) {
                app.combo_draft_positions.insert(u);
            }
        } else {
            app.selected_key = Some(idx);
            app.sync_raw_binding_draft();
        }
    }

    let doc_opt = app.repo.as_ref().and_then(|r| r.keymap.as_ref());

    for key in &app.layout.keys {
        let binding = doc_opt
            .and_then(|d| d.layers.get(app.active_layer))
            .and_then(|l| l.bindings.get(key.index));

        let fallback_binding = Binding::trans();
        let active_binding = binding.unwrap_or(&fallback_binding);
        let cat = behavior_category(&active_binding.behavior);
        let accent = pal.behavior_accent(cat, app.theme);

        let is_selected = app.selected_key == Some(key.index);
        let is_combo_picked =
            app.combo_pick_mode && app.combo_draft_positions.contains(&(key.index as u32));
        let is_hovered = hovered_key == Some(key.index);

        let inset = KEY_PAD / unit_px;
        let mut inner_key = key.clone();
        inner_key.x += inset;
        inner_key.y += inset;
        inner_key.w = (key.w - inset * 2.0).max(0.2);
        inner_key.h = (key.h - inset * 2.0).max(0.2);

        let corners: Vec<Pos2> = inner_key
            .corners()
            .into_iter()
            .map(|(x, y)| to_screen(x, y))
            .collect();

        // Subtle drop shadow
        let shadow_pts: Vec<Pos2> = corners.iter().map(|p| *p + vec2(0.0, 2.5)).collect();
        painter.add(Shape::Path(PathShape::convex_polygon(
            shadow_pts,
            pal.keycap_shadow,
            Stroke::NONE,
        )));

        let fill = if is_selected || is_combo_picked {
            pal.keycap_fill_selected
        } else if is_hovered {
            pal.bg_hover
        } else {
            pal.keycap_fill
        };
        let stroke_color = if is_combo_picked {
            pal.warning
        } else if is_selected {
            pal.keycap_border_selected
        } else if is_hovered {
            accent
        } else {
            pal.keycap_border
        };
        let stroke_width = if is_selected || is_combo_picked {
            2.0
        } else {
            1.0
        };

        painter.add(Shape::Path(PathShape::convex_polygon(
            corners.clone(),
            fill,
            Stroke::new(stroke_width, stroke_color),
        )));

        // Top semantic accent bar along edge 0 -> 1
        let bar_a = corners[0].lerp(corners[1], 0.14).lerp(corners[3], 0.08);
        let bar_b = corners[0].lerp(corners[1], 0.86).lerp(corners[2], 0.08);
        painter.line_segment(
            [bar_a, bar_b],
            Stroke::new(2.2 * app.canvas_zoom.min(1.2), accent),
        );

        // Center text legends
        let (cx, cy) = inner_key.center();
        let center_pos = to_screen(cx, cy);

        let (primary, secondary) = match doc_opt {
            Some(doc) => format_binding_legend(active_binding, doc),
            None => ("?".to_string(), None),
        };

        let pri_size = (13.0 * app.canvas_zoom).clamp(8.5, 18.0);
        let sub_size = (9.5 * app.canvas_zoom).clamp(7.0, 13.0);

        let text_color = if matches!(active_binding.behavior.as_str(), "trans" | "none") {
            pal.text_muted
        } else {
            pal.text_primary
        };

        if let Some(sub) = secondary {
            painter.text(
                center_pos - vec2(0.0, 5.0 * app.canvas_zoom),
                Align2::CENTER_CENTER,
                primary,
                FontId::proportional(pri_size),
                text_color,
            );
            painter.text(
                center_pos + vec2(0.0, 10.5 * app.canvas_zoom),
                Align2::CENTER_CENTER,
                sub,
                FontId::proportional(sub_size),
                accent,
            );
        } else {
            painter.text(
                center_pos,
                Align2::CENTER_CENTER,
                primary,
                FontId::proportional(pri_size),
                text_color,
            );
        }

        // Combo indicator dot
        if combo_keys.contains(&key.index) {
            let dot_pos = corners[1].lerp(center_pos, 0.25);
            painter.circle_filled(dot_pos, (3.2 * app.canvas_zoom).max(2.0), pal.warning);
        }

        // Key index overlay
        if app.show_key_indices {
            let idx_pos = corners[3].lerp(center_pos, 0.30);
            painter.text(
                idx_pos,
                Align2::CENTER_CENTER,
                format!("{}", key.index),
                FontId::monospace((8.5 * app.canvas_zoom).clamp(6.5, 11.0)),
                pal.text_muted,
            );
        }
    }

    // Hover tooltip
    if let Some(idx) = hovered_key {
        let tip = if let Some(doc) = doc_opt {
            let binding_str = doc
                .layers
                .get(app.active_layer)
                .and_then(|l| l.bindings.get(idx))
                .map(Binding::to_dts)
                .unwrap_or_else(|| "—".into());
            format!("Key #{idx}: {binding_str}")
        } else {
            format!("Key #{idx}")
        };
        let _ = Rect::NOTHING;
        response.on_hover_text(tip);
    }
}
