//! Cross-platform serial port enumeration with XIAO RP2350 detection.

use serde::{Deserialize, Serialize};
use serialport::SerialPortType;

use crate::constants::{VID_RASPBERRY_PI, VID_SEEED};

/// Information about a discovered serial port.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SerialPortInfo {
    pub device: String,
    pub description: String,
    pub hwid: String,
    pub vid: Option<u16>,
    pub pid: Option<u16>,
    pub recommended: bool,
}

/// Enumerate available COM/serial ports, sorting likely XIAO RP2350 boards first.
pub fn list_serial_ports() -> Vec<SerialPortInfo> {
    let Ok(available) = serialport::available_ports() else {
        return Vec::new();
    };

    let mut ports: Vec<SerialPortInfo> = available
        .into_iter()
        .map(|p| {
            let (vid, pid, description, hwid) = match p.port_type {
                SerialPortType::UsbPort(info) => {
                    let desc = info
                        .product
                        .or(info.manufacturer)
                        .unwrap_or_else(|| "USB Serial".to_string());
                    let hwid = format!(
                        "USB VID:PID={:04X}:{:04X}{}",
                        info.vid,
                        info.pid,
                        info.serial_number
                            .as_deref()
                            .map(|s| format!(" SER={s}"))
                            .unwrap_or_default()
                    );
                    (Some(info.vid), Some(info.pid), desc, hwid)
                }
                SerialPortType::BluetoothPort => {
                    (None, None, "Bluetooth Serial".to_string(), String::new())
                }
                SerialPortType::PciPort => (None, None, "PCI Serial".to_string(), String::new()),
                SerialPortType::Unknown => (None, None, String::new(), String::new()),
            };

            let desc_upper = description.to_ascii_uppercase();
            let recommended = matches!(vid, Some(VID_SEEED) | Some(VID_RASPBERRY_PI))
                || desc_upper.contains("RP2350")
                || desc_upper.contains("XIAO")
                || desc_upper.contains("USB SERIAL")
                || desc_upper.contains("PICO");

            SerialPortInfo {
                device: p.port_name,
                description,
                hwid,
                vid,
                pid,
                recommended,
            }
        })
        .collect();

    ports.sort_by(|a, b| (!a.recommended).cmp(&(!b.recommended)).then_with(|| a.device.cmp(&b.device)));
    ports
}
