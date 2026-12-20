//! Embedded RP2350 UF2 firmware inspector and flasher.
//!
//! Handles RP2350 multi-stream UF2 images (RP2350-E10 errata) and immediate
//! USB mass-storage reboot disconnects on final block flush.

use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{CatEarsError, Result};
use crate::serial_io::list_serial_ports;

/// Prebuilt `cat_ears_eeg` firmware UF2 embedded directly into the library/binary.
pub const EMBEDDED_FIRMWARE_UF2: &[u8] = include_bytes!("../assets/cat_ears_eeg.ino.uf2");

const UF2_BLOCK_SIZE: usize = 512;
const UF2_MAGIC_START0: u32 = 0x0A32_4655; // "UF2\n"
const UF2_MAGIC_START1: u32 = 0x9E5D_5157;
const UF2_MAGIC_END: u32 = 0x0AB1_6F30;
const UF2_FLAG_FAMILY_ID_PRESENT: u32 = 0x0000_2000;

/// RP2350 UF2 family IDs (Absolute, ARM-S, RISC-V, ARM-NS).
const RP2350_FAMILY_IDS: [u32; 4] = [0xE48B_FF57, 0xE48B_FF59, 0xE48B_FF5A, 0xE48B_FF5B];

/// Metadata parsed from a UF2 firmware image.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Uf2Info {
    pub byte_len: usize,
    pub block_count: usize,
    pub total_payload_bytes: usize,
    pub family_ids: Vec<u32>,
    pub sha256_hex: String,
    pub is_rp2350_compatible: bool,
}

/// A mounted RP2350 BOOTSEL USB mass-storage drive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BootselDrive {
    pub root: PathBuf,
    pub label: String,
    pub info_uf2_txt: Option<String>,
}

/// Options controlling the UF2 flashing workflow.
#[derive(Debug, Clone)]
pub struct FlashOptions {
    /// Optional external `.uf2` file path; when `None`, uses `EMBEDDED_FIRMWARE_UF2`.
    pub uf2_override: Option<PathBuf>,
    /// Optional preferred COM port for 1200 bps automatic BOOTSEL reset.
    pub preferred_port: Option<String>,
    /// Optional explicit BOOTSEL drive root (e.g. `E:\`).
    pub preferred_drive: Option<PathBuf>,
    /// Whether to attempt a 1200 bps USB CDC touch when no BOOTSEL drive is mounted.
    pub allow_1200bps_touch: bool,
    /// Maximum time to wait for a BOOTSEL drive to mount.
    pub wait_timeout: Duration,
}

impl Default for FlashOptions {
    fn default() -> Self {
        Self {
            uf2_override: None,
            preferred_port: None,
            preferred_drive: None,
            allow_1200bps_touch: true,
            wait_timeout: Duration::from_secs(25),
        }
    }
}

/// Progress events emitted during `flash_rp2350`.
#[derive(Debug, Clone)]
pub enum FlashEvent {
    ValidatedUf2(Uf2Info),
    FoundBootselDrive(BootselDrive),
    TouchingSerialPort(String),
    WaitingForBootselDrive {
        elapsed_secs: u64,
        timeout_secs: u64,
    },
    Writing {
        bytes_written: usize,
        total_bytes: usize,
    },
    Completed {
        drive: PathBuf,
        bytes_written: usize,
        reboot_detected: bool,
    },
}

/// Final outcome returned by `flash_rp2350`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlashOutcome {
    pub drive: PathBuf,
    pub bytes_written: usize,
    pub reboot_detected: bool,
    pub uf2_info: Uf2Info,
}

#[inline]
fn read_u32_le(slice: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([slice[off], slice[off + 1], slice[off + 2], slice[off + 3]])
}

/// Validate a UF2 image (including multi-stream RP2350 UF2 files) and return metadata.
pub fn inspect_uf2(bytes: &[u8]) -> Result<Uf2Info> {
    if bytes.is_empty() {
        return Err(CatEarsError::InvalidUf2("UF2 image is empty".to_string()));
    }
    if !bytes.len().is_multiple_of(UF2_BLOCK_SIZE) {
        return Err(CatEarsError::InvalidUf2(format!(
            "size {} is not a multiple of 512 bytes",
            bytes.len()
        )));
    }

    let block_count = bytes.len() / UF2_BLOCK_SIZE;
    let mut total_payload_bytes = 0usize;
    let mut family_ids = Vec::new();

    for idx in 0..block_count {
        let block = &bytes[idx * UF2_BLOCK_SIZE..(idx + 1) * UF2_BLOCK_SIZE];
        let magic0 = read_u32_le(block, 0);
        let magic1 = read_u32_le(block, 4);
        let flags = read_u32_le(block, 8);
        let payload_size = read_u32_le(block, 16) as usize;
        let family_id = read_u32_le(block, 28);
        let magic_end = read_u32_le(block, 508);

        if magic0 != UF2_MAGIC_START0 || magic1 != UF2_MAGIC_START1 || magic_end != UF2_MAGIC_END {
            return Err(CatEarsError::InvalidUf2(format!(
                "invalid UF2 magic numbers at block {idx}"
            )));
        }
        if payload_size > 476 {
            return Err(CatEarsError::InvalidUf2(format!(
                "invalid payload size {payload_size} at block {idx}"
            )));
        }
        total_payload_bytes += payload_size;
        if (flags & UF2_FLAG_FAMILY_ID_PRESENT) != 0 && !family_ids.contains(&family_id) {
            family_ids.push(family_id);
        }
    }

    let is_rp2350_compatible = family_ids.iter().any(|id| RP2350_FAMILY_IDS.contains(id));

    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let sha256_hex = digest.iter().map(|b| format!("{b:02X}")).collect();

    Ok(Uf2Info {
        byte_len: bytes.len(),
        block_count,
        total_payload_bytes,
        family_ids,
        sha256_hex,
        is_rp2350_compatible,
    })
}

/// Enumerate mounted `RP2350` BOOTSEL USB drives.
#[cfg(windows)]
pub fn find_rp2350_drives() -> Vec<BootselDrive> {
    use windows_sys::Win32::Storage::FileSystem::{
        GetLogicalDriveStringsW, GetVolumeInformationW,
    };

    let mut buf = vec![0u16; 512];
    let len = unsafe { GetLogicalDriveStringsW(buf.len() as u32, buf.as_mut_ptr()) } as usize;
    if len == 0 || len >= buf.len() {
        return Vec::new();
    }

    let mut drives = Vec::new();
    for segment in buf[..len].split(|&c| c == 0) {
        if segment.is_empty() {
            continue;
        }
        let mut root_w = segment.to_vec();
        root_w.push(0);

        let mut vol_name = [0u16; 261];
        let mut serial = 0u32;
        let mut max_comp = 0u32;
        let mut fs_flags = 0u32;
        let ok = unsafe {
            GetVolumeInformationW(
                root_w.as_ptr(),
                vol_name.as_mut_ptr(),
                vol_name.len() as u32,
                &mut serial,
                &mut max_comp,
                &mut fs_flags,
                std::ptr::null_mut(),
                0,
            )
        };
        if ok == 0 {
            continue;
        }

        let name_end = vol_name.iter().position(|&c| c == 0).unwrap_or(0);
        let label = String::from_utf16_lossy(&vol_name[..name_end]);
        let root_str = String::from_utf16_lossy(segment);
        let root = PathBuf::from(&root_str);

        let info_txt = fs::read_to_string(root.join("INFO_UF2.TXT")).ok();
        let label_match = label.eq_ignore_ascii_case("RP2350");
        let info_match = info_txt
            .as_deref()
            .map(|s| s.to_ascii_uppercase().contains("RP2350"))
            .unwrap_or(false);

        if label_match || info_match {
            drives.push(BootselDrive {
                root,
                label,
                info_uf2_txt: info_txt,
            });
        }
    }
    drives
}

/// Enumerate mounted `RP2350` BOOTSEL USB drives (Unix fallback).
#[cfg(not(windows))]
pub fn find_rp2350_drives() -> Vec<BootselDrive> {
    let mut roots = Vec::new();
    for base in ["/Volumes", "/media", "/run/media"] {
        let p = std::path::Path::new(base);
        if let Ok(rd) = fs::read_dir(p) {
            for entry in rd.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    roots.push(path);
                }
            }
        }
    }
    let mut drives = Vec::new();
    for root in roots {
        let label = root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let info_txt = fs::read_to_string(root.join("INFO_UF2.TXT")).ok();
        let match_label = label.eq_ignore_ascii_case("RP2350");
        let match_info = info_txt
            .as_deref()
            .map(|s| s.to_ascii_uppercase().contains("RP2350"))
            .unwrap_or(false);
        if match_label || match_info {
            drives.push(BootselDrive {
                root,
                label,
                info_uf2_txt: info_txt,
            });
        }
    }
    drives
}

/// Trigger the RP2350 Arduino core 1200 bps USB CDC touch to reboot into BOOTSEL mode.
pub fn trigger_bootsel_1200bps(port: &str) -> Result<()> {
    let mut sp = serialport::new(port, 1200)
        .timeout(Duration::from_millis(200))
        .open()?;
    let _ = sp.write_data_terminal_ready(false);
    thread::sleep(Duration::from_millis(120));
    drop(sp);
    thread::sleep(Duration::from_millis(250));
    Ok(())
}

/// Flash the embedded (or overridden) UF2 firmware image to an RP2350 BOOTSEL drive.
pub fn flash_rp2350<F>(opts: &FlashOptions, mut on_event: F) -> Result<FlashOutcome>
where
    F: FnMut(FlashEvent),
{
    let owned_uf2: Vec<u8>;
    let uf2_bytes: &[u8] = if let Some(path) = opts.uf2_override.as_deref() {
        owned_uf2 = fs::read(path)?;
        &owned_uf2
    } else {
        EMBEDDED_FIRMWARE_UF2
    };

    let info = inspect_uf2(uf2_bytes)?;
    if !info.is_rp2350_compatible {
        return Err(CatEarsError::InvalidUf2(format!(
            "UF2 does not contain an RP2350 family ID (found: {:?})",
            info
                .family_ids
                .iter()
                .map(|id| format!("0x{id:08X}"))
                .collect::<Vec<_>>()
        )));
    }
    on_event(FlashEvent::ValidatedUf2(info.clone()));

    let mut target_drive: Option<BootselDrive> = if let Some(pref) = opts.preferred_drive.as_ref() {
        if pref.is_dir() {
            let label = pref
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| pref.to_string_lossy().into_owned());
            let info_txt = fs::read_to_string(pref.join("INFO_UF2.TXT")).ok();
            Some(BootselDrive {
                root: pref.clone(),
                label,
                info_uf2_txt: info_txt,
            })
        } else {
            return Err(CatEarsError::FlashError(format!(
                "指定されたドライブが見つかりません: {}",
                pref.display()
            )));
        }
    } else {
        find_rp2350_drives().into_iter().next()
    };

    if target_drive.is_none() && opts.allow_1200bps_touch {
        let touch_port = opts.preferred_port.clone().or_else(|| {
            list_serial_ports()
                .into_iter()
                .find(|p| p.recommended)
                .map(|p| p.device)
        });
        if let Some(port) = touch_port {
            on_event(FlashEvent::TouchingSerialPort(port.clone()));
            let _ = trigger_bootsel_1200bps(&port);
        }
    }

    if target_drive.is_none() {
        let start = Instant::now();
        let timeout_secs = opts.wait_timeout.as_secs();
        let mut last_reported_sec = u64::MAX;
        while start.elapsed() < opts.wait_timeout {
            if let Some(d) = find_rp2350_drives().into_iter().next() {
                target_drive = Some(d);
                break;
            }
            let elapsed_secs = start.elapsed().as_secs();
            if elapsed_secs != last_reported_sec {
                last_reported_sec = elapsed_secs;
                on_event(FlashEvent::WaitingForBootselDrive {
                    elapsed_secs,
                    timeout_secs,
                });
            }
            thread::sleep(Duration::from_millis(250));
        }
    }

    let drive = target_drive.ok_or_else(|| {
        CatEarsError::FlashError(
            "RP2350 BOOTSEL ドライブが検出されませんでした。[B] (BOOT) ボタンを押しながら USB-C を接続してください。"
                .to_string(),
        )
    })?;
    on_event(FlashEvent::FoundBootselDrive(drive.clone()));

    let dest = drive.root.join("cat_ears_eeg.ino.uf2");
    let mut file = File::create(&dest)?;
    let total_bytes = uf2_bytes.len();
    let mut written = 0usize;
    let mut reboot_detected = false;

    const CHUNK_SIZE: usize = 4096; // 8 * 512-byte UF2 blocks
    for chunk in uf2_bytes.chunks(CHUNK_SIZE) {
        if let Err(err) = file.write_all(chunk) {
            // If the bootloader rebooted right on the final chunk, verify the drive vanished.
            if written + chunk.len() >= total_bytes && !drive.root.exists() {
                reboot_detected = true;
                written = total_bytes;
                on_event(FlashEvent::Writing {
                    bytes_written: written,
                    total_bytes,
                });
                break;
            }
            return Err(CatEarsError::FlashError(format!(
                "書き込みエラー ({written}/{total_bytes} bytes): {err}"
            )));
        }
        written += chunk.len();
        on_event(FlashEvent::Writing {
            bytes_written: written,
            total_bytes,
        });
    }

    if !reboot_detected {
        if let Err(err) = file.flush().and_then(|_| file.sync_all()) {
            if !drive.root.exists() || find_rp2350_drives().is_empty() {
                reboot_detected = true;
            } else {
                return Err(CatEarsError::FlashError(format!(
                    "フラッシュ完了時の同期に失敗しました: {err}"
                )));
            }
        }
        drop(file);
        if !reboot_detected {
            // Give the RP2350 bootloader a brief moment to commit & reboot.
            thread::sleep(Duration::from_millis(200));
            reboot_detected = !drive.root.exists();
        }
    }

    on_event(FlashEvent::Completed {
        drive: drive.root.clone(),
        bytes_written: written,
        reboot_detected,
    });

    Ok(FlashOutcome {
        drive: drive.root,
        bytes_written: written,
        reboot_detected,
        uf2_info: info,
    })
}
