//! USB CDC-ACM serial and BLE GATT discovery for ZMK Studio devices.

use std::time::Duration;

use btleplug::api::{Central, Manager as _, Peripheral as _, ScanFilter};
use btleplug::platform::Manager;
use serialport::{SerialPortType, available_ports};
use uuid::Uuid;

use crate::{StudioDeviceInfo, StudioTransportKind, ZMK_STUDIO_SERVICE_UUID};

/// Discovers USB serial ports and nearby BLE peripherals advertising ZMK Studio.
pub fn discover_all_devices() -> Vec<StudioDeviceInfo> {
    let mut devices = discover_usb_serial();
    devices.extend(discover_ble_devices());
    devices
}

pub fn discover_usb_serial() -> Vec<StudioDeviceInfo> {
    let Ok(ports) = available_ports() else {
        return Vec::new();
    };
    ports
        .into_iter()
        .map(|p| match p.port_type {
            SerialPortType::UsbPort(info) => {
                let name = info
                    .product
                    .clone()
                    .unwrap_or_else(|| p.port_name.clone());
                let mfg = info.manufacturer.unwrap_or_default();
                StudioDeviceInfo {
                    id: p.port_name.clone(),
                    name,
                    transport: StudioTransportKind::UsbSerial,
                    detail: format!("{} ({:04x}:{:04x}) {}", p.port_name, info.vid, info.pid, mfg)
                        .trim()
                        .to_string(),
                }
            }
            _ => StudioDeviceInfo {
                id: p.port_name.clone(),
                name: p.port_name.clone(),
                transport: StudioTransportKind::UsbSerial,
                detail: "Serial port".to_string(),
            },
        })
        .collect()
}

/// Scans Bluetooth LE adapters for peripherals advertising the ZMK Studio GATT service UUID.
pub fn discover_ble_devices() -> Vec<StudioDeviceInfo> {
    let Ok(svc_uuid) = Uuid::parse_str(ZMK_STUDIO_SERVICE_UUID) else {
        return Vec::new();
    };
    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return Vec::new();
    };

    rt.block_on(async move {
        let Ok(manager) = Manager::new().await else {
            return Vec::new();
        };
        let Ok(adapters) = manager.adapters().await else {
            return Vec::new();
        };
        let Some(adapter) = adapters.into_iter().next() else {
            return Vec::new();
        };

        let filter = ScanFilter {
            services: vec![svc_uuid],
        };
        if adapter.start_scan(filter).await.is_err() {
            return Vec::new();
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
        let _ = adapter.stop_scan().await;

        let Ok(peripherals) = adapter.peripherals().await else {
            return Vec::new();
        };

        let mut out = Vec::new();
        for p in peripherals {
            if let Ok(Some(props)) = p.properties().await {
                let advertises_studio = props.services.contains(&svc_uuid);
                let name = props
                    .local_name
                    .unwrap_or_else(|| "ZMK BLE Keyboard".to_string());
                if advertises_studio || name.to_lowercase().contains("zmk") {
                    let rssi = props
                        .rssi
                        .map(|r| format!("{r} dBm"))
                        .unwrap_or_else(|| "n/a".into());
                    out.push(StudioDeviceInfo {
                        id: p.id().to_string(),
                        name,
                        transport: StudioTransportKind::BleGatt,
                        detail: format!("BLE • RSSI {rssi}"),
                    });
                }
            }
        }
        out
    })
}
