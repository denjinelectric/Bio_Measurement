//! Comprehensive unit and integration tests for `cat_ears_core`.

use std::f64::consts::PI;
use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use cat_ears_core::{
    adc_volts_to_input_uv, compute_eeg_fft, decode_cap_hex_line, inspect_uf2, list_sessions,
    parse_data_line, parse_firmware_line, q4_to_adc_volts, read_eeg_overview, read_eeg_window,
    read_session_meta, volts_to_q4, BackendController, CaptureRateKsps, ChannelDsp, ChannelId,
    ChannelView, DecimMode, DeviceCommand, DspConfig, FilterMode, FirmwareMessage, LedMode,
    NotchFreq, OversampleRate, SampleRate, Theme, ViewConfig, YScale, EMBEDDED_FIRMWARE_UF2,
};

fn unique_temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("cat_ears_rs_test_{label}_{nanos}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn protocol_parsing_and_conversions() {
    let s = parse_data_line("D,42,32768,33000,5\r\n").expect("valid D line");
    assert_eq!(s.seq, 42);
    assert_eq!(s.ch1_q4, 32768);
    assert_eq!(s.ch2_q4, 33000);
    assert_eq!(s.flags, 5);

    assert!(parse_data_line("D,bad,1,2,3").is_none());
    assert!(parse_data_line("D,1,2,3").is_none());
    assert!(parse_data_line("D,1,2,3,4,5").is_none());

    let v_mid = q4_to_adc_volts(volts_to_q4(1.65));
    assert!((v_mid - 1.65).abs() < 0.001);
    let uv_zero = adc_volts_to_input_uv(1.65, true);
    assert!(uv_zero.abs() < 1e-9);
    // Inverting stage: +0.004333 V above GNDREF corresponds to -10 uV input when invert=true.
    let uv_inv = adc_volts_to_input_uv(1.65 + 433.3333333333333 * 10e-6, true);
    assert!((uv_inv + 10.0).abs() < 0.01);

    let cap = decode_cap_hex_line("0007FFFFF123");
    assert_eq!(cap, vec![0x000, 0x7FF, 0xFFF, 0x123]);

    let info_msg = parse_firmware_line(
        "#INFO,board=cat_ears_xiao_rp2350,fs=500,osr=32,auto=1,test=0,h1=1,h2=0,led=2,decim=2ch",
    );
    match info_msg {
        Some(FirmwareMessage::Info(info)) => {
            assert_eq!(info.fs, Some(500));
            assert_eq!(info.osr, Some(32));
            assert_eq!(info.auto_settle, Some(true));
            assert_eq!(info.test_mode, Some(false));
            assert_eq!(info.hold_ch1, Some(true));
            assert_eq!(info.hold_ch2, Some(false));
            assert_eq!(info.led_mode, Some(LedMode::Blink));
            assert_eq!(info.decim_mode, Some(DecimMode::TwoCh));
        }
        other => panic!("unexpected message: {other:?}"),
    }

    assert_eq!(
        parse_firmware_line("#ACK,RATE,1000"),
        Some(FirmwareMessage::AckRate(1000))
    );
    assert_eq!(
        parse_firmware_line("#ACK,DECIM,CH1_500K"),
        Some(FirmwareMessage::AckDecim(DecimMode::Ch1_500k))
    );
    assert_eq!(parse_firmware_line("#CAP_END"), Some(FirmwareMessage::CapEnd));

    let cmds = [
        DeviceCommand::Info,
        DeviceCommand::SettleBoth,
        DeviceCommand::AutoSettle(true),
        DeviceCommand::SampleRate(SampleRate::Hz500),
        DeviceCommand::Oversample(OversampleRate::X32),
        DeviceCommand::DecimMode(DecimMode::Burst),
        DeviceCommand::LedMode(LedMode::Dim),
        DeviceCommand::HoldCh1(true),
        DeviceCommand::Capture {
            ch: ChannelId::Ch2,
            ksps: CaptureRateKsps::Ksps100,
        },
    ];
    for c in cmds {
        let w = c.to_wire();
        assert_eq!(DeviceCommand::parse_wire(&w).unwrap(), c);
    }
    assert!(DeviceCommand::parse_wire("BADCMD").is_err());
}

#[test]
fn dsp_filter_and_fft_accuracy() {
    let fs = 250.0;
    let cfg = DspConfig {
        filter_mode: FilterMode::Eeg,
        notch_freq: NotchFreq::Hz50,
        use_harmonic: true,
        ma_size: 1,
        invert_polarity: true,
    };
    let mut dsp_50 = ChannelDsp::new();
    dsp_50.configure(fs, &cfg);
    let mut dsp_10 = ChannelDsp::new();
    dsp_10.configure(fs, &cfg);

    let mut tail_50 = Vec::new();
    let mut tail_10 = Vec::new();
    let mut synth = Vec::new();

    for i in 0..1024 {
        let t = i as f64 / fs;
        // 50 Hz hum + DC offset
        let y50 = dsp_50.process(100.0 + 20.0 * (2.0 * PI * 50.0 * t).sin());
        // 10 Hz alpha + DC offset
        let y10 = dsp_10.process(100.0 + 20.0 * (2.0 * PI * 10.0 * t).sin());
        if i >= 512 {
            tail_50.push(y50);
            tail_10.push(y10);
        }
        // Synthetic signal for FFT peak & band check (strong 10 Hz alpha + weak 20 Hz beta)
        synth.push(20.0 * (2.0 * PI * 10.0 * t).sin() + 5.0 * (2.0 * PI * 20.0 * t).sin());
    }

    let rms_50 = (tail_50.iter().map(|v| v * v).sum::<f64>() / tail_50.len() as f64).sqrt();
    let rms_10 = (tail_10.iter().map(|v| v * v).sum::<f64>() / tail_10.len() as f64).sqrt();
    // 50 Hz hum & DC must be heavily attenuated; 10 Hz alpha must pass nearly intact (~14.14 uVrms).
    assert!(rms_50 < 1.0, "expected strong 50Hz attenuation, got {rms_50}");
    assert!(
        (rms_10 - (20.0 / 2.0f64.sqrt())).abs() < 1.5,
        "expected ~14.14 uVrms at 10Hz, got {rms_10}"
    );

    let fft = compute_eeg_fft(&synth, fs).expect("fft result");
    assert!(
        (fft.spectrum.peak_hz - 10.0).abs() <= 0.6,
        "expected peak near 10 Hz, got {} Hz",
        fft.spectrum.peak_hz
    );
    let pcts = fft.bands.pct();
    let sum_pct: f64 = pcts.iter().sum();
    assert!((sum_pct - 100.0).abs() < 1e-6);
    assert!(pcts[2] > 75.0, "expected alpha dominance, got {:?}", pcts);
    assert!(fft.bands.alpha_beta_ratio().unwrap() > 5.0);
}

#[test]
fn embedded_uf2_validation() {
    let info = inspect_uf2(EMBEDDED_FIRMWARE_UF2).expect("valid embedded RP2350 UF2");
    assert_eq!(info.byte_len, 156_672);
    assert_eq!(info.block_count, 306);
    assert!(info.is_rp2350_compatible);
    assert!(info.family_ids.contains(&0xE48B_FF57));
    assert!(info.family_ids.contains(&0xE48B_FF59));
    assert_eq!(
        info.sha256_hex,
        "9DC8D696FD79C367219110D5D520EF64016EFD6222E801F799BE33D19502AE12"
    );

    // Reject truncated/invalid images
    assert!(inspect_uf2(&[]).is_err());
    assert!(inspect_uf2(&[0u8; 100]).is_err());
    assert!(inspect_uf2(&[0u8; 512]).is_err());
}

#[test]
fn live_demo_record_export_and_replay_roundtrip() {
    let tmp = unique_temp_dir("roundtrip");
    let mut ctrl = BackendController::new(&tmp);

    ctrl.engine.set_demo(true);
    let rec_start = ctrl.start_recording().expect("start recording");
    assert!(rec_start.active);
    let session_name = rec_start.session_name.expect("session name");

    // Let demo engine generate >0.5s of samples
    thread::sleep(Duration::from_millis(650));

    // Record marker containing a comma to verify RFC 4180 CSV quoting
    let ev = ctrl
        .recorder
        .add_marker("深呼吸, テスト")
        .expect("add marker");
    assert_eq!(ev.marker, "深呼吸, テスト");

    // Record dummy JPEG frame and streaming video chunk
    let frame_info = ctrl
        .recorder
        .save_frame(&[0xFF, 0xD8, 0xFF, 0xD9], "深呼吸, テスト")
        .expect("save frame");
    assert!(frame_info.filepath.is_file());
    let vid_info = ctrl
        .recorder
        .append_video_chunk(&[0x1A, 0x45, 0xDF, 0xA3], "webm", Some(0.1))
        .expect("append video chunk");
    assert!(vid_info.filepath.is_file());

    // Wait briefly so the marker row is flushed into eeg.csv
    thread::sleep(Duration::from_millis(120));

    // High-speed one-shot capture + CSV save
    let cap = ctrl
        .engine
        .trigger_capture(ChannelId::Ch1, CaptureRateKsps::Ksps100)
        .expect("demo capture");
    assert_eq!(cap.n, 4096);
    assert_eq!(cap.fs, 100_000);
    let saved_cap = ctrl
        .engine
        .save_last_capture(Some(&tmp))
        .expect("save capture csv");
    assert!(saved_cap.filepath.is_file());

    // Check live render frame & export both live and scope PNGs
    let view = ViewConfig {
        ch_view: ChannelView::Both,
        timebase_sec: 5.0,
        y_scale: YScale::Auto,
        theme: Theme::Light,
        accent_rgb: None,
        max_plot_points: Some(400),
    };
    let live_frame = ctrl.engine.live_render_frame(&view);
    assert!(live_frame.ch1.as_ref().unwrap().points.len() > 20);
    assert!(live_frame.ch2.as_ref().unwrap().points.len() > 20);

    let live_png = tmp.join("live.png");
    let scope_png = tmp.join("scope.png");
    ctrl.export_live_png(&view, &live_png).expect("export live png");
    ctrl.export_last_scope_png(true, Theme::Dark, &scope_png)
        .expect("export scope png");
    assert_eq!(&fs::read(&live_png).unwrap()[..4], b"\x89PNG");
    assert_eq!(&fs::read(&scope_png).unwrap()[..4], b"\x89PNG");

    let stopped = ctrl.stop_recording();
    assert!(!stopped.active);
    assert!(stopped.samples > 50, "expected >50 recorded samples, got {}", stopped.samples);

    // Reload into ReplayController and verify full roundtrip
    let sessions = ctrl.list_sessions();
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].session_name, session_name);
    assert!(sessions[0].has_video);
    assert_eq!(sessions[0].events, 1);
    assert_eq!(sessions[0].frames, 1);

    ctrl.load_session(&session_name).expect("load session");
    assert_eq!(ctrl.replay.events().len(), 1);
    assert_eq!(ctrl.replay.events()[0].marker, "深呼吸, テスト");
    assert_eq!(ctrl.replay.frames().len(), 1);
    assert_eq!(ctrl.replay.frames()[0].marker, "深呼吸, テスト");

    ctrl.replay.seek(0.2);
    let rep_frame = ctrl.replay.render_frame(&view);
    assert_eq!(rep_frame.session_name, session_name);
    assert!(rep_frame.ch1.as_ref().unwrap().points.len() > 10);
    assert!(rep_frame.nearest_frame.is_some());

    ctrl.engine.shutdown();
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn real_existing_recording_compatibility() {
    let real_recordings = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("..")
        .join("cat_ears_eeg")
        .join("recordings");
    let target = real_recordings.join("session_20261216_064736");
    if !target.is_dir() {
        return;
    }

    let sessions = list_sessions(&real_recordings);
    assert!(
        sessions
            .iter()
            .any(|s| s.session_name == "session_20261216_064736"),
        "expected session_20261216_064736 in list_sessions"
    );

    let meta = read_session_meta(&target);
    assert_eq!(meta.fs, 250);
    assert!(meta.duration_s > 100.0);

    let eeg_path = target.join("eeg.csv");
    let (dur, bins) = read_eeg_overview(&eeg_path, 120).expect("overview read");
    assert!(dur > 100.0);
    assert!(bins.len() > 50);

    let win = read_eeg_window(&eeg_path, 60.0, 5.0, 2.0, 10_000).expect("window read");
    assert!(win.len() > 1000);
    assert!(win.first().unwrap().elapsed_s <= 56.5);
    assert!(win.last().unwrap().elapsed_s >= 62.5);
}

#[test]
fn demo_toggle_cycle_stays_clean() {
    let tmp = unique_temp_dir("demo_cycle");
    let ctrl = BackendController::new(&tmp);
    ctrl.engine.set_demo(true);
    thread::sleep(Duration::from_millis(120));
    assert_eq!(ctrl.engine.status().mode, cat_ears_core::AcquisitionMode::Demo);

    ctrl.engine.set_demo(false);
    thread::sleep(Duration::from_millis(80));
    assert_eq!(ctrl.engine.status().mode, cat_ears_core::AcquisitionMode::Idle);

    // Re-enabling demo or disconnecting must never deadlock or stay stuck.
    ctrl.engine.set_demo(true);
    thread::sleep(Duration::from_millis(120));
    assert_eq!(ctrl.engine.status().mode, cat_ears_core::AcquisitionMode::Demo);
    ctrl.engine.disconnect();
    ctrl.engine.shutdown();
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn recorder_set_output_dir_switches_and_guards_active_session() {
    let dir_a = unique_temp_dir("rec_dir_a");
    let dir_b = unique_temp_dir("rec_dir_b");
    let ctrl = BackendController::new(&dir_a);
    assert_eq!(ctrl.recorder.output_dir(), dir_a);

    // Switching while idle succeeds and creates the directory if needed.
    ctrl.recorder.set_output_dir(&dir_b).expect("switch dir");
    assert_eq!(ctrl.recorder.output_dir(), dir_b);
    assert!(dir_b.is_dir());

    // Switching while recording is rejected.
    ctrl.start_recording().expect("start recording");
    assert!(ctrl.recorder.set_output_dir(&dir_a).is_err());
    ctrl.stop_recording();

    // Switching works again after stopping.
    ctrl.recorder.set_output_dir(&dir_a).expect("switch back");
    assert_eq!(ctrl.recorder.output_dir(), dir_a);

    let _ = fs::remove_dir_all(&dir_a);
    let _ = fs::remove_dir_all(&dir_b);
}
