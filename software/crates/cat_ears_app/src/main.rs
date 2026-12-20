#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod camera;
mod panels;
mod settings;
mod theme;
mod video_player;
mod waveform;
mod widgets;

use app::CatEarsApp;

/// Windows 11 CapabilityAccessManager rejects webcam access (`0x80070490`) for
/// executables running directly from virtual/cloud volumes such as Google Drive
/// (`\Device\Volume{...}`). When launched from a non-`\Device\HarddiskVolume`
/// drive, transparently stage a copy into `%LOCALAPPDATA%\ExGView\` and re-exec
/// while preserving `EXGVIEW_RECORDINGS_DIR` and the caller's working directory.
#[cfg(windows)]
fn maybe_relocate_to_local_disk(args: &[String], wait_for_child: bool) -> bool {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::time::UNIX_EPOCH;
    use windows::core::HSTRING;
    use windows::Win32::Storage::FileSystem::QueryDosDeviceW;

    if args.iter().any(|a| a == "--no-relocate") {
        return false;
    }

    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let exe_str = exe.to_string_lossy();
    let trimmed = exe_str.strip_prefix(r"\\?\").unwrap_or(&exe_str);
    let bytes = trimmed.as_bytes();
    if bytes.len() < 2 || bytes[1] != b':' || !bytes[0].is_ascii_alphabetic() {
        return false;
    }
    let drive = format!("{}:", (bytes[0] as char).to_ascii_uppercase());
    let drive_w = HSTRING::from(&drive);
    let mut buf = vec![0u16; 512];
    let len = unsafe { QueryDosDeviceW(&drive_w, Some(&mut buf)) } as usize;
    if len == 0 {
        return false;
    }
    let nul = buf.iter().position(|&c| c == 0).unwrap_or(len.min(buf.len()));
    let nt_path = String::from_utf16_lossy(&buf[..nul]);
    if nt_path.starts_with(r"\Device\HarddiskVolume") {
        return false;
    }

    let Some(local_appdata) = std::env::var_os("LOCALAPPDATA") else {
        return false;
    };
    let stage_dir = PathBuf::from(local_appdata).join("ExGView");
    if fs::create_dir_all(&stage_dir).is_err() {
        return false;
    }

    let Ok(src_meta) = fs::metadata(&exe) else {
        return false;
    };
    let src_len = src_meta.len();
    let src_mtime = src_meta.modified().ok();
    let same_file = |path: &Path| -> bool {
        if let Ok(m) = fs::metadata(path) {
            if m.len() != src_len {
                return false;
            }
            match (src_mtime, m.modified().ok()) {
                (Some(a), Some(b)) => a == b,
                _ => false,
            }
        } else {
            false
        }
    };

    let primary = stage_dir.join("ExGView.exe");
    let target = if same_file(&primary) || fs::copy(&exe, &primary).is_ok() {
        primary
    } else {
        let mtime_secs = src_mtime
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let fallback = stage_dir.join(format!("ExGView_{src_len}_{mtime_secs}.exe"));
        if !fallback.exists() && fs::copy(&exe, &fallback).is_err() {
            return false;
        }
        fallback
    };

    let default_data_dir = exe
        .parent()
        .map(|p| p.join("recordings"))
        .unwrap_or_else(|| PathBuf::from("recordings"));

    let mut cmd = Command::new(&target);
    cmd.args(&args[1..])
        .arg("--no-relocate")
        .env("EXGVIEW_DEFAULT_DATA_DIR", default_data_dir);
    if let Ok(cwd) = std::env::current_dir() {
        cmd.current_dir(cwd);
    }

    match cmd.spawn() {
        Ok(mut child) => {
            if wait_for_child {
                let _ = child.wait();
            }
            true
        }
        Err(_) => false,
    }
}

#[cfg(not(windows))]
fn maybe_relocate_to_local_disk(_args: &[String], _wait_for_child: bool) -> bool {
    false
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let probe_pos = args.iter().position(|a| a == "--probe-cam");

    if maybe_relocate_to_local_disk(&args, probe_pos.is_some()) {
        return Ok(());
    }

    if let Some(pos) = probe_pos {
        let out_path = args.get(pos + 1).cloned().unwrap_or_default();
        let exe = std::env::current_exe()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| "?".to_string());
        let rec_dir = app::detect_recordings_dir().display().to_string();
        let res = match camera::probe_camera_once() {
            Ok(msg) => msg,
            Err(err) => format!("ERR {err}"),
        };
        let content = format!("exe={exe}\nrecordings_dir={rec_dir}\nresult={res}\n");
        if !out_path.is_empty() {
            let _ = std::fs::write(&out_path, content);
        } else {
            eprintln!("{content}");
        }
        return Ok(());
    }

    let start_demo = args.iter().any(|a| a == "--demo");

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("ExGView")
        .with_decorations(false)
        .with_inner_size([1280.0, 760.0])
        .with_min_inner_size([960.0, 600.0]);
    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "ExGView",
        options,
        Box::new(move |cc| Ok(Box::new(CatEarsApp::new(cc, start_demo)))),
    )
}

fn load_app_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../assets/exgview_icon.png");
    let img = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}
