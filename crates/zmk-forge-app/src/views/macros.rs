//! ZMK Macros editor with ordered binding steps and reorder/add/delete controls.

use egui::{RichText, Ui};
use zmk_core::dts::model::{Binding, MacroDef};

use crate::app::ZmkForgeApp;
use crate::theme::AppPalette;

pub fn show(app: &mut ZmkForgeApp, ui: &mut Ui) {
    let pal = AppPalette::for_kind(app.theme);
    ui.heading("Macros");
    ui.label(
        RichText::new("Define reusable sequences of key presses and actions.")
            .color(pal.text_muted),
    );
    ui.separator();

    let macros: Vec<MacroDef> = app
        .repo
        .as_ref()
        .and_then(|r| r.keymap.as_ref())
        .map(|d| d.macros.clone())
        .unwrap_or_default();

    ui.columns(2, |cols| {
        cols[0].strong(format!("Configured Macros ({})", macros.len()));
        if cols[0].button("+ New Macro").clicked() {
            app.selected_macro = None;
            app.macro_draft_name = format!("macro_{}", macros.len() + 1);
            app.macro_draft_wait = "20".into();
            app.macro_draft_tap = "20".into();
            app.macro_draft_steps = vec!["&kp H".into(), "&kp I".into()];
        }
        cols[0].separator();

        let mut delete_idx = None;
        for (idx, m) in macros.iter().enumerate() {
            let selected = app.selected_macro == Some(idx);
            cols[0].horizontal(|ui| {
                if ui
                    .selectable_label(
                        selected,
                        format!("&{} ({} steps)", m.phandle(), m.bindings.len()),
                    )
                    .clicked()
                {
                    app.selected_macro = Some(idx);
                    app.macro_draft_name = m.phandle().to_string();
                    app.macro_draft_wait = m.wait_ms.map(|v| v.to_string()).unwrap_or_default();
                    app.macro_draft_tap = m.tap_ms.map(|v| v.to_string()).unwrap_or_default();
                    app.macro_draft_steps = m.bindings.iter().map(Binding::to_dts).collect();
                }
                if ui.small_button("Del").clicked() {
                    delete_idx = Some(idx);
                }
            });
        }

        if let Some(idx) = delete_idx {
            let snap = app.snapshot_history("Delete macro");
            let mut ok = false;
            if let Some(repo) = &mut app.repo
                && let Some(doc) = &mut repo.keymap
                && doc.delete_macro(idx).is_ok()
            {
                repo.keymap_dirty = true;
                app.raw_keymap_draft = doc.source.clone();
                ok = true;
            }
            if ok {
                app.undo.push(snap);
                app.selected_macro = None;
                app.refresh_layout_and_validation();
            }
        }

        let ed = &mut cols[1];
        ed.strong(if app.selected_macro.is_some() {
            "Edit Macro"
        } else {
            "Create Macro"
        });
        ed.separator();

        egui::Grid::new("macro_form_grid")
            .num_columns(2)
            .spacing([10.0, 6.0])
            .show(ed, |ui| {
                ui.label("Label / Name:");
                ui.text_edit_singleline(&mut app.macro_draft_name);
                ui.end_row();
                ui.label("wait-ms:");
                ui.text_edit_singleline(&mut app.macro_draft_wait);
                ui.end_row();
                ui.label("tap-ms:");
                ui.text_edit_singleline(&mut app.macro_draft_tap);
                ui.end_row();
            });

        ed.add_space(6.0);
        ed.label("Steps:");
        let mut move_up = None;
        let mut move_down = None;
        let mut remove = None;
        egui::ScrollArea::vertical()
            .max_height(260.0)
            .show(ed, |ui| {
                let len = app.macro_draft_steps.len();
                for (i, step) in app.macro_draft_steps.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(format!("{}.", i + 1));
                        ui.add(
                            egui::TextEdit::singleline(step)
                                .font(egui::TextStyle::Monospace)
                                .desired_width(180.0),
                        );
                        if i > 0 && ui.small_button("Up").clicked() {
                            move_up = Some(i);
                        }
                        if i + 1 < len && ui.small_button("Dn").clicked() {
                            move_down = Some(i);
                        }
                        if ui.small_button("X").clicked() {
                            remove = Some(i);
                        }
                    });
                }
            });
        if let Some(i) = move_up {
            app.macro_draft_steps.swap(i, i - 1);
        }
        if let Some(i) = move_down {
            app.macro_draft_steps.swap(i, i + 1);
        }
        if let Some(i) = remove {
            app.macro_draft_steps.remove(i);
        }

        ed.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut app.macro_new_step)
                    .font(egui::TextStyle::Monospace)
                    .desired_width(180.0),
            );
            if ui.button("+ Add Step").clicked() && !app.macro_new_step.trim().is_empty() {
                app.macro_draft_steps
                    .push(app.macro_new_step.trim().to_string());
            }
        });

        ed.add_space(8.0);
        if ed.button("Save Macro").clicked() {
            let name = app.macro_draft_name.trim().to_string();
            let macro_def = MacroDef {
                label: Some(name.clone()),
                name,
                binding_cells: 0,
                wait_ms: app.macro_draft_wait.trim().parse().ok(),
                tap_ms: app.macro_draft_tap.trim().parse().ok(),
                bindings: app
                    .macro_draft_steps
                    .iter()
                    .map(|s| Binding::from_raw(s))
                    .collect(),
                span: Default::default(),
            };
            let snap = app.snapshot_history(format!("Save macro &{}", macro_def.phandle()));
            let mut ok = false;
            if let Some(repo) = &mut app.repo
                && let Some(doc) = &mut repo.keymap
                && doc.upsert_macro(app.selected_macro, &macro_def).is_ok()
            {
                repo.keymap_dirty = true;
                app.raw_keymap_draft = doc.source.clone();
                ok = true;
            }
            if ok {
                app.undo.push(snap);
                app.refresh_layout_and_validation();
                app.toast("Macro saved.", false);
            }
        }
    });
}
