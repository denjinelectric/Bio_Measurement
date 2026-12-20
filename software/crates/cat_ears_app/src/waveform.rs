//! Custom borderless waveform, FFT, high-speed scope, and timeline scrubber canvases.

use cat_ears_core::{
    ChannelRenderData, EegFftResult, OverviewBin, ReplayEvent, ScopeCaptureResult, EEG_BANDS,
};
use egui::{pos2, vec2, Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui};

use crate::theme::UiColors;

/// Draw a crisp 1px horizontal dashed voltage guide line (`dash=2px / gap=4px`).
pub fn draw_dashed_hline(painter: &Painter, x0: f32, x1: f32, y: f32, color: Color32) {
    let mut x = x0;
    let dash = 2.0_f32;
    let gap = 4.0_f32;
    let stroke = Stroke::new(1.0_f32, color);
    while x < x1 {
        let end = (x + dash).min(x1);
        painter.line_segment([pos2(x, y), pos2(end, y)], stroke);
        x += dash + gap;
    }
}

/// Parameters for drawing a single borderless EEG waveform channel.
pub struct ChannelPlotOptions<'a> {
    pub label: &'a str,
    pub subtitle: Option<String>,
    pub color: Color32,
    pub stroke_width: f32,
    pub show_guides: bool,
    pub show_time_axis: bool,
    pub time_label_mode: TimeLabelMode,
    pub playhead_frac: Option<f32>,
    pub show_playhead_triangle: bool,
}

#[derive(Debug, Clone, Copy)]
pub enum TimeLabelMode {
    RelativeSeconds,
    AbsoluteHms,
}

/// Draw one borderless EEG channel directly onto the L0 canvas.
pub fn draw_eeg_channel(
    ui: &mut Ui,
    rect: Rect,
    data: &ChannelRenderData,
    opts: ChannelPlotOptions<'_>,
    colors: &UiColors,
) {
    let painter = ui.painter_at(rect);
    let pad_l = 58.0;
    let pad_r = 18.0;
    let pad_t = 22.0;
    let pad_b = if opts.show_time_axis { 26.0 } else { 8.0 };

    let plot = Rect::from_min_max(
        pos2(rect.left() + pad_l, rect.top() + pad_t),
        pos2((rect.right() - pad_r).max(rect.left() + pad_l + 20.0), (rect.bottom() - pad_b).max(rect.top() + pad_t + 20.0)),
    );

    // Top-left subtle channel title + live reading
    painter.text(
        pos2(plot.left(), rect.top() + 4.0),
        Align2::LEFT_TOP,
        opts.label,
        FontId::proportional(11.5),
        opts.color,
    );
    if let Some(sub) = opts.subtitle {
        painter.text(
            pos2(plot.left() + 34.0, rect.top() + 4.0),
            Align2::LEFT_TOP,
            sub,
            FontId::monospace(11.0),
            colors.text_secondary,
        );
    }

    // Fixed-slot status badges so flickering SAT never shifts HOLD / SETTLE
    let mut badge_x = plot.right();
    for (active, text, bw, col) in [
        (data.saturated, "SAT", 40.0_f32, colors.danger),
        (data.settling, "SETTLE", 56.0_f32, colors.primary),
        (data.hold, "HOLD", 46.0_f32, colors.ch2),
    ] {
        let br = Rect::from_min_size(pos2(badge_x - bw, rect.top() + 2.0), vec2(bw, 16.0));
        if active {
            painter.rect_filled(br, CornerRadius::same(4), col.linear_multiply(0.22));
            painter.text(br.center(), Align2::CENTER_CENTER, text, FontId::monospace(9.5), col);
        }
        badge_x -= bw + 6.0;
    }

    let y_span = (data.y_max - data.y_min).max(1e-6);
    let x_span = (data.x_max - data.x_min).max(1e-6);

    // Horizontal dashed voltage guide lines & minimal left ticks
    let label_indices: Vec<usize> = if data.y_ticks.len() == 5 {
        vec![0, 2, 4]
    } else {
        (0..data.y_ticks.len()).collect()
    };
    for (i, &val) in data.y_ticks.iter().enumerate() {
        let frac = ((val - data.y_min) / y_span).clamp(0.0, 1.0) as f32;
        let py = plot.bottom() - frac * plot.height();
        let is_mid = (val - data.mid_val).abs() < 1e-6;
        let guide_col = if is_mid {
            colors.guide_zero
        } else {
            colors.guide_normal
        };
        if opts.show_guides {
            draw_dashed_hline(&painter, plot.left(), plot.right(), py, guide_col);
        }

        if label_indices.contains(&i) {
            painter.line_segment(
                [pos2(plot.left() - 6.0, py), pos2(plot.left() - 2.0, py)],
                Stroke::new(1.0_f32, colors.text_secondary.linear_multiply(0.6)),
            );
            let txt = if data.is_raw_mode {
                format!("{val:.2}V")
            } else if val.abs() < 1e-6 {
                "0 µV".to_string()
            } else if val > 0.0 {
                format!("+{val:.0} µV")
            } else {
                format!("{val:.0} µV")
            };
            painter.text(
                pos2(plot.left() - 10.0, py),
                Align2::RIGHT_CENTER,
                txt,
                FontId::monospace(10.5),
                colors.text_secondary,
            );
        }
    }

    // Bottom time axis (drawn ONLY on bottom visible channel)
    if opts.show_time_axis {
        let steps = if (x_span - 30.0).abs() < 0.5 { 6 } else { 5 };
        for s in 0..=steps {
            let frac = s as f32 / steps as f32;
            let px = plot.left() + frac * plot.width();
            painter.line_segment(
                [pos2(px, plot.bottom() + 2.0), pos2(px, plot.bottom() + 6.0)],
                Stroke::new(1.0_f32, colors.text_secondary.linear_multiply(0.6)),
            );
            let t_lbl = match opts.time_label_mode {
                TimeLabelMode::RelativeSeconds => format!("{:.0}s", frac as f64 * x_span),
                TimeLabelMode::AbsoluteHms => {
                    let sec = (data.x_min + frac as f64 * x_span).max(0.0);
                    format_mmss(sec)
                }
            };
            painter.text(
                pos2(px, plot.bottom() + 9.0),
                Align2::CENTER_TOP,
                t_lbl,
                FontId::monospace(10.5),
                colors.text_secondary,
            );
        }
    }

    // Waveform polyline (1.5px anti-aliased)
    if data.points.len() > 1 {
        let wave_painter = ui.painter_at(plot.expand(1.0));
        let pts: Vec<Pos2> = data
            .points
            .iter()
            .map(|pt| {
                let fx = ((pt.x - data.x_min) / x_span).clamp(0.0, 1.0) as f32;
                let fy = ((pt.y.clamp(data.y_min, data.y_max) - data.y_min) / y_span).clamp(0.0, 1.0) as f32;
                pos2(plot.left() + fx * plot.width(), plot.bottom() - fy * plot.height())
            })
            .collect();
        wave_painter.add(Shape::line(pts, Stroke::new(opts.stroke_width.clamp(0.8, 4.0), opts.color)));
    }

    // Optional vertical playhead line (replay mode)
    if let Some(frac) = opts.playhead_frac {
        let px = plot.left() + frac.clamp(0.0, 1.0) * plot.width();
        let top_y = if opts.show_playhead_triangle {
            plot.top() - 8.0
        } else {
            rect.top()
        };
        let bot_y = if opts.show_time_axis {
            plot.bottom()
        } else {
            rect.bottom()
        };
        painter.line_segment([pos2(px, top_y), pos2(px, bot_y)], Stroke::new(1.5_f32, colors.playhead));
        if opts.show_playhead_triangle {
            let tri = vec![
                pos2(px - 4.0, top_y - 3.0),
                pos2(px + 4.0, top_y - 3.0),
                pos2(px, top_y + 3.0),
            ];
            painter.add(Shape::convex_polygon(tri, colors.playhead, Stroke::NONE));
        }
    }
}

/// Draw the 1-channel 4096-point high-speed oscilloscope canvas (horizontal axis in `ms`).
pub fn draw_scope_canvas(
    ui: &mut Ui,
    rect: Rect,
    capture: Option<&ScopeCaptureResult>,
    auto_zoom: bool,
    stroke_width: f32,
    show_guides: bool,
    colors: &UiColors,
) {
    let painter = ui.painter_at(rect);
    let pad_l = 64.0;
    let pad_r = 20.0;
    let pad_t = 30.0;
    let pad_b = 30.0;

    let plot = Rect::from_min_max(
        pos2(rect.left() + pad_l, rect.top() + pad_t),
        pos2((rect.right() - pad_r).max(rect.left() + pad_l + 20.0), (rect.bottom() - pad_b).max(rect.top() + pad_t + 20.0)),
    );

    let Some(cap) = capture else {
        painter.text(
            plot.center(),
            Align2::CENTER_CENTER,
            "右パネルの「ワンショット捕捉」を押すと 4096点 生ADC波形を表示します",
            FontId::proportional(13.0),
            colors.text_secondary,
        );
        return;
    };

    let rd = cap.build_render_data(auto_zoom);
    let header = format!(
        "CH{} · {:.0} kSPS · {} pts  Vpp {:.4}V  RMS {:.2}mV",
        cap.ch.as_u8(),
        cap.fs as f64 / 1000.0,
        cap.n,
        cap.vpp,
        cap.vrms * 1000.0
    );
    painter.text(
        pos2(plot.left(), rect.top() + 8.0),
        Align2::LEFT_TOP,
        header,
        FontId::monospace(10.5),
        colors.text_secondary,
    );
    if plot.width() >= 560.0 {
        if let (Some(khz), Some(mv)) = (rd.peak_khz, rd.peak_mv) {
            painter.text(
                pos2(plot.right(), rect.top() + 8.0),
                Align2::RIGHT_TOP,
                format!("Peak: {khz:.2} kHz ({mv:.2} mV)"),
                FontId::monospace(10.5),
                colors.primary,
            );
        }
    }

    let y_span = (rd.wave_y_max - rd.wave_y_min).max(1e-6);
    for i in 0..=4 {
        let frac = i as f32 / 4.0;
        let val = rd.wave_y_min + y_span * frac as f64;
        let py = plot.bottom() - frac * plot.height();
        let guide = if i == 2 {
            colors.guide_zero
        } else {
            colors.guide_normal
        };
        if show_guides {
            draw_dashed_hline(&painter, plot.left(), plot.right(), py, guide);
        }
        painter.line_segment(
            [pos2(plot.left() - 6.0, py), pos2(plot.left() - 2.0, py)],
            Stroke::new(1.0_f32, colors.text_secondary.linear_multiply(0.6)),
        );
        painter.text(
            pos2(plot.left() - 10.0, py),
            Align2::RIGHT_CENTER,
            format!("{val:.3} V"),
            FontId::monospace(10.5),
            colors.text_secondary,
        );
    }

    let total_ms = rd.wave_x_max_ms.max(1e-6);
    for i in 0..=4 {
        let frac = i as f32 / 4.0;
        let px = plot.left() + frac * plot.width();
        painter.line_segment(
            [pos2(px, plot.bottom() + 2.0), pos2(px, plot.bottom() + 6.0)],
            Stroke::new(1.0_f32, colors.text_secondary.linear_multiply(0.6)),
        );
        painter.text(
            pos2(px, plot.bottom() + 9.0),
            Align2::CENTER_TOP,
            format!("{:.1} ms", total_ms * frac as f64),
            FontId::monospace(10.5),
            colors.text_secondary,
        );
    }

    if rd.wave_points.len() > 1 {
        let trace_col = if cap.ch.as_u8() == 2 {
            colors.ch2
        } else {
            colors.ch1
        };
        let wave_painter = ui.painter_at(plot.expand(1.0));
        let pts: Vec<Pos2> = rd
            .wave_points
            .iter()
            .map(|pt| {
                let fx = (pt.x / total_ms).clamp(0.0, 1.0) as f32;
                let fy = ((pt.y - rd.wave_y_min) / y_span).clamp(0.0, 1.0) as f32;
                pos2(plot.left() + fx * plot.width(), plot.bottom() - fy * plot.height())
            })
            .collect();
        wave_painter.add(Shape::line(pts, Stroke::new(stroke_width.clamp(0.8, 4.0), trace_col)));
    }
}

/// Parameters for the optional 0–60 Hz FFT spectrum strip.
pub struct FftStripOptions<'a> {
    pub fft1: Option<&'a EegFftResult>,
    pub fft2: Option<&'a EegFftResult>,
    pub y_max: f64,
    pub show_ch1: bool,
    pub show_ch2: bool,
    pub stroke_width: f32,
    pub show_guides: bool,
}

/// Optional borderless 0–60 Hz FFT spectrum strip (toggled via `詳細DSP ▾`).
pub fn draw_fft_strip(ui: &mut Ui, rect: Rect, opts: FftStripOptions<'_>, colors: &UiColors) {
    let FftStripOptions {
        fft1,
        fft2,
        y_max,
        show_ch1,
        show_ch2,
        stroke_width,
        show_guides,
    } = opts;
    let painter = ui.painter_at(rect);
    let pad_l = 58.0;
    let pad_r = 18.0;
    let pad_t = 20.0;
    let pad_b = 22.0;
    let plot = Rect::from_min_max(
        pos2(rect.left() + pad_l, rect.top() + pad_t),
        pos2((rect.right() - pad_r).max(rect.left() + pad_l + 20.0), (rect.bottom() - pad_b).max(rect.top() + pad_t + 20.0)),
    );

    let f_max = 60.0_f64;
    for b in &EEG_BANDS {
        let x1 = plot.left() + ((b.lo_hz / f_max) as f32) * plot.width();
        let x2 = plot.left() + ((b.hi_hz.min(f_max) / f_max) as f32) * plot.width();
        let bg = if colors.is_dark { b.bg_dark } else { b.bg_light };
        let col = Color32::from_rgba_unmultiplied(bg.0[0], bg.0[1], bg.0[2], bg.0[3]);
        painter.rect_filled(
            Rect::from_min_max(pos2(x1, plot.top()), pos2(x2, plot.bottom())),
            CornerRadius::ZERO,
            col,
        );
        // Subtle 1px monochrome divider at upper band boundary
        painter.line_segment(
            [pos2(x2, plot.top()), pos2(x2, plot.bottom())],
            Stroke::new(1.0_f32, colors.guide_normal),
        );
        painter.text(
            pos2((x1 + x2) * 0.5, rect.top() + 4.0),
            Align2::CENTER_TOP,
            b.short_label,
            FontId::proportional(10.5),
            colors.text_secondary,
        );
    }

    // Subtle peak frequency readout in top-right corner
    let mut peak_parts = Vec::new();
    if show_ch1 {
        if let Some(f1) = fft1 {
            peak_parts.push(format!("CH1 {:.1} Hz", f1.spectrum.peak_hz));
        }
    }
    if show_ch2 {
        if let Some(f2) = fft2 {
            peak_parts.push(format!("CH2 {:.1} Hz", f2.spectrum.peak_hz));
        }
    }
    if !peak_parts.is_empty() {
        painter.text(
            pos2(plot.right(), rect.top() + 4.0),
            Align2::RIGHT_TOP,
            peak_parts.join(" · "),
            FontId::monospace(10.0),
            colors.text_secondary,
        );
    }

    let ym = y_max.max(5.0);
    for i in 0..=2 {
        let frac = i as f32 / 2.0;
        let py = plot.bottom() - frac * plot.height();
        if show_guides {
            draw_dashed_hline(&painter, plot.left(), plot.right(), py, colors.guide_normal);
        }
        painter.text(
            pos2(plot.left() - 10.0, py),
            Align2::RIGHT_CENTER,
            format!("{:.0}", ym * frac as f64),
            FontId::monospace(10.0),
            colors.text_secondary,
        );
    }
    for f in (0..=60).step_by(10) {
        let px = plot.left() + (f as f32 / f_max as f32) * plot.width();
        painter.text(
            pos2(px, plot.bottom() + 4.0),
            Align2::CENTER_TOP,
            format!("{f}Hz"),
            FontId::monospace(10.0),
            colors.text_secondary,
        );
    }

    let plot_trace = |fft: &EegFftResult, col: Color32| {
        let pts: Vec<Pos2> = (1..fft.spectrum.freqs.len())
            .filter_map(|k| {
                let f = fft.spectrum.freqs[k];
                if f > f_max {
                    return None;
                }
                let fx = (f / f_max) as f32;
                let fy = (fft.spectrum.amp[k] / ym).clamp(0.0, 1.0) as f32;
                Some(pos2(plot.left() + fx * plot.width(), plot.bottom() - fy * plot.height()))
            })
            .collect();
        if pts.len() > 1 {
            painter.add(Shape::line(pts, Stroke::new(stroke_width.clamp(0.8, 4.0), col)));
        }
    };

    if show_ch1 {
        if let Some(f1) = fft1 {
            plot_trace(f1, colors.ch1);
        }
    }
    if show_ch2 {
        if let Some(f2) = fft2 {
            plot_trace(f2, colors.ch2);
        }
    }
}

/// Parameters for the interactive replay overview timeline scrubber.
pub struct OverviewScrubberOptions<'a> {
    pub width: f32,
    pub height: f32,
    pub bins: &'a [OverviewBin],
    pub events: &'a [ReplayEvent],
    pub playhead_s: f64,
    pub duration_s: f64,
    pub win_s: f64,
}

/// Interactive replay overview timeline bar with orange window highlight & playhead.
/// Returns `Some(target_seconds)` when clicked or dragged.
pub fn draw_overview_scrubber(
    ui: &mut Ui,
    opts: OverviewScrubberOptions<'_>,
    colors: &UiColors,
) -> Option<f64> {
    let OverviewScrubberOptions {
        width,
        height,
        bins,
        events,
        playhead_s,
        duration_s,
        win_s,
    } = opts;
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click_and_drag());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let painter = ui.painter_at(rect);

    painter.rect_filled(rect, CornerRadius::same(6), colors.l1);
    painter.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0_f32, colors.guide_normal),
        egui::StrokeKind::Inside,
    );

    let dur = duration_s.max(0.1);
    if bins.len() > 1 {
        let mut max_rms = 20.0_f64;
        for b in bins {
            if b.ch1_rms_uv > max_rms && b.ch1_rms_uv < 5000.0 {
                max_rms = b.ch1_rms_uv;
            }
            if b.ch2_rms_uv > max_rms && b.ch2_rms_uv < 5000.0 {
                max_rms = b.ch2_rms_uv;
            }
        }
        let pts: Vec<Pos2> = bins
            .iter()
            .map(|b| {
                let fx = (b.t / dur).clamp(0.0, 1.0) as f32;
                let fy = (b.ch1_rms_uv.max(b.ch2_rms_uv) / max_rms).clamp(0.0, 1.0) as f32;
                pos2(rect.left() + fx * rect.width(), rect.bottom() - 4.0 - fy * (rect.height() - 8.0))
            })
            .collect();
        painter.add(Shape::line(pts, Stroke::new(1.0_f32, colors.text_secondary.linear_multiply(0.55))));
    }

    // Event marker vertical ticks
    for ev in events {
        let fx = (ev.elapsed_s / dur).clamp(0.0, 1.0) as f32;
        let ex = rect.left() + fx * rect.width();
        painter.line_segment(
            [pos2(ex, rect.top() + 3.0), pos2(ex, rect.bottom() - 3.0)],
            Stroke::new(1.0_f32, colors.primary.linear_multiply(0.45)),
        );
    }

    // Active view window shade + orange edge brackets
    let x_start = rect.left() + (((playhead_s - win_s * 0.5) / dur).clamp(0.0, 1.0) as f32) * rect.width();
    let x_end = rect.left() + (((playhead_s + win_s * 0.5) / dur).clamp(0.0, 1.0) as f32) * rect.width();
    let win_rect = Rect::from_min_max(pos2(x_start, rect.top()), pos2(x_end.max(x_start + 6.0), rect.bottom()));
    painter.rect_filled(win_rect, CornerRadius::same(3), colors.primary.linear_multiply(0.18));
    painter.line_segment([win_rect.left_top(), win_rect.left_bottom()], Stroke::new(2.0_f32, colors.primary));
    painter.line_segment([win_rect.right_top(), win_rect.right_bottom()], Stroke::new(2.0_f32, colors.primary));

    // Playhead cursor
    let cx = rect.left() + ((playhead_s / dur).clamp(0.0, 1.0) as f32) * rect.width();
    painter.line_segment([pos2(cx, rect.top() - 2.0), pos2(cx, rect.bottom() + 2.0)], Stroke::new(1.5_f32, colors.playhead));
    let tri = vec![
        pos2(cx - 3.5, rect.top() - 4.0),
        pos2(cx + 3.5, rect.top() - 4.0),
        pos2(cx, rect.top() + 1.5),
    ];
    painter.add(Shape::convex_polygon(tri, colors.playhead, Stroke::NONE));

    if resp.clicked() || resp.dragged() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let frac = ((pos.x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0) as f64;
            return Some(frac * dur);
        }
    }
    None
}

pub fn format_mmss(sec: f64) -> String {
    let s = sec.max(0.0).floor() as u64;
    let m = (s / 60) % 60;
    let h = s / 3600;
    let rem = s % 60;
    if h > 0 {
        format!("{h:02}:{m:02}:{rem:02}")
    } else {
        format!("{m:02}:{rem:02}")
    }
}

pub fn format_hms_tenths(sec: f64) -> String {
    let s = sec.max(0.0);
    let total_s = s.floor() as u64;
    let h = total_s / 3600;
    let m = (total_s % 3600) / 60;
    let rem = s - (h * 3600 + m * 60) as f64;
    if h > 0 {
        format!("{h:02}:{m:02}:{rem:04.1}")
    } else {
        format!("{m:02}:{rem:04.1}")
    }
}

pub fn format_timer_hms(sec: f64) -> String {
    let s = sec.max(0.0).floor() as u64;
    let h = s / 3600;
    let m = (s % 3600) / 60;
    let rem = s % 60;
    format!("{h:02}:{m:02}:{rem:02}")
}
