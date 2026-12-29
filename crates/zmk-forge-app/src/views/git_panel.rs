//! Git & GitHub Actions panel: branch status, unified diff viewer, commit & push.

use egui::{RichText, Ui};
use zmk_build::git::{git_commit_and_push, git_diff};

use crate::app::{ActiveTab, ZmkForgeApp};
use crate::theme::AppPalette;

pub fn show(app: &mut ZmkForgeApp, ui: &mut Ui) {
    let pal = AppPalette::for_kind(app.theme);
    ui.horizontal(|ui| {
        ui.heading("Git & GitHub Actions");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Refresh").clicked() {
                app.refresh_git_status();
                if let Some(repo) = &app.repo
                    && let Ok(d) = git_diff(&repo.root, app.git_selected_file.as_deref())
                {
                    app.git_diff_text = d;
                }
            }
        });
    });
    ui.separator();

    if !app.git_status.is_repo {
        ui.label(
            RichText::new("The opened folder is not a Git repository (run `git init` to enable Git & Actions).")
                .color(pal.text_muted),
        );
        return;
    }

    ui.horizontal(|ui| {
        ui.strong("Branch:");
        ui.colored_label(pal.accent, &app.git_status.branch);
        if let Some(remote) = &app.git_status.remote_url {
            ui.separator();
            ui.label(RichText::new(remote).small().color(pal.text_muted));
        }
    });

    ui.separator();

    ui.columns(2, |cols| {
        cols[0].strong(format!("Changed Files ({})", app.git_status.files.len()));
        cols[0].separator();
        let mut load_diff_for: Option<Option<String>> = None;
        if cols[0]
            .selectable_label(app.git_selected_file.is_none(), "All Changes")
            .clicked()
        {
            load_diff_for = Some(None);
        }
        for f in &app.git_status.files {
            let sel = app.git_selected_file.as_deref() == Some(f.path.as_str());
            if cols[0]
                .selectable_label(sel, format!("[{}] {}", f.status_code, f.path))
                .clicked()
            {
                load_diff_for = Some(Some(f.path.clone()));
            }
        }
        if let Some(sel) = load_diff_for {
            app.git_selected_file = sel.clone();
            if let Some(repo) = &app.repo
                && let Ok(d) = git_diff(&repo.root, sel.as_deref())
            {
                app.git_diff_text = d;
            }
        }

        cols[0].add_space(10.0);
        cols[0].label("Commit Message:");
        cols[0].text_edit_singleline(&mut app.git_commit_msg);
        cols[0].horizontal(|ui| {
            let has_files = !app.git_status.files.is_empty();
            if ui
                .add_enabled(has_files, egui::Button::new("Commit"))
                .clicked()
                && let Some(repo) = &app.repo
            {
                let files: Vec<String> = app
                    .git_status
                    .files
                    .iter()
                    .map(|f| f.path.clone())
                    .collect();
                match git_commit_and_push(&repo.root, &files, &app.git_commit_msg, false) {
                    Ok(_) => {
                        app.toast("Committed changes.", false);
                        app.refresh_git_status();
                    }
                    Err(e) => app.toast(format!("Commit failed: {e}"), true),
                }
            }
            if ui.button("Commit & Push").clicked()
                && let Some(repo) = &app.repo
            {
                let files: Vec<String> = app
                    .git_status
                    .files
                    .iter()
                    .map(|f| f.path.clone())
                    .collect();
                match git_commit_and_push(&repo.root, &files, &app.git_commit_msg, true) {
                    Ok(_) => {
                        app.toast("Pushed to origin!", false);
                        app.refresh_git_status();
                    }
                    Err(e) => app.toast(format!("Push failed: {e}"), true),
                }
            }
            if ui.button("Actions Build ->").clicked() {
                app.build_backend = zmk_build::BuildBackendKind::GitHubActions;
                app.active_tab = ActiveTab::Build;
            }
        });

        cols[1].strong("Diff Preview");
        cols[1].separator();
        egui::ScrollArea::vertical()
            .id_salt("git_diff_scroll")
            .show(&mut cols[1], |ui| {
                if app.git_diff_text.is_empty() {
                    ui.label(RichText::new("No diff loaded.").color(pal.text_muted));
                } else {
                    for line in app.git_diff_text.lines() {
                        let color = if line.starts_with('+') && !line.starts_with("+++") {
                            pal.success
                        } else if line.starts_with('-') && !line.starts_with("---") {
                            pal.error
                        } else if line.starts_with("@@") {
                            pal.accent
                        } else {
                            pal.text_primary
                        };
                        ui.label(RichText::new(line).monospace().small().color(color));
                    }
                }
            });
    });
}
