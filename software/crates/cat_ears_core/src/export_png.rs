//! Pure-Rust composite PNG exporter with built-in 5x7 bitmap font (zero external font deps).

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

use crate::constants::{Rgba, EEG_BANDS};
use crate::dsp::DspConfig;
use crate::error::Result;
use crate::render_model::{
    ChannelRenderData, LiveRenderFrame, ReplayRenderFrame, ScopeCaptureResult, Theme, ViewConfig,
};

struct Canvas {
    w: usize,
    h: usize,
    pixels: Vec<u8>,
}

impl Canvas {
    fn new(w: usize, h: usize, bg: Rgba) -> Self {
        let mut pixels = vec![0u8; w * h * 4];
        for px in pixels.as_chunks_mut::<4>().0 {
            *px = bg.to_array();
        }
        Self { w, h, pixels }
    }

    #[inline]
    fn blend_px(&mut self, x: i32, y: i32, color: Rgba) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
            return;
        }
        let idx = (y as usize * self.w + x as usize) * 4;
        let a = color.0[3] as f32 / 255.0;
        let inv = 1.0 - a;
        self.pixels[idx] = (color.0[0] as f32 * a + self.pixels[idx] as f32 * inv) as u8;
        self.pixels[idx + 1] = (color.0[1] as f32 * a + self.pixels[idx + 1] as f32 * inv) as u8;
        self.pixels[idx + 2] = (color.0[2] as f32 * a + self.pixels[idx + 2] as f32 * inv) as u8;
        self.pixels[idx + 3] = 255;
    }

    fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: Rgba) {
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w).min(self.w as i32);
        let y1 = (y + h).min(self.h as i32);
        for py in y0..y1 {
            for px in x0..x1 {
                self.blend_px(px, py, color);
            }
        }
    }

    fn stroke_rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: Rgba) {
        self.draw_line(x, y, x + w, y, color);
        self.draw_line(x, y + h, x + w, y + h, color);
        self.draw_line(x, y, x, y + h, color);
        self.draw_line(x + w, y, x + w, y + h, color);
    }

    fn draw_line(&mut self, mut x0: i32, mut y0: i32, x1: i32, y1: i32, color: Rgba) {
        let dx = (x1 - x0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let dy = -(y1 - y0).abs();
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        loop {
            self.blend_px(x0, y0, color);
            if x0 == x1 && y0 == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x0 += sx;
            }
            if e2 <= dx {
                err += dx;
                y0 += sy;
            }
        }
    }

    fn draw_dashed_hline(&mut self, x0: i32, x1: i32, y: i32, color: Rgba, dash: i32, gap: i32) {
        let mut x = x0;
        let step = (dash + gap).max(1);
        while x < x1 {
            let end = (x + dash).min(x1);
            for px in x..end {
                self.blend_px(px, y, color);
            }
            x += step;
        }
    }

    fn draw_thick_line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, color: Rgba) {
        self.draw_line(x0, y0, x1, y1, color);
        self.draw_line(x0, y0 + 1, x1, y1 + 1, color);
    }

    fn fill_circle(&mut self, cx: i32, cy: i32, r: i32, color: Rgba) {
        let r2 = r * r;
        for dy in -r..=r {
            for dx in -r..=r {
                if dx * dx + dy * dy <= r2 {
                    self.blend_px(cx + dx, cy + dy, color);
                }
            }
        }
    }

    fn draw_text(&mut self, x: i32, y: i32, text: &str, color: Rgba, scale: i32) {
        let mut cur_x = x;
        for ch in text.chars() {
            let glyph = glyph_5x7(ch);
            for (row, &bits) in glyph.iter().enumerate() {
                for col in 0..5 {
                    if (bits & (1 << (4 - col))) != 0 {
                        self.fill_rect(
                            cur_x + col * scale,
                            y + row as i32 * scale,
                            scale,
                            scale,
                            color,
                        );
                    }
                }
            }
            cur_x += 6 * scale;
        }
    }

    fn save_png(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let file = File::create(path)?;
        let writer = BufWriter::new(file);
        let mut encoder = png::Encoder::new(writer, self.w as u32, self.h as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut png_writer = encoder.write_header()?;
        png_writer.write_image_data(&self.pixels)?;
        Ok(())
    }
}

struct Rect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

fn draw_waveform_panel(
    canvas: &mut Canvas,
    rect: Rect,
    ch: &ChannelRenderData,
    trace_color: Rgba,
    theme: Theme,
    show_time_axis: bool,
    playhead_frac: Option<f64>,
) {
    let Rect { x, y, w, h } = rect;
    let pal = theme.palette();
    canvas.fill_rect(x, y, w, h, pal.canvas_bg);

    let pad_l = 64;
    let pad_r = 16;
    let pad_t = 12;
    let pad_b = if show_time_axis { 24 } else { 10 };
    let plot_w = (w - pad_l - pad_r).max(10);
    let plot_h = (h - pad_t - pad_b).max(10);
    let y_span = (ch.y_max - ch.y_min).max(1e-6);
    let x_span = (ch.x_max - ch.x_min).max(1e-6);

    for &val in &ch.y_ticks {
        let frac = ((val - ch.y_min) / y_span).clamp(0.0, 1.0);
        let py = y + pad_t + ((1.0 - frac) * plot_h as f64) as i32;
        let line_col = if (val - ch.mid_val).abs() < 1e-6 {
            pal.grid_center
        } else {
            pal.grid_minor
        };
        canvas.draw_line(x + pad_l - 4, py, x + pad_l, py, pal.axis_text);
        canvas.draw_dashed_hline(x + pad_l, x + pad_l + plot_w, py, line_col, 2, 4);
        let lbl = if ch.is_raw_mode {
            format!("{val:.2}V")
        } else if val >= 0.0 {
            format!("+{val:.0}")
        } else {
            format!("{val:.0}")
        };
        canvas.draw_text(x + 8, py - 4, &lbl, pal.axis_text, 1);
    }

    if show_time_axis {
        let time_steps = 5;
        for s in 0..=time_steps {
            let frac = s as f64 / time_steps as f64;
            let px = x + pad_l + (frac * plot_w as f64) as i32;
            canvas.draw_line(px, y + pad_t + plot_h, px, y + pad_t + plot_h + 4, pal.axis_text);
            let t_lbl = format!("{:.1}s", ch.x_min + frac * x_span);
            canvas.draw_text(px - 14, y + pad_t + plot_h + 8, &t_lbl, pal.axis_text, 1);
        }
    }

    if let Some(frac) = playhead_frac {
        let px = x + pad_l + (frac.clamp(0.0, 1.0) * plot_w as f64) as i32;
        canvas.draw_line(px, y + pad_t, px, y + pad_t + plot_h, pal.cursor);
    }

    if ch.points.len() > 1 {
        let mut prev = None;
        for pt in &ch.points {
            let fx = ((pt.x - ch.x_min) / x_span).clamp(0.0, 1.0);
            let fy = ((pt.y.clamp(ch.y_min, ch.y_max) - ch.y_min) / y_span).clamp(0.0, 1.0);
            let px = x + pad_l + (fx * plot_w as f64) as i32;
            let py = y + pad_t + ((1.0 - fy) * plot_h as f64) as i32;
            if let Some((lx, ly)) = prev {
                canvas.draw_thick_line(lx, ly, px, py, trace_color);
            }
            prev = Some((px, py));
        }
    }
}

/// Export a composite live EEG + FFT PNG image matching the web viewer layout.
pub fn export_live_png(
    frame: &LiveRenderFrame,
    view: &ViewConfig,
    dsp: &DspConfig,
    path: &Path,
) -> Result<()> {
    let pal = view.theme.palette_with_accent(view.accent_rgb);
    let mut panel_count = 1; // FFT panel
    if frame.ch1.is_some() {
        panel_count += 1;
    }
    if frame.ch2.is_some() {
        panel_count += 1;
    }

    let out_w = 1200usize;
    let header_h = 46i32;
    let title_h = 24i32;
    let block_h = 248i32;
    let out_h = (header_h + panel_count * (title_h + block_h + 6) + 12) as usize;
    let mut canvas = Canvas::new(out_w, out_h, pal.export_bg);

    let header = format!(
        "EEGraph 2ch EEG Capture | {:?} | Notch {:?} | Fs={}Hz",
        dsp.filter_mode, dsp.notch_freq, frame.fs
    );
    canvas.draw_text(16, 15, &header, pal.export_title, 2);

    let mut cur_y = header_h;
    if let Some(ch1) = &frame.ch1 {
        let unit = if ch1.is_raw_mode { "V" } else { "uV" };
        let title = format!(
            "CH1 (J1/D0)  Vpp:{:.2} {}  RMS:{:.2} {}  DC:{:.3} V",
            ch1.stats.vpp, unit, ch1.stats.rms, unit, ch1.stats.dc_v
        );
        canvas.draw_text(16, cur_y + 6, &title, pal.export_sub, 1);
        draw_waveform_panel(
            &mut canvas,
            Rect {
                x: 16,
                y: cur_y + title_h,
                w: out_w as i32 - 32,
                h: block_h,
            },
            ch1,
            pal.ch1,
            view.theme,
            frame.ch2.is_none(),
            None,
        );
        cur_y += title_h + block_h + 6;
    }

    if let Some(ch2) = &frame.ch2 {
        let unit = if ch2.is_raw_mode { "V" } else { "uV" };
        let title = format!(
            "CH2 (J2/D1)  Vpp:{:.2} {}  RMS:{:.2} {}  DC:{:.3} V",
            ch2.stats.vpp, unit, ch2.stats.rms, unit, ch2.stats.dc_v
        );
        canvas.draw_text(16, cur_y + 6, &title, pal.export_sub, 1);
        draw_waveform_panel(
            &mut canvas,
            Rect {
                x: 16,
                y: cur_y + title_h,
                w: out_w as i32 - 32,
                h: block_h,
            },
            ch2,
            pal.ch2,
            view.theme,
            true,
            None,
        );
        cur_y += title_h + block_h + 6;
    }

    // FFT panel (0–60 Hz)
    let pk1 = frame
        .fft1
        .as_ref()
        .map(|f| format!("{:.1} Hz", f.spectrum.peak_hz))
        .unwrap_or_else(|| "-- Hz".to_string());
    let pk2 = frame
        .fft2
        .as_ref()
        .map(|f| format!("{:.1} Hz", f.spectrum.peak_hz))
        .unwrap_or_else(|| "-- Hz".to_string());
    let fft_title = format!("FFT (0-60 Hz)  CH1 Peak:{pk1}  CH2 Peak:{pk2}");
    canvas.draw_text(16, cur_y + 6, &fft_title, pal.export_sub, 1);

    let fx = 16i32;
    let fy = cur_y + title_h;
    let fw = out_w as i32 - 32;
    let fh = block_h;
    canvas.fill_rect(fx, fy, fw, fh, pal.canvas_bg);

    let pad_l = 52;
    let pad_r = 16;
    let pad_t = 18;
    let pad_b = 24;
    let plot_w = (fw - pad_l - pad_r).max(10);
    let plot_h = (fh - pad_t - pad_b).max(10);
    let f_max = 60.0;

    for b in &EEG_BANDS {
        let x1 = fx + pad_l + ((b.lo_hz / f_max) * plot_w as f64) as i32;
        let x2 = fx + pad_l + (((b.hi_hz.min(f_max)) / f_max) * plot_w as f64) as i32;
        let bg = if view.theme == Theme::Dark {
            b.bg_dark
        } else {
            b.bg_light
        };
        canvas.fill_rect(x1, fy + pad_t, (x2 - x1).max(1), plot_h, bg);
        canvas.draw_text((x1 + x2) / 2 - 4, fy + 5, &b.key[..1].to_ascii_uppercase(), pal.band_label, 1);
    }

    let y_max = frame.fft_y_max.max(5.0);
    for i in 0..=4 {
        let val = (y_max * i as f64) / 4.0;
        let py = fy + pad_t + ((1.0 - i as f64 / 4.0) * plot_h as f64) as i32;
        canvas.draw_line(fx + pad_l, py, fx + pad_l + plot_w, py, pal.grid_minor);
        canvas.draw_text(fx + 8, py - 4, &format!("{val:.0}"), pal.axis_text, 1);
    }
    for f in (0..=60).step_by(10) {
        let px = fx + pad_l + ((f as f64 / f_max) * plot_w as f64) as i32;
        canvas.draw_line(px, fy + pad_t, px, fy + pad_t + plot_h, pal.grid_minor);
        canvas.draw_text(px - 10, fy + pad_t + plot_h + 6, &format!("{f}Hz"), pal.axis_text, 1);
    }

    let plot_fft = |canvas: &mut Canvas, fft: &crate::dsp::EegFftResult, col: Rgba| {
        let mut prev = None;
        for k in 1..fft.spectrum.freqs.len() {
            let f = fft.spectrum.freqs[k];
            if f > f_max {
                break;
            }
            let px = fx + pad_l + ((f / f_max) * plot_w as f64) as i32;
            let frac = (fft.spectrum.amp[k] / y_max).clamp(0.0, 1.0);
            let py = fy + pad_t + ((1.0 - frac) * plot_h as f64) as i32;
            if let Some((lx, ly)) = prev {
                canvas.draw_thick_line(lx, ly, px, py, col);
            }
            prev = Some((px, py));
        }
    };
    if view.ch_view.show_ch1() {
        if let Some(f1) = &frame.fft1 {
            plot_fft(&mut canvas, f1, pal.ch1);
        }
    }
    if view.ch_view.show_ch2() {
        if let Some(f2) = &frame.fft2 {
            plot_fft(&mut canvas, f2, pal.ch2);
        }
    }

    canvas.save_png(path)
}

/// Export a composite high-speed oscilloscope capture (waveform + FFT) to PNG.
pub fn export_scope_png(
    cap: &ScopeCaptureResult,
    auto_zoom: bool,
    theme: Theme,
    path: &Path,
) -> Result<()> {
    export_scope_png_with_accent(cap, auto_zoom, theme, None, path)
}

/// Export a composite high-speed oscilloscope capture using an optional OS accent color.
pub fn export_scope_png_with_accent(
    cap: &ScopeCaptureResult,
    auto_zoom: bool,
    theme: Theme,
    accent_rgb: Option<[u8; 3]>,
    path: &Path,
) -> Result<()> {
    let pal = theme.palette_with_accent(accent_rgb);
    let rd = cap.build_render_data(auto_zoom);
    let out_w = 1200usize;
    let out_h = 560usize;
    let mut canvas = Canvas::new(out_w, out_h, pal.export_bg);

    let pk_txt = match (rd.peak_khz, rd.peak_mv) {
        (Some(khz), Some(mv)) => format!("{khz:.2} kHz ({mv:.2} mV)"),
        _ => "--".to_string(),
    };
    let header = format!(
        "EEGraph Scope | CH{} | Fs={:.1} kSPS | Vpp={:.4}V | Peak={}",
        cap.ch.as_u8(),
        cap.fs as f64 / 1000.0,
        cap.vpp,
        pk_txt
    );
    canvas.draw_text(16, 15, &header, pal.export_title, 2);

    // Top waveform box
    let wx = 16i32;
    let wy = 44i32;
    let ww = out_w as i32 - 32;
    let wh = 240i32;
    canvas.fill_rect(wx, wy, ww, wh, pal.canvas_bg);
    canvas.stroke_rect(wx, wy, ww, wh, pal.export_border);
    let pad_l = 66;
    let pad_r = 16;
    let pad_t = 14;
    let pad_b = 24;
    let pw = (ww - pad_l - pad_r).max(10);
    let ph = (wh - pad_t - pad_b).max(10);
    let y_span = (rd.wave_y_max - rd.wave_y_min).max(1e-6);
    for i in 0..=4 {
        let val = rd.wave_y_min + y_span * i as f64 / 4.0;
        let py = wy + pad_t + ((1.0 - i as f64 / 4.0) * ph as f64) as i32;
        canvas.draw_line(wx + pad_l, py, wx + pad_l + pw, py, pal.grid_minor);
        canvas.draw_text(wx + 6, py - 4, &format!("{val:.3}V"), pal.axis_text, 1);
    }
    let trace_col = if cap.ch.as_u8() == 2 { pal.ch2 } else { pal.ch1 };
    let mut prev = None;
    for pt in &rd.wave_points {
        let fx = (pt.x / rd.wave_x_max_ms.max(1e-6)).clamp(0.0, 1.0);
        let fy = ((pt.y - rd.wave_y_min) / y_span).clamp(0.0, 1.0);
        let px = wx + pad_l + (fx * pw as f64) as i32;
        let py = wy + pad_t + ((1.0 - fy) * ph as f64) as i32;
        if let Some((lx, ly)) = prev {
            canvas.draw_line(lx, ly, px, py, trace_col);
        }
        prev = Some((px, py));
    }

    // Bottom FFT box
    let fx = 16i32;
    let fy = 300i32;
    let fw = out_w as i32 - 32;
    let fh = 240i32;
    canvas.fill_rect(fx, fy, fw, fh, pal.canvas_bg);
    canvas.stroke_rect(fx, fy, fw, fh, pal.export_border);
    let fpw = (fw - pad_l - pad_r).max(10);
    let fph = (fh - pad_t - pad_b).max(10);
    for i in 0..=4 {
        let mv = rd.fft_y_max_mv * i as f64 / 4.0;
        let py = fy + pad_t + ((1.0 - i as f64 / 4.0) * fph as f64) as i32;
        canvas.draw_dashed_hline(fx + pad_l, fx + pad_l + fpw, py, pal.grid_minor, 2, 4);
        canvas.draw_text(fx + 6, py - 4, &format!("{mv:.1}mV"), pal.axis_text, 1);
    }
    let mut prev_f = None;
    for pt in &rd.fft_points {
        let frac_x = (pt.x / rd.fft_x_max_khz.max(1e-6)).clamp(0.0, 1.0);
        let frac_y = (pt.y / rd.fft_y_max_mv.max(1e-6)).clamp(0.0, 1.0);
        let px = fx + pad_l + (frac_x * fpw as f64) as i32;
        let py = fy + pad_t + ((1.0 - frac_y) * fph as f64) as i32;
        if let Some((lx, ly)) = prev_f {
            canvas.draw_line(lx, ly, px, py, pal.scope_fft);
        }
        prev_f = Some((px, py));
    }
    if let (Some(pkhz), Some(pmv)) = (rd.peak_khz, rd.peak_mv) {
        let px = fx + pad_l + ((pkhz / rd.fft_x_max_khz.max(1e-6)).clamp(0.0, 1.0) * fpw as f64) as i32;
        let py = fy + pad_t + ((1.0 - (pmv / rd.fft_y_max_mv.max(1e-6)).clamp(0.0, 1.0)) * fph as f64) as i32;
        canvas.fill_circle(px, py, 4, pal.scope_peak_dot);
        canvas.draw_text(px + 8, (py - 8).max(fy + 4), &pk_txt, pal.scope_peak_text, 1);
    }

    canvas.save_png(path)
}

/// Export a replay snapshot (CH1/CH2 around playhead) to PNG.
pub fn export_replay_png(
    frame: &ReplayRenderFrame,
    view: &ViewConfig,
    dsp: &DspConfig,
    path: &Path,
) -> Result<()> {
    let pal = view.theme.palette_with_accent(view.accent_rgb);
    let mut panel_count = 0i32;
    if frame.ch1.is_some() {
        panel_count += 1;
    }
    if frame.ch2.is_some() {
        panel_count += 1;
    }
    panel_count = panel_count.max(1);

    let out_w = 1200usize;
    let header_h = 46i32;
    let title_h = 24i32;
    let block_h = 250i32;
    let out_h = (header_h + panel_count * (title_h + block_h + 6) + 12) as usize;
    let mut canvas = Canvas::new(out_w, out_h, pal.export_bg);

    let header = format!(
        "EEGraph Replay | {} | t={:.1}s | {:?} | Fs={}Hz",
        frame.session_name, frame.playhead_s, dsp.filter_mode, frame.fs
    );
    canvas.draw_text(16, 15, &header, pal.export_title, 2);

    let mut cur_y = header_h;
    if let Some(ch1) = &frame.ch1 {
        let unit = if ch1.is_raw_mode { "V" } else { "uV" };
        let title = format!(
            "CH1  Vpp:{:.2} {}  RMS:{:.2} {}  DC:{:.3} V",
            ch1.stats.vpp, unit, ch1.stats.rms, unit, ch1.stats.dc_v
        );
        canvas.draw_text(16, cur_y + 6, &title, pal.export_sub, 1);
        draw_waveform_panel(
            &mut canvas,
            Rect {
                x: 16,
                y: cur_y + title_h,
                w: out_w as i32 - 32,
                h: block_h,
            },
            ch1,
            pal.ch1,
            view.theme,
            frame.ch2.is_none(),
            Some(0.5),
        );
        cur_y += title_h + block_h + 6;
    }
    if let Some(ch2) = &frame.ch2 {
        let unit = if ch2.is_raw_mode { "V" } else { "uV" };
        let title = format!(
            "CH2  Vpp:{:.2} {}  RMS:{:.2} {}  DC:{:.3} V",
            ch2.stats.vpp, unit, ch2.stats.rms, unit, ch2.stats.dc_v
        );
        canvas.draw_text(16, cur_y + 6, &title, pal.export_sub, 1);
        draw_waveform_panel(
            &mut canvas,
            Rect {
                x: 16,
                y: cur_y + title_h,
                w: out_w as i32 - 32,
                h: block_h,
            },
            ch2,
            pal.ch2,
            view.theme,
            true,
            Some(0.5),
        );
    }

    canvas.save_png(path)
}

/// Minimal built-in 5x7 ASCII bitmap font for PNG axis ticks and headers.
fn glyph_5x7(c: char) -> [u8; 7] {
    match c.to_ascii_uppercase() {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x11, 0x19, 0x15, 0x13, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        ',' => [0x00, 0x00, 0x00, 0x00, 0x0C, 0x04, 0x08],
        ':' => [0x00, 0x0C, 0x0C, 0x00, 0x0C, 0x0C, 0x00],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '+' => [0x00, 0x04, 0x04, 0x1F, 0x04, 0x04, 0x00],
        '=' => [0x00, 0x00, 0x1F, 0x00, 0x1F, 0x00, 0x00],
        '/' => [0x01, 0x01, 0x02, 0x04, 0x08, 0x10, 0x10],
        '|' => [0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        '(' => [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02],
        ')' => [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08],
        '_' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1F],
        _ => [0x00; 7],
    }
}
