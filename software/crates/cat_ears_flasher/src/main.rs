//! Standalone RP2350 UF2 firmware writer (`cat_ears_flasher`).
//!
//! Embeds the prebuilt `cat_ears_eeg.ino.uf2` image so end users can flash
//! XIAO RP2350 boards with zero external tools or compilers.

use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use cat_ears_core::{
    find_rp2350_drives, flash_rp2350, inspect_uf2, list_serial_ports, FlashEvent, FlashOptions,
    EMBEDDED_FIRMWARE_UF2,
};

#[derive(Default)]
struct CliArgs {
    show_help: bool,
    show_info: bool,
    list_devices: bool,
    no_touch: bool,
    no_pause: bool,
    has_explicit_flag: bool,
    timeout_secs: Option<u64>,
    port: Option<String>,
    drive: Option<PathBuf>,
    uf2: Option<PathBuf>,
}

fn parse_args() -> Result<CliArgs, String> {
    let mut parsed = CliArgs::default();
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        parsed.has_explicit_flag = true;
        match arg.as_str() {
            "-h" | "--help" => parsed.show_help = true,
            "--info" => parsed.show_info = true,
            "--list" => parsed.list_devices = true,
            "--no-touch" => parsed.no_touch = true,
            "--no-pause" | "-y" => parsed.no_pause = true,
            "--port" => {
                let v = args
                    .next()
                    .ok_or_else(|| "--port には COM ポート名が必要です (例: --port COM5)".to_string())?;
                parsed.port = Some(v);
            }
            "--drive" => {
                let v = args
                    .next()
                    .ok_or_else(|| "--drive にはドライブパスが必要です (例: --drive E:\\)".to_string())?;
                parsed.drive = Some(PathBuf::from(v));
            }
            "--uf2" => {
                let v = args
                    .next()
                    .ok_or_else(|| "--uf2 には .uf2 ファイルパスが必要です".to_string())?;
                parsed.uf2 = Some(PathBuf::from(v));
            }
            "--timeout" => {
                let v = args
                    .next()
                    .ok_or_else(|| "--timeout には秒数が必要です (例: --timeout 30)".to_string())?;
                let secs: u64 = v
                    .parse()
                    .map_err(|_| format!("--timeout の値が不正です: {v}"))?;
                parsed.timeout_secs = Some(secs);
            }
            other => return Err(format!("未対応のオプションです: {other}")),
        }
    }
    Ok(parsed)
}

fn print_help() {
    println!("cat_ears_flasher — Seeed XIAO RP2350 ファームウェア書き込みツール");
    println!();
    println!("使い方 (Usage):");
    println!("  cat_ears_flasher [OPTIONS]");
    println!();
    println!("引数なし（ダブルクリック）で起動すると、内蔵の cat_ears_eeg.ino.uf2 を");
    println!("自動検出した XIAO RP2350（BOOTSELドライブ または 1200bps自動切替）へ書き込みます。");
    println!();
    println!("Options:");
    println!("  --info            内蔵 (または --uf2 指定) UF2 の詳細情報・SHA-256 を表示");
    println!("  --list            検出中の RP2350 ドライブと COM ポート一覧を表示");
    println!("  --port <COMx>     1200bps BOOTSEL 切替を試みる COM ポートを指定");
    println!("  --drive <PATH>    書き込み先 BOOTSEL ドライブを直接指定 (例: E:\\)");
    println!("  --uf2 <PATH>      内蔵バイナリの代わりに外部 .uf2 ファイルを書き込む");
    println!("  --no-touch        1200bps 自動リセットを行わず BOOTSEL ドライブのみ待機");
    println!("  --timeout <SECS>  BOOTSEL ドライブ検出待機タイムアウト秒数 (既定: 25秒)");
    println!("  --no-pause, -y    終了時に Enter キー待ちを行わない");
    println!("  -h, --help        このヘルプを表示");
}

fn pause_if_needed(args: &CliArgs) {
    if !args.no_pause && !args.has_explicit_flag {
        print!("\nEnter キーを押して終了してください...");
        let _ = io::stdout().flush();
        let mut buf = String::new();
        let _ = io::stdin().read_line(&mut buf);
    }
}

fn print_uf2_info(path_override: Option<&PathBuf>) -> Result<(), String> {
    let (label, bytes): (String, Vec<u8>) = if let Some(p) = path_override {
        let b = fs::read(p).map_err(|e| format!("UF2 読み込み失敗 ({}): {e}", p.display()))?;
        (p.display().to_string(), b)
    } else {
        ("embedded://cat_ears_eeg.ino.uf2".to_string(), EMBEDDED_FIRMWARE_UF2.to_vec())
    };
    let info = inspect_uf2(&bytes).map_err(|e| e.to_string())?;
    let fams: Vec<String> = info.family_ids.iter().map(|id| format!("0x{id:08X}")).collect();
    println!("=== UF2 Firmware Info ===");
    println!("Source            : {label}");
    println!("File size         : {} bytes", info.byte_len);
    println!("UF2 blocks        : {} (x 512 bytes)", info.block_count);
    println!("Payload size      : {} bytes", info.total_payload_bytes);
    println!("Family IDs        : {}", fams.join(", "));
    println!("RP2350 compatible : {}", if info.is_rp2350_compatible { "YES" } else { "NO" });
    println!("SHA-256           : {}", info.sha256_hex);
    Ok(())
}

fn print_devices() {
    println!("=== RP2350 BOOTSEL Drives ===");
    let drives = find_rp2350_drives();
    if drives.is_empty() {
        println!("  (検出なし)");
    } else {
        for d in drives {
            println!("  {}  [label={}]", d.root.display(), d.label);
        }
    }

    println!();
    println!("=== Serial COM Ports ===");
    let ports = list_serial_ports();
    if ports.is_empty() {
        println!("  (検出なし)");
    } else {
        for p in ports {
            let rec = if p.recommended { " ★推奨" } else { "" };
            let vidpid = match (p.vid, p.pid) {
                (Some(v), Some(pid)) => format!(" [{v:04X}:{pid:04X}]"),
                _ => String::new(),
            };
            println!("  {} - {}{}{}", p.device, p.description, vidpid, rec);
        }
    }
}

fn run_flash(args: &CliArgs) -> Result<(), String> {
    println!("[cat_ears_flasher] XIAO RP2350 ファームウェア書き込みを開始します...");
    let opts = FlashOptions {
        uf2_override: args.uf2.clone(),
        preferred_port: args.port.clone(),
        preferred_drive: args.drive.clone(),
        allow_1200bps_touch: !args.no_touch,
        wait_timeout: Duration::from_secs(args.timeout_secs.unwrap_or(25)),
    };

    let mut progress_printed = false;
    let outcome = flash_rp2350(&opts, |ev| match ev {
        FlashEvent::ValidatedUf2(info) => {
            let fams: Vec<String> = info.family_ids.iter().map(|id| format!("0x{id:08X}")).collect();
            println!(
                "[INFO] UF2 検証OK: {} bytes ({} blocks, family={})",
                info.byte_len,
                info.block_count,
                fams.join("/")
            );
            println!("[INFO] SHA-256: {}", info.sha256_hex);
        }
        FlashEvent::TouchingSerialPort(port) => {
            println!("[INFO] {port} へ 1200bps BOOTSEL 切替信号を送ります...");
        }
        FlashEvent::WaitingForBootselDrive {
            elapsed_secs,
            timeout_secs,
        } => {
            if elapsed_secs == 0 {
                println!(
                    "[INFO] RP2350 ドライブ待機中 ([B] BOOT ボタンを押しながら USB-C を接続してください)..."
                );
            }
            print!("\r       待機中: {elapsed_secs}/{timeout_secs}s   ");
            let _ = io::stdout().flush();
            progress_printed = true;
        }
        FlashEvent::FoundBootselDrive(drive) => {
            if progress_printed {
                println!();
                progress_printed = false;
            }
            println!(
                "[INFO] BOOTSEL ドライブ検出: {} (label={})",
                drive.root.display(),
                drive.label
            );
        }
        FlashEvent::Writing {
            bytes_written,
            total_bytes,
        } => {
            let pct = (bytes_written * 100).checked_div(total_bytes).unwrap_or(100);
            let filled = pct / 5;
            let bar = format!("{}{}", "#".repeat(filled), "-".repeat(20 - filled));
            print!("\r[FLASH] [{bar}] {pct:3}% ({bytes_written}/{total_bytes} bytes)");
            let _ = io::stdout().flush();
            progress_printed = true;
        }
        FlashEvent::Completed {
            drive,
            bytes_written,
            reboot_detected,
        } => {
            if progress_printed {
                println!();
                progress_printed = false;
            }
            println!(
                "[OK] 書き込み完了: {} ({} bytes){}",
                drive.display(),
                bytes_written,
                if reboot_detected {
                    " — 再起動を検知しました。"
                } else {
                    ""
                }
            );
        }
    })
    .map_err(|e| e.to_string())?;

    println!(
        "[DONE] cat_ears_eeg ファームウェア ({} blocks) の書き込みが正常に完了しました。",
        outcome.uf2_info.block_count
    );
    Ok(())
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(a) => a,
        Err(msg) => {
            eprintln!("[ERROR] {msg}");
            eprintln!("使い方: cat_ears_flasher --help");
            return ExitCode::from(2);
        }
    };

    if args.show_help {
        print_help();
        return ExitCode::SUCCESS;
    }

    let res = if args.show_info {
        print_uf2_info(args.uf2.as_ref())
    } else if args.list_devices {
        print_devices();
        Ok(())
    } else {
        run_flash(&args)
    };

    match res {
        Ok(()) => {
            pause_if_needed(&args);
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("\n[ERROR] {err}");
            pause_if_needed(&args);
            ExitCode::FAILURE
        }
    }
}
