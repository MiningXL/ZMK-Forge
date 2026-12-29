//! Build & Targets panel: editable `build.yaml` matrix, Docker/Local west/GitHub Actions
//! backend selectors, live log console, and artifact cards with "Send to Flasher".

use egui::{RichText, Ui};
use zmk_build::{BuildBackendKind, LogStream};
use zmk_core::build_yaml::BuildTarget;

use crate::app::{ActiveTab, ZmkForgeApp};
use crate::theme::AppPalette;

pub fn show(app: &mut ZmkForgeApp, ui: &mut Ui) {
    let pal = AppPalette::for_kind(app.theme);
    let ctx = ui.ctx().clone();

    ui.horizontal(|ui| {
        ui.heading("Build & Targets");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Some(handle) = &app.build_handle {
                if ui
                    .button(RichText::new("Cancel Build").color(pal.error))
                    .clicked()
                {
                    handle.cancel();
                }
            } else if ui
                .button(RichText::new("Build Selected").strong())
                .clicked()
            {
                app.start_build(&ctx);
            }
            ui.checkbox(&mut app.build_pristine, "Pristine (-p)");
            ui.checkbox(&mut app.build_enable_studio, "Enable ZMK Studio")
                .on_hover_text("Inject studio-rpc-usb-uart snippet and -DCONFIG_ZMK_STUDIO=y");
        });
    });

    ui.separator();

    // Backend tabs & detected tool badges
    ui.horizontal(|ui| {
        for &backend in BuildBackendKind::ALL {
            ui.selectable_value(&mut app.build_backend, backend, backend.label());
        }
        ui.separator();
        let docker_txt = match app.env_probe.docker {
            Some(rt) => format!("{}: OK", rt.label()),
            None => "Docker/Podman: missing".into(),
        };
        let west_txt = if app.env_probe.west_found {
            "west: OK"
        } else {
            "west: missing"
        };
        let gh_txt = if app.env_probe.gh_authenticated {
            "gh: signed in"
        } else if app.env_probe.has_env_token {
            "GITHUB_TOKEN: set"
        } else {
            "GitHub: PAT needed"
        };
        ui.label(
            RichText::new(format!("{docker_txt}  |  {west_txt}  |  {gh_txt}"))
                .small()
                .color(pal.text_muted),
        );
    });

    match app.build_backend {
        BuildBackendKind::Docker => {
            ui.horizontal(|ui| {
                ui.label("Image:");
                ui.add(
                    egui::TextEdit::singleline(&mut app.build_docker_image).desired_width(260.0),
                );
                ui.label("Cache volume:");
                ui.add(
                    egui::TextEdit::singleline(&mut app.build_docker_volume).desired_width(200.0),
                );
            });
        }
        BuildBackendKind::LocalWest => {
            ui.horizontal(|ui| {
                ui.label("ZMK app dir:");
                ui.add(
                    egui::TextEdit::singleline(&mut app.build_local_zmk_dir).desired_width(360.0),
                );
            });
        }
        BuildBackendKind::GitHubActions => {
            ui.horizontal(|ui| {
                ui.label("Workflow:");
                ui.add(egui::TextEdit::singleline(&mut app.build_gh_workflow).desired_width(120.0));
                ui.label("Branch:");
                ui.add(egui::TextEdit::singleline(&mut app.build_gh_branch).desired_width(100.0));
                ui.label("PAT (optional if gh/env):");
                ui.add(
                    egui::TextEdit::singleline(&mut app.build_gh_pat)
                        .password(true)
                        .desired_width(160.0),
                );
                ui.checkbox(&mut app.build_gh_push, "Push before build");
            });
        }
    }

    ui.separator();

    // Editable build.yaml matrix
    ui.horizontal(|ui| {
        ui.strong("build.yaml Targets");
        if ui.small_button("+ Add Target").clicked()
            && let Some(repo) = &mut app.repo
        {
            let new_idx = repo.build_matrix.include.len();
            repo.build_matrix.include.push(BuildTarget {
                board: "nice_nano_v2".into(),
                shield: Some("corne_left".into()),
                snippet: None,
                cmake_args: None,
                artifact_name: None,
            });
            repo.build_yaml_dirty = true;
            app.build_selected_targets.insert(new_idx);
        }
    });

    let mut remove_idx = None;
    let mut dirty = false;
    if let Some(repo) = &mut app.repo {
        egui::Grid::new("build_matrix_grid")
            .striped(true)
            .num_columns(6)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                ui.strong("Build");
                ui.strong("Board");
                ui.strong("Shield");
                ui.strong("Snippet");
                ui.strong("Artifact");
                ui.strong("");
                ui.end_row();

                for (i, t) in repo.build_matrix.include.iter_mut().enumerate() {
                    let mut checked = app.build_selected_targets.contains(&i);
                    if ui.checkbox(&mut checked, "").changed() {
                        if checked {
                            app.build_selected_targets.insert(i);
                        } else {
                            app.build_selected_targets.remove(&i);
                        }
                    }
                    if ui
                        .add(egui::TextEdit::singleline(&mut t.board).desired_width(130.0))
                        .changed()
                    {
                        dirty = true;
                    }
                    let mut sh = t.shield.clone().unwrap_or_default();
                    if ui
                        .add(egui::TextEdit::singleline(&mut sh).desired_width(160.0))
                        .changed()
                    {
                        t.shield = (!sh.trim().is_empty()).then_some(sh);
                        dirty = true;
                    }
                    let mut sn = t.snippet.clone().unwrap_or_default();
                    if ui
                        .add(egui::TextEdit::singleline(&mut sn).desired_width(160.0))
                        .changed()
                    {
                        t.snippet = (!sn.trim().is_empty()).then_some(sn);
                        dirty = true;
                    }
                    let mut an = t.artifact_name.clone().unwrap_or_default();
                    if ui
                        .add(egui::TextEdit::singleline(&mut an).desired_width(140.0))
                        .changed()
                    {
                        t.artifact_name = (!an.trim().is_empty()).then_some(an);
                        dirty = true;
                    }
                    if ui.small_button("Del").clicked() {
                        remove_idx = Some(i);
                    }
                    ui.end_row();
                }
            });
        if dirty {
            repo.build_yaml_dirty = true;
        }
        if let Some(i) = remove_idx {
            repo.build_matrix.include.remove(i);
            repo.build_yaml_dirty = true;
            app.build_selected_targets.remove(&i);
        }
    }

    // Artifacts bar
    if !app.build_artifacts.is_empty() {
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.strong("Built Artifacts:");
            for art in &app.build_artifacts {
                ui.label(
                    RichText::new(format!(
                        "{} ({} KB)",
                        art.target_name,
                        art.size_bytes / 1024
                    ))
                    .color(pal.success),
                );
            }
            if ui.button("Send to Flasher ->").clicked() {
                app.rebuild_split_flash_plan();
                app.poll_hardware_devices();
                app.active_tab = ActiveTab::Flash;
            }
        });
    }

    ui.separator();
    ui.horizontal(|ui| {
        ui.strong("Build Output");
        ui.label(RichText::new(&app.build_status).color(pal.text_muted));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button("Clear").clicked() {
                app.build_logs.clear();
            }
        });
    });

    egui::ScrollArea::vertical()
        .id_salt("build_log_scroll")
        .stick_to_bottom(true)
        .show(ui, |ui| {
            for line in &app.build_logs {
                let color = match line.stream {
                    LogStream::Stdout => pal.text_primary,
                    LogStream::Stderr => pal.warning,
                    LogStream::System => pal.accent,
                };
                ui.label(RichText::new(&line.text).monospace().small().color(color));
            }
        });
}
