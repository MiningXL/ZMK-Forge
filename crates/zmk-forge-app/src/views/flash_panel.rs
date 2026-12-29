//! Flash panel: live UF2 drives (`INFO_UF2.TXT`), Linux unmounted bootloader mount helper,
//! 1200-baud serial touch, guided split-keyboard flash wizard, and CLI runner fallbacks.

use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;

use egui::{ProgressBar, RichText, Ui};
use zmk_flash::{FlashEvent, FlashStepStatus};

use crate::app::ZmkForgeApp;
use crate::theme::AppPalette;

pub fn show(app: &mut ZmkForgeApp, ui: &mut Ui) {
    let pal = AppPalette::for_kind(app.theme);
    ui.horizontal(|ui| {
        ui.heading("Flash Firmware");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Refresh Drives").clicked() {
                app.poll_hardware_devices();
            }
        });
    });
    ui.separator();

    // Detected mounted UF2 drives
    ui.strong(format!(
        "Detected UF2 Bootloaders ({})",
        app.uf2_drives.len()
    ));
    if app.uf2_drives.is_empty() {
        ui.label(
            RichText::new(
                "Double-tap reset on your keyboard (or use 1200bps touch below) to enter UF2 mode.",
            )
            .color(pal.text_muted),
        );
    } else {
        for drive in &app.uf2_drives {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.colored_label(pal.success, "UF2");
                    ui.strong(drive.info.model.as_deref().unwrap_or("Unknown UF2 Board"));
                    if let Some(id) = &drive.info.board_id {
                        ui.label(RichText::new(format!("Board-ID: {id}")).monospace().small());
                    }
                    ui.label(
                        RichText::new(drive.mount_point.display().to_string())
                            .small()
                            .color(pal.text_muted),
                    );
                });
            });
        }
    }

    // Linux unmounted removable FAT bootloaders
    if !app.unmounted_bootloaders.is_empty() {
        ui.add_space(6.0);
        ui.strong("Unmounted Bootloader Partitions (Linux)");
        let mut mount_target = None;
        for dev in &app.unmounted_bootloaders {
            ui.horizontal(|ui| {
                ui.label(format!(
                    "{} ({} • {})",
                    dev.device_path, dev.label, dev.fstype
                ));
                if ui.small_button("Mount (udisksctl)").clicked() {
                    mount_target = Some(dev.device_path.clone());
                }
            });
        }
        if let Some(path) = mount_target {
            match zmk_flash::uf2::mount_bootloader_udisks(&path) {
                Ok(mp) => {
                    app.toast(format!("Mounted at {}", mp.display()), false);
                    app.poll_hardware_devices();
                }
                Err(e) => app.toast(format!("Mount failed: {e}"), true),
            }
        }
    }

    ui.separator();

    // 1200-baud bootloader reset touch
    ui.strong("Enter Bootloader via 1200-baud Touch");
    ui.horizontal(|ui| {
        let sel_label = app
            .selected_touch_port
            .clone()
            .unwrap_or_else(|| "No USB serial port".into());
        egui::ComboBox::from_id_salt("touch_port_combo")
            .selected_text(sel_label)
            .width(300.0)
            .show_ui(ui, |ui| {
                for p in &app.serial_ports {
                    ui.selectable_value(
                        &mut app.selected_touch_port,
                        Some(p.port_name.clone()),
                        p.display_label(),
                    );
                }
            });
        if ui
            .add_enabled(
                app.selected_touch_port.is_some(),
                egui::Button::new("Trigger Bootloader"),
            )
            .clicked()
            && let Some(port) = &app.selected_touch_port
        {
            match zmk_flash::bootloader::trigger_1200bps_touch(port) {
                Ok(()) => app.toast("Sent 1200bps reset touch. Waiting for UF2 drive...", false),
                Err(e) => app.toast(format!("Touch failed: {e}"), true),
            }
        }
    });

    ui.separator();

    // Guided Split Keyboard Wizard
    ui.horizontal(|ui| {
        ui.strong("Guided Split-Keyboard Flash Wizard");
        if ui
            .checkbox(&mut app.flash_include_reset, "Include settings_reset.uf2")
            .changed()
        {
            app.rebuild_split_flash_plan();
        }
        if !app.split_flash_plan.steps.is_empty() && ui.small_button("Reset Wizard").clicked() {
            app.split_flash_plan.reset();
        }
    });

    if app.split_flash_plan.steps.is_empty() {
        ui.label(
            RichText::new(
                "Build your firmware first (Build & Targets) to populate the split flash sequence.",
            )
            .color(pal.text_muted),
        );
    } else {
        let active_drive = app.uf2_drives.first().map(|d| d.mount_point.clone());
        let mut flash_now: Option<(PathBuf, PathBuf)> = None;

        for (i, step) in app.split_flash_plan.steps.iter().enumerate() {
            let is_cur = i == app.split_flash_plan.current_index;
            let color = match step.status {
                FlashStepStatus::Done => pal.success,
                FlashStepStatus::Failed => pal.error,
                FlashStepStatus::WaitForBootloader | FlashStepStatus::Flashing => pal.accent,
                _ => pal.text_muted,
            };
            ui.horizontal(|ui| {
                ui.colored_label(color, format!("{}.", i + 1));
                ui.strong(&step.label);
                ui.colored_label(color, format!("[{}]", step.status.label()));
                if is_cur
                    && step.status != FlashStepStatus::Done
                    && let Some(mp) = &active_drive
                    && ui
                        .add_enabled(app.flash_rx.is_none(), egui::Button::new("Flash Step"))
                        .clicked()
                {
                    flash_now = Some((step.artifact_path.clone(), mp.clone()));
                }
            });
        }

        if let Some((uf2, mp)) = flash_now {
            start_uf2_flash_worker(app, uf2, mp, true);
        }
    }

    ui.separator();

    // Single UF2 manual flash
    ui.strong("Flash Single .uf2 File");
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut app.flash_single_path).desired_width(360.0));
        if ui.button("Browse...").clicked()
            && let Some(file) = rfd::FileDialog::new()
                .add_filter("UF2 Firmware", &["uf2"])
                .pick_file()
        {
            app.flash_single_path = file.display().to_string();
        }
        let can_flash = !app.flash_single_path.is_empty()
            && !app.uf2_drives.is_empty()
            && app.flash_rx.is_none();
        if ui
            .add_enabled(can_flash, egui::Button::new("Flash UF2"))
            .clicked()
        {
            let mp = app.uf2_drives[0].mount_point.clone();
            start_uf2_flash_worker(app, PathBuf::from(&app.flash_single_path), mp, true);
        }
    });

    if app.flash_rx.is_some() || app.flash_progress > 0.0 {
        ui.add_space(6.0);
        ui.add(ProgressBar::new(app.flash_progress).text(&app.flash_status));
    }

    if !app.cli_runners.is_empty() {
        ui.separator();
        ui.label(
            RichText::new(format!(
                "Available CLI runners: {}",
                app.cli_runners
                    .iter()
                    .map(|r| r.label())
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
            .small()
            .color(pal.text_muted),
        );
    }

    if !app.flash_logs.is_empty() {
        ui.separator();
        egui::ScrollArea::vertical()
            .max_height(140.0)
            .show(ui, |ui| {
                for line in &app.flash_logs {
                    ui.label(RichText::new(line).monospace().small());
                }
            });
    }
}

fn start_uf2_flash_worker(
    app: &mut ZmkForgeApp,
    uf2_path: PathBuf,
    mount_point: PathBuf,
    wait_for_disconnect: bool,
) {
    let (tx, rx) = mpsc::channel();
    app.flash_progress = 0.05;
    app.flash_status = "Starting flash...".into();
    app.flash_logs.clear();
    if let Some(cur) = app.split_flash_plan.current_step_mut() {
        cur.status = FlashStepStatus::Flashing;
    }

    thread::spawn(move || {
        let tx_clone = tx.clone();
        let res =
            zmk_flash::uf2::flash_uf2_file(&uf2_path, &mount_point, wait_for_disconnect, |ev| {
                let _ = tx_clone.send(ev);
            });
        if let Err(e) = res {
            let _ = tx.send(FlashEvent::Completed {
                success: false,
                message: format!("Flash error: {e}"),
            });
        }
    });

    app.flash_rx = Some(rx);
}
