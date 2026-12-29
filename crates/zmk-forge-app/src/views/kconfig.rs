//! Categorized, searchable Kconfig (`.conf`) editor with raw text toggle.

use egui::{RichText, Ui};
use zmk_core::kconfig::{KCONFIG_CATALOG, KconfigDoc, KconfigKind, KconfigValue};

use crate::app::ZmkForgeApp;
use crate::theme::AppPalette;

pub fn show(app: &mut ZmkForgeApp, ui: &mut Ui) {
    let pal = AppPalette::for_kind(app.theme);
    ui.horizontal(|ui| {
        ui.heading("Kconfig (.conf)");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.toggle_value(&mut app.show_raw_kconfig, "Raw .conf");
        });
    });

    if app.repo.as_ref().and_then(|r| r.kconfig.as_ref()).is_none() {
        ui.label("No .conf file found in the current repository.");
        return;
    }

    if app.show_raw_kconfig {
        ui.add(
            egui::TextEdit::multiline(&mut app.raw_kconfig_draft)
                .font(egui::TextStyle::Monospace)
                .desired_width(f32::INFINITY)
                .desired_rows(28),
        );
        if ui.button("Apply Raw .conf").clicked() {
            let snap = app.snapshot_history("Edit raw .conf");
            if let Some(repo) = &mut app.repo {
                repo.kconfig = Some(KconfigDoc::parse(&app.raw_kconfig_draft));
                repo.kconfig_dirty = true;
            }
            app.undo.push(snap);
            app.toast("Applied .conf changes.", false);
        }
        return;
    }

    ui.horizontal(|ui| {
        ui.label("Filter:");
        ui.text_edit_singleline(&mut app.kconfig_search);
    });
    ui.separator();

    let search = app.kconfig_search.trim().to_ascii_lowercase();
    let mut pending_set: Option<(&'static str, KconfigValue)> = None;

    egui::ScrollArea::vertical().show(ui, |ui| {
        let mut last_cat = "";
        for meta in KCONFIG_CATALOG {
            if !search.is_empty()
                && !meta.key.to_ascii_lowercase().contains(&search)
                && !meta.label.to_ascii_lowercase().contains(&search)
                && !meta.description.to_ascii_lowercase().contains(&search)
            {
                continue;
            }
            if meta.category != last_cat {
                ui.add_space(8.0);
                ui.label(RichText::new(meta.category).strong().color(pal.accent));
                ui.separator();
                last_cat = meta.category;
            }

            let cur_val = app
                .repo
                .as_ref()
                .and_then(|r| r.kconfig.as_ref())
                .and_then(|k| k.get(meta.key))
                .cloned();

            ui.horizontal(|ui| {
                match meta.kind {
                    KconfigKind::Bool(default) => {
                        let mut val = match cur_val {
                            Some(KconfigValue::Bool(b)) => b,
                            _ => default,
                        };
                        if ui.checkbox(&mut val, meta.label).changed() {
                            pending_set = Some((meta.key, KconfigValue::Bool(val)));
                        }
                    }
                    KconfigKind::Int { default, min, max } => {
                        let mut val = match cur_val {
                            Some(KconfigValue::Int(n)) => n,
                            _ => default,
                        };
                        ui.label(meta.label);
                        if ui
                            .add(egui::DragValue::new(&mut val).range(min..=max))
                            .changed()
                        {
                            pending_set = Some((meta.key, KconfigValue::Int(val)));
                        }
                    }
                    KconfigKind::Str(default) => {
                        let mut val = match cur_val {
                            Some(KconfigValue::Str(s)) => s,
                            _ => default.to_string(),
                        };
                        ui.label(meta.label);
                        if ui.text_edit_singleline(&mut val).changed() {
                            pending_set = Some((meta.key, KconfigValue::Str(val)));
                        }
                    }
                }
                ui.label(
                    RichText::new(meta.key)
                        .small()
                        .monospace()
                        .color(pal.text_muted),
                );
            });
            ui.label(
                RichText::new(meta.description)
                    .small()
                    .color(pal.text_muted),
            );
            ui.add_space(4.0);
        }
    });

    if let Some((key, val)) = pending_set {
        let snap = app.snapshot_history(format!("Set {key}"));
        if let Some(repo) = &mut app.repo
            && let Some(k) = &mut repo.kconfig
        {
            k.set(key, val);
            repo.kconfig_dirty = true;
            app.raw_kconfig_draft = k.source.clone();
        }
        app.undo.push(snap);
    }
}
