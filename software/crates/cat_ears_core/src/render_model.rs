//! GUI-agnostic rendering data models ready for `egui` / `iced` / native canvas drawing.

use serde::{Deserialize, Serialize};

use crate::constants::Rgba;
use crate::dsp::{EegFftResult, FftResult, SignalStats};
use crate::protocol::ChannelId;
use crate::recorder::RecordingStatus;

/// Active visual theme (Dark = night measurement default, Light = print-friendly white).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Theme {
    Light,
    #[default]
    Dark,
}

/// Complete theme color palette matching the borderless Fluent design specification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemePalette {
    pub canvas_bg: Rgba,
    pub export_bg: Rgba,
    pub export_title: Rgba,
    pub export_sub: Rgba,
    pub export_border: Rgba,
    pub grid_minor: Rgba,
    pub grid_center: Rgba,
    pub axis_text: Rgba,
    pub band_label: Rgba,
    pub placeholder: Rgba,
    pub ch1: Rgba,
    pub ch2: Rgba,
    pub scope_fft: Rgba,
    pub scope_peak_dot: Rgba,
    pub scope_peak_text: Rgba,
    pub marker_line: Rgba,
    pub marker_text: Rgba,
    pub overview_shade: Rgba,
    pub cursor: Rgba,
}

impl Theme {
    pub const fn palette(self) -> ThemePalette {
        match self {
            Self::Light => ThemePalette {
                canvas_bg: Rgba::rgb(255, 255, 255),
                export_bg: Rgba::rgb(255, 255, 255),
                export_title: Rgba::rgb(20, 20, 23),
                export_sub: Rgba::rgb(96, 96, 108),
                export_border: Rgba::rgb(216, 216, 224),
                grid_minor: Rgba::rgb(216, 216, 224),
                grid_center: Rgba::rgb(184, 184, 196),
                axis_text: Rgba::rgb(96, 96, 108),
                band_label: Rgba::rgb(96, 96, 108),
                placeholder: Rgba::rgb(120, 120, 134),
                ch1: Rgba::rgb(217, 84, 0),
                ch2: Rgba::rgb(74, 85, 104),
                scope_fft: Rgba::rgb(74, 85, 104),
                scope_peak_dot: Rgba::rgb(217, 84, 0),
                scope_peak_text: Rgba::rgb(20, 20, 23),
                marker_line: Rgba::rgb(217, 84, 0),
                marker_text: Rgba::rgb(217, 84, 0),
                overview_shade: Rgba::new(217, 84, 0, 32),
                cursor: Rgba::rgb(26, 26, 32),
            },
            Self::Dark => ThemePalette {
                canvas_bg: Rgba::rgb(11, 11, 13),
                export_bg: Rgba::rgb(11, 11, 13),
                export_title: Rgba::rgb(230, 230, 234),
                export_sub: Rgba::rgb(142, 142, 152),
                export_border: Rgba::rgb(36, 36, 42),
                grid_minor: Rgba::rgb(36, 36, 42),
                grid_center: Rgba::rgb(50, 50, 58),
                axis_text: Rgba::rgb(142, 142, 152),
                band_label: Rgba::rgb(142, 142, 152),
                placeholder: Rgba::rgb(142, 142, 152),
                ch1: Rgba::rgb(255, 107, 0),
                ch2: Rgba::rgb(223, 180, 140),
                scope_fft: Rgba::rgb(223, 180, 140),
                scope_peak_dot: Rgba::rgb(255, 107, 0),
                scope_peak_text: Rgba::rgb(230, 230, 234),
                marker_line: Rgba::rgb(255, 107, 0),
                marker_text: Rgba::rgb(255, 107, 0),
                overview_shade: Rgba::new(255, 107, 0, 42),
                cursor: Rgba::rgb(240, 240, 244),
            },
        }
    }

    /// Derive a theme palette tinted with an OS system accent color (`[r, g, b]`).
    pub fn palette_with_accent(self, accent: Option<[u8; 3]>) -> ThemePalette {
        let mut pal = self.palette();
        let Some([r, g, b]) = accent else {
            return pal;
        };
        let (ch1, ch2) = derive_accent_traces(self, [r, g, b]);
        let ch1_rgba = Rgba::rgb(ch1[0], ch1[1], ch1[2]);
        let ch2_rgba = Rgba::rgb(ch2[0], ch2[1], ch2[2]);
        pal.ch1 = ch1_rgba;
        pal.ch2 = ch2_rgba;
        pal.scope_fft = ch2_rgba;
        pal.scope_peak_dot = ch1_rgba;
        pal.marker_line = ch1_rgba;
        pal.marker_text = ch1_rgba;
        let alpha = match self {
            Self::Dark => 42,
            Self::Light => 32,
        };
        pal.overview_shade = Rgba::new(ch1[0], ch1[1], ch1[2], alpha);
        pal
    }
}

/// Derive contrast-safe `(ch1, ch2)` RGB trace colors from an OS accent color.
pub fn derive_accent_traces(theme: Theme, accent: [u8; 3]) -> ([u8; 3], [u8; 3]) {
    let blend = |a: [u8; 3], b: [u8; 3], t: f32| -> [u8; 3] {
        [
            (a[0] as f32 * (1.0 - t) + b[0] as f32 * t).round().clamp(0.0, 255.0) as u8,
            (a[1] as f32 * (1.0 - t) + b[1] as f32 * t).round().clamp(0.0, 255.0) as u8,
            (a[2] as f32 * (1.0 - t) + b[2] as f32 * t).round().clamp(0.0, 255.0) as u8,
        ]
    };
    let lum = (0.299 * accent[0] as f32 + 0.587 * accent[1] as f32 + 0.114 * accent[2] as f32)
        / 255.0;
    match theme {
        Theme::Dark => {
            let ch1 = if lum < 0.28 {
                blend(accent, [255, 255, 255], 0.24)
            } else {
                accent
            };
            let ch2 = blend(ch1, [215, 212, 218], 0.52);
            (ch1, ch2)
        }
        Theme::Light => {
            let ch1 = if lum > 0.55 {
                [
                    (accent[0] as f32 * 0.84).round().clamp(0.0, 255.0) as u8,
                    (accent[1] as f32 * 0.84).round().clamp(0.0, 255.0) as u8,
                    (accent[2] as f32 * 0.84).round().clamp(0.0, 255.0) as u8,
                ]
            } else {
                accent
            };
            (ch1, [74, 85, 104])
        }
    }
}

/// Which channels should be rendered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum ChannelView {
    #[default]
    Both,
    Ch1Only,
    Ch2Only,
}

impl ChannelView {
    pub fn show_ch1(self) -> bool {
        self != Self::Ch2Only
    }

    pub fn show_ch2(self) -> bool {
        self != Self::Ch1Only
    }
}

/// Vertical axis scaling mode for waveform plots.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub enum YScale {
    #[default]
    Auto,
    FixedUv(f64),
}

/// Rendering configuration supplied by the frontend on each frame.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ViewConfig {
    pub ch_view: ChannelView,
    pub timebase_sec: f64,
    pub y_scale: YScale,
    pub theme: Theme,
    /// Optional OS system accent color (`[r, g, b]`) applied to exported graph traces.
    #[serde(default)]
    pub accent_rgb: Option<[u8; 3]>,
    /// Optional cap for min-max polyline downsampling (e.g., `Some(pixel_width)`).
    pub max_plot_points: Option<usize>,
}

impl Default for ViewConfig {
    fn default() -> Self {
        Self {
            ch_view: ChannelView::Both,
            timebase_sec: 5.0,
            y_scale: YScale::Auto,
            theme: Theme::Light,
            accent_rgb: None,
            max_plot_points: None,
        }
    }
}

/// 2D plot coordinate in domain units (x = seconds or kHz, y = µV or V or mV).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PlotPoint {
    pub x: f64,
    pub y: f64,
}

/// Min-max envelope downsampling preserving local peaks and troughs for crisp waveform drawing.
pub fn downsample_minmax(xs: &[f64], ys: &[f64], max_bins: usize) -> Vec<PlotPoint> {
    let n = xs.len().min(ys.len());
    if n == 0 {
        return Vec::new();
    }
    if max_bins == 0 || n <= max_bins * 2 {
        return (0..n)
            .map(|i| PlotPoint { x: xs[i], y: ys[i] })
            .collect();
    }

    let mut out = Vec::with_capacity(max_bins * 2);
    for b in 0..max_bins {
        let start = (b * n) / max_bins;
        let end = (((b + 1) * n) / max_bins).min(n);
        if start >= end {
            continue;
        }
        let mut min_i = start;
        let mut max_i = start;
        let mut min_y = ys[start];
        let mut max_y = ys[start];
        for (i, &y) in ys.iter().enumerate().take(end).skip(start + 1) {
            if y < min_y {
                min_y = y;
                min_i = i;
            }
            if y > max_y {
                max_y = y;
                max_i = i;
            }
        }
        if min_i <= max_i {
            out.push(PlotPoint {
                x: xs[min_i],
                y: ys[min_i],
            });
            if max_i != min_i {
                out.push(PlotPoint {
                    x: xs[max_i],
                    y: ys[max_i],
                });
            }
        } else {
            out.push(PlotPoint {
                x: xs[max_i],
                y: ys[max_i],
            });
            out.push(PlotPoint {
                x: xs[min_i],
                y: ys[min_i],
            });
        }
    }
    out
}

/// Complete waveform plot data for a single channel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChannelRenderData {
    pub points: Vec<PlotPoint>,
    pub x_min: f64,
    pub x_max: f64,
    pub y_min: f64,
    pub y_max: f64,
    pub y_ticks: Vec<f64>,
    pub mid_val: f64,
    pub is_raw_mode: bool,
    pub stats: SignalStats,
    pub saturated: bool,
    pub settling: bool,
    pub hold: bool,
}

/// Operating mode of `AcquisitionEngine`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum AcquisitionMode {
    #[default]
    Idle,
    Serial,
    Demo,
}

/// Complete snapshot returned every UI frame for live EEG & FFT rendering.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveRenderFrame {
    pub fs: u16,
    pub sps_actual: f64,
    pub mode: AcquisitionMode,
    pub paused: bool,
    pub last_seq: u32,
    pub last_flags: u8,
    pub ch1: Option<ChannelRenderData>,
    pub ch2: Option<ChannelRenderData>,
    pub fft1: Option<EegFftResult>,
    pub fft2: Option<EegFftResult>,
    pub fft_y_max: f64,
    pub recording: RecordingStatus,
}

/// Compute shared Y-axis ceiling for the 0–60 Hz EEG FFT panel (rounded up to a multiple of 5).
pub fn compute_fft_y_max(
    fft1: Option<&EegFftResult>,
    fft2: Option<&EegFftResult>,
    ch_view: ChannelView,
) -> f64 {
    let mut max_amp = 5.0f64;
    let scan = |fft: &EegFftResult, acc: &mut f64| {
        for k in 1..fft.spectrum.freqs.len() {
            let f = fft.spectrum.freqs[k];
            if (0.5..=60.0).contains(&f) && fft.spectrum.amp[k] > *acc {
                *acc = fft.spectrum.amp[k];
            }
        }
    };
    if ch_view.show_ch1() {
        if let Some(f1) = fft1 {
            scan(f1, &mut max_amp);
        }
    }
    if ch_view.show_ch2() {
        if let Some(f2) = fft2 {
            scan(f2, &mut max_amp);
        }
    }
    ((max_amp * 1.15) / 5.0).ceil() * 5.0
}

/// One-shot high-speed ADC capture result (4096 points).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScopeCaptureResult {
    pub ch: ChannelId,
    pub fs: u32,
    pub n: usize,
    pub h1: bool,
    pub h2: bool,
    pub timestamp: String,
    pub vmin: f64,
    pub vmax: f64,
    pub vpp: f64,
    pub vavg: f64,
    pub vrms: f64,
    pub raw: Vec<u16>,
    pub volts: Vec<f64>,
    pub fft: Option<FftResult>,
}

/// Precomputed high-speed oscilloscope rendering geometry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScopeRenderData {
    pub ch: ChannelId,
    pub wave_points: Vec<PlotPoint>,
    pub wave_x_max_ms: f64,
    pub wave_y_min: f64,
    pub wave_y_max: f64,
    pub fft_points: Vec<PlotPoint>,
    pub fft_x_max_khz: f64,
    pub fft_y_max_mv: f64,
    pub peak_khz: Option<f64>,
    pub peak_mv: Option<f64>,
}

impl ScopeCaptureResult {
    /// Build render-ready waveform and FFT plot data from this capture.
    pub fn build_render_data(&self, auto_zoom: bool) -> ScopeRenderData {
        let mut y_min = 0.0;
        let mut y_max = 3.3;
        if auto_zoom {
            let half_span = ((self.vmax - self.vavg)
                .max(self.vavg - self.vmin)
                * 1.25)
                .max(0.025);
            y_min = (self.vavg - half_span).max(0.0);
            y_max = (self.vavg + half_span).min(3.3);
            if y_max - y_min < 0.04 {
                y_min = (self.vavg - 0.02).max(0.0);
                y_max = (self.vavg + 0.02).min(3.3);
            }
        }

        let total_ms = if self.fs > 0 {
            (self.n as f64 / self.fs as f64) * 1000.0
        } else {
            0.0
        };
        let wave_points: Vec<PlotPoint> = if self.volts.len() > 1 {
            let denom = (self.volts.len() - 1) as f64;
            self.volts
                .iter()
                .enumerate()
                .map(|(i, &v)| PlotPoint {
                    x: (i as f64 / denom) * total_ms,
                    y: v.clamp(y_min, y_max),
                })
                .collect()
        } else {
            Vec::new()
        };

        let nyq_khz = (self.fs as f64 * 0.5) / 1000.0;
        let mut fft_points = Vec::new();
        let mut max_mv = 2.0f64;
        let mut peak_khz = None;
        let mut peak_mv = None;
        if let Some(fft) = &self.fft {
            for k in 1..fft.freqs.len() {
                let mv = fft.amp[k] * 1000.0;
                if mv > max_mv {
                    max_mv = mv;
                }
                fft_points.push(PlotPoint {
                    x: fft.freqs[k] / 1000.0,
                    y: mv,
                });
            }
            if fft.peak_hz > 0.0 {
                peak_khz = Some(fft.peak_hz / 1000.0);
                peak_mv = Some(fft.peak_val * 1000.0);
            }
        }
        let fft_y_max_mv = ((max_mv * 1.15) / 2.0).ceil() * 2.0;

        ScopeRenderData {
            ch: self.ch,
            wave_points,
            wave_x_max_ms: total_ms,
            wave_y_min: y_min,
            wave_y_max: y_max,
            fft_points,
            fft_x_max_khz: nyq_khz,
            fft_y_max_mv,
            peak_khz,
            peak_mv,
        }
    }
}

/// Overview timeline bin sampled across an entire multi-hour recording.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct OverviewBin {
    pub t: f64,
    pub ch1_rms_uv: f64,
    pub ch2_rms_uv: f64,
    pub ch1_dc_v: f64,
    pub ch2_dc_v: f64,
    pub sat: bool,
}

/// Event marker entry loaded from `events.csv`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayEvent {
    pub elapsed_s: f64,
    pub iso_time: String,
    pub seq: u32,
    pub marker: String,
}

/// Synchronized JPEG frame entry loaded from `frames.csv`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayFrameEntry {
    pub frame_idx: u64,
    pub elapsed_s: f64,
    pub iso_time: String,
    pub seq: u32,
    pub filename: String,
    pub filepath: std::path::PathBuf,
    pub marker: String,
}

/// Complete snapshot returned every UI frame for replay rendering.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayRenderFrame {
    pub session_name: String,
    pub playhead_s: f64,
    pub duration_s: f64,
    pub fs: u16,
    pub playing: bool,
    pub speed: f64,
    pub overview: Vec<OverviewBin>,
    pub events: Vec<ReplayEvent>,
    pub ch1: Option<ChannelRenderData>,
    pub ch2: Option<ChannelRenderData>,
    pub fft1: Option<EegFftResult>,
    pub fft2: Option<EegFftResult>,
    pub fft_y_max: f64,
    pub nearest_frame: Option<ReplayFrameEntry>,
}
