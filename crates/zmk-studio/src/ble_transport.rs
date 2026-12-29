//! `btleplug`-backed `std::io::{Read, Write}` transport adapter for `zmk_studio_api::StudioClient`.
//!
//! Uses `btleplug 0.13` (bluez-async on Linux, CoreBluetooth on macOS, WinRT on Windows)
//! so we avoid the `bluer 0.16` Rust 1.100 compatibility issue in `zmk-studio-api`'s `ble` feature.

use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use btleplug::api::{
    Central, Characteristic, Manager as _, Peripheral as _, ScanFilter, WriteType,
};
use btleplug::platform::{Manager, Peripheral};
use futures::StreamExt;
use tokio::runtime::Runtime;
use uuid::Uuid;

use crate::{StudioError, ZMK_STUDIO_RPC_CHAR_UUID, ZMK_STUDIO_SERVICE_UUID};

pub struct BleGattTransport {
    rt: Runtime,
    peripheral: Peripheral,
    characteristic: Characteristic,
    rx: Receiver<Vec<u8>>,
    buf: VecDeque<u8>,
}

impl BleGattTransport {
    /// Connects to a BLE peripheral by `btleplug` peripheral ID string and subscribes to
    /// indications on the ZMK Studio RPC characteristic.
    pub fn connect(device_id: &str) -> Result<Self, StudioError> {
        let svc_uuid = Uuid::parse_str(ZMK_STUDIO_SERVICE_UUID)
            .map_err(|e| StudioError::Transport(e.to_string()))?;
        let char_uuid = Uuid::parse_str(ZMK_STUDIO_RPC_CHAR_UUID)
            .map_err(|e| StudioError::Transport(e.to_string()))?;

        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|e| StudioError::Transport(e.to_string()))?;

        let (peripheral, characteristic, rx) =
            rt.block_on(async move {
                let manager = Manager::new()
                    .await
                    .map_err(|e| StudioError::Transport(e.to_string()))?;
                let adapters = manager
                    .adapters()
                    .await
                    .map_err(|e| StudioError::Transport(e.to_string()))?;
                let adapter = adapters
                    .into_iter()
                    .next()
                    .ok_or_else(|| StudioError::Transport("No Bluetooth adapter found".into()))?;

                let mut target = find_peripheral(&adapter, device_id).await;
                if target.is_none() {
                    let _ = adapter
                        .start_scan(ScanFilter {
                            services: vec![svc_uuid],
                        })
                        .await;
                    tokio::time::sleep(Duration::from_secs(3)).await;
                    let _ = adapter.stop_scan().await;
                    target = find_peripheral(&adapter, device_id).await;
                }

                let peripheral = target.ok_or_else(|| {
                    StudioError::Transport(format!("BLE device '{device_id}' not found"))
                })?;

                peripheral
                    .connect()
                    .await
                    .map_err(|e| StudioError::Transport(format!("BLE connect failed: {e}")))?;
                peripheral.discover_services().await.map_err(|e| {
                    StudioError::Transport(format!("Service discovery failed: {e}"))
                })?;

                let characteristic = peripheral
                    .characteristics()
                    .into_iter()
                    .find(|c| c.uuid == char_uuid)
                    .ok_or_else(|| {
                        StudioError::Transport(
                            "Device does not expose ZMK Studio RPC characteristic".into(),
                        )
                    })?;

                peripheral
                    .subscribe(&characteristic)
                    .await
                    .map_err(|e| StudioError::Transport(format!("GATT subscribe failed: {e}")))?;

                let mut stream = peripheral.notifications().await.map_err(|e| {
                    StudioError::Transport(format!("Notification stream failed: {e}"))
                })?;

                let (tx, rx) = mpsc::channel::<Vec<u8>>();
                tokio::spawn(async move {
                    while let Some(note) = stream.next().await {
                        if note.uuid == char_uuid && tx.send(note.value).is_err() {
                            break;
                        }
                    }
                });

                Ok::<_, StudioError>((peripheral, characteristic, rx))
            })?;

        Ok(Self {
            rt,
            peripheral,
            characteristic,
            rx,
            buf: VecDeque::new(),
        })
    }
}

async fn find_peripheral(
    adapter: &btleplug::platform::Adapter,
    device_id: &str,
) -> Option<Peripheral> {
    let list = adapter.peripherals().await.ok()?;
    for p in list {
        if p.id().to_string() == device_id {
            return Some(p);
        }
    }
    None
}

impl Read for BleGattTransport {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        if self.buf.is_empty() {
            match self.rx.recv_timeout(Duration::from_millis(500)) {
                Ok(chunk) => self.buf.extend(chunk),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    return Err(io::Error::new(io::ErrorKind::TimedOut, "BLE read timeout"));
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(io::Error::new(
                        io::ErrorKind::BrokenPipe,
                        "BLE notification channel closed",
                    ));
                }
            }
        }
        let mut count = 0;
        while count < out.len() {
            let Some(b) = self.buf.pop_front() else {
                break;
            };
            out[count] = b;
            count += 1;
        }
        Ok(count)
    }
}

impl Write for BleGattTransport {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let p = self.peripheral.clone();
        let ch = self.characteristic.clone();
        let payload = data.to_vec();
        self.rt.block_on(async move {
            // Chunk writes safely for typical BLE MTU
            for chunk in payload.chunks(20) {
                p.write(&ch, chunk, WriteType::WithResponse)
                    .await
                    .map_err(|e| io::Error::other(e.to_string()))?;
            }
            Ok::<_, io::Error>(payload.len())
        })
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Drop for BleGattTransport {
    fn drop(&mut self) {
        let p = self.peripheral.clone();
        self.rt.block_on(async move {
            let _ = p.disconnect().await;
        });
    }
}
