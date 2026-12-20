//! Live serial/demo acquisition engine, DSP pipeline, ring buffers, and one-shot capture.

use std::collections::{HashMap, VecDeque};
use std::f64::consts::PI;
use std::fs::{self, File};
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use chrono::Local;
use serde::{Deserialize, Serialize};
use serialport::SerialPort;

use crate::constants::{
    ADC_MAX, AFE_GAIN, CAPTURE_LEN, DEFAULT_BAUD_RATE, DEFAULT_MAX_RING, DEFAULT_SAMPLE_RATE_HZ,
    FLAG_CH1_HOLD, FLAG_CH1_SAT, FLAG_CH1_SETTLE, FLAG_CH2_HOLD, FLAG_CH2_SAT, FLAG_CH2_SETTLE,
    GNDREF_V, SAT_Q4_HIGH, SAT_Q4_LOW, VREF,
};
use crate::dsp::{
    compute_eeg_fft, compute_fft_generic, compute_stats, nice_auto_scale, ChannelDsp, DspConfig,
    EegFftResult,
};
use crate::error::{CatEarsError, Result};
use crate::protocol::{
    adc_volts_to_input_uv, parse_firmware_line, q4_to_adc_volts, volts_to_q4, CaptureMeta,
    CaptureRateKsps, ChannelId, DecimMode, DeviceCommand, FirmwareMessage, LedMode, RawSample,
};
use crate::recorder::{RecordingStatus, SessionRecorder};
use crate::render_model::{
    compute_fft_y_max, downsample_minmax, AcquisitionMode, ChannelRenderData, LiveRenderFrame,
    PlotPoint, ScopeCaptureResult, ViewConfig, YScale,
};

/// Status snapshot matching `/api/status` plus `decim_mode`, `led_mode`, and `paused`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EngineStatus {
    pub mode: AcquisitionMode,
    pub port: String,
    pub fs: u16,
    pub osr: u8,
    pub decim_mode: DecimMode,
    pub led_mode: LedMode,
    pub sps_actual: f64,
    pub auto_settle: bool,
    pub test_mode: bool,
    pub hold_ch1: bool,
    pub hold_ch2: bool,
    pub paused: bool,
    pub firmware_info: String,
    pub last_error: String,
    pub recording: RecordingStatus,
}

/// Information returned when saving the latest high-speed capture to CSV.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedCaptureInfo {
    pub filepath: PathBuf,
    pub filename: String,
    pub samples: usize,
}

/// Lightweight deterministic PRNG (SplitMix64 + Box-Muller) for demo EEG synthesis.
struct FastRng {
    state: u64,
    spare: Option<f64>,
}

impl FastRng {
    fn new(seed: u64) -> Self {
        Self { state: seed, spare: None }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn next_f64_open(&mut self) -> f64 {
        let v = (self.next_u64() >> 11) as f64 / ((1u64 << 53) as f64);
        v.max(1e-12)
    }

    fn gauss(&mut self, mean: f64, std_dev: f64) -> f64 {
        if let Some(s) = self.spare.take() {
            return mean + s * std_dev;
        }
        let u1 = self.next_f64_open();
        let u2 = self.next_f64_open();
        let r = (-2.0 * u1.ln()).sqrt();
        let theta = 2.0 * PI * u2;
        self.spare = Some(r * theta.sin());
        mean + r * theta.cos() * std_dev
    }
}

enum WorkerMsg {
    Connect(Box<dyn SerialPort>),
    Disconnect(Option<Sender<()>>),
    Write(String),
}

struct SharedState {
    mode: AcquisitionMode,
    port_name: String,

    fs: u16,
    osr: u8,
    decim_mode: DecimMode,
    led_mode: LedMode,
    auto_settle: bool,
    test_mode: bool,
    hold_ch1: bool,
    hold_ch2: bool,
    paused: bool,
    firmware_info: String,
    last_error: String,

    sample_timestamps: VecDeque<Instant>,
    sps_actual: f64,

    // Demo synthesis state
    demo_seq: u32,
    demo_settle_ch1_until: Option<Instant>,
    demo_settle_ch2_until: Option<Instant>,
    demo_pink1: f64,
    demo_pink2: f64,

    // Live DSP & ring buffers
    max_ring: usize,
    dsp_cfg: DspConfig,
    dsp1: ChannelDsp,
    dsp2: ChannelDsp,
    raw_v1: VecDeque<f64>,
    raw_v2: VecDeque<f64>,
    filt1: VecDeque<f64>,
    filt2: VecDeque<f64>,
    last_seq: u32,
    last_flags: u8,

    // Cached 10 Hz FFT
    last_fft_at: Option<Instant>,
    fft_dirty: bool,
    fft1: Option<EegFftResult>,
    fft2: Option<EegFftResult>,

    // Latest completed high-speed capture
    last_capture: Option<ScopeCaptureResult>,
}

impl SharedState {
    fn new(max_ring: usize) -> Self {
        let dsp_cfg = DspConfig::default();
        let mut dsp1 = ChannelDsp::new();
        let mut dsp2 = ChannelDsp::new();
        dsp1.configure(DEFAULT_SAMPLE_RATE_HZ as f64, &dsp_cfg);
        dsp2.configure(DEFAULT_SAMPLE_RATE_HZ as f64, &dsp_cfg);
        Self {
            mode: AcquisitionMode::Idle,
            port_name: String::new(),
            fs: DEFAULT_SAMPLE_RATE_HZ,
            osr: 32,
            decim_mode: DecimMode::TwoCh,
            led_mode: LedMode::Off,
            auto_settle: false,
            test_mode: false,
            hold_ch1: false,
            hold_ch2: false,
            paused: false,
            firmware_info: String::new(),
            last_error: String::new(),
            sample_timestamps: VecDeque::with_capacity(600),
            sps_actual: 0.0,
            demo_seq: 0,
            demo_settle_ch1_until: None,
            demo_settle_ch2_until: None,
            demo_pink1: 0.0,
            demo_pink2: 0.0,
            max_ring,
            dsp_cfg,
            dsp1,
            dsp2,
            raw_v1: VecDeque::with_capacity(max_ring),
            raw_v2: VecDeque::with_capacity(max_ring),
            filt1: VecDeque::with_capacity(max_ring),
            filt2: VecDeque::with_capacity(max_ring),
            last_seq: 0,
            last_flags: 0,
            last_fft_at: None,
            fft_dirty: false,
            fft1: None,
            fft2: None,
            last_capture: None,
        }
    }

    fn reset_dsp_and_buffers(&mut self) {
        self.dsp1.configure(self.fs as f64, &self.dsp_cfg);
        self.dsp2.configure(self.fs as f64, &self.dsp_cfg);
        self.raw_v1.clear();
        self.raw_v2.clear();
        self.filt1.clear();
        self.filt2.clear();
        self.fft1 = None;
        self.fft2 = None;
        self.fft_dirty = true;
        self.last_fft_at = None;
    }

    fn record_sps(&mut self, count: usize, now: Instant) {
        for _ in 0..count {
            if self.sample_timestamps.len() >= 600 {
                self.sample_timestamps.pop_front();
            }
            self.sample_timestamps.push_back(now);
        }
        if self.sample_timestamps.len() >= 10 {
            if let (Some(first), Some(last)) = (
                self.sample_timestamps.front(),
                self.sample_timestamps.back(),
            ) {
                let dt = last.duration_since(*first).as_secs_f64();
                if dt > 0.05 {
                    self.sps_actual = (self.sample_timestamps.len() - 1) as f64 / dt;
                }
            }
        }
    }

    fn push_samples(&mut self, samples: &[RawSample]) {
        if self.paused || samples.is_empty() {
            return;
        }
        let raw_mode = self.dsp_cfg.filter_mode.is_raw();
        let invert = self.dsp_cfg.invert_polarity;

        for s in samples {
            self.last_seq = s.seq;
            self.last_flags = s.flags;
            let v1 = q4_to_adc_volts(s.ch1_q4);
            let v2 = q4_to_adc_volts(s.ch2_q4);
            self.raw_v1.push_back(v1);
            self.raw_v2.push_back(v2);

            if raw_mode {
                self.filt1.push_back(v1);
                self.filt2.push_back(v2);
            } else {
                let uv1 = adc_volts_to_input_uv(v1, invert);
                let uv2 = adc_volts_to_input_uv(v2, invert);
                let f1 = self.dsp1.process(uv1);
                let f2 = self.dsp2.process(uv2);
                self.filt1.push_back(f1);
                self.filt2.push_back(f2);
            }
        }

        while self.raw_v1.len() > self.max_ring {
            self.raw_v1.pop_front();
            self.raw_v2.pop_front();
            self.filt1.pop_front();
            self.filt2.pop_front();
        }
        self.fft_dirty = true;
    }

    fn apply_firmware_message(&mut self, msg: &FirmwareMessage) {
        match msg {
            FirmwareMessage::Info(info) => {
                self.firmware_info = info.raw.clone();
                if let Some(fs) = info.fs {
                    if fs != self.fs && fs > 0 {
                        self.fs = fs;
                        self.reset_dsp_and_buffers();
                    }
                }
                if let Some(osr) = info.osr {
                    self.osr = osr;
                }
                if let Some(auto) = info.auto_settle {
                    self.auto_settle = auto;
                }
                if let Some(test) = info.test_mode {
                    self.test_mode = test;
                }
                if let Some(h1) = info.hold_ch1 {
                    self.hold_ch1 = h1;
                }
                if let Some(h2) = info.hold_ch2 {
                    self.hold_ch2 = h2;
                }
                if let Some(led) = info.led_mode {
                    self.led_mode = led;
                }
                if let Some(dm) = info.decim_mode {
                    self.decim_mode = dm;
                }
            }
            FirmwareMessage::AckRate(fs) => {
                if *fs != self.fs && *fs > 0 {
                    self.fs = *fs;
                    self.reset_dsp_and_buffers();
                }
            }
            FirmwareMessage::AckOsr(osr) => self.osr = *osr,
            FirmwareMessage::AckAuto(v) => self.auto_settle = *v,
            FirmwareMessage::AckTest(v) => self.test_mode = *v,
            FirmwareMessage::AckHoldBoth(v) => {
                self.hold_ch1 = *v;
                self.hold_ch2 = *v;
            }
            FirmwareMessage::AckHoldCh1(v) => self.hold_ch1 = *v,
            FirmwareMessage::AckHoldCh2(v) => self.hold_ch2 = *v,
            FirmwareMessage::AckDecim(dm) => self.decim_mode = *dm,
            FirmwareMessage::AckLed(lm) => self.led_mode = *lm,
            _ => {}
        }
    }

    fn disconnect_locked(&mut self) {
        if self.mode == AcquisitionMode::Serial {
            self.mode = AcquisitionMode::Idle;
        }
        self.port_name.clear();
        self.sample_timestamps.clear();
        self.sps_actual = 0.0;
    }
}

struct CaptureSync {
    in_progress: bool,
    active: bool,
    done: bool,
    meta: CaptureMeta,
    raw: Vec<u16>,
}

impl CaptureSync {
    fn new() -> Self {
        Self {
            in_progress: false,
            active: false,
            done: false,
            meta: CaptureMeta::default(),
            raw: Vec::new(),
        }
    }
}

fn summarize_capture(
    ch: ChannelId,
    fs: u32,
    raw: Vec<u16>,
    h1: bool,
    h2: bool,
) -> ScopeCaptureResult {
    let volts: Vec<f64> = raw
        .iter()
        .map(|&r| (((r as f64 * VREF) / ADC_MAX) * 100_000.0).round() / 100_000.0)
        .collect();
    let n = volts.len();
    let (vmin, vmax, vpp, vavg, vrms) = if n > 0 {
        let mut min = f64::INFINITY;
        let mut max = f64::NEG_INFINITY;
        let mut sum = 0.0;
        for &v in &volts {
            if v < min {
                min = v;
            }
            if v > max {
                max = v;
            }
            sum += v;
        }
        let avg = sum / n as f64;
        let sq = volts.iter().map(|&v| (v - avg).powi(2)).sum::<f64>();
        let rms = (sq / n as f64).sqrt();
        (min, max, max - min, avg, rms)
    } else {
        (0.0, 0.0, 0.0, 0.0, 0.0)
    };
    let fft = if n >= 4096 {
        compute_fft_generic(&volts, fs as f64, 4096, 10.0, fs as f64 * 0.5)
    } else {
        None
    };

    ScopeCaptureResult {
        ch,
        fs,
        n,
        h1,
        h2,
        timestamp: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        vmin: (vmin * 10_000.0).round() / 10_000.0,
        vmax: (vmax * 10_000.0).round() / 10_000.0,
        vpp: (vpp * 10_000.0).round() / 10_000.0,
        vavg: (vavg * 10_000.0).round() / 10_000.0,
        vrms: (vrms * 10_000.0).round() / 10_000.0,
        raw,
        volts,
        fft,
    }
}

/// Real-time 2ch acquisition engine managing Serial/Demo input, DSP, FFT, and high-speed capture.
pub struct AcquisitionEngine {
    shared: Arc<Mutex<SharedState>>,
    capture: Arc<(Mutex<CaptureSync>, Condvar)>,
    recorder: SessionRecorder,
    stop_flag: Arc<AtomicBool>,
    worker_tx: Mutex<Sender<WorkerMsg>>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl AcquisitionEngine {
    /// Create and start a new acquisition engine connected to `recorder`.
    pub fn new(recorder: SessionRecorder) -> Self {
        let shared = Arc::new(Mutex::new(SharedState::new(DEFAULT_MAX_RING)));
        let capture = Arc::new((Mutex::new(CaptureSync::new()), Condvar::new()));
        let stop_flag = Arc::new(AtomicBool::new(false));
        let (worker_tx, worker_rx) = mpsc::channel();

        let worker_shared = Arc::clone(&shared);
        let worker_capture = Arc::clone(&capture);
        let worker_recorder = recorder.clone();
        let worker_stop = Arc::clone(&stop_flag);

        let worker = thread::Builder::new()
            .name("cat_ears_acq".to_string())
            .spawn(move || {
                acq_worker_loop(
                    worker_shared,
                    worker_capture,
                    worker_recorder,
                    worker_stop,
                    worker_rx,
                );
            })
            .expect("failed to spawn acquisition thread");

        Self {
            shared,
            capture,
            recorder,
            stop_flag,
            worker_tx: Mutex::new(worker_tx),
            worker: Mutex::new(Some(worker)),
        }
    }

    /// Connect to a XIAO RP2350 serial port at 115200 baud and request `#INFO`.
    pub fn connect_serial(&self, port: &str) -> Result<String> {
        let clean = port.trim();
        if clean.is_empty() {
            return Err(CatEarsError::Other("COMポートが指定されていません".to_string()));
        }
        self.disconnect();

        let mut conn = match serialport::new(clean, DEFAULT_BAUD_RATE)
            .timeout(Duration::from_millis(15))
            .open()
        {
            Ok(c) => c,
            Err(err) => {
                let mut g = self.shared.lock().unwrap();
                g.mode = AcquisitionMode::Idle;
                g.port_name.clear();
                g.last_error = err.to_string();
                return Err(CatEarsError::Serial(err));
            }
        };

        // RP2350 / TinyUSB CDC on Windows needs a clean DTR rising edge on reopen
        // so the firmware resumes streaming without unplugging USB-C.
        let _ = conn.write_data_terminal_ready(false);
        let _ = conn.write_request_to_send(false);
        thread::sleep(Duration::from_millis(30));
        let _ = conn.write_data_terminal_ready(true);
        let _ = conn.write_request_to_send(true);
        thread::sleep(Duration::from_millis(30));
        let _ = conn.clear(serialport::ClearBuffer::All);
        // Do NOT call conn.flush(): Windows FlushFileBuffers can stall/fail on usbser.sys.
        let _ = conn.write_all(b"I\n");

        {
            let mut g = self.shared.lock().unwrap();
            g.mode = AcquisitionMode::Serial;
            g.port_name = clean.to_string();
            g.last_error.clear();
            g.firmware_info.clear();
            g.sample_timestamps.clear();
            g.sps_actual = 0.0;
            g.reset_dsp_and_buffers();
        }
        let _ = self.worker_tx.lock().unwrap().send(WorkerMsg::Connect(conn));
        Ok(format!("{clean} に接続しました"))
    }

    /// Disconnect from any active serial port and wait briefly for the handle to close.
    pub fn disconnect(&self) {
        let (done_tx, done_rx) = mpsc::channel();
        let sent = self
            .worker_tx
            .lock()
            .unwrap()
            .send(WorkerMsg::Disconnect(Some(done_tx)))
            .is_ok();
        if sent {
            let _ = done_rx.recv_timeout(Duration::from_millis(300));
        }
        {
            let mut g = self.shared.lock().unwrap();
            g.disconnect_locked();
        }
        let (lock, cvar) = &*self.capture;
        let mut cap = lock.lock().unwrap();
        cap.active = false;
        if cap.in_progress {
            cap.done = true;
            cvar.notify_all();
        }
    }

    /// Enable or disable the built-in synthetic EEG demo signal generator.
    pub fn set_demo(&self, enabled: bool) {
        if enabled {
            self.disconnect();
            let mut g = self.shared.lock().unwrap();
            g.mode = AcquisitionMode::Demo;
            g.port_name = "DEMO".to_string();
            g.last_error.clear();
            g.demo_seq = 0;
            g.sample_timestamps.clear();
            g.sps_actual = 0.0;
            g.reset_dsp_and_buffers();
        } else {
            let mut g = self.shared.lock().unwrap();
            if g.mode == AcquisitionMode::Demo {
                g.mode = AcquisitionMode::Idle;
                g.port_name.clear();
                g.sample_timestamps.clear();
                g.sps_actual = 0.0;
            }
        }
    }

    /// Pause or resume live waveform buffer updates (equivalent to Space bar in web UI).
    pub fn set_paused(&self, paused: bool) {
        self.shared.lock().unwrap().paused = paused;
    }

    pub fn is_paused(&self) -> bool {
        self.shared.lock().unwrap().paused
    }

    /// Update the live DSP configuration; resets filters and ring buffers cleanly.
    pub fn set_dsp_config(&self, cfg: DspConfig) {
        let mut g = self.shared.lock().unwrap();
        if g.dsp_cfg != cfg {
            g.dsp_cfg = cfg;
            g.reset_dsp_and_buffers();
        }
    }

    pub fn dsp_config(&self) -> DspConfig {
        self.shared.lock().unwrap().dsp_cfg
    }

    /// Send a strongly typed command to the connected device (or simulate it in Demo mode).
    pub fn send_command(&self, cmd: DeviceCommand) -> Result<String> {
        let wire = cmd.to_wire();
        let mut g = self.shared.lock().unwrap();
        match g.mode {
            AcquisitionMode::Demo => {
                let now = Instant::now();
                let until = now + Duration::from_millis(500);
                match cmd {
                    DeviceCommand::SettleBoth => {
                        g.demo_settle_ch1_until = Some(until);
                        g.demo_settle_ch2_until = Some(until);
                    }
                    DeviceCommand::SettleCh1 => g.demo_settle_ch1_until = Some(until),
                    DeviceCommand::SettleCh2 => g.demo_settle_ch2_until = Some(until),
                    DeviceCommand::AutoSettle(v) => g.auto_settle = v,
                    DeviceCommand::SampleRate(r) => {
                        g.fs = r.as_hz();
                        g.reset_dsp_and_buffers();
                    }
                    DeviceCommand::Oversample(o) => g.osr = o.as_u8(),
                    DeviceCommand::DecimMode(dm) => g.decim_mode = dm,
                    DeviceCommand::LedMode(lm) => g.led_mode = lm,
                    DeviceCommand::McuTest(v) => g.test_mode = v,
                    DeviceCommand::HoldBoth(v) => {
                        g.hold_ch1 = v;
                        g.hold_ch2 = v;
                    }
                    DeviceCommand::HoldCh1(v) => g.hold_ch1 = v,
                    DeviceCommand::HoldCh2(v) => g.hold_ch2 = v,
                    _ => {}
                }
                Ok(format!("Demoモードで {wire} を適用しました"))
            }
            AcquisitionMode::Serial => {
                drop(g);
                let _ = self
                    .worker_tx
                    .lock()
                    .unwrap()
                    .send(WorkerMsg::Write(wire.clone()));
                Ok(format!("コマンド {wire} を送信しました"))
            }
            AcquisitionMode::Idle => Err(CatEarsError::NotConnected),
        }
    }

    /// Send a raw ASCII command string after validating it against `DeviceCommand`.
    pub fn send_wire_command(&self, cmd: &str) -> Result<String> {
        let parsed = DeviceCommand::parse_wire(cmd)?;
        self.send_command(parsed)
    }

    /// Trigger a 4096-sample high-speed one-shot ADC capture.
    pub fn trigger_capture(
        &self,
        ch: ChannelId,
        ksps: CaptureRateKsps,
    ) -> Result<ScopeCaptureResult> {
        let (mode, h1, h2) = {
            let g = self.shared.lock().unwrap();
            (g.mode, g.hold_ch1, g.hold_ch2)
        };

        if mode == AcquisitionMode::Demo {
            let actual_fs = ksps.as_u32() * 1000;
            let osc_hz = if ksps == CaptureRateKsps::Ksps20 {
                3200.0
            } else {
                18_500.0
            };
            let mut rng = FastRng::new(0xCA7E_A250_2026_1220);
            let mut raw = Vec::with_capacity(CAPTURE_LEN);
            for i in 0..CAPTURE_LEN {
                let t = i as f64 / actual_fs as f64;
                let v = GNDREF_V
                    + 0.125 * (2.0 * PI * osc_hz * t).sin()
                    + 0.040 * (2.0 * PI * 1000.0 * t + 0.5).sin()
                    + rng.gauss(0.0, 0.008);
                let code = ((v / VREF) * ADC_MAX).round().clamp(0.0, 4095.0) as u16;
                raw.push(code);
            }
            let cap = summarize_capture(ch, actual_fs, raw, h1, h2);
            self.shared.lock().unwrap().last_capture = Some(cap.clone());
            return Ok(cap);
        }

        if mode != AcquisitionMode::Serial {
            return Err(CatEarsError::NotConnected);
        }

        let (lock, cvar) = &*self.capture;
        {
            let mut cap = lock.lock().unwrap();
            if cap.in_progress {
                return Err(CatEarsError::CaptureInProgress);
            }
            cap.in_progress = true;
            cap.active = false;
            cap.done = false;
            cap.meta = CaptureMeta::default();
            cap.raw.clear();
        }

        let wire = DeviceCommand::Capture { ch, ksps }.to_wire();
        let _ = self.worker_tx.lock().unwrap().send(WorkerMsg::Write(wire));

        let result = {
            let cap_guard = lock.lock().unwrap();
            let (mut cap_guard, wait_res) = cvar
                .wait_timeout_while(cap_guard, Duration::from_secs(5), |c| !c.done)
                .unwrap();
            let timed_out = wait_res.timed_out() && !cap_guard.done;
            let raw = std::mem::take(&mut cap_guard.raw);
            let meta = std::mem::take(&mut cap_guard.meta);
            cap_guard.in_progress = false;
            cap_guard.active = false;
            cap_guard.done = false;

            if timed_out {
                Err(CatEarsError::CaptureTimeout)
            } else if raw.is_empty() {
                Err(CatEarsError::NoCaptureData)
            } else {
                let res_ch = meta.ch.map(ChannelId::from_u8).unwrap_or(ch);
                let res_fs = meta.fs.unwrap_or(ksps.as_u32() * 1000);
                Ok(summarize_capture(res_ch, res_fs, raw, meta.h1, meta.h2))
            }
        };

        if let Ok(ref cap) = result {
            self.shared.lock().unwrap().last_capture = Some(cap.clone());
        }
        result
    }

    pub fn last_capture(&self) -> Option<ScopeCaptureResult> {
        self.shared.lock().unwrap().last_capture.clone()
    }

    /// Save the most recent high-speed capture to CSV (defaults to `recorder.output_dir()`).
    pub fn save_last_capture(&self, target_dir: Option<&Path>) -> Result<SavedCaptureInfo> {
        let cap = self
            .last_capture()
            .ok_or(CatEarsError::NoCaptureData)?;
        let dir = target_dir
            .map(PathBuf::from)
            .unwrap_or_else(|| self.recorder.output_dir());
        fs::create_dir_all(&dir)?;

        let stamp = Local::now().format("%Y%m%d_%H%M%S").to_string();
        let ksps = ((cap.fs as f64) / 1000.0).round().max(1.0) as u32;
        let filename = format!("cat_ears_capture_CH{}_{}kSPS_{stamp}.csv", cap.ch.as_u8(), ksps);
        let filepath = dir.join(&filename);

        let mut writer = csv::Writer::from_writer(BufWriter::new(File::create(&filepath)?));
        writer.write_record(["sample_idx", "time_us", "raw_12bit", "adc_v"])?;
        let fs_hz = cap.fs as f64;
        for (idx, (&raw_val, &volt_val)) in cap.raw.iter().zip(cap.volts.iter()).enumerate() {
            let time_us = (idx as f64 * 1e6) / fs_hz;
            writer.write_record([
                &idx.to_string(),
                &format!("{time_us:.3}"),
                &raw_val.to_string(),
                &format!("{volt_val:.5}"),
            ])?;
        }
        writer.flush()?;

        Ok(SavedCaptureInfo {
            filepath,
            filename,
            samples: cap.n,
        })
    }

    /// Get a status snapshot of the acquisition engine and recorder.
    pub fn status(&self) -> EngineStatus {
        let g = self.shared.lock().unwrap();
        EngineStatus {
            mode: g.mode,
            port: g.port_name.clone(),
            fs: g.fs,
            osr: g.osr,
            decim_mode: g.decim_mode,
            led_mode: g.led_mode,
            sps_actual: (g.sps_actual * 10.0).round() / 10.0,
            auto_settle: g.auto_settle,
            test_mode: g.test_mode,
            hold_ch1: g.hold_ch1,
            hold_ch2: g.hold_ch2,
            paused: g.paused,
            firmware_info: g.firmware_info.clone(),
            last_error: g.last_error.clone(),
            recording: self.recorder.status(),
        }
    }

    /// Produce a complete render-ready snapshot for a 60 fps native GUI frame.
    ///
    /// FFT computation is throttled internally to at most 10 Hz (`100 ms`).
    pub fn live_render_frame(&self, view: &ViewConfig) -> LiveRenderFrame {
        let mut g = self.shared.lock().unwrap();
        let fs = g.fs;
        let is_raw = g.dsp_cfg.filter_mode.is_raw();
        let timebase = view.timebase_sec.max(0.5);
        let n_show = ((fs as f64 * timebase).floor() as usize).max(10);

        let build_ch = |filt: &VecDeque<f64>,
                        raw_v: &VecDeque<f64>,
                        flags: u8,
                        is_ch2: bool|
         -> ChannelRenderData {
            let start = filt.len().saturating_sub(n_show);
            let slice_y: Vec<f64> = filt.iter().skip(start).copied().collect();
            let raw_start = raw_v.len().saturating_sub(n_show);
            let slice_r: Vec<f64> = raw_v.iter().skip(raw_start).copied().collect();
            let stats = compute_stats(&slice_y, &slice_r);

            let (y_min, y_max, mid_val, y_ticks) = if is_raw {
                (0.0, 3.3, 1.65, vec![0.0, 0.825, 1.65, 2.475, 3.3])
            } else {
                let span = match view.y_scale {
                    YScale::Auto => nice_auto_scale(stats.max_abs),
                    YScale::FixedUv(v) => v.max(1.0),
                };
                (-span, span, 0.0, vec![-span, -span * 0.5, 0.0, span * 0.5, span])
            };

            let offset = n_show.saturating_sub(slice_y.len());
            let denom = (n_show.saturating_sub(1)).max(1) as f64;
            let xs: Vec<f64> = (0..slice_y.len())
                .map(|i| -timebase + (((offset + i) as f64) / denom) * timebase)
                .collect();

            let points = match view.max_plot_points {
                Some(max_pts) if max_pts > 0 => downsample_minmax(&xs, &slice_y, max_pts),
                _ => xs
                    .iter()
                    .zip(slice_y.iter())
                    .map(|(&x, &y)| PlotPoint { x, y })
                    .collect(),
            };

            let (settle_bit, sat_bit, hold_bit) = if is_ch2 {
                (FLAG_CH2_SETTLE, FLAG_CH2_SAT, FLAG_CH2_HOLD)
            } else {
                (FLAG_CH1_SETTLE, FLAG_CH1_SAT, FLAG_CH1_HOLD)
            };
            ChannelRenderData {
                points,
                x_min: -timebase,
                x_max: 0.0,
                y_min,
                y_max,
                y_ticks,
                mid_val,
                is_raw_mode: is_raw,
                stats,
                saturated: (flags & sat_bit) != 0,
                settling: (flags & settle_bit) != 0,
                hold: (flags & hold_bit) != 0,
            }
        };

        let ch1 = view
            .ch_view
            .show_ch1()
            .then(|| build_ch(&g.filt1, &g.raw_v1, g.last_flags, false));
        let ch2 = view
            .ch_view
            .show_ch2()
            .then(|| build_ch(&g.filt2, &g.raw_v2, g.last_flags, true));

        let should_recompute_fft = !is_raw
            && g.fft_dirty
            && g.last_fft_at
                .map(|t| t.elapsed() >= Duration::from_millis(100))
                .unwrap_or(true);
        if should_recompute_fft {
            let s1: Vec<f64> = g.filt1.iter().copied().collect();
            let s2: Vec<f64> = g.filt2.iter().copied().collect();
            g.fft1 = compute_eeg_fft(&s1, fs as f64);
            g.fft2 = compute_eeg_fft(&s2, fs as f64);
            g.last_fft_at = Some(Instant::now());
            g.fft_dirty = false;
        }
        let fft1 = if is_raw { None } else { g.fft1.clone() };
        let fft2 = if is_raw { None } else { g.fft2.clone() };
        let fft_y_max = compute_fft_y_max(fft1.as_ref(), fft2.as_ref(), view.ch_view);

        LiveRenderFrame {
            fs,
            sps_actual: (g.sps_actual * 10.0).round() / 10.0,
            mode: g.mode,
            paused: g.paused,
            last_seq: g.last_seq,
            last_flags: g.last_flags,
            ch1,
            ch2,
            fft1,
            fft2,
            fft_y_max,
            recording: self.recorder.status(),
        }
    }

    /// Gracefully stop the acquisition worker thread and close any active recording.
    pub fn shutdown(&self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        self.disconnect();
        self.recorder.stop();
        if let Some(handle) = self.worker.lock().unwrap().take() {
            let _ = handle.join();
        }
    }
}

impl Drop for AcquisitionEngine {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn acq_worker_loop(
    shared: Arc<Mutex<SharedState>>,
    capture: Arc<(Mutex<CaptureSync>, Condvar)>,
    recorder: SessionRecorder,
    stop_flag: Arc<AtomicBool>,
    worker_rx: Receiver<WorkerMsg>,
) {
    let mut rng = FastRng::new(0x1234_5678_9ABC_DEF0);
    let mut serial_conn: Option<Box<dyn SerialPort>> = None;
    let mut pending_writes = VecDeque::<String>::new();
    let mut rx_buf = Vec::<u8>::with_capacity(8192);
    let mut read_tmp = [0u8; 4096];
    let mut serial_batch = Vec::<RawSample>::with_capacity(32);
    let mut last_serial_flush = Instant::now();

    let mut next_demo_t = Instant::now();
    let mut demo_batch = Vec::<RawSample>::with_capacity(32);
    let mut last_demo_flush = Instant::now();

    // Retain any future-proof key-value diagnostics map if needed locally.
    let _extra: HashMap<&'static str, ()> = HashMap::new();

    while !stop_flag.load(Ordering::Relaxed) {
        // Drain control messages completely outside any shared lock.
        while let Ok(msg) = worker_rx.try_recv() {
            match msg {
                WorkerMsg::Connect(conn) => {
                    serial_conn = Some(conn);
                    pending_writes.clear();
                    rx_buf.clear();
                    serial_batch.clear();
                    last_serial_flush = Instant::now();
                }
                WorkerMsg::Disconnect(reply) => {
                    serial_conn = None;
                    pending_writes.clear();
                    rx_buf.clear();
                    serial_batch.clear();
                    if let Some(tx) = reply {
                        let _ = tx.send(());
                    }
                }
                WorkerMsg::Write(cmd) => {
                    pending_writes.push_back(cmd);
                }
            }
        }

        let (mode, fs) = {
            let g = shared.lock().unwrap();
            (g.mode, g.fs)
        };

        if mode == AcquisitionMode::Serial {
            if let Some(conn) = serial_conn.as_mut() {
                // Perform all serial writes WITHOUT holding `shared` lock or calling FlushFileBuffers.
                let mut write_err = None;
                while let Some(cmd) = pending_writes.pop_front() {
                    if let Err(err) = conn.write_all(format!("{cmd}\n").as_bytes()) {
                        write_err = Some(err.to_string());
                        break;
                    }
                }
                if let Some(e) = write_err {
                    serial_conn = None;
                    pending_writes.clear();
                    rx_buf.clear();
                    serial_batch.clear();
                    {
                        let mut g = shared.lock().unwrap();
                        g.last_error = format!("シリアル送信エラー: {e}");
                        g.disconnect_locked();
                    }
                    let (lock, cvar) = &*capture;
                    let mut cap = lock.lock().unwrap();
                    if cap.in_progress {
                        cap.active = false;
                        cap.done = true;
                        cvar.notify_all();
                    }
                    thread::sleep(Duration::from_millis(10));
                    continue;
                }

                // Perform blocking serial read WITHOUT holding `shared` lock.
                match conn.read(&mut read_tmp) {
                    Ok(n) => {
                        if n > 0 {
                            rx_buf.extend_from_slice(&read_tmp[..n]);
                            while let Some(pos) = rx_buf.iter().position(|&b| b == b'\n') {
                                let line_bytes: Vec<u8> = rx_buf.drain(..=pos).collect();
                                let line = String::from_utf8_lossy(&line_bytes);
                                if let Some(msg) = parse_firmware_line(&line) {
                                    match msg {
                                        FirmwareMessage::Data(sample) => serial_batch.push(sample),
                                        FirmwareMessage::CapBegin(meta) => {
                                            let (lock, _) = &*capture;
                                            let mut cap = lock.lock().unwrap();
                                            cap.active = true;
                                            cap.meta = meta;
                                            cap.raw.clear();
                                        }
                                        FirmwareMessage::CapData(samples) => {
                                            let (lock, _) = &*capture;
                                            let mut cap = lock.lock().unwrap();
                                            if cap.active {
                                                cap.raw.extend(samples);
                                            }
                                        }
                                        FirmwareMessage::CapEnd => {
                                            let (lock, cvar) = &*capture;
                                            let mut cap = lock.lock().unwrap();
                                            cap.active = false;
                                            cap.done = true;
                                            cvar.notify_all();
                                        }
                                        other => {
                                            shared.lock().unwrap().apply_firmware_message(&other);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::TimedOut => {}
                    Err(err) => {
                        serial_conn = None;
                        pending_writes.clear();
                        rx_buf.clear();
                        serial_batch.clear();
                        {
                            let mut g = shared.lock().unwrap();
                            g.last_error = format!("USB切断または読み取りエラー: {err}");
                            g.disconnect_locked();
                        }
                        let (lock, cvar) = &*capture;
                        let mut cap = lock.lock().unwrap();
                        if cap.in_progress {
                            cap.active = false;
                            cap.done = true;
                            cvar.notify_all();
                        }
                        continue;
                    }
                }
            } else {
                thread::sleep(Duration::from_millis(10));
                continue;
            }

            let now = Instant::now();
            if !serial_batch.is_empty()
                && (now.duration_since(last_serial_flush) >= Duration::from_millis(10)
                    || serial_batch.len() >= 16)
            {
                recorder.write_samples(&serial_batch);
                {
                    let mut g = shared.lock().unwrap();
                    g.record_sps(serial_batch.len(), now);
                    g.push_samples(&serial_batch);
                }
                serial_batch.clear();
                last_serial_flush = now;
            }
            next_demo_t = now;
            continue;
        }

        if mode == AcquisitionMode::Demo {
            let now = Instant::now();
            let period = Duration::from_secs_f64(1.0 / fs.max(1) as f64);
            if now > next_demo_t + Duration::from_millis(250) {
                next_demo_t = now;
            }

            {
                let mut g = shared.lock().unwrap();
                while next_demo_t <= now {
                    let seq = g.demo_seq;
                    g.demo_seq = g.demo_seq.wrapping_add(1);
                    let settling1 = g
                        .demo_settle_ch1_until
                        .map(|u| now < u)
                        .unwrap_or(false);
                    let settling2 = g
                        .demo_settle_ch2_until
                        .map(|u| now < u)
                        .unwrap_or(false);
                    let hold1 = g.hold_ch1;
                    let hold2 = g.hold_ch2;
                    let cur_fs = g.fs as f64;
                    let t = seq as f64 / cur_fs;

                    let alpha_env = 0.65 + 0.35 * (2.0 * PI * 0.08 * t).sin();
                    g.demo_pink1 = 0.96 * g.demo_pink1 + rng.gauss(0.0, 1.4);
                    g.demo_pink2 = 0.96 * g.demo_pink2 + rng.gauss(0.0, 1.4);

                    let blink_phase = (t + 2.0) % 7.0;
                    let blink_uv =
                        95.0 * (-((blink_phase - 0.35).powi(2)) / (2.0 * 0.065 * 0.065)).exp();

                    let ch1_uv = 17.5 * alpha_env * (2.0 * PI * 10.0 * t).sin()
                        + 5.5 * (2.0 * PI * 6.0 * t + 0.4).sin()
                        + 12.5 * (2.0 * PI * 50.0 * t).sin()
                        + g.demo_pink1
                        + blink_uv;
                    let ch2_uv = 14.0 * alpha_env * (2.0 * PI * 11.0 * t + 0.6).sin()
                        + 6.5 * (2.0 * PI * 20.0 * t + 1.1).sin()
                        + 11.0 * (2.0 * PI * 50.0 * t + 0.2).sin()
                        + g.demo_pink2
                        + 0.4 * blink_uv;

                    let mut v1 = GNDREF_V - (ch1_uv * 1e-6) * AFE_GAIN;
                    let mut v2 = GNDREF_V - (ch2_uv * 1e-6) * AFE_GAIN;
                    let mut flags = 0u8;
                    if hold1 || settling1 {
                        flags |= FLAG_CH1_SETTLE;
                        v1 = GNDREF_V + (v1 - GNDREF_V) * 0.05;
                    }
                    if hold2 || settling2 {
                        flags |= FLAG_CH2_SETTLE;
                        v2 = GNDREF_V + (v2 - GNDREF_V) * 0.05;
                    }
                    if hold1 {
                        flags |= FLAG_CH1_HOLD;
                    }
                    if hold2 {
                        flags |= FLAG_CH2_HOLD;
                    }
                    let q1 = volts_to_q4(v1);
                    let q2 = volts_to_q4(v2);
                    if !(SAT_Q4_LOW..=SAT_Q4_HIGH).contains(&q1) {
                        flags |= FLAG_CH1_SAT;
                    }
                    if !(SAT_Q4_LOW..=SAT_Q4_HIGH).contains(&q2) {
                        flags |= FLAG_CH2_SAT;
                    }

                    demo_batch.push(RawSample {
                        seq,
                        ch1_q4: q1,
                        ch2_q4: q2,
                        flags,
                    });
                    next_demo_t += period;
                }
            }

            if !demo_batch.is_empty()
                && (now.duration_since(last_demo_flush) >= Duration::from_millis(10)
                    || demo_batch.len() >= 16)
            {
                recorder.write_samples(&demo_batch);
                {
                    let mut g = shared.lock().unwrap();
                    g.record_sps(demo_batch.len(), now);
                    g.push_samples(&demo_batch);
                }
                demo_batch.clear();
                last_demo_flush = now;
            }
            thread::sleep(Duration::from_millis(4));
            continue;
        }

        thread::sleep(Duration::from_millis(30));
        next_demo_t = Instant::now();
    }
}
