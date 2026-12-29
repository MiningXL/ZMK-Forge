//! Custom behaviors editor: hold-tap, mod-morph, and tap-dance.

use egui::{RichText, Ui};
use zmk_core::dts::model::{Binding, CustomBehavior, CustomBehaviorKind};

use crate::app::ZmkForgeApp;
use crate::theme::AppPalette;

const KINDS: &[&str] = &["Hold-Tap", "Mod-Morph", "Tap-Dance"];
const FLAVORS: &[&str] = &[
    "balanced",
    "tap-preferred",
    "hold-preferred",
    "tap-unless-interrupted",
];

pub fn show(app: &mut ZmkForgeApp, ui: &mut Ui) {
    let pal = AppPalette::for_kind(app.theme);
    ui.heading("Custom Behaviors");
    ui.label(
        RichText::new("Configure hold-taps (home-row mods), mod-morphs, and tap-dances.")
            .color(pal.text_muted),
    );
    ui.separator();

    let behaviors: Vec<CustomBehavior> = app
        .repo
        .as_ref()
        .and_then(|r| r.keymap.as_ref())
        .map(|d| d.behaviors.clone())
        .unwrap_or_default();

    ui.columns(2, |cols| {
        cols[0].strong(format!("Configured Behaviors ({})", behaviors.len()));
        if cols[0].button("+ New Behavior").clicked() {
            app.selected_behavior = None;
            app.beh_draft_name = format!("beh_{}", behaviors.len() + 1);
            app.beh_draft_kind = 0;
            app.beh_draft_flavor = "balanced".into();
            app.beh_draft_tapping_term = "200".into();
            app.beh_draft_quick_tap = "150".into();
            app.beh_draft_idle = "125".into();
            app.beh_draft_bindings = "&kp, &kp".into();
            app.beh_draft_hold_positions.clear();
            app.beh_draft_mods = "MOD_LSFT".into();
        }
        cols[0].separator();

        let mut delete_idx = None;
        for (idx, b) in behaviors.iter().enumerate() {
            let selected = app.selected_behavior == Some(idx);
            cols[0].horizontal(|ui| {
                if ui
                    .selectable_label(
                        selected,
                        format!("&{}  ({})", b.phandle(), b.kind.display_name()),
                    )
                    .clicked()
                {
                    app.selected_behavior = Some(idx);
                    app.beh_draft_name = b.phandle().to_string();
                    app.beh_draft_kind = match b.kind {
                        CustomBehaviorKind::HoldTap => 0,
                        CustomBehaviorKind::ModMorph => 1,
                        CustomBehaviorKind::TapDance => 2,
                        CustomBehaviorKind::Other(_) => 0,
                    };
                    app.beh_draft_flavor = b.flavor.clone().unwrap_or_default();
                    app.beh_draft_tapping_term =
                        b.tapping_term_ms.map(|v| v.to_string()).unwrap_or_default();
                    app.beh_draft_quick_tap =
                        b.quick_tap_ms.map(|v| v.to_string()).unwrap_or_default();
                    app.beh_draft_idle = b
                        .require_prior_idle_ms
                        .map(|v| v.to_string())
                        .unwrap_or_default();
                    app.beh_draft_bindings = b
                        .bindings
                        .iter()
                        .map(Binding::to_dts)
                        .collect::<Vec<_>>()
                        .join(", ");
                    app.beh_draft_hold_positions = b
                        .hold_trigger_key_positions
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(" ");
                    app.beh_draft_mods = b.mods.clone().unwrap_or_default();
                }
                if ui.small_button("Del").clicked() {
                    delete_idx = Some(idx);
                }
            });
        }

        if let Some(idx) = delete_idx {
            let snap = app.snapshot_history("Delete behavior");
            let mut ok = false;
            if let Some(repo) = &mut app.repo
                && let Some(doc) = &mut repo.keymap
                && doc.delete_behavior(idx).is_ok()
            {
                repo.keymap_dirty = true;
                app.raw_keymap_draft = doc.source.clone();
                ok = true;
            }
            if ok {
                app.undo.push(snap);
                app.selected_behavior = None;
                app.refresh_layout_and_validation();
            }
        }

        let ed = &mut cols[1];
        ed.strong(if app.selected_behavior.is_some() {
            "Edit Behavior"
        } else {
            "Create Behavior"
        });
        ed.separator();

        egui::Grid::new("behavior_form_grid")
            .num_columns(2)
            .spacing([10.0, 6.0])
            .show(ed, |ui| {
                ui.label("Label / Name:");
                ui.text_edit_singleline(&mut app.beh_draft_name);
                ui.end_row();

                ui.label("Type:");
                egui::ComboBox::from_id_salt("beh_kind_combo")
                    .selected_text(KINDS[app.beh_draft_kind])
                    .show_ui(ui, |ui| {
                        for (i, label) in KINDS.iter().enumerate() {
                            ui.selectable_value(&mut app.beh_draft_kind, i, *label);
                        }
                    });
                ui.end_row();

                if app.beh_draft_kind == 0 {
                    ui.label("Flavor:");
                    egui::ComboBox::from_id_salt("beh_flavor_combo")
                        .selected_text(&app.beh_draft_flavor)
                        .show_ui(ui, |ui| {
                            for &fl in FLAVORS {
                                ui.selectable_value(&mut app.beh_draft_flavor, fl.into(), fl);
                            }
                        });
                    ui.end_row();
                }

                if app.beh_draft_kind != 1 {
                    ui.label("tapping-term-ms:");
                    ui.text_edit_singleline(&mut app.beh_draft_tapping_term);
                    ui.end_row();
                }

                if app.beh_draft_kind == 0 {
                    ui.label("quick-tap-ms:");
                    ui.text_edit_singleline(&mut app.beh_draft_quick_tap);
                    ui.end_row();
                    ui.label("require-prior-idle-ms:");
                    ui.text_edit_singleline(&mut app.beh_draft_idle);
                    ui.end_row();
                    ui.label("hold-trigger-key-pos:");
                    ui.text_edit_singleline(&mut app.beh_draft_hold_positions);
                    ui.end_row();
                }

                if app.beh_draft_kind == 1 {
                    ui.label("mods:");
                    ui.text_edit_singleline(&mut app.beh_draft_mods);
                    ui.end_row();
                }

                ui.label("bindings (comma-sep):");
                ui.add(
                    egui::TextEdit::singleline(&mut app.beh_draft_bindings)
                        .font(egui::TextStyle::Monospace),
                );
                ui.end_row();
            });

        ed.add_space(8.0);
        if ed.button("Save Behavior").clicked() {
            let name = app.beh_draft_name.trim().to_string();
            let kind = match app.beh_draft_kind {
                0 => CustomBehaviorKind::HoldTap,
                1 => CustomBehaviorKind::ModMorph,
                _ => CustomBehaviorKind::TapDance,
            };
            let binding_cells = match kind {
                CustomBehaviorKind::HoldTap => 2,
                _ => 0,
            };
            let bindings = app
                .beh_draft_bindings
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(Binding::from_raw)
                .collect();
            let hold_trigger_key_positions = app
                .beh_draft_hold_positions
                .split_whitespace()
                .filter_map(|s| s.parse::<u32>().ok())
                .collect();
            let behavior = CustomBehavior {
                label: Some(name.clone()),
                name,
                compatible: kind.compatible().to_string(),
                kind,
                binding_cells,
                flavor: (app.beh_draft_kind == 0 && !app.beh_draft_flavor.trim().is_empty())
                    .then(|| app.beh_draft_flavor.trim().to_string()),
                tapping_term_ms: app.beh_draft_tapping_term.trim().parse().ok(),
                quick_tap_ms: app.beh_draft_quick_tap.trim().parse().ok(),
                require_prior_idle_ms: app.beh_draft_idle.trim().parse().ok(),
                hold_trigger_key_positions,
                bindings,
                mods: (app.beh_draft_kind == 1 && !app.beh_draft_mods.trim().is_empty())
                    .then(|| app.beh_draft_mods.trim().to_string()),
                keep_mods: None,
                span: Default::default(),
            };
            let snap = app.snapshot_history(format!("Save behavior &{}", behavior.phandle()));
            let mut ok = false;
            if let Some(repo) = &mut app.repo
                && let Some(doc) = &mut repo.keymap
                && doc
                    .upsert_behavior(app.selected_behavior, &behavior)
                    .is_ok()
            {
                repo.keymap_dirty = true;
                app.raw_keymap_draft = doc.source.clone();
                ok = true;
            }
            if ok {
                app.undo.push(snap);
                app.refresh_layout_and_validation();
                app.toast("Custom behavior saved.", false);
            }
        }
    });
}
