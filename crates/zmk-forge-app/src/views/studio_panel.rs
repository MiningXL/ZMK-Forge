//! ZMK Studio Live RPC panel: USB Serial & BLE GATT discovery, Mock Keyboard mode,
//! lock/unlock banner, save/discard/reset, and lossless export to local `.keymap`.

use egui::{RichText, Ui};
use zmk_studio::bridge::export_studio_to_keymap;
use zmk_studio::{StudioCommand, StudioLockState, StudioTransportKind};

use crate::app::{ActiveTab, ZmkForgeApp};
use crate::theme::AppPalette;

pub fn show(app: &mut ZmkForgeApp, ui: &mut Ui) {
    let pal = AppPalette::for_kind(app.theme);
    ui.heading("ZMK Studio Live RPC");
    ui.label(
        RichText::new("Connect over USB Serial or Bluetooth LE GATT to edit bindings live without reflashing.")
            .color(pal.text_muted),
    );
    ui.separator();

    ui.horizontal(|ui| {
        if ui.button("Scan USB & BLE Devices").clicked() {
            app.studio_worker.send(StudioCommand::ScanDevices);
        }
        if ui.button("Connect Mock Keyboard").clicked() {
            app.studio_worker.send(StudioCommand::ConnectMock);
        }
        if app.studio_snapshot.is_some() && ui.button("Disconnect").clicked() {
            app.studio_worker.send(StudioCommand::Disconnect);
        }
        ui.checkbox(&mut app.studio_live_sync, "Live sync canvas edits");
    });

    ui.label(
        RichText::new(format!("Status: {}", app.studio_status))
            .small()
            .color(pal.text_muted),
    );
    ui.separator();

    if let Some(snap) = app.studio_snapshot.clone() {
        // Lock status banner
        let (banner_color, banner_text) = match snap.lock_state {
            StudioLockState::Unlocked => (
                pal.success,
                format!("{} is UNLOCKED — live edits are active.", snap.device_name),
            ),
            StudioLockState::Locked => (
                pal.warning,
                format!(
                    "{} is LOCKED — press &studio_unlock on your keyboard to enable live edits.",
                    snap.device_name
                ),
            ),
            StudioLockState::Unknown => (
                pal.accent,
                format!("{} connected (lock state unknown).", snap.device_name),
            ),
        };
        egui::Frame::group(ui.style())
            .stroke(egui::Stroke::new(1.5, banner_color))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.colored_label(banner_color, banner_text);
                    if snap.transport == StudioTransportKind::Mock
                        && snap.lock_state != StudioLockState::Unlocked
                        && ui.button("Simulate Unlock").clicked()
                    {
                        app.studio_worker.send(StudioCommand::SimulateMockUnlock);
                    }
                });
            });

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let can_save = snap.lock_state == StudioLockState::Unlocked && snap.unsaved_changes;
            if ui
                .add_enabled(can_save, egui::Button::new("Save Changes to Flash"))
                .clicked()
            {
                app.studio_worker.send(StudioCommand::SaveChanges);
            }
            if ui
                .add_enabled(snap.unsaved_changes, egui::Button::new("Discard Changes"))
                .clicked()
            {
                app.studio_worker.send(StudioCommand::DiscardChanges);
            }
            if ui
                .add_enabled(
                    snap.lock_state == StudioLockState::Unlocked,
                    egui::Button::new("Reset Settings"),
                )
                .clicked()
            {
                app.studio_worker.send(StudioCommand::ResetSettings);
            }
            if ui.button("Refresh").clicked() {
                app.studio_worker.send(StudioCommand::RefreshState);
            }
            if ui.button("Open Canvas").clicked() {
                app.active_tab = ActiveTab::Keymap;
            }
        });

        ui.add_space(6.0);
        if ui
            .add_enabled(
                app.repo.as_ref().and_then(|r| r.keymap.as_ref()).is_some(),
                egui::Button::new("Export Live Studio Keymap -> Local .keymap"),
            )
            .clicked()
        {
            let hist = app.snapshot_history("Export Studio keymap");
            let mut result = None;
            if let Some(repo) = &mut app.repo
                && let Some(doc) = &mut repo.keymap
            {
                result = Some(export_studio_to_keymap(&snap, doc));
                if matches!(result, Some(Ok(n)) if n > 0) {
                    repo.keymap_dirty = true;
                    app.raw_keymap_draft = doc.source.clone();
                }
            }
            match result {
                Some(Ok(n)) => {
                    if n > 0 {
                        app.undo.push(hist);
                    }
                    app.refresh_layout_and_validation();
                    app.sync_raw_binding_draft();
                    app.toast(
                        format!("Exported {n} changed binding(s) into local .keymap."),
                        false,
                    );
                }
                Some(Err(e)) => app.toast(format!("Export failed: {e}"), true),
                None => {}
            }
        }

        ui.separator();
        ui.strong(format!("Device Info • {}", snap.transport.label()));
        ui.label(format!(
            "Layers: {}   |   Behaviors: {}   |   Physical Layouts: {}",
            snap.layers.len(),
            snap.behaviors.len(),
            snap.physical_layouts.len()
        ));
    } else {
        ui.strong(format!("Discovered Devices ({})", app.studio_devices.len()));
        if app.studio_devices.is_empty() {
            ui.label(
                RichText::new("No devices scanned yet. Click 'Scan USB & BLE Devices' or 'Connect Mock Keyboard'.")
                    .color(pal.text_muted),
            );
        } else {
            for dev in &app.studio_devices {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.strong(&dev.name);
                        ui.label(
                            RichText::new(dev.transport.label())
                                .small()
                                .color(pal.accent),
                        );
                        ui.label(RichText::new(&dev.detail).small().color(pal.text_muted));
                        if ui.button("Connect").clicked() {
                            match dev.transport {
                                StudioTransportKind::UsbSerial => {
                                    app.studio_worker
                                        .send(StudioCommand::ConnectSerial(dev.id.clone()));
                                }
                                StudioTransportKind::BleGatt => {
                                    app.studio_worker
                                        .send(StudioCommand::ConnectBle(dev.id.clone()));
                                }
                                StudioTransportKind::Mock => {
                                    app.studio_worker.send(StudioCommand::ConnectMock);
                                }
                            }
                        }
                    });
                });
            }
        }
    }
}
