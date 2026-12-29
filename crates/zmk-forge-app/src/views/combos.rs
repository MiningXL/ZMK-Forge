//! Combos editor with optional interactive "Pick Keys on Canvas" workflow.

use egui::{RichText, Ui};
use zmk_core::dts::model::{Binding, Combo};

use crate::app::{ActiveTab, ZmkForgeApp};
use crate::theme::AppPalette;

pub fn show(app: &mut ZmkForgeApp, ui: &mut Ui) {
    let pal = AppPalette::for_kind(app.theme);
    ui.heading("Combos");
    ui.label(
        RichText::new("Trigger a binding when multiple keys are pressed simultaneously.")
            .color(pal.text_muted),
    );
    ui.separator();

    let combos: Vec<Combo> = app
        .repo
        .as_ref()
        .and_then(|r| r.keymap.as_ref())
        .map(|d| d.combos.clone())
        .unwrap_or_default();

    ui.columns(2, |cols| {
        cols[0].strong(format!("Configured Combos ({})", combos.len()));
        if cols[0].button("+ New Combo").clicked() {
            app.selected_combo = None;
            app.combo_draft_name = format!("combo_{}", combos.len() + 1);
            app.combo_draft_positions.clear();
            app.combo_draft_binding = "&kp ESC".into();
            app.combo_draft_timeout = "40".into();
            app.combo_draft_idle.clear();
            app.combo_draft_layers.clear();
        }
        cols[0].separator();

        let mut delete_idx = None;
        for (idx, c) in combos.iter().enumerate() {
            let selected = app.selected_combo == Some(idx);
            cols[0].horizontal(|ui| {
                let pos: Vec<String> = c.key_positions.iter().map(ToString::to_string).collect();
                if ui
                    .selectable_label(
                        selected,
                        format!("{}  [{}] -> {}", c.name, pos.join(","), c.binding.to_dts()),
                    )
                    .clicked()
                {
                    app.selected_combo = Some(idx);
                    app.combo_draft_name = c.name.clone();
                    app.combo_draft_positions = c.key_positions.iter().copied().collect();
                    app.combo_draft_binding = c.binding.to_dts();
                    app.combo_draft_timeout =
                        c.timeout_ms.map(|v| v.to_string()).unwrap_or_default();
                    app.combo_draft_idle = c
                        .require_prior_idle_ms
                        .map(|v| v.to_string())
                        .unwrap_or_default();
                    app.combo_draft_layers =
                        c.layers.as_ref().map(|l| l.join(" ")).unwrap_or_default();
                }
                if ui.small_button("Del").clicked() {
                    delete_idx = Some(idx);
                }
            });
        }

        if let Some(idx) = delete_idx {
            let snap = app.snapshot_history("Delete combo");
            let mut ok = false;
            if let Some(repo) = &mut app.repo
                && let Some(doc) = &mut repo.keymap
                && doc.delete_combo(idx).is_ok()
            {
                repo.keymap_dirty = true;
                app.raw_keymap_draft = doc.source.clone();
                ok = true;
            }
            if ok {
                app.undo.push(snap);
                app.selected_combo = None;
                app.refresh_layout_and_validation();
            }
        }

        // Right column: editor
        let ed = &mut cols[1];
        ed.strong(if app.selected_combo.is_some() {
            "Edit Combo"
        } else {
            "Create Combo"
        });
        ed.separator();

        egui::Grid::new("combo_form_grid")
            .num_columns(2)
            .spacing([10.0, 6.0])
            .show(ed, |ui| {
                ui.label("Node Name:");
                ui.text_edit_singleline(&mut app.combo_draft_name);
                ui.end_row();

                ui.label("Binding:");
                ui.add(
                    egui::TextEdit::singleline(&mut app.combo_draft_binding)
                        .font(egui::TextStyle::Monospace),
                );
                ui.end_row();

                ui.label("Timeout (ms):");
                ui.text_edit_singleline(&mut app.combo_draft_timeout);
                ui.end_row();

                ui.label("Prior Idle (ms):");
                ui.text_edit_singleline(&mut app.combo_draft_idle);
                ui.end_row();

                ui.label("Layers (optional):");
                ui.text_edit_singleline(&mut app.combo_draft_layers)
                    .on_hover_text(
                        "Space-separated layer numbers or #define names (e.g. BASE LOWER)",
                    );
                ui.end_row();
            });

        let mut sorted_pos: Vec<u32> = app.combo_draft_positions.iter().copied().collect();
        sorted_pos.sort_unstable();
        ed.horizontal(|ui| {
            ui.label(format!(
                "Key Positions: [{}]",
                sorted_pos
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(" ")
            ));
            let pick_label = if app.combo_pick_mode {
                "Stop Picking"
            } else {
                "Pick on Canvas"
            };
            if ui.button(pick_label).clicked() {
                app.combo_pick_mode = !app.combo_pick_mode;
                if app.combo_pick_mode {
                    app.show_key_indices = true;
                    app.active_tab = ActiveTab::Keymap;
                }
            }
            if ui.button("Clear").clicked() {
                app.combo_draft_positions.clear();
            }
        });

        ed.add_space(8.0);
        if ed.button("Save Combo").clicked() {
            if sorted_pos.len() < 2 {
                app.toast("Select at least 2 key positions for a combo.", true);
                return;
            }
            let layers = {
                let list: Vec<String> = app
                    .combo_draft_layers
                    .split_whitespace()
                    .map(ToString::to_string)
                    .collect();
                (!list.is_empty()).then_some(list)
            };
            let combo = Combo {
                name: app.combo_draft_name.trim().to_string(),
                key_positions: sorted_pos,
                binding: Binding::from_raw(&app.combo_draft_binding),
                timeout_ms: app.combo_draft_timeout.trim().parse().ok(),
                require_prior_idle_ms: app.combo_draft_idle.trim().parse().ok(),
                layers,
                span: Default::default(),
            };
            let snap = app.snapshot_history(format!("Save combo {}", combo.name));
            let mut ok = false;
            if let Some(repo) = &mut app.repo
                && let Some(doc) = &mut repo.keymap
                && doc.upsert_combo(app.selected_combo, &combo).is_ok()
            {
                repo.keymap_dirty = true;
                app.raw_keymap_draft = doc.source.clone();
                ok = true;
            }
            if ok {
                app.undo.push(snap);
                app.combo_pick_mode = false;
                app.refresh_layout_and_validation();
                app.toast("Combo saved.", false);
            }
        }
    });
}
