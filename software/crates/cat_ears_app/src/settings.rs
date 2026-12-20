//! Persistent user appearance and recording preferences (`%LOCALAPPDATA%\ExGView\settings.json`).

use std::fs;
use std::path::PathBuf;

use cat_ears_core::Theme;
use serde::{Deserialize, Serialize};

pub const VIDEO_FPS_OPTIONS: [u32; 5] = [1, 5, 10, 15, 30];
pub const VIDEO_BITRATE_OPTIONS: [u32; 4] = [250, 500, 1000, 2000];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub theme: Theme,
    pub use_system_accent: bool,
    pub custom_accent_rgb: [u8; 3],
    pub use_custom_ch2: bool,
    pub custom_ch2_rgb: [u8; 3],
    pub wave_stroke_width: f32,
    pub fft_stroke_width: f32,
    pub show_voltage_guides: bool,
    pub guide_opacity_scale: f32,
    pub cam_video_fps: u32,
    pub cam_bitrate_kbps: u32,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: Theme::Dark,
            use_system_accent: true,
            custom_accent_rgb: [0xFF, 0x6B, 0x00],
            use_custom_ch2: false,
            custom_ch2_rgb: [0xDF, 0xB4, 0x8C],
            wave_stroke_width: 1.5,
            fft_stroke_width: 1.4,
            show_voltage_guides: true,
            guide_opacity_scale: 1.0,
            cam_video_fps: 15,
            cam_bitrate_kbps: 500,
        }
    }
}

impl AppSettings {
    /// Clamp numeric values and normalize option ranges after load or edit.
    pub fn normalized(mut self) -> Self {
        self.wave_stroke_width = self.wave_stroke_width.clamp(0.8, 4.0);
        self.fft_stroke_width = self.fft_stroke_width.clamp(0.8, 4.0);
        self.guide_opacity_scale = self.guide_opacity_scale.clamp(0.3, 2.5);
        self.cam_video_fps = self.cam_video_fps.clamp(1, 30);
        if !VIDEO_FPS_OPTIONS.contains(&self.cam_video_fps) {
            self.cam_video_fps = 15;
        }
        self.cam_bitrate_kbps = self.cam_bitrate_kbps.clamp(250, 2000);
        if !VIDEO_BITRATE_OPTIONS.contains(&self.cam_bitrate_kbps) {
            self.cam_bitrate_kbps = 500;
        }
        self
    }

    pub fn config_path() -> Option<PathBuf> {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            return Some(PathBuf::from(local).join("ExGView").join("settings.json"));
        }
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("settings.json")))
    }

    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::default();
        };
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str::<Self>(&raw)
            .map(Self::normalized)
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = Self::config_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(&self.clone().normalized()) {
            let _ = fs::write(path, json);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_roundtrip_json() {
        let s = AppSettings {
            theme: Theme::Light,
            use_system_accent: false,
            custom_accent_rgb: [0x10, 0xB9, 0x81],
            use_custom_ch2: true,
            custom_ch2_rgb: [0x3B, 0x82, 0xF6],
            wave_stroke_width: 2.6,
            fft_stroke_width: 2.0,
            show_voltage_guides: false,
            guide_opacity_scale: 1.6,
            cam_video_fps: 30,
            cam_bitrate_kbps: 1000,
        };
        let json = serde_json::to_string(&s).expect("serialize settings");
        let parsed: AppSettings = serde_json::from_str(&json).expect("deserialize settings");
        assert_eq!(parsed.normalized(), s);

        let partial: AppSettings = serde_json::from_str::<AppSettings>(
            r#"{"wave_stroke_width": 99.0, "cam_video_fps": 12}"#,
        )
        .expect("partial json")
        .normalized();
        assert_eq!(partial.wave_stroke_width, 4.0);
        assert_eq!(partial.cam_video_fps, 15);
        assert!(partial.use_system_accent);
    }
}
