//! Active ZMK Studio session unifying USB Serial, BLE GATT, and Mock backends.

use std::time::Duration;

use zmk_studio_api::StudioClient;
use zmk_studio_api::proto::zmk::core::LockState;
use zmk_studio_api::transport::serial::SerialTransport;

use crate::ble_transport::BleGattTransport;
use crate::bridge::{dts_to_studio_binding, proto_layout_to_core, studio_binding_to_dts};
use crate::mock::MockStudioDevice;
use crate::{
    StudioBehaviorMeta, StudioBinding, StudioError, StudioLayer, StudioLockState, StudioSnapshot,
    StudioTransportKind,
};

enum Backend {
    Serial(Box<StudioClient<SerialTransport>>),
    Ble(Box<StudioClient<BleGattTransport>>),
    Mock(MockStudioDevice),
}

pub struct ActiveStudioSession {
    backend: Backend,
    pub snapshot: StudioSnapshot,
}

impl ActiveStudioSession {
    pub fn connect_serial(port: &str) -> Result<Self, StudioError> {
        let mut client =
            StudioClient::open_serial(port).map_err(|e| StudioError::Transport(e.to_string()))?;
        client.set_call_timeout(Duration::from_secs(5));
        let snapshot = fetch_snapshot_from_client(&mut client, StudioTransportKind::UsbSerial)?;
        Ok(Self {
            backend: Backend::Serial(Box::new(client)),
            snapshot,
        })
    }

    pub fn connect_ble(device_id: &str) -> Result<Self, StudioError> {
        let transport = BleGattTransport::connect(device_id)?;
        let mut client = StudioClient::new(transport);
        client.set_call_timeout(Duration::from_secs(8));
        let snapshot = fetch_snapshot_from_client(&mut client, StudioTransportKind::BleGatt)?;
        Ok(Self {
            backend: Backend::Ble(Box::new(client)),
            snapshot,
        })
    }

    pub fn connect_mock() -> Self {
        let mock = MockStudioDevice::new_corne();
        let snapshot = mock.snapshot();
        Self {
            backend: Backend::Mock(mock),
            snapshot,
        }
    }

    pub fn simulate_mock_unlock(&mut self) -> bool {
        if let Backend::Mock(mock) = &mut self.backend {
            mock.unlock();
            self.snapshot = mock.snapshot();
            true
        } else {
            false
        }
    }

    pub fn refresh(&mut self) -> Result<StudioSnapshot, StudioError> {
        self.snapshot = match &mut self.backend {
            Backend::Serial(c) => fetch_snapshot_from_client(c, StudioTransportKind::UsbSerial)?,
            Backend::Ble(c) => fetch_snapshot_from_client(c, StudioTransportKind::BleGatt)?,
            Backend::Mock(m) => m.snapshot(),
        };
        Ok(self.snapshot.clone())
    }

    pub fn set_layer_binding(
        &mut self,
        layer_id: u32,
        key_position: usize,
        dts_binding: &str,
    ) -> Result<StudioSnapshot, StudioError> {
        match &mut self.backend {
            Backend::Mock(m) => {
                m.set_layer_binding(layer_id, key_position, dts_binding)?;
                self.snapshot = m.snapshot();
            }
            Backend::Serial(c) => {
                let beh = dts_to_studio_binding(dts_binding, &self.snapshot.behaviors).ok_or_else(
                    || {
                        StudioError::Rpc(format!(
                            "Behavior in '{dts_binding}' not reported by device"
                        ))
                    },
                )?;
                c.set_layer_binding(layer_id, key_position as i32, beh)
                    .map_err(|e| StudioError::Rpc(e.to_string()))?;
                self.snapshot = fetch_snapshot_from_client(c, StudioTransportKind::UsbSerial)?;
            }
            Backend::Ble(c) => {
                let beh = dts_to_studio_binding(dts_binding, &self.snapshot.behaviors).ok_or_else(
                    || {
                        StudioError::Rpc(format!(
                            "Behavior in '{dts_binding}' not reported by device"
                        ))
                    },
                )?;
                c.set_layer_binding(layer_id, key_position as i32, beh)
                    .map_err(|e| StudioError::Rpc(e.to_string()))?;
                self.snapshot = fetch_snapshot_from_client(c, StudioTransportKind::BleGatt)?;
            }
        }
        Ok(self.snapshot.clone())
    }

    pub fn set_active_physical_layout(
        &mut self,
        index: usize,
    ) -> Result<StudioSnapshot, StudioError> {
        match &mut self.backend {
            Backend::Mock(m) => {
                m.set_active_layout(index)?;
                self.snapshot = m.snapshot();
            }
            Backend::Serial(c) => {
                c.set_active_physical_layout(index as u32)
                    .map_err(|e| StudioError::Rpc(e.to_string()))?;
                self.snapshot = fetch_snapshot_from_client(c, StudioTransportKind::UsbSerial)?;
            }
            Backend::Ble(c) => {
                c.set_active_physical_layout(index as u32)
                    .map_err(|e| StudioError::Rpc(e.to_string()))?;
                self.snapshot = fetch_snapshot_from_client(c, StudioTransportKind::BleGatt)?;
            }
        }
        Ok(self.snapshot.clone())
    }

    pub fn save_changes(&mut self) -> Result<StudioSnapshot, StudioError> {
        match &mut self.backend {
            Backend::Mock(m) => {
                m.save_changes()?;
                self.snapshot = m.snapshot();
            }
            Backend::Serial(c) => {
                c.save_changes()
                    .map_err(|e| StudioError::Rpc(e.to_string()))?;
                self.snapshot = fetch_snapshot_from_client(c, StudioTransportKind::UsbSerial)?;
            }
            Backend::Ble(c) => {
                c.save_changes()
                    .map_err(|e| StudioError::Rpc(e.to_string()))?;
                self.snapshot = fetch_snapshot_from_client(c, StudioTransportKind::BleGatt)?;
            }
        }
        Ok(self.snapshot.clone())
    }

    pub fn discard_changes(&mut self) -> Result<StudioSnapshot, StudioError> {
        match &mut self.backend {
            Backend::Mock(m) => {
                m.discard_changes()?;
                self.snapshot = m.snapshot();
            }
            Backend::Serial(c) => {
                c.discard_changes()
                    .map_err(|e| StudioError::Rpc(e.to_string()))?;
                self.snapshot = fetch_snapshot_from_client(c, StudioTransportKind::UsbSerial)?;
            }
            Backend::Ble(c) => {
                c.discard_changes()
                    .map_err(|e| StudioError::Rpc(e.to_string()))?;
                self.snapshot = fetch_snapshot_from_client(c, StudioTransportKind::BleGatt)?;
            }
        }
        Ok(self.snapshot.clone())
    }

    pub fn reset_settings(&mut self) -> Result<StudioSnapshot, StudioError> {
        match &mut self.backend {
            Backend::Mock(m) => {
                m.reset_settings()?;
                self.snapshot = m.snapshot();
            }
            Backend::Serial(c) => {
                c.reset_settings()
                    .map_err(|e| StudioError::Rpc(e.to_string()))?;
                self.snapshot = fetch_snapshot_from_client(c, StudioTransportKind::UsbSerial)?;
            }
            Backend::Ble(c) => {
                c.reset_settings()
                    .map_err(|e| StudioError::Rpc(e.to_string()))?;
                self.snapshot = fetch_snapshot_from_client(c, StudioTransportKind::BleGatt)?;
            }
        }
        Ok(self.snapshot.clone())
    }
}

fn fetch_snapshot_from_client<T: std::io::Read + std::io::Write>(
    client: &mut StudioClient<T>,
    transport: StudioTransportKind,
) -> Result<StudioSnapshot, StudioError> {
    let info = client
        .get_device_info()
        .map_err(|e| StudioError::Rpc(format!("get_device_info: {e}")))?;

    let lock_state = match client.get_lock_state() {
        Ok(LockState::ZmkStudioCoreLockStateUnlocked) => StudioLockState::Unlocked,
        Ok(LockState::ZmkStudioCoreLockStateLocked) => StudioLockState::Locked,
        Err(_) => StudioLockState::Unknown,
    };

    let unsaved_changes = client.check_unsaved_changes().unwrap_or(false);

    let mut behaviors = Vec::new();
    if let Ok(ids) = client.list_all_behaviors() {
        for id in ids {
            if let Ok(details) = client.get_behavior_details(id) {
                behaviors.push(StudioBehaviorMeta {
                    id: details.id,
                    display_name: details.display_name,
                });
            }
        }
    }

    let (physical_layouts, active_layout_index) = match client.get_physical_layouts() {
        Ok(pl) => {
            let layouts = pl.layouts.iter().map(proto_layout_to_core).collect();
            (layouts, pl.active_layout_index as usize)
        }
        Err(_) => (Vec::new(), 0),
    };

    let layers = match client.get_keymap() {
        Ok(km) => km
            .layers
            .into_iter()
            .map(|l| StudioLayer {
                id: l.id,
                name: if l.name.is_empty() {
                    format!("Layer {}", l.id)
                } else {
                    l.name
                },
                bindings: l
                    .bindings
                    .into_iter()
                    .map(|b| StudioBinding {
                        behavior_id: b.behavior_id as u32,
                        param1: b.param1,
                        param2: b.param2,
                        display_dts: studio_binding_to_dts(&b, &behaviors),
                    })
                    .collect(),
            })
            .collect(),
        Err(_) => Vec::new(),
    };

    Ok(StudioSnapshot {
        device_name: info.name,
        transport,
        lock_state,
        unsaved_changes,
        physical_layouts,
        active_layout_index,
        layers,
        behaviors,
    })
}
