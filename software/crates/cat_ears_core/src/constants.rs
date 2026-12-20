//! Hardware, DSP, EEG band, and USB identifier constants for `cat_ears`.

/// ADC reference voltage (+3.3VA).
pub const VREF: f64 = 3.3;

/// Maximum 12-bit ADC count (0..=4095).
pub const ADC_MAX: f64 = 4095.0;

/// Fixed-point oversampling scale (Q4 = 16 * 12-bit count).
pub const QSCALE: f64 = 16.0;

/// Virtual ground reference voltage (GNDREF = 1.65 V).
pub const GNDREF_V: f64 = 1.65;

/// Analog front-end total voltage gain: (13/3) * 100 = 433.3333... V/V (inverting).
pub const AFE_GAIN: f64 = (13.0 / 3.0) * 100.0;

/// Default serial baud rate used by the XIAO RP2350 USB CDC firmware.
pub const DEFAULT_BAUD_RATE: u32 = 115_200;

/// Default sample rate (Hz).
pub const DEFAULT_SAMPLE_RATE_HZ: u16 = 250;

/// Saturation thresholds in Q4 units (~100*16 and ~3995*16).
pub const SAT_Q4_LOW: u16 = 1600;
pub const SAT_Q4_HIGH: u16 = 63920;

/// Telemetry status flag bits (`D,<seq>,<ch1_q4>,<ch2_q4>,<flags>`).
pub const FLAG_CH1_SETTLE: u8 = 0x01;
pub const FLAG_CH2_SETTLE: u8 = 0x02;
pub const FLAG_CH1_SAT: u8 = 0x04;
pub const FLAG_CH2_SAT: u8 = 0x08;
pub const FLAG_CH1_HOLD: u8 = 0x10;
pub const FLAG_CH2_HOLD: u8 = 0x20;

/// Default ring buffer capacity (samples per channel).
pub const DEFAULT_MAX_RING: usize = 32_000;

/// Maximum high-speed one-shot capture length in samples.
pub const CAPTURE_LEN: usize = 4096;

/// Seeed Studio USB Vendor ID (XIAO RP2350).
pub const VID_SEEED: u16 = 0x2886;

/// Raspberry Pi USB Vendor ID (RP2350 / Pico).
pub const VID_RASPBERRY_PI: u16 = 0x2E8A;

/// RGBA color encoded as 8-bit components `[r, g, b, a]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Rgba(pub [u8; 4]);

impl Rgba {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self([r, g, b, a])
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self([r, g, b, 255])
    }

    pub const fn to_array(self) -> [u8; 4] {
        self.0
    }
}

/// Static definition of a canonical EEG frequency band.
#[derive(Debug, Clone, Copy)]
pub struct EegBandDef {
    pub key: &'static str,
    pub short_label: &'static str,
    pub label: &'static str,
    pub range_label: &'static str,
    pub lo_hz: f64,
    pub hi_hz: f64,
    pub bg_light: Rgba,
    pub bg_dark: Rgba,
}

/// Canonical EEG frequency bands with neutral monochrome luminance fills (zero saturation).
pub const EEG_BANDS: [EegBandDef; 5] = [
    EegBandDef {
        key: "delta",
        short_label: "δ",
        label: "δ デルタ",
        range_label: "0.5–4 Hz",
        lo_hz: 0.5,
        hi_hz: 4.0,
        bg_light: Rgba::new(20, 20, 28, 10),
        bg_dark: Rgba::new(255, 255, 255, 8),
    },
    EegBandDef {
        key: "theta",
        short_label: "θ",
        label: "θ シータ",
        range_label: "4–8 Hz",
        lo_hz: 4.0,
        hi_hz: 8.0,
        bg_light: Rgba::new(20, 20, 28, 16),
        bg_dark: Rgba::new(255, 255, 255, 14),
    },
    EegBandDef {
        key: "alpha",
        short_label: "α",
        label: "α アルファ",
        range_label: "8–13 Hz",
        lo_hz: 8.0,
        hi_hz: 13.0,
        bg_light: Rgba::new(20, 20, 28, 24),
        bg_dark: Rgba::new(255, 255, 255, 22),
    },
    EegBandDef {
        key: "beta",
        short_label: "β",
        label: "β ベータ",
        range_label: "13–30 Hz",
        lo_hz: 13.0,
        hi_hz: 30.0,
        bg_light: Rgba::new(20, 20, 28, 12),
        bg_dark: Rgba::new(255, 255, 255, 11),
    },
    EegBandDef {
        key: "gamma",
        short_label: "γ",
        label: "γ ガンマ",
        range_label: "30–50 Hz",
        lo_hz: 30.0,
        hi_hz: 50.0,
        bg_light: Rgba::new(20, 20, 28, 6),
        bg_dark: Rgba::new(255, 255, 255, 5),
    },
];
