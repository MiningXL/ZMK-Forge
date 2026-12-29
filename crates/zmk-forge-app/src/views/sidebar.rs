//! Left sidebar: navigation tabs, layer manager, and physical layout source selector.

use egui::{RichText, Ui};
use zmk_core::dts::model::Binding;
use zmk_core::layout::presets::PRESET_LIST;

use crate::app::{ActiveTab, ZmkForgeApp};
use crate::theme::AppPalette;

pub fn show(app: &mut ZmkForgeApp, ui: &mut Ui) {
    let pal = AppPalette::for_kind(app.theme);

    egui::Panel::left("sidebar_panel")
        .resizable(true)
        .default_size(220.0)
        .min_size(180.0)
        .max_size(340.0)
        .show(ui, |ui| {
            ui.add_space(4.0);
            ui.label(RichText::new("WORKBENCH").small().color(pal.text_muted));
            ui.add_space(2.0);
            for &tab in ActiveTab::ALL {
                let selected = app.active_tab == tab;
                let resp = ui.selectable_label(selected, tab.label());
                if resp.clicked() {
                    app.active_tab = tab;
                    if tab == ActiveTab::Git {
                        app.refresh_git_status();
                    } else if tab == ActiveTab::Flash {
                        app.poll_hardware_devices();
                    }
                }
            }

            ui.separator();

            if app.active_tab == ActiveTab::Keymap {
                show_layers_section(app, ui, &pal);
                ui.separator();
                show_layout_section(app, ui, &pal);
            }
        });
}

fn show_layers_section(app: &mut ZmkForgeApp, ui: &mut Ui, pal: &AppPalette) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("LAYERS").small().color(pal.text_muted));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button("+").on_hover_text("Add layer").clicked() {
                let snap = app.snapshot_history("Add layer");
                let mut ok = false;
                let mut new_idx = 0;
                if let Some(repo) = &mut app.repo
                    && let Some(doc) = &mut repo.keymap
                {
                    let count = doc.layers.first().map(|l| l.bindings.len()).unwrap_or(42);
                    new_idx = doc.layers.len();
                    let bindings = vec![Binding::trans(); count];
                    if doc
                        .add_layer(
                            &format!("layer_{new_idx}"),
                            &format!("Layer {new_idx}"),
                            &bindings,
                        )
                        .is_ok()
                    {
                        repo.keymap_dirty = true;
                        app.raw_keymap_draft = doc.source.clone();
                        ok = true;
                    }
                }
                if ok {
                    app.undo.push(snap);
                    app.active_layer = new_idx;
                    app.refresh_layout_and_validation();
                    app.sync_raw_binding_draft();
                }
            }
        });
    });

    let layer_items: Vec<(usize, String, Option<String>)> = app
        .repo
        .as_ref()
        .and_then(|r| r.keymap.as_ref())
        .map(|doc| {
            doc.layers
                .iter()
                .enumerate()
                .map(|(i, l)| {
                    (
                        i,
                        l.title().to_string(),
                        doc.layer_define_name(i).map(ToString::to_string),
                    )
                })
                .collect()
        })
        .unwrap_or_default();

    let mut action_select = None;
    let mut action_rename = None;
    let mut action_delete = None;
    let mut action_move = None;

    egui::ScrollArea::vertical()
        .id_salt("layers_scroll")
        .max_height(260.0)
        .show(ui, |ui| {
            for (idx, title, def_name) in &layer_items {
                let selected = app.active_layer == *idx;
                ui.horizontal(|ui| {
                    let badge = match def_name {
                        Some(d) => format!("{idx}: {title} ({d})"),
                        None => format!("{idx}: {title}"),
                    };
                    if ui.selectable_label(selected, badge).clicked() {
                        action_select = Some(*idx);
                    }
                });
                if selected {
                    ui.horizontal(|ui| {
                        if ui.small_button("Ren").clicked() {
                            action_rename = Some((*idx, title.clone()));
                        }
                        if *idx > 0 && ui.small_button("Up").clicked() {
                            action_move = Some((*idx, idx - 1));
                        }
                        if *idx + 1 < layer_items.len() && ui.small_button("Dn").clicked() {
                            action_move = Some((*idx, idx + 1));
                        }
                        if layer_items.len() > 1 && ui.small_button("Del").clicked() {
                            action_delete = Some(*idx);
                        }
                    });
                }
            }
        });

    if let Some(idx) = action_select {
        app.active_layer = idx;
        app.sync_raw_binding_draft();
    }
    if let Some((idx, title)) = action_rename {
        app.rename_layer_draft = Some((idx, title));
    }
    if let Some((a, b)) = action_move {
        let snap = app.snapshot_history("Reorder layers");
        let mut ok = false;
        if let Some(repo) = &mut app.repo
            && let Some(doc) = &mut repo.keymap
            && doc.move_layer(a, b).is_ok()
        {
            repo.keymap_dirty = true;
            app.raw_keymap_draft = doc.source.clone();
            app.active_layer = b;
            ok = true;
        }
        if ok {
            app.undo.push(snap);
            app.refresh_layout_and_validation();
        }
    }
    if let Some(idx) = action_delete {
        let snap = app.snapshot_history(format!("Delete layer #{idx}"));
        let mut ok = false;
        if let Some(repo) = &mut app.repo
            && let Some(doc) = &mut repo.keymap
            && doc.delete_layer(idx).is_ok()
        {
            repo.keymap_dirty = true;
            app.raw_keymap_draft = doc.source.clone();
            app.active_layer = app.active_layer.min(doc.layers.len().saturating_sub(1));
            ok = true;
        }
        if ok {
            app.undo.push(snap);
            app.refresh_layout_and_validation();
            app.sync_raw_binding_draft();
        }
    }
}

fn show_layout_section(app: &mut ZmkForgeApp, ui: &mut Ui, pal: &AppPalette) {
    ui.label(
        RichText::new("PHYSICAL LAYOUT")
            .small()
            .color(pal.text_muted),
    );
    ui.label(RichText::new(app.layout.source.display_label()).small());

    let current_label = app
        .forced_preset
        .as_deref()
        .and_then(|id| {
            PRESET_LIST
                .iter()
                .find(|(pid, _)| *pid == id)
                .map(|(_, l)| *l)
        })
        .unwrap_or("Auto Resolve");

    let mut changed = false;
    egui::ComboBox::from_id_salt("layout_preset_combo")
        .selected_text(current_label)
        .width(190.0)
        .show_ui(ui, |ui| {
            if ui
                .selectable_label(app.forced_preset.is_none(), "Auto Resolve")
                .clicked()
            {
                app.forced_preset = None;
                changed = true;
            }
            for &(id, label) in PRESET_LIST {
                if ui
                    .selectable_label(app.forced_preset.as_deref() == Some(id), label)
                    .clicked()
                {
                    app.forced_preset = Some(id.to_string());
                    changed = true;
                }
            }
        });

    ui.checkbox(&mut app.show_key_indices, "Show key indices");

    if matches!(
        app.layout.source,
        zmk_core::layout::LayoutSource::GridFallback
    ) {
        ui.horizontal(|ui| {
            ui.label("Cols:");
            if ui
                .add(egui::DragValue::new(&mut app.grid_cols).range(1..=24))
                .changed()
            {
                changed = true;
            }
        });
        if ui
            .checkbox(&mut app.grid_split_gap, "Split center gap")
            .changed()
        {
            changed = true;
        }
    }

    if changed {
        app.refresh_layout_and_validation();
        app.canvas_user_transformed = false;
        app.canvas_fit_pending_frames = 4;
    }
}
