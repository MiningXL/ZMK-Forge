//! USB CDC-ACM serial port enumeration and 1200-baud bootloader reset touch.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serialport::{SerialPortType, available_ports};

use crate::FlashError;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SerialDeviceInfo {
    pub port_name: String,
    pub product: Option<String>,
    pub manufacturer: Option<String>,
    pub vid: Option<u16>,
    pub pid: Option<u16>,
    pub is_usb: bool,
}

impl SerialDeviceInfo {
    pub fn display_label(&self) -> String {
        match &self.product {
            Some(prod) if !prod.is_empty() => format!("{} — {}", self.port_name, prod),
            _ => self.port_name.clone(),
        }
    }
}

pub fn list_serial_devices() -> Vec<SerialDeviceInfo> {
    let Ok(ports) = available_ports() else {
        return Vec::new();
    };
    ports
        .into_iter()
        .map(|p| match p.port_type {
            SerialPortType::UsbPort(info) => SerialDeviceInfo {
                port_name: p.port_name,
                product: info.product,
                manufacturer: info.manufacturer,
                vid: Some(info.vid),
                pid: Some(info.pid),
                is_usb: true,
            },
            _ => SerialDeviceInfo {
                port_name: p.port_name,
                product: None,
                manufacturer: None,
                vid: None,
                pid: None,
                is_usb: false,
            },
        })
        .collect()
}

/// Triggers the standard 1200-baud DTR touch used by nRF52840 / RP2040 / SAMD bootloaders
/// to reboot into UF2 bootloader mode without pressing the physical reset button.
pub fn trigger_1200bps_touch(port_name: &str) -> Result<(), FlashError> {
    let mut port = serialport::new(port_name, 1200)
        .timeout(Duration::from_millis(300))
        .open()?;
    let _ = port.write_data_terminal_ready(true);
    std::thread::sleep(Duration::from_millis(40));
    let _ = port.write_data_terminal_ready(false);
    std::thread::sleep(Duration::from_millis(60));
    drop(port);
    Ok(())
}
