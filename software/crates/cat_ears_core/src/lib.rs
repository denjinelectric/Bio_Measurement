//! `cat_ears_core` — pure-Rust backend library for the `cat_ears` 2ch EEG system.
//!
//! Designed for direct embedding into native Rust GUIs (`egui`, `iced`, etc.)
//! with zero HTTP server overhead. Provides:
//! - Live serial (XIAO RP2350) & synthetic demo EEG acquisition
//! - Exact DSP (biquad BPF/notch/harmonic, moving average, stats) & Hann FFT + EEG bands
//! - Synchronized session recording (CSV + markers + JPEG frames + streaming video)
//! - Fast binary-search replay controller compatible with `software/cat_ears_eeg/recordings/`
//! - Pure-Rust composite PNG export (live EEG/FFT and high-speed scope)
//! - Embedded RP2350 UF2 firmware validation, 1200 bps BOOTSEL reset, and flashing

pub mod acquisition;
pub mod constants;
pub mod dsp;
pub mod error;
pub mod export_png;
pub mod flasher;
pub mod protocol;
pub mod recorder;
pub mod render_model;
pub mod replay;
pub mod serial_io;

use std::path::Path;

pub use acquisition::{AcquisitionEngine, EngineStatus, SavedCaptureInfo};
pub use constants::{EegBandDef, Rgba, AFE_GAIN, EEG_BANDS, GNDREF_V, QSCALE, VREF};
pub use dsp::{
    build_biquad_chain, compute_eeg_fft, compute_fft_generic, compute_stats, nice_auto_scale,
    Biquad, ChannelDsp, DspConfig, EegBandPowers, EegFftResult, FftResult, FilterMode, NotchFreq,
    SignalStats,
};
pub use error::{CatEarsError, Result};
pub use export_png::{
    export_live_png, export_replay_png, export_scope_png, export_scope_png_with_accent,
};
pub use flasher::{
    find_rp2350_drives, flash_rp2350, inspect_uf2, trigger_bootsel_1200bps, BootselDrive,
    FlashEvent, FlashOptions, FlashOutcome, Uf2Info, EMBEDDED_FIRMWARE_UF2,
};
pub use protocol::{
    adc_volts_to_input_uv, decode_cap_hex_line, parse_data_line, parse_firmware_line,
    q4_to_adc_volts, volts_to_q4, CaptureMeta, CaptureRateKsps, ChannelId, DecimMode,
    DeviceCommand, FirmwareInfo, FirmwareMessage, LedMode, OversampleRate, RawSample, SampleRate,
};
pub use recorder::{
    MarkerEvent, RecordingStatus, SavedFrameInfo, SavedVideoInfo, SessionRecorder, VideoChunkInfo,
};
pub use render_model::{
    compute_fft_y_max, derive_accent_traces, downsample_minmax, AcquisitionMode,
    ChannelRenderData, ChannelView, LiveRenderFrame, OverviewBin, PlotPoint, ReplayEvent,
    ReplayFrameEntry, ReplayRenderFrame, ScopeCaptureResult, ScopeRenderData, Theme, ThemePalette,
    ViewConfig, YScale,
};
pub use replay::{
    list_sessions, read_eeg_overview, read_eeg_window, read_events, read_frames, read_session_meta,
    EegCsvRow, ReplayController, SessionMeta,
};
pub use serial_io::{list_serial_ports, SerialPortInfo};

/// High-level ergonomic facade combining acquisition, recording, replay, and firmware flashing.
///
/// Native GUI frontends (`egui`, `iced`, etc.) typically hold a single `BackendController`
/// instance inside their application state struct.
pub struct BackendController {
    pub recorder: SessionRecorder,
    pub engine: std::sync::Arc<AcquisitionEngine>,
    pub replay: ReplayController,
}

impl BackendController {
    /// Create a new backend controller saving/reading sessions under `recordings_dir`.
    pub fn new(recordings_dir: impl Into<std::path::PathBuf>) -> Self {
        let dir = recordings_dir.into();
        let recorder = SessionRecorder::new(dir);
        let engine = std::sync::Arc::new(AcquisitionEngine::new(recorder.clone()));
        Self {
            recorder,
            engine,
            replay: ReplayController::new(),
        }
    }

    /// List available serial ports (likely XIAO RP2350 ports marked `recommended`).
    pub fn list_ports(&self) -> Vec<SerialPortInfo> {
        list_serial_ports()
    }

    /// List recorded sessions in the configured recordings directory.
    pub fn list_sessions(&self) -> Vec<SessionMeta> {
        list_sessions(&self.recorder.output_dir())
    }

    /// Load a recorded session into the replay controller.
    pub fn load_session(&mut self, session_name: &str) -> Result<()> {
        let dir = self.recorder.output_dir();
        self.replay.load_session(&dir, session_name)
    }

    /// Start synchronized session recording using the engine's current sample rate.
    pub fn start_recording(&self) -> Result<RecordingStatus> {
        let fs = self.engine.status().fs;
        self.recorder.start(fs)
    }

    /// Stop synchronized session recording.
    pub fn stop_recording(&self) -> RecordingStatus {
        self.recorder.stop()
    }

    /// Export a composite live PNG using the engine's current DSP settings.
    pub fn export_live_png(&self, view: &ViewConfig, path: &Path) -> Result<()> {
        let frame = self.engine.live_render_frame(view);
        let dsp = self.engine.dsp_config();
        export_live_png(&frame, view, &dsp, path)
    }

    /// Export the most recent high-speed oscilloscope capture to PNG.
    pub fn export_last_scope_png(
        &self,
        auto_zoom: bool,
        theme: Theme,
        path: &Path,
    ) -> Result<()> {
        self.export_last_scope_png_with_accent(auto_zoom, theme, None, path)
    }

    /// Export the most recent high-speed oscilloscope capture with an optional OS accent color.
    pub fn export_last_scope_png_with_accent(
        &self,
        auto_zoom: bool,
        theme: Theme,
        accent_rgb: Option<[u8; 3]>,
        path: &Path,
    ) -> Result<()> {
        let cap = self
            .engine
            .last_capture()
            .ok_or(CatEarsError::NoCaptureData)?;
        export_scope_png_with_accent(&cap, auto_zoom, theme, accent_rgb, path)
    }

    /// Export a composite replay PNG centered at the current playhead.
    pub fn export_replay_png(&mut self, view: &ViewConfig, path: &Path) -> Result<()> {
        let frame = self.replay.render_frame(view);
        let dsp = self.replay.dsp_config();
        export_replay_png(&frame, view, &dsp, path)
    }

    /// Disconnect any active serial connection so the COM port is unlocked, then flash RP2350.
    pub fn flash_firmware<F>(&self, opts: &FlashOptions, on_event: F) -> Result<FlashOutcome>
    where
        F: FnMut(FlashEvent),
    {
        self.engine.disconnect();
        flash_rp2350(opts, on_event)
    }
}
