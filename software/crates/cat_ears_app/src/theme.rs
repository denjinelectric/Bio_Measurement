//! Borderless Fluent color palette, surface hierarchy, and Windows typography setup.

use std::fs;
use std::sync::Arc;

use cat_ears_core::{derive_accent_traces, Theme};
use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle, Visuals};

/// Complete UI surface & accent color set derived from the design specification.
#[derive(Debug, Clone, Copy)]
pub struct UiColors {
    pub is_dark: bool,
    /// L0: Waveform canvas & app background.
    pub l0: Color32,
    /// L1: Header bar & right side panel background (separated from L0 without borders).
    pub l1: Color32,
    /// L2: Buttons, dropdowns, list cards default face.
    pub l2: Color32,
    /// L3: Hover / pressed feedback face.
    pub l3: Color32,
    /// Floating popover / dropdown menu background.
    pub popup_bg: Color32,
    /// Primary accent (CH1 trace, primary CTA, tab underline, active list left bar).
    pub primary: Color32,
    pub primary_hover: Color32,
    /// CH1 & CH2 waveform colors.
    pub ch1: Color32,
    pub ch2: Color32,
    /// Text hierarchy.
    pub text_primary: Color32,
    pub text_secondary: Color32,
    /// Horizontal dashed voltage guide lines.
    pub guide_normal: Color32,
    pub guide_zero: Color32,
    /// Replay vertical playhead line.
    pub playhead: Color32,
    /// Subtle status colors.
    pub danger: Color32,
    pub switch_off_border: Color32,
    pub switch_knob_off: Color32,
}

impl UiColors {
    pub fn from_settings(
        theme: Theme,
        accent_rgb: (u8, u8, u8),
        custom_ch2: Option<[u8; 3]>,
        guide_scale: f32,
    ) -> Self {
        let mut c = Self::from_theme_with_accent(theme, accent_rgb);
        if let Some([r, g, b]) = custom_ch2 {
            c.ch2 = Color32::from_rgb(r, g, b);
        }
        let scale = guide_scale.clamp(0.3, 2.5);
        let scale_color = |base: Color32, target: Color32| -> Color32 {
            let ch = |a: u8, b: u8| -> u8 {
                let v = a as f32 + (b as f32 - a as f32) * scale;
                v.round().clamp(0.0, 255.0) as u8
            };
            Color32::from_rgb(
                ch(base.r(), target.r()),
                ch(base.g(), target.g()),
                ch(base.b(), target.b()),
            )
        };
        c.guide_normal = scale_color(c.l0, c.guide_normal);
        c.guide_zero = scale_color(c.l0, c.guide_zero);
        c
    }

    pub fn from_theme_with_accent(theme: Theme, accent_rgb: (u8, u8, u8)) -> Self {
        let mut c = Self::from_theme(theme);
        let (ch1, ch2) = derive_accent_traces(theme, [accent_rgb.0, accent_rgb.1, accent_rgb.2]);
        let primary = Color32::from_rgb(ch1[0], ch1[1], ch1[2]);
        let primary_hover = if c.is_dark {
            Color32::from_rgb(
                (ch1[0] as f32 * 0.84 + 255.0 * 0.16).round() as u8,
                (ch1[1] as f32 * 0.84 + 255.0 * 0.16).round() as u8,
                (ch1[2] as f32 * 0.84 + 255.0 * 0.16).round() as u8,
            )
        } else {
            Color32::from_rgb(accent_rgb.0, accent_rgb.1, accent_rgb.2)
        };
        c.primary = primary;
        c.primary_hover = primary_hover;
        c.ch1 = primary;
        c.ch2 = Color32::from_rgb(ch2[0], ch2[1], ch2[2]);
        c
    }

    pub const fn from_theme(theme: Theme) -> Self {
        match theme {
            Theme::Dark => Self {
                is_dark: true,
                l0: Color32::from_rgb(0x0B, 0x0B, 0x0D),
                l1: Color32::from_rgb(0x14, 0x14, 0x17),
                l2: Color32::from_rgb(0x1E, 0x1E, 0x22),
                l3: Color32::from_rgb(0x28, 0x28, 0x2E),
                popup_bg: Color32::from_rgb(0x1A, 0x1A, 0x1F),
                primary: Color32::from_rgb(0xFF, 0x6B, 0x00),
                primary_hover: Color32::from_rgb(0xFF, 0x7F, 0x24),
                ch1: Color32::from_rgb(0xFF, 0x6B, 0x00),
                ch2: Color32::from_rgb(0xDF, 0xB4, 0x8C),
                text_primary: Color32::from_rgb(0xE6, 0xE6, 0xEA),
                text_secondary: Color32::from_rgb(0x8E, 0x8E, 0x98),
                guide_normal: Color32::from_rgb(0x24, 0x24, 0x2A),
                guide_zero: Color32::from_rgb(0x32, 0x32, 0x3A),
                playhead: Color32::from_rgb(0xF0, 0xF0, 0xF4),
                danger: Color32::from_rgb(0xE5, 0x48, 0x4D),
                switch_off_border: Color32::from_rgb(0x52, 0x52, 0x5E),
                switch_knob_off: Color32::from_rgb(0xB4, 0xB4, 0xBE),
            },
            Theme::Light => Self {
                is_dark: false,
                l0: Color32::from_rgb(0xFF, 0xFF, 0xFF),
                l1: Color32::from_rgb(0xF5, 0xF5, 0xF7),
                l2: Color32::from_rgb(0xEA, 0xEA, 0xEF),
                l3: Color32::from_rgb(0xDC, 0xDC, 0xE4),
                popup_bg: Color32::from_rgb(0xF8, 0xF8, 0xFA),
                primary: Color32::from_rgb(0xD9, 0x54, 0x00),
                primary_hover: Color32::from_rgb(0xE8, 0x62, 0x0C),
                ch1: Color32::from_rgb(0xD9, 0x54, 0x00),
                ch2: Color32::from_rgb(0x4A, 0x55, 0x68),
                text_primary: Color32::from_rgb(0x14, 0x14, 0x17),
                text_secondary: Color32::from_rgb(0x64, 0x64, 0x70),
                guide_normal: Color32::from_rgb(0xD8, 0xD8, 0xE0),
                guide_zero: Color32::from_rgb(0xB8, 0xB8, 0xC4),
                playhead: Color32::from_rgb(0x18, 0x18, 0x1D),
                danger: Color32::from_rgb(0xD9, 0x38, 0x3D),
                switch_off_border: Color32::from_rgb(0xA4, 0xA4, 0xB2),
                switch_knob_off: Color32::from_rgb(0x64, 0x64, 0x70),
            },
        }
    }
}

/// Apply borderless Fluent `Visuals` and spacing rules matching the design spec.
pub fn apply_visuals(ctx: &egui::Context, theme: Theme, accent_rgb: (u8, u8, u8)) {
    let c = UiColors::from_theme_with_accent(theme, accent_rgb);
    let mut visuals = if c.is_dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };

    visuals.panel_fill = c.l0;
    visuals.window_fill = c.popup_bg;
    visuals.extreme_bg_color = c.l0;
    visuals.faint_bg_color = c.l2;
    visuals.code_bg_color = c.l2;
    visuals.window_stroke = Stroke::NONE;
    visuals.window_corner_radius = CornerRadius::same(8);
    visuals.menu_corner_radius = CornerRadius::same(8);
    visuals.override_text_color = Some(c.text_primary);
    visuals.selection.bg_fill = c.primary.linear_multiply(0.35);
    visuals.selection.stroke = Stroke::new(1.0_f32, c.primary);
    visuals.popup_shadow = egui::epaint::Shadow {
        offset: [0, 6],
        blur: 16,
        spread: 0,
        color: Color32::from_black_alpha(if c.is_dark { 130 } else { 40 }),
    };

    // Borderless controls across all states
    let r = CornerRadius::same(7);
    visuals.widgets.noninteractive.bg_fill = c.l1;
    visuals.widgets.noninteractive.weak_bg_fill = c.l1;
    visuals.widgets.noninteractive.bg_stroke = Stroke::NONE;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, c.text_primary);
    visuals.widgets.noninteractive.corner_radius = r;

    visuals.widgets.inactive.bg_fill = c.l2;
    visuals.widgets.inactive.weak_bg_fill = c.l2;
    visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, c.text_primary);
    visuals.widgets.inactive.corner_radius = r;

    visuals.widgets.hovered.bg_fill = c.l3;
    visuals.widgets.hovered.weak_bg_fill = c.l3;
    visuals.widgets.hovered.bg_stroke = Stroke::NONE;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, c.text_primary);
    visuals.widgets.hovered.corner_radius = r;

    visuals.widgets.active.bg_fill = c.l3;
    visuals.widgets.active.weak_bg_fill = c.l3;
    visuals.widgets.active.bg_stroke = Stroke::NONE;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, c.primary);
    visuals.widgets.active.corner_radius = r;

    visuals.widgets.open.bg_fill = c.l3;
    visuals.widgets.open.weak_bg_fill = c.l3;
    visuals.widgets.open.bg_stroke = Stroke::NONE;
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, c.text_primary);
    visuals.widgets.open.corner_radius = r;

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(10.0, 6.0);
    style.spacing.window_margin = egui::Margin::same(12);
    style.spacing.menu_margin = egui::Margin::same(6);
    style.spacing.scroll = egui::style::ScrollStyle {
        bar_width: 5.0,
        floating: true,
        foreground_color: false,
        ..Default::default()
    };
    style.text_styles.insert(TextStyle::Heading, FontId::new(18.0, FontFamily::Proportional));
    style.text_styles.insert(TextStyle::Body, FontId::new(13.0, FontFamily::Proportional));
    style.text_styles.insert(TextStyle::Button, FontId::new(12.5, FontFamily::Proportional));
    style.text_styles.insert(TextStyle::Small, FontId::new(11.0, FontFamily::Proportional));
    style.text_styles.insert(TextStyle::Monospace, FontId::new(12.0, FontFamily::Monospace));
    ctx.set_style(style);
}

/// Load Windows standard UI fonts (`Yu Gothic UI` for unified Latin+JP baseline, `Consolas` for tabular numbers).
pub fn install_windows_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let mut prop_names = Vec::new();
    let mut mono_names = Vec::new();

    // Prefer Yu Gothic UI (index 1 in YuGothM/R.ttc) so mixed Latin+Japanese labels align cleanly.
    for path in [
        r"C:\Windows\Fonts\YuGothM.ttc",
        r"C:\Windows\Fonts\YuGothR.ttc",
    ] {
        if let Ok(bytes) = fs::read(path) {
            let mut data = FontData::from_owned(bytes);
            data.index = 1; // Yu Gothic UI (matches Windows 11 Fluent metrics)
            fonts.font_data.insert("yu_gothic_ui".to_owned(), Arc::new(data));
            prop_names.push("yu_gothic_ui".to_owned());
            break;
        }
    }

    if let Ok(bytes) = fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        fonts
            .font_data
            .insert("segoe_ui".to_owned(), Arc::new(FontData::from_owned(bytes)));
        prop_names.push("segoe_ui".to_owned());
    }

    if let Ok(bytes) = fs::read(r"C:\Windows\Fonts\consola.ttf") {
        fonts
            .font_data
            .insert("consolas".to_owned(), Arc::new(FontData::from_owned(bytes)));
        mono_names.push("consolas".to_owned());
    }
    if fonts.font_data.contains_key("yu_gothic_ui") {
        mono_names.push("yu_gothic_ui".to_owned());
    }

    if !prop_names.is_empty() {
        let fam = fonts.families.entry(FontFamily::Proportional).or_default();
        for (i, name) in prop_names.into_iter().enumerate() {
            fam.insert(i, name);
        }
    }
    if !mono_names.is_empty() {
        let fam = fonts.families.entry(FontFamily::Monospace).or_default();
        for (i, name) in mono_names.into_iter().enumerate() {
            fam.insert(i, name);
        }
    }

    ctx.set_fonts(fonts);
}

#[cfg(windows)]
pub mod win11 {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::ffi::c_void;
    use std::mem::size_of;
    use windows::core::HSTRING;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_DEFAULT,
        DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DWM_WINDOW_CORNER_PREFERENCE,
    };
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};

    pub fn extract_hwnd(cc: &eframe::CreationContext<'_>) -> Option<isize> {
        let wh = cc.window_handle().ok()?;
        match wh.as_raw() {
            RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
            _ => None,
        }
    }

    pub fn apply_rounded_corners(hwnd: isize) {
        let pref: DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND;
        unsafe {
            let _ = DwmSetWindowAttribute(
                HWND(hwnd as *mut c_void),
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&pref as *const DWM_WINDOW_CORNER_PREFERENCE).cast::<c_void>(),
                size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
            );
        }
    }

    pub fn apply_border_color(hwnd: isize, rgb: Option<(u8, u8, u8)>) {
        let colorref: u32 = match rgb {
            Some((r, g, b)) => (r as u32) | ((g as u32) << 8) | ((b as u32) << 16),
            None => DWMWA_COLOR_DEFAULT,
        };
        unsafe {
            let _ = DwmSetWindowAttribute(
                HWND(hwnd as *mut c_void),
                DWMWA_BORDER_COLOR,
                (&colorref as *const u32).cast::<c_void>(),
                size_of::<u32>() as u32,
            );
        }
    }

    fn read_dwm_dword(value_name: &str) -> Option<u32> {
        let subkey = HSTRING::from(r"Software\Microsoft\Windows\DWM");
        let name = HSTRING::from(value_name);
        let mut data: u32 = 0;
        let mut size: u32 = size_of::<u32>() as u32;
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                &subkey,
                &name,
                RRF_RT_REG_DWORD,
                None,
                Some((&mut data as *mut u32).cast::<c_void>()),
                Some(&mut size),
            )
        };
        (status.0 == 0).then_some(data)
    }

    pub fn read_system_accent_color() -> Option<(u8, u8, u8)> {
        if let Some(v) = read_dwm_dword("AccentColor") {
            // AccentColor is stored as 0xAABBGGRR
            return Some(((v & 0xFF) as u8, ((v >> 8) & 0xFF) as u8, ((v >> 16) & 0xFF) as u8));
        }
        if let Some(v) = read_dwm_dword("ColorizationColor") {
            // ColorizationColor is stored as 0xAARRGGBB
            return Some((((v >> 16) & 0xFF) as u8, ((v >> 8) & 0xFF) as u8, (v & 0xFF) as u8));
        }
        None
    }
}

#[cfg(not(windows))]
pub mod win11 {
    pub fn extract_hwnd(_cc: &eframe::CreationContext<'_>) -> Option<isize> {
        None
    }
    pub fn apply_rounded_corners(_hwnd: isize) {}
    pub fn apply_border_color(_hwnd: isize, _rgb: Option<(u8, u8, u8)>) {}
    pub fn read_system_accent_color() -> Option<(u8, u8, u8)> {
        None
    }
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn reads_windows_accent_color() {
        let rgb = super::win11::read_system_accent_color();
        println!("Windows accent RGB: {rgb:?}");
        assert!(rgb.is_some(), "expected Windows DWM accent color");
    }
}
