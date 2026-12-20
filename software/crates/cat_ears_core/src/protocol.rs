//! Firmware serial protocol types, unit conversions, and line parsers.

use serde::{Deserialize, Serialize};

use crate::constants::{ADC_MAX, AFE_GAIN, GNDREF_V, QSCALE, VREF};
use crate::error::{CatEarsError, Result};

/// A single 2ch telemetry sample decoded from `D,<seq>,<ch1_q4>,<ch2_q4>,<flags>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawSample {
    pub seq: u32,
    pub ch1_q4: u16,
    pub ch2_q4: u16,
    pub flags: u8,
}

/// Convert a Q4 oversampled ADC value (`16 * 12-bit count`) to ADC pin voltage (V).
#[inline]
pub fn q4_to_adc_volts(q4: u16) -> f64 {
    (q4 as f64 / QSCALE) * (VREF / ADC_MAX)
}

/// Convert ADC pin voltage around `GNDREF` (1.65 V) to input-referred microvolts (µV).
#[inline]
pub fn adc_volts_to_input_uv(v_adc: f64, invert: bool) -> f64 {
    let mut delta = v_adc - GNDREF_V;
    if invert {
        delta = -delta;
    }
    (delta / AFE_GAIN) * 1e6
}

/// Convert ADC pin voltage (V) back into a clamped Q4 integer (`0..=65520`).
#[inline]
pub fn volts_to_q4(v_adc: f64) -> u16 {
    let raw = ((v_adc / VREF) * ADC_MAX * QSCALE).round();
    if !raw.is_finite() {
        return 0;
    }
    raw.clamp(0.0, 65520.0) as u16
}

/// Analog channel identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ChannelId {
    Ch1 = 1,
    Ch2 = 2,
}

impl ChannelId {
    pub fn as_u8(self) -> u8 {
        self as u8
    }

    pub fn from_u8(v: u8) -> Self {
        if v == 2 {
            Self::Ch2
        } else {
            Self::Ch1
        }
    }
}

/// Supported firmware output sample rates (Hz).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SampleRate {
    Hz250 = 250,
    Hz500 = 500,
    Hz1000 = 1000,
}

impl SampleRate {
    pub fn as_hz(self) -> u16 {
        self as u16
    }

    pub fn from_hz(hz: u16) -> Option<Self> {
        match hz {
            250 => Some(Self::Hz250),
            500 => Some(Self::Hz500),
            1000 => Some(Self::Hz1000),
            _ => None,
        }
    }
}

/// Oversampling ratio used in burst mode (`O1` / `O32`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OversampleRate {
    X1 = 1,
    X32 = 32,
}

impl OversampleRate {
    pub fn as_u8(self) -> u8 {
        self as u8
    }

    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            1 => Some(Self::X1),
            32 => Some(Self::X32),
            _ => None,
        }
    }
}

/// RP2350 Core 1 continuous decimation mode (`D0` / `D1` / `D2` / `DB`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum DecimMode {
    #[default]
    TwoCh,
    Ch1_500k,
    Ch2_500k,
    Burst,
}

impl DecimMode {
    pub fn from_wire(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "2ch" => Some(Self::TwoCh),
            "ch1_500k" => Some(Self::Ch1_500k),
            "ch2_500k" => Some(Self::Ch2_500k),
            "burst" => Some(Self::Burst),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::TwoCh => "2ch",
            Self::Ch1_500k => "ch1_500k",
            Self::Ch2_500k => "ch2_500k",
            Self::Burst => "burst",
        }
    }
}

/// Onboard LED mode (`L0` / `L1` / `L2`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum LedMode {
    #[default]
    Off = 0,
    Dim = 1,
    Blink = 2,
}

impl LedMode {
    pub fn as_u8(self) -> u8 {
        self as u8
    }

    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::Off),
            1 => Some(Self::Dim),
            2 => Some(Self::Blink),
            _ => None,
        }
    }
}

/// Supported high-speed one-shot ADC capture rates (kSPS).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CaptureRateKsps {
    Ksps20 = 20,
    Ksps100 = 100,
    Ksps500 = 500,
}

impl CaptureRateKsps {
    pub fn as_u32(self) -> u32 {
        self as u32
    }

    pub fn from_u32(v: u32) -> Option<Self> {
        match v {
            20 => Some(Self::Ksps20),
            100 => Some(Self::Ksps100),
            500 => Some(Self::Ksps500),
            _ => None,
        }
    }
}

/// Strongly typed firmware command matching `cat_ears_eeg.ino`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DeviceCommand {
    Info,
    SettleBoth,
    SettleCh1,
    SettleCh2,
    AutoSettle(bool),
    SampleRate(SampleRate),
    McuTest(bool),
    Oversample(OversampleRate),
    DecimMode(DecimMode),
    LedMode(LedMode),
    PlotterMode(bool),
    HoldBoth(bool),
    HoldCh1(bool),
    HoldCh2(bool),
    Capture {
        ch: ChannelId,
        ksps: CaptureRateKsps,
    },
}

impl DeviceCommand {
    /// Encode the command into its ASCII wire representation (without trailing `\n`).
    pub fn to_wire(&self) -> String {
        match self {
            Self::Info => "I".to_string(),
            Self::SettleBoth => "S".to_string(),
            Self::SettleCh1 => "S1".to_string(),
            Self::SettleCh2 => "S2".to_string(),
            Self::AutoSettle(true) => "A1".to_string(),
            Self::AutoSettle(false) => "A0".to_string(),
            Self::SampleRate(SampleRate::Hz250) => "R250".to_string(),
            Self::SampleRate(SampleRate::Hz500) => "R500".to_string(),
            Self::SampleRate(SampleRate::Hz1000) => "R1000".to_string(),
            Self::McuTest(true) => "M1".to_string(),
            Self::McuTest(false) => "M0".to_string(),
            Self::Oversample(OversampleRate::X1) => "O1".to_string(),
            Self::Oversample(OversampleRate::X32) => "O32".to_string(),
            Self::DecimMode(DecimMode::TwoCh) => "D0".to_string(),
            Self::DecimMode(DecimMode::Ch1_500k) => "D1".to_string(),
            Self::DecimMode(DecimMode::Ch2_500k) => "D2".to_string(),
            Self::DecimMode(DecimMode::Burst) => "DB".to_string(),
            Self::LedMode(LedMode::Off) => "L0".to_string(),
            Self::LedMode(LedMode::Dim) => "L1".to_string(),
            Self::LedMode(LedMode::Blink) => "L2".to_string(),
            Self::PlotterMode(true) => "P1".to_string(),
            Self::PlotterMode(false) => "P0".to_string(),
            Self::HoldBoth(true) => "H1".to_string(),
            Self::HoldBoth(false) => "H0".to_string(),
            Self::HoldCh1(true) => "H11".to_string(),
            Self::HoldCh1(false) => "H10".to_string(),
            Self::HoldCh2(true) => "H21".to_string(),
            Self::HoldCh2(false) => "H20".to_string(),
            Self::Capture { ch, ksps } => format!("C{},{}", ch.as_u8(), ksps.as_u32()),
        }
    }

    /// Parse an ASCII command string (case-insensitive, trimmed).
    pub fn parse_wire(cmd: &str) -> Result<Self> {
        let norm = cmd.trim().to_ascii_uppercase();
        match norm.as_str() {
            "I" => Ok(Self::Info),
            "S" => Ok(Self::SettleBoth),
            "S1" => Ok(Self::SettleCh1),
            "S2" => Ok(Self::SettleCh2),
            "A1" => Ok(Self::AutoSettle(true)),
            "A0" => Ok(Self::AutoSettle(false)),
            "R250" => Ok(Self::SampleRate(SampleRate::Hz250)),
            "R500" => Ok(Self::SampleRate(SampleRate::Hz500)),
            "R1000" => Ok(Self::SampleRate(SampleRate::Hz1000)),
            "M1" => Ok(Self::McuTest(true)),
            "M0" => Ok(Self::McuTest(false)),
            "O1" => Ok(Self::Oversample(OversampleRate::X1)),
            "O32" => Ok(Self::Oversample(OversampleRate::X32)),
            "D0" => Ok(Self::DecimMode(DecimMode::TwoCh)),
            "D1" => Ok(Self::DecimMode(DecimMode::Ch1_500k)),
            "D2" => Ok(Self::DecimMode(DecimMode::Ch2_500k)),
            "DB" => Ok(Self::DecimMode(DecimMode::Burst)),
            "L0" => Ok(Self::LedMode(LedMode::Off)),
            "L1" => Ok(Self::LedMode(LedMode::Dim)),
            "L2" => Ok(Self::LedMode(LedMode::Blink)),
            "P1" => Ok(Self::PlotterMode(true)),
            "P0" => Ok(Self::PlotterMode(false)),
            "H1" => Ok(Self::HoldBoth(true)),
            "H0" => Ok(Self::HoldBoth(false)),
            "H11" => Ok(Self::HoldCh1(true)),
            "H10" => Ok(Self::HoldCh1(false)),
            "H21" => Ok(Self::HoldCh2(true)),
            "H20" => Ok(Self::HoldCh2(false)),
            s if (s.starts_with("C1,") || s.starts_with("C2,")) => {
                let ch = if s.starts_with("C2,") {
                    ChannelId::Ch2
                } else {
                    ChannelId::Ch1
                };
                let ksps_num: u32 = s[3..]
                    .parse()
                    .map_err(|_| CatEarsError::InvalidCommand(cmd.to_string()))?;
                let ksps = CaptureRateKsps::from_u32(ksps_num)
                    .ok_or_else(|| CatEarsError::InvalidCommand(cmd.to_string()))?;
                Ok(Self::Capture { ch, ksps })
            }
            _ => Err(CatEarsError::InvalidCommand(cmd.to_string())),
        }
    }
}

/// Parsed `#INFO,...` firmware status report.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FirmwareInfo {
    pub raw: String,
    pub fs: Option<u16>,
    pub osr: Option<u8>,
    pub auto_settle: Option<bool>,
    pub test_mode: Option<bool>,
    pub hold_ch1: Option<bool>,
    pub hold_ch2: Option<bool>,
    pub led_mode: Option<LedMode>,
    pub decim_mode: Option<DecimMode>,
}

/// Parsed `#CAP_BEGIN,...` header for high-speed capture.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureMeta {
    pub ch: Option<u8>,
    pub fs: Option<u32>,
    pub n: Option<usize>,
    pub h1: bool,
    pub h2: bool,
}

/// Parsed line emitted by the `cat_ears_eeg` firmware.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FirmwareMessage {
    Data(RawSample),
    Info(FirmwareInfo),
    AckRate(u16),
    AckOsr(u8),
    AckAuto(bool),
    AckTest(bool),
    AckHoldBoth(bool),
    AckHoldCh1(bool),
    AckHoldCh2(bool),
    AckDecim(DecimMode),
    AckLed(LedMode),
    CapBegin(CaptureMeta),
    CapData(Vec<u16>),
    CapEnd,
    Other(String),
}

/// Parse a firmware telemetry line `D,<seq>,<ch1_q4>,<ch2_q4>,<flags>`.
pub fn parse_data_line(line: &str) -> Option<RawSample> {
    let text = line.trim();
    if !text.starts_with("D,") {
        return None;
    }
    let mut parts = text.split(',');
    let _tag = parts.next()?;
    let seq: u32 = parts.next()?.parse().ok()?;
    let ch1_q4: u16 = parts.next()?.parse().ok()?;
    let ch2_q4: u16 = parts.next()?.parse().ok()?;
    let flags: u8 = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some(RawSample {
        seq,
        ch1_q4,
        ch2_q4,
        flags,
    })
}

/// Decode a `#CAP_DATA,` payload of concatenated 3-hex-digit 12-bit ADC samples.
pub fn decode_cap_hex_line(hex_payload: &str) -> Vec<u16> {
    let s = hex_payload.trim().as_bytes();
    let mut out = Vec::with_capacity(s.len() / 3);
    let mut i = 0;
    while i + 2 < s.len() {
        if let (Some(h), Some(m), Some(l)) = (
            hex_nibble(s[i]),
            hex_nibble(s[i + 1]),
            hex_nibble(s[i + 2]),
        ) {
            out.push(((h as u16) << 8) | ((m as u16) << 4) | (l as u16));
        }
        i += 3;
    }
    out
}

#[inline]
fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Parse any single line from the firmware (`D,...` or `#...`).
pub fn parse_firmware_line(line: &str) -> Option<FirmwareMessage> {
    let text = line.trim();
    if text.is_empty() {
        return None;
    }
    if text.starts_with("D,") {
        return parse_data_line(text).map(FirmwareMessage::Data);
    }
    if !text.starts_with('#') {
        return None;
    }

    if let Some(rest) = text.strip_prefix("#CAP_BEGIN,") {
        let mut meta = CaptureMeta::default();
        for token in rest.split(',') {
            if let Some((k, v)) = token.split_once('=') {
                match k {
                    "ch" => meta.ch = v.parse().ok(),
                    "fs" => meta.fs = v.parse().ok(),
                    "n" => meta.n = v.parse().ok(),
                    "h1" => meta.h1 = v == "1",
                    "h2" => meta.h2 = v == "1",
                    _ => {}
                }
            }
        }
        return Some(FirmwareMessage::CapBegin(meta));
    }

    if let Some(rest) = text.strip_prefix("#CAP_DATA,") {
        return Some(FirmwareMessage::CapData(decode_cap_hex_line(rest)));
    }

    if text == "#CAP_END" {
        return Some(FirmwareMessage::CapEnd);
    }

    if let Some(rest) = text.strip_prefix("#INFO,") {
        let mut info = FirmwareInfo {
            raw: text.to_string(),
            ..FirmwareInfo::default()
        };
        for token in rest.split(',') {
            if let Some((k, v)) = token.split_once('=') {
                match k {
                    "fs" => info.fs = v.parse().ok(),
                    "osr" => info.osr = v.parse().ok(),
                    "auto" => info.auto_settle = Some(v == "1"),
                    "test" => info.test_mode = Some(v == "1"),
                    "h1" => info.hold_ch1 = Some(v == "1"),
                    "h2" => info.hold_ch2 = Some(v == "1"),
                    "led" => info.led_mode = v.parse::<u8>().ok().and_then(LedMode::from_u8),
                    "decim" => info.decim_mode = DecimMode::from_wire(v),
                    _ => {}
                }
            }
        }
        return Some(FirmwareMessage::Info(info));
    }

    if let Some(v) = text.strip_prefix("#ACK,RATE,") {
        if let Ok(fs) = v.parse::<u16>() {
            return Some(FirmwareMessage::AckRate(fs));
        }
    } else if let Some(v) = text.strip_prefix("#ACK,OSR,") {
        if let Ok(osr) = v.parse::<u8>() {
            return Some(FirmwareMessage::AckOsr(osr));
        }
    } else if let Some(v) = text.strip_prefix("#ACK,AUTO,") {
        return Some(FirmwareMessage::AckAuto(v == "1"));
    } else if let Some(v) = text.strip_prefix("#ACK,TEST,") {
        return Some(FirmwareMessage::AckTest(v == "1"));
    } else if let Some(v) = text.strip_prefix("#ACK,HOLD,BOTH,") {
        return Some(FirmwareMessage::AckHoldBoth(v == "1"));
    } else if let Some(v) = text.strip_prefix("#ACK,HOLD,CH1,") {
        return Some(FirmwareMessage::AckHoldCh1(v == "1"));
    } else if let Some(v) = text.strip_prefix("#ACK,HOLD,CH2,") {
        return Some(FirmwareMessage::AckHoldCh2(v == "1"));
    } else if let Some(v) = text.strip_prefix("#ACK,DECIM,") {
        if let Some(dm) = DecimMode::from_wire(v) {
            return Some(FirmwareMessage::AckDecim(dm));
        }
    } else if let Some(v) = text.strip_prefix("#ACK,LED,") {
        if let Some(lm) = v.parse::<u8>().ok().and_then(LedMode::from_u8) {
            return Some(FirmwareMessage::AckLed(lm));
        }
    }

    Some(FirmwareMessage::Other(text.to_string()))
}
