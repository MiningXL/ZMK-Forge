//! Non-blocking ZMK Studio RPC client supporting:
//! - USB CDC-ACM serial (`zmk_studio_api::transport::serial::SerialTransport`)
//! - Bluetooth LE GATT (`btleplug 0.13` adapter plugged into `StudioClient<T: Read + Write>`)
//! - In-memory mock 42-key Corne keyboard for deterministic testing & hardware-free preview
//! - Lossless `.keymap` export bridge via `zmk-core`

pub mod ble_transport;
pub mod bridge;
pub mod client;
pub mod discovery;
pub mod mock;

use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use zmk_core::layout::PhysicalLayout;

/// Official ZMK Studio GATT Service UUID.
pub const ZMK_STUDIO_SERVICE_UUID: &str = "00000000-0196-6107-c967-c5cfb1c2482a";
/// Official ZMK Studio GATT RPC Characteristic UUID (Write + Indicate).
pub const ZMK_STUDIO_RPC_CHAR_UUID: &str = "00000001-0196-6107-c967-c5cfb1c2482a";

#[derive(Debug, Error)]
pub enum StudioError {
    #[error("transport error: {0}")]
    Transport(String),
    #[error("RPC error: {0}")]
    Rpc(String),
    #[error("device is locked — press &studio_unlock on the keyboard first")]
    Locked,
    #[error("not connected")]
    NotConnected,
    #[error("keymap patch error: {0}")]
    Patch(#[from] zmk_core::dts::PatchError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StudioTransportKind {
    UsbSerial,
    BleGatt,
    Mock,
}

impl StudioTransportKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::UsbSerial => "USB Serial",
            Self::BleGatt => "BLE GATT",
            Self::Mock => "Mock Device",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioDeviceInfo {
    pub id: String,
    pub name: String,
    pub transport: StudioTransportKind,
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StudioLockState {
    Locked,
    Unlocked,
    Unknown,
}

impl StudioLockState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Locked => "Locked",
            Self::Unlocked => "Unlocked",
            Self::Unknown => "Unknown",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioBehaviorMeta {
    pub id: u32,
    pub display_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioBinding {
    pub behavior_id: u32,
    pub param1: u32,
    pub param2: u32,
    pub display_dts: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioLayer {
    pub id: u32,
    pub name: String,
    pub bindings: Vec<StudioBinding>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StudioSnapshot {
    pub device_name: String,
    pub transport: StudioTransportKind,
    pub lock_state: StudioLockState,
    pub unsaved_changes: bool,
    pub physical_layouts: Vec<PhysicalLayout>,
    pub active_layout_index: usize,
    pub layers: Vec<StudioLayer>,
    pub behaviors: Vec<StudioBehaviorMeta>,
}

impl StudioSnapshot {
    pub fn active_layout(&self) -> Option<&PhysicalLayout> {
        self.physical_layouts.get(self.active_layout_index)
    }
}

#[derive(Debug, Clone)]
pub enum StudioCommand {
    ScanDevices,
    ConnectSerial(String),
    ConnectBle(String),
    ConnectMock,
    Disconnect,
    RefreshState,
    SimulateMockUnlock,
    SetLayerBinding {
        layer_id: u32,
        key_position: usize,
        dts_binding: String,
    },
    SetActivePhysicalLayout(usize),
    SaveChanges,
    DiscardChanges,
    ResetSettings,
}

#[derive(Debug, Clone)]
pub enum StudioEvent {
    DevicesDiscovered(Vec<StudioDeviceInfo>),
    Connected(StudioSnapshot),
    SnapshotUpdated(StudioSnapshot),
    LockStateChanged(StudioLockState),
    UnsavedChangesChanged(bool),
    Status(String),
    Error(String),
    Disconnected,
}

/// Non-blocking handle to the background ZMK Studio RPC worker thread.
pub struct StudioWorkerHandle {
    cmd_tx: Sender<StudioCommand>,
    event_rx: Receiver<StudioEvent>,
    _join: thread::JoinHandle<()>,
}

impl StudioWorkerHandle {
    pub fn spawn(on_event: Option<Box<dyn Fn() + Send + Sync + 'static>>) -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (event_tx, event_rx) = mpsc::channel();

        let emit = move |ev: StudioEvent| {
            let _ = event_tx.send(ev);
            if let Some(cb) = &on_event {
                cb();
            }
        };

        let join = thread::spawn(move || {
            let mut active: Option<client::ActiveStudioSession> = None;

            while let Ok(cmd) = cmd_rx.recv() {
                match cmd {
                    StudioCommand::ScanDevices => {
                        emit(StudioEvent::Status("Scanning USB & BLE devices...".into()));
                        let devices = discovery::discover_all_devices();
                        emit(StudioEvent::DevicesDiscovered(devices));
                    }
                    StudioCommand::ConnectSerial(port) => {
                        emit(StudioEvent::Status(format!(
                            "Connecting to {port} (USB Serial)..."
                        )));
                        match client::ActiveStudioSession::connect_serial(&port) {
                            Ok(sess) => {
                                let snap = sess.snapshot.clone();
                                active = Some(sess);
                                emit(StudioEvent::Connected(snap));
                            }
                            Err(e) => emit(StudioEvent::Error(e.to_string())),
                        }
                    }
                    StudioCommand::ConnectBle(id) => {
                        emit(StudioEvent::Status(format!(
                            "Connecting to BLE device {id}..."
                        )));
                        match client::ActiveStudioSession::connect_ble(&id) {
                            Ok(sess) => {
                                let snap = sess.snapshot.clone();
                                active = Some(sess);
                                emit(StudioEvent::Connected(snap));
                            }
                            Err(e) => emit(StudioEvent::Error(e.to_string())),
                        }
                    }
                    StudioCommand::ConnectMock => {
                        let sess = client::ActiveStudioSession::connect_mock();
                        let snap = sess.snapshot.clone();
                        active = Some(sess);
                        emit(StudioEvent::Connected(snap));
                    }
                    StudioCommand::Disconnect => {
                        active = None;
                        emit(StudioEvent::Disconnected);
                    }
                    StudioCommand::RefreshState => {
                        if let Some(sess) = active.as_mut() {
                            match sess.refresh() {
                                Ok(snap) => emit(StudioEvent::SnapshotUpdated(snap)),
                                Err(e) => emit(StudioEvent::Error(e.to_string())),
                            }
                        }
                    }
                    StudioCommand::SimulateMockUnlock => {
                        if let Some(sess) = active.as_mut() {
                            if sess.simulate_mock_unlock() {
                                emit(StudioEvent::LockStateChanged(sess.snapshot.lock_state));
                                emit(StudioEvent::SnapshotUpdated(sess.snapshot.clone()));
                            }
                        }
                    }
                    StudioCommand::SetLayerBinding {
                        layer_id,
                        key_position,
                        dts_binding,
                    } => {
                        if let Some(sess) = active.as_mut() {
                            match sess.set_layer_binding(layer_id, key_position, &dts_binding) {
                                Ok(snap) => {
                                    emit(StudioEvent::UnsavedChangesChanged(snap.unsaved_changes));
                                    emit(StudioEvent::SnapshotUpdated(snap));
                                }
                                Err(e) => emit(StudioEvent::Error(e.to_string())),
                            }
                        } else {
                            emit(StudioEvent::Error("No Studio device connected".into()));
                        }
                    }
                    StudioCommand::SetActivePhysicalLayout(index) => {
                        if let Some(sess) = active.as_mut() {
                            match sess.set_active_physical_layout(index) {
                                Ok(snap) => emit(StudioEvent::SnapshotUpdated(snap)),
                                Err(e) => emit(StudioEvent::Error(e.to_string())),
                            }
                        }
                    }
                    StudioCommand::SaveChanges => {
                        if let Some(sess) = active.as_mut() {
                            match sess.save_changes() {
                                Ok(snap) => {
                                    emit(StudioEvent::Status("Saved changes to flash.".into()));
                                    emit(StudioEvent::UnsavedChangesChanged(false));
                                    emit(StudioEvent::SnapshotUpdated(snap));
                                }
                                Err(e) => emit(StudioEvent::Error(e.to_string())),
                            }
                        }
                    }
                    StudioCommand::DiscardChanges => {
                        if let Some(sess) = active.as_mut() {
                            match sess.discard_changes() {
                                Ok(snap) => {
                                    emit(StudioEvent::Status("Discarded unsaved changes.".into()));
                                    emit(StudioEvent::UnsavedChangesChanged(false));
                                    emit(StudioEvent::SnapshotUpdated(snap));
                                }
                                Err(e) => emit(StudioEvent::Error(e.to_string())),
                            }
                        }
                    }
                    StudioCommand::ResetSettings => {
                        if let Some(sess) = active.as_mut() {
                            match sess.reset_settings() {
                                Ok(snap) => {
                                    emit(StudioEvent::Status("Device settings reset.".into()));
                                    emit(StudioEvent::SnapshotUpdated(snap));
                                }
                                Err(e) => emit(StudioEvent::Error(e.to_string())),
                            }
                        }
                    }
                }
            }
        });

        Self {
            cmd_tx,
            event_rx,
            _join: join,
        }
    }

    pub fn send(&self, cmd: StudioCommand) {
        let _ = self.cmd_tx.send(cmd);
    }

    pub fn try_recv(&self) -> Option<StudioEvent> {
        self.event_rx.try_recv().ok()
    }
}
