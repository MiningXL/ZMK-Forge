//! Top toolbar: Open Repo, Sample Configs, Undo/Redo, Save, Diagnostics, Studio Pill, Build/Flash, Theme.

use std::path::PathBuf;

use egui::{RichText, Ui};
use zmk_core::DiagnosticSeverity;
use zmk_studio::StudioLockState;

use crate::app::{ActiveTab, ZmkForgeApp};
use crate::theme::{AppPalette, ThemeKind, apply_theme};

pub fn show(app: &mut ZmkForgeApp, ui: &mut Ui) {
    let pal = AppPalette::for_kind(app.theme);
    let ctx = ui.ctx().clone();

    egui::Panel::top("top_bar").show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("ZMK Forge")
                    .strong()
                    .size(16.0)
                    .color(pal.accent),
            );
            ui.separator();

            let dialog_busy = app.dialog_rx.is_some();
            let open_lbl = if dialog_busy {
                "Opening..."
            } else {
                "Open Repo..."
            };
            if ui
                .add_enabled(!dialog_busy, egui::Button::new(open_lbl))
                .clicked()
            {
                app.open_repo_dialog(&ctx);
            }

            let mut open_recent: Option<PathBuf> = None;
            let mut clear_recents = false;
            let active_root = app.repo.as_ref().map(|r| r.root.as_path());
            egui::ComboBox::from_id_salt("recent_repos_combo")
                .selected_text("Recent")
                .width(76.0)
                .show_ui(ui, |ui| {
                    if app.recent_repos.is_empty() {
                        ui.label(RichText::new("No recent repositories").color(pal.text_muted));
                    } else {
                        for path in &app.recent_repos {
                            let label = path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .map(ToString::to_string)
                                .unwrap_or_else(|| path.display().to_string());
                            let is_active = active_root == Some(path.as_path());
                            if ui
                                .selectable_label(is_active, label)
                                .on_hover_text(path.display().to_string())
                                .clicked()
                            {
                                open_recent = Some(path.clone());
                            }
                        }
                        ui.separator();
                        if ui.selectable_label(false, "Clear Recents").clicked() {
                            clear_recents = true;
                        }
                    }
                });
            if let Some(path) = open_recent {
                app.open_repo(path);
            } else if clear_recents {
                app.clear_recent_repos();
            }

            egui::ComboBox::from_id_salt("sample_configs_combo")
                .selected_text("Samples")
                .width(88.0)
                .show_ui(ui, |ui| {
                    if ui.selectable_label(false, "Corne 42 Split").clicked() {
                        app.open_repo(crate::app::resolve_fixture_path("corne-split"));
                    }
                    if ui.selectable_label(false, "60% ANSI").clicked() {
                        app.open_repo(crate::app::resolve_fixture_path("ansi-60"));
                    }
                });

            if let Some(repo) = &app.repo {
                let dirty = if repo.is_dirty() { " •" } else { "" };
                ui.label(RichText::new(format!("{}{dirty}", repo.repo_name())).strong());
            }

            ui.separator();

            if ui
                .add_enabled(app.undo.can_undo(), egui::Button::new("Undo"))
                .on_hover_text(app.undo.last_undo_label().unwrap_or("Nothing to undo"))
                .clicked()
            {
                app.perform_undo();
            }
            if ui
                .add_enabled(app.undo.can_redo(), egui::Button::new("Redo"))
                .on_hover_text(app.undo.last_redo_label().unwrap_or("Nothing to redo"))
                .clicked()
            {
                app.perform_redo();
            }

            let is_dirty = app.repo.as_ref().is_some_and(|r| r.is_dirty());
            let save_text = if is_dirty { "Save*" } else { "Save" };
            if ui
                .add_enabled(app.repo.is_some(), egui::Button::new(save_text))
                .on_hover_text("Save all modified files (Ctrl+S)")
                .clicked()
            {
                app.save_repo();
            }

            // Diagnostics badge
            let err_count = app
                .diagnostics
                .iter()
                .filter(|d| d.severity == DiagnosticSeverity::Error)
                .count();
            let warn_count = app
                .diagnostics
                .iter()
                .filter(|d| d.severity == DiagnosticSeverity::Warning)
                .count();
            let (diag_label, diag_color) = if err_count > 0 {
                (format!("{err_count} err / {warn_count} warn"), pal.error)
            } else if warn_count > 0 {
                (format!("{warn_count} warn"), pal.warning)
            } else {
                ("OK".into(), pal.success)
            };
            if ui
                .button(RichText::new(diag_label).color(diag_color))
                .on_hover_text("Show validation diagnostics")
                .clicked()
            {
                app.show_diagnostics_window = !app.show_diagnostics_window;
            }

            ui.separator();

            // Studio status pill
            let (st_label, st_color) = match &app.studio_snapshot {
                Some(s) if s.lock_state == StudioLockState::Unlocked => {
                    let unsaved = if s.unsaved_changes { "*" } else { "" };
                    (format!("Studio: Live{unsaved}"), pal.success)
                }
                Some(s) if s.lock_state == StudioLockState::Locked => {
                    ("Studio: Locked".into(), pal.warning)
                }
                Some(_) => ("Studio: Connected".into(), pal.accent),
                None => ("Studio: Offline".into(), pal.text_muted),
            };
            if ui.button(RichText::new(st_label).color(st_color)).clicked() {
                app.active_tab = ActiveTab::Studio;
            }

            if ui.button("Build").clicked() {
                app.start_build(&ctx);
            }
            if ui.button("Flash").clicked() {
                app.poll_hardware_devices();
                app.active_tab = ActiveTab::Flash;
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let theme_lbl = match app.theme {
                    ThemeKind::Dark => "Light",
                    ThemeKind::Light => "Dark",
                };
                if ui.button(theme_lbl).clicked() {
                    app.theme = match app.theme {
                        ThemeKind::Dark => ThemeKind::Light,
                        ThemeKind::Light => ThemeKind::Dark,
                    };
                    apply_theme(&ctx, app.theme);
                }
                if app.active_tab == ActiveTab::Keymap {
                    ui.toggle_value(&mut app.show_split_raw_dts, "Split DTS");
                }
            });
        });
    });
}
