//! Raw `.keymap` Devicetree editor with bidirectional sync and parse diagnostics.

use egui::{RichText, Ui};
use zmk_core::dts::parse_keymap;

use crate::app::ZmkForgeApp;
use crate::theme::AppPalette;

pub fn show(app: &mut ZmkForgeApp, ui: &mut Ui, compact: bool) {
    let pal = AppPalette::for_kind(app.theme);
    ui.horizontal(|ui| {
        if compact {
            ui.strong("Raw .keymap (DTS)");
        } else {
            ui.heading("Raw Devicetree (.keymap)");
        }
        let line_count = app.raw_keymap_draft.lines().count();
        ui.label(
            RichText::new(format!("{line_count} lines"))
                .small()
                .color(pal.text_muted),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Apply Raw Changes").clicked() {
                let snap = app.snapshot_history("Edit raw .keymap");
                if let Some(repo) = &mut app.repo {
                    repo.keymap = Some(parse_keymap(&app.raw_keymap_draft));
                    repo.keymap_dirty = true;
                }
                app.undo.push(snap);
                app.refresh_layout_and_validation();
                app.sync_raw_binding_draft();
                app.toast("Parsed & applied raw .keymap.", false);
            }
            if ui.button("Revert").clicked()
                && let Some(doc) = app.repo.as_ref().and_then(|r| r.keymap.as_ref())
            {
                app.raw_keymap_draft = doc.source.clone();
            }
        });
    });

    egui::ScrollArea::vertical()
        .id_salt(if compact {
            "raw_dts_compact"
        } else {
            "raw_dts_full"
        })
        .show(ui, |ui| {
            ui.add(
                egui::TextEdit::multiline(&mut app.raw_keymap_draft)
                    .font(egui::TextStyle::Monospace)
                    .code_editor()
                    .desired_width(f32::INFINITY)
                    .desired_rows(if compact { 12 } else { 36 }),
            );
        });
}
