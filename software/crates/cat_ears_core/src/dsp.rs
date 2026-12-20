//! Digital signal processing (biquad filters, moving average, stats, and FFT).
//!
//! Coefficients and scaling match `software/cat_ears_eeg/viewer/static/app.js`
//! and `replay.js` for exact numerical parity.

use std::f64::consts::PI;

use rustfft::num_complex::Complex64;
use rustfft::FftPlanner;
use serde::{Deserialize, Serialize};

use crate::constants::EEG_BANDS;

const BUTTERWORTH_Q1: f64 = 0.54119610;
const BUTTERWORTH_Q2: f64 = 1.30656296;
const BUTTERWORTH_2ND_Q: f64 = std::f64::consts::FRAC_1_SQRT_2;

/// Display/bandpass filter mode matching the web viewer selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum FilterMode {
    /// 4th-order Butterworth 1–40 Hz bandpass.
    #[default]
    Eeg,
    /// 2nd-order Butterworth 1–40 Hz low-latency bandpass.
    EegFast,
    /// 4th-order Butterworth 8–13 Hz alpha focus.
    Alpha,
    /// 4th-order Butterworth 13–30 Hz beta focus.
    Beta,
    /// 4th-order Butterworth 0.5–100 Hz wideband (EEG/EOG/EMG).
    Wide,
    /// 4th-order 0.5 Hz high-pass only (DC removal).
    Hpf,
    /// Bypass filters and display raw ADC voltage (0–3.3 V).
    Raw,
}

impl FilterMode {
    pub fn is_raw(self) -> bool {
        self == Self::Raw
    }

    pub fn label_ja(self) -> &'static str {
        match self {
            Self::Eeg => "脳波 EEG (4次 1–40 Hz)",
            Self::EegFast => "低遅延 EEG (2次 1–40 Hz)",
            Self::Alpha => "α波集中 (8–13 Hz)",
            Self::Beta => "β波集中 (13–30 Hz)",
            Self::Wide => "広帯域 EEG/EOG/EMG (0.5–100 Hz)",
            Self::Hpf => "DC除去のみ (0.5 Hz HPF)",
            Self::Raw => "生ADC電圧 (0–3.3 V)",
        }
    }
}

/// Power-line notch filter frequency.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum NotchFreq {
    Off,
    #[default]
    Hz50,
    Hz60,
}

impl NotchFreq {
    pub fn as_hz(self) -> f64 {
        match self {
            Self::Off => 0.0,
            Self::Hz50 => 50.0,
            Self::Hz60 => 60.0,
        }
    }

    pub fn label_ja(self) -> &'static str {
        match self {
            Self::Off => "OFF",
            Self::Hz50 => "50 Hz (東日本)",
            Self::Hz60 => "60 Hz (西日本)",
        }
    }
}

/// Complete DSP configuration for live and replay filtering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DspConfig {
    pub filter_mode: FilterMode,
    pub notch_freq: NotchFreq,
    pub use_harmonic: bool,
    pub ma_size: usize,
    pub invert_polarity: bool,
}

impl Default for DspConfig {
    fn default() -> Self {
        Self {
            filter_mode: FilterMode::Eeg,
            notch_freq: NotchFreq::Hz50,
            use_harmonic: true,
            ma_size: 1,
            invert_polarity: true,
        }
    }
}

/// Direct Form II Transposed biquad filter.
#[derive(Debug, Clone, Copy)]
pub struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

impl Biquad {
    pub fn new(b0: f64, b1: f64, b2: f64, a1: f64, a2: f64) -> Self {
        Self {
            b0,
            b1,
            b2,
            a1,
            a2,
            z1: 0.0,
            z2: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    #[inline]
    pub fn process(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }

    pub fn lowpass(fs: f64, fc: f64, q: f64) -> Self {
        let w0 = (2.0 * PI * fc) / fs;
        let cos_w = w0.cos();
        let alpha = w0.sin() / (2.0 * q);
        let a0 = 1.0 + alpha;
        Self::new(
            ((1.0 - cos_w) * 0.5) / a0,
            (1.0 - cos_w) / a0,
            ((1.0 - cos_w) * 0.5) / a0,
            (-2.0 * cos_w) / a0,
            (1.0 - alpha) / a0,
        )
    }

    pub fn highpass(fs: f64, fc: f64, q: f64) -> Self {
        let w0 = (2.0 * PI * fc) / fs;
        let cos_w = w0.cos();
        let alpha = w0.sin() / (2.0 * q);
        let a0 = 1.0 + alpha;
        Self::new(
            ((1.0 + cos_w) * 0.5) / a0,
            (-(1.0 + cos_w)) / a0,
            ((1.0 + cos_w) * 0.5) / a0,
            (-2.0 * cos_w) / a0,
            (1.0 - alpha) / a0,
        )
    }

    pub fn notch(fs: f64, fc: f64, q: f64) -> Self {
        let w0 = (2.0 * PI * fc) / fs;
        let cos_w = w0.cos();
        let alpha = w0.sin() / (2.0 * q);
        let a0 = 1.0 + alpha;
        Self::new(
            1.0 / a0,
            (-2.0 * cos_w) / a0,
            1.0 / a0,
            (-2.0 * cos_w) / a0,
            (1.0 - alpha) / a0,
        )
    }
}

/// Build the cascaded biquad chain for a given sample rate and DSP configuration.
pub fn build_biquad_chain(fs: f64, cfg: &DspConfig) -> Vec<Biquad> {
    let mut chain = Vec::with_capacity(6);
    if cfg.filter_mode == FilterMode::Raw || fs <= 0.0 {
        return chain;
    }

    let notch_hz = cfg.notch_freq.as_hz();
    if notch_hz > 0.0 && notch_hz < fs * 0.46 {
        chain.push(Biquad::notch(fs, notch_hz, 25.0));
        let f2 = notch_hz * 2.0;
        if cfg.use_harmonic && f2 < fs * 0.46 {
            chain.push(Biquad::notch(fs, f2, 20.0));
        }
    }

    let (hp, lp, fourth_order) = match cfg.filter_mode {
        FilterMode::Eeg => (1.0, 40.0, true),
        FilterMode::EegFast => (1.0, 40.0, false),
        FilterMode::Alpha => (8.0, 13.0, true),
        FilterMode::Beta => (13.0, 30.0, true),
        FilterMode::Wide => (0.5, 100.0, true),
        FilterMode::Hpf => (0.5, 0.0, true),
        FilterMode::Raw => (0.0, 0.0, true),
    };

    if hp > 0.0 && hp < fs * 0.45 {
        if fourth_order {
            chain.push(Biquad::highpass(fs, hp, BUTTERWORTH_Q1));
            chain.push(Biquad::highpass(fs, hp, BUTTERWORTH_Q2));
        } else {
            chain.push(Biquad::highpass(fs, hp, BUTTERWORTH_2ND_Q));
        }
    }
    if lp > 0.0 && lp < fs * 0.45 {
        if fourth_order {
            chain.push(Biquad::lowpass(fs, lp, BUTTERWORTH_Q1));
            chain.push(Biquad::lowpass(fs, lp, BUTTERWORTH_Q2));
        } else {
            chain.push(Biquad::lowpass(fs, lp, BUTTERWORTH_2ND_Q));
        }
    }
    chain
}

/// Per-channel stateful DSP processor (biquad cascade + O(1) ring moving average).
#[derive(Debug, Clone)]
pub struct ChannelDsp {
    biquads: Vec<Biquad>,
    ma_size: usize,
    ma_buf: Vec<f64>,
    ma_idx: usize,
    ma_sum: f64,
}

impl Default for ChannelDsp {
    fn default() -> Self {
        Self::new()
    }
}

impl ChannelDsp {
    pub fn new() -> Self {
        Self {
            biquads: Vec::new(),
            ma_size: 1,
            ma_buf: vec![0.0],
            ma_idx: 0,
            ma_sum: 0.0,
        }
    }

    pub fn configure(&mut self, fs: f64, cfg: &DspConfig) {
        self.biquads = build_biquad_chain(fs, cfg);
        self.ma_size = cfg.ma_size.max(1);
        self.ma_buf = vec![0.0; self.ma_size];
        self.ma_idx = 0;
        self.ma_sum = 0.0;
    }

    pub fn reset(&mut self) {
        for bq in &mut self.biquads {
            bq.reset();
        }
        self.ma_buf.fill(0.0);
        self.ma_idx = 0;
        self.ma_sum = 0.0;
    }

    #[inline]
    pub fn process(&mut self, sample: f64) -> f64 {
        let mut y = sample;
        for bq in &mut self.biquads {
            y = bq.process(y);
        }
        if self.ma_size > 1 {
            self.ma_sum -= self.ma_buf[self.ma_idx];
            self.ma_buf[self.ma_idx] = y;
            self.ma_sum += y;
            self.ma_idx = (self.ma_idx + 1) % self.ma_size;
            y = self.ma_sum / self.ma_size as f64;
        }
        y
    }
}

/// Summary statistics over a displayed signal window.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SignalStats {
    pub vpp: f64,
    pub rms: f64,
    pub dc_v: f64,
    pub max_abs: f64,
}

impl Default for SignalStats {
    fn default() -> Self {
        Self {
            vpp: 0.0,
            rms: 0.0,
            dc_v: 1.65,
            max_abs: 10.0,
        }
    }
}

/// Compute Vpp, AC RMS, raw DC mean (V), and max absolute value over a window.
pub fn compute_stats(filt: &[f64], raw_v: &[f64]) -> SignalStats {
    if filt.is_empty() {
        return SignalStats::default();
    }
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    let mut sum = 0.0;
    for &v in filt {
        if v < min {
            min = v;
        }
        if v > max {
            max = v;
        }
        sum += v;
    }
    let mean = sum / filt.len() as f64;
    let mut sq = 0.0;
    for &v in filt {
        let d = v - mean;
        sq += d * d;
    }
    let rms = (sq / filt.len() as f64).sqrt();
    let dc_v = if raw_v.is_empty() {
        1.65
    } else {
        raw_v.iter().copied().sum::<f64>() / raw_v.len() as f64
    };
    SignalStats {
        vpp: max - min,
        rms,
        dc_v,
        max_abs: min.abs().max(max.abs()),
    }
}

/// Snap an automatic vertical axis half-span to a clean human-readable step.
pub fn nice_auto_scale(max_abs: f64) -> f64 {
    const STEPS: [f64; 10] = [
        10.0, 25.0, 50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10_000.0,
    ];
    let target = max_abs * 1.18;
    for s in STEPS {
        if target <= s {
            return s;
        }
    }
    (target / 1000.0).ceil() * 1000.0
}

/// Generic single-sided Hann-windowed FFT result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FftResult {
    pub freqs: Vec<f64>,
    pub amp: Vec<f64>,
    pub power: Vec<f64>,
    pub peak_hz: f64,
    pub peak_val: f64,
}

/// Integrated EEG band powers (`µV²` sum over bins in `[lo, hi)`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct EegBandPowers {
    pub delta: f64,
    pub theta: f64,
    pub alpha: f64,
    pub beta: f64,
    pub gamma: f64,
    pub total: f64,
}

impl EegBandPowers {
    /// Percentage breakdown `[delta, theta, alpha, beta, gamma]` in `0.0..=100.0`.
    pub fn pct(self) -> [f64; 5] {
        if self.total <= 0.0 {
            return [0.0; 5];
        }
        [
            (self.delta / self.total) * 100.0,
            (self.theta / self.total) * 100.0,
            (self.alpha / self.total) * 100.0,
            (self.beta / self.total) * 100.0,
            (self.gamma / self.total) * 100.0,
        ]
    }

    /// Alpha / Beta power ratio (returns `None` when beta power is effectively zero).
    pub fn alpha_beta_ratio(self) -> Option<f64> {
        if self.beta > 1e-9 {
            Some(self.alpha / self.beta)
        } else {
            None
        }
    }
}

/// EEG FFT spectrum plus integrated canonical band powers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EegFftResult {
    pub spectrum: FftResult,
    pub bands: EegBandPowers,
}

/// Compute a Hann-windowed single-sided FFT over the last `n` samples of `samples`.
pub fn compute_fft_generic(
    samples: &[f64],
    fs: f64,
    n: usize,
    min_peak_hz: f64,
    max_peak_hz: f64,
) -> Option<FftResult> {
    if n < 2 || samples.len() < n || fs <= 0.0 {
        return None;
    }
    let start = samples.len() - n;
    let slice = &samples[start..];

    let mean = slice.iter().copied().sum::<f64>() / n as f64;
    let mut buf = Vec::with_capacity(n);
    let denom = (n - 1) as f64;
    for (i, &v) in slice.iter().enumerate() {
        let w = 0.5 * (1.0 - ((2.0 * PI * i as f64) / denom).cos());
        buf.push(Complex64::new((v - mean) * w, 0.0));
    }

    let mut planner = FftPlanner::<f64>::new();
    let fft = planner.plan_fft_forward(n);
    fft.process(&mut buf);

    let bins = n / 2;
    let mut freqs = Vec::with_capacity(bins);
    let mut amp = Vec::with_capacity(bins);
    let mut power = Vec::with_capacity(bins);
    let scale = 2.0 / (n as f64 * 0.5);
    let df = fs / n as f64;

    let mut peak_hz = 0.0;
    let mut peak_val = -1.0;

    for (k, c) in buf.iter().take(bins).enumerate() {
        let f = k as f64 * df;
        let mag = c.norm() * scale;
        freqs.push(f);
        amp.push(mag);
        power.push(mag * mag);
        if k >= 1 && f >= min_peak_hz && f <= max_peak_hz && mag > peak_val {
            peak_val = mag;
            peak_hz = f;
        }
    }

    Some(FftResult {
        freqs,
        amp,
        power,
        peak_hz,
        peak_val,
    })
}

/// Compute the EEG FFT (`n=512` at 250 Hz, `1024` at 500 Hz, `2048` at 1000 Hz) and band powers.
pub fn compute_eeg_fft(samples: &[f64], fs: f64) -> Option<EegFftResult> {
    let n = if fs > 600.0 {
        2048
    } else if fs > 300.0 {
        1024
    } else {
        512
    };
    let spectrum = compute_fft_generic(samples, fs, n, 1.0, 60.0)?;
    let mut band_sums = [0.0f64; 5];
    for (idx, b) in EEG_BANDS.iter().enumerate() {
        let mut s = 0.0;
        for k in 1..spectrum.freqs.len() {
            let f = spectrum.freqs[k];
            if f >= b.lo_hz && f < b.hi_hz {
                s += spectrum.power[k];
            }
        }
        band_sums[idx] = s;
    }
    let total: f64 = band_sums.iter().sum();
    let bands = EegBandPowers {
        delta: band_sums[0],
        theta: band_sums[1],
        alpha: band_sums[2],
        beta: band_sums[3],
        gamma: band_sums[4],
        total,
    };
    Some(EegFftResult { spectrum, bands })
}
