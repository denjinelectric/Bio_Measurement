//! Replay view: left waveforms + overview timeline + transport bar, right session/events/snapshots panel.

use egui::{vec2, Align, CornerRadius, Layout, RichText, TextEdit};

use crate::app::{CameraZoomSource, CatEarsApp};
use crate::panels::live_bar::draw_detail_dsp_popover;
use crate::theme::UiColors;
use crate::waveform::{
    draw_eeg_channel, draw_fft_strip, draw_overview_scrubber, format_hms_tenths, format_mmss,
    ChannelPlotOptions, FftStripOptions, OverviewScrubberOptions, TimeLabelMode,
};
use crate::widgets::{
    borderless_dropdown, circle_action_button, fluent_list_card, section_heading, surface_button,
    Icon,
};

pub fn draw_replay_view(app: &mut CatEarsApp, ctx: &egui::Context, colors: &UiColors) {
    // Fixed-width right panel (304px, L1)
    let side_frame = egui::Frame::new()
        .fill(colors.l1)
        .inner_margin(egui::Margin {
            left: 16,
            right: 16,
            top: 14,
            bottom: 16,
        });

    egui::SidePanel::right("replay_side_panel")
        .exact_width(304.0)
        .resizable(false)
        .frame(side_frame)
        .show(ctx, |ui| {
            // Session picker row
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let cur_name = if app.selected_session.is_empty() {
                    "(セッション選択)".to_string()
                } else {
                    app.selected_session
                        .strip_prefix("session_")
                        .unwrap_or(&app.selected_session)
                        .to_string()
                };
                let drop_w = (ui.available_width() - 64.0 - 12.0).max(120.0);
                borderless_dropdown(ui, "rep_sess_sel", &cur_name, drop_w, 30.0, colors, |ui| {
                    if app.sessions.is_empty() {
                        ui.label(RichText::new("(記録済みセッションなし)").color(colors.text_secondary));
                    } else {
                        for s in &app.sessions.clone() {
                            let label = format!(
                                "{} ({})",
                                s.session_name.strip_prefix("session_").unwrap_or(&s.session_name),
                                format_mmss(s.duration_s)
                            );
                            if ui
                                .selectable_label(app.selected_session == s.session_name, label)
                                .clicked()
                            {
                                app.load_replay_session(&s.session_name);
                            }
                        }
                    }
                });
                if surface_button(ui, "", Some(Icon::Refresh), false, Some(30.0), 30.0, colors)
                    .on_hover_text("セッション一覧を更新")
                    .clicked()
                {
                    app.refresh_sessions();
                }
                let cur_dir_full = app.backend.recorder.output_dir().display().to_string();
                if surface_button(ui, "", Some(Icon::Folder), false, Some(30.0), 30.0, colors)
                    .on_hover_text(format!("データ参照フォルダを変更\n現在: {cur_dir_full}"))
                    .clicked()
                {
                    app.pick_recordings_dir();
                }
            });

            ui.add_space(4.0);
            let cur_dir_full = app.backend.recorder.output_dir().display().to_string();
            let short_dir = app.short_recordings_dir_label();
            ui.label(
                RichText::new(format!("参照先: {short_dir}"))
                    .monospace()
                    .size(10.5)
                    .color(colors.text_secondary),
            )
            .on_hover_text(cur_dir_full);

            ui.add_space(12.0);

            let has_video = app.replay_video.has_video();
            let frames = app.backend.replay.frames().to_vec();
            let playhead = app.backend.replay.playhead_s();

            // Pinned 16:9 synchronized preview (VIDEO playback or nearest SNAP)
            if has_video || !frames.is_empty() {
                if !has_video {
                    if let Some(nf) = app.backend.replay.nearest_frame(playhead).cloned() {
                        app.load_snapshot_preview(&nf.filepath);
                    }
                }
                let prev_w = ui.available_width();
                let prev_h = (prev_w * 9.0 / 16.0).round();
                let (prev_r, prev_resp) = ui.allocate_exact_size(vec2(prev_w, prev_h), egui::Sense::click());
                ui.painter().rect_filled(prev_r, CornerRadius::same(8), colors.l0);

                let tex_opt = if has_video {
                    app.replay_video.update_for_playhead(playhead, ctx)
                } else {
                    app.replay_snap_texture.as_ref()
                };
                if let Some(tex) = tex_opt {
                    let tex_sz = tex.size_vec2();
                    let draw_rect = if tex_sz.x > 0.0 && tex_sz.y > 0.0 {
                        let scale = (prev_r.width() / tex_sz.x).min(prev_r.height() / tex_sz.y);
                        egui::Rect::from_center_size(prev_r.center(), tex_sz * scale)
                    } else {
                        prev_r
                    };
                    egui::Image::new(tex)
                        .corner_radius(CornerRadius::same(8))
                        .paint_at(ui, draw_rect);
                } else {
                    ui.painter().text(
                        prev_r.center(),
                        egui::Align2::CENTER_CENTER,
                        if has_video {
                            "動画読込中..."
                        } else {
                            "スナップショット読込中..."
                        },
                        egui::FontId::proportional(11.5),
                        colors.text_secondary,
                    );
                }

                let badge_txt = if has_video { "VIDEO" } else { "SNAP" };
                let badge_r = egui::Rect::from_min_size(prev_r.min + vec2(8.0, 8.0), vec2(44.0, 17.0));
                ui.painter().rect_filled(
                    badge_r,
                    CornerRadius::same(4),
                    egui::Color32::from_black_alpha(155),
                );
                ui.painter().text(
                    badge_r.center(),
                    egui::Align2::CENTER_CENTER,
                    badge_txt,
                    egui::FontId::monospace(9.5),
                    if has_video { colors.primary } else { colors.text_primary },
                );

                let prev_resp = prev_resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("クリックで拡大表示");
                if prev_resp.clicked() {
                    app.camera_zoom = Some(CameraZoomSource::Replay);
                }

                ui.add_space(12.0);
            }

            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                // Event markers list
                section_heading(ui, "イベントマーカー", colors);
                ui.add_space(6.0);
                let events = app.backend.replay.events().to_vec();
                if events.is_empty() {
                    ui.label(
                        RichText::new("マーカーはありません")
                            .size(12.0)
                            .color(colors.text_secondary),
                    );
                } else {
                    for (i, ev) in events.iter().enumerate() {
                        let is_sel = app.selected_event_idx == Some(i)
                            || (playhead - ev.elapsed_s).abs() < 1.0;
                        let short_lbl: String = ev.marker.chars().take(16).collect();
                        if fluent_list_card(
                            ui,
                            &format_mmss(ev.elapsed_s),
                            &short_lbl,
                            None,
                            is_sel,
                            colors,
                        )
                        .clicked()
                        {
                            app.selected_event_idx = Some(i);
                            app.backend.replay.seek(ev.elapsed_s);
                        }
                        ui.add_space(4.0);
                    }
                }

                ui.add_space(16.0);

                // Snapshots list
                section_heading(ui, "スナップショット", colors);
                ui.add_space(6.0);
                if frames.is_empty() {
                    ui.label(
                        RichText::new("スナップショットはありません")
                            .size(12.0)
                            .color(colors.text_secondary),
                    );
                } else {
                    for (i, fr) in frames.iter().enumerate() {
                        let is_sel = app.selected_frame_idx == Some(i);
                        let lbl = if !fr.marker.is_empty() {
                            format!("snap_{:02} {}", fr.frame_idx, fr.marker)
                        } else {
                            format!("snap_{:02}", fr.frame_idx)
                        };
                        let short_lbl: String = lbl.chars().take(14).collect();
                        if fluent_list_card(
                            ui,
                            &format_mmss(fr.elapsed_s),
                            &short_lbl,
                            Some(Icon::Image),
                            is_sel,
                            colors,
                        )
                        .clicked()
                        {
                            app.selected_frame_idx = Some(i);
                            app.backend.replay.seek(fr.elapsed_s);
                            app.load_snapshot_preview(&fr.filepath);
                        }
                        ui.add_space(4.0);
                    }
                }
            });
        });

    // Left main area (L0)
    let main_frame = egui::Frame::new()
        .fill(colors.l0)
        .inner_margin(egui::Margin {
            left: 16,
            right: 16,
            top: 12,
            bottom: 16,
        });

    egui::CentralPanel::default()
        .frame(main_frame)
        .show(ctx, |ui| {
            // Deterministic vertical spacing so the bottom transport bar keeps full 16px margin.
            ui.spacing_mut().item_spacing.y = 0.0;
            let dt = ctx.input(|i| i.stable_dt as f64);
            app.backend.replay.tick(dt);
            let frame = app.backend.replay.render_frame(&app.view);

            let total_h = ui.available_height();
            let scrubber_h = 38.0;
            let bar_h = 38.0;
            let gaps_h = 8.0 + 10.0;
            let wave_h = (total_h - scrubber_h - bar_h - gaps_h).max(160.0);
            let wave_w = ui.available_width();
            let (wave_area, _) = ui.allocate_exact_size(vec2(wave_w, wave_h), egui::Sense::hover());

            if frame.session_name.is_empty() {
                ui.painter().text(
                    wave_area.center(),
                    egui::Align2::CENTER_CENTER,
                    "右パネルから記録済みセッションを選択してください",
                    egui::FontId::proportional(13.0),
                    colors.text_secondary,
                );
            } else {
                let show_fft = app.show_replay_fft_strip && !app.replay_dsp.filter_mode.is_raw();
                let fft_h = if show_fft { 128.0_f32 } else { 0.0_f32 };
                let eeg_area = egui::Rect::from_min_size(
                    wave_area.min,
                    vec2(wave_area.width(), (wave_area.height() - fft_h).max(120.0)),
                );

                let both = frame.ch1.is_some() && frame.ch2.is_some();
                if both {
                    let top_h = eeg_area.height() * 0.48;
                    let top_rect = egui::Rect::from_min_size(eeg_area.min, vec2(eeg_area.width(), top_h));
                    let bot_rect = egui::Rect::from_min_size(
                        egui::pos2(eeg_area.left(), eeg_area.top() + top_h + 6.0),
                        vec2(eeg_area.width(), (eeg_area.height() - top_h - 6.0).max(40.0)),
                    );
                    if let Some(ch1) = &frame.ch1 {
                        draw_eeg_channel(
                            ui,
                            top_rect,
                            ch1,
                            ChannelPlotOptions {
                                label: "CH1",
                                subtitle: None,
                                color: colors.ch1,
                                stroke_width: app.settings.wave_stroke_width,
                                show_guides: app.settings.show_voltage_guides,
                                show_time_axis: false,
                                time_label_mode: TimeLabelMode::AbsoluteHms,
                                playhead_frac: Some(0.5),
                                show_playhead_triangle: true,
                            },
                            colors,
                        );
                    }
                    if let Some(ch2) = &frame.ch2 {
                        draw_eeg_channel(
                            ui,
                            bot_rect,
                            ch2,
                            ChannelPlotOptions {
                                label: "CH2",
                                subtitle: None,
                                color: colors.ch2,
                                stroke_width: app.settings.wave_stroke_width,
                                show_guides: app.settings.show_voltage_guides,
                                show_time_axis: true,
                                time_label_mode: TimeLabelMode::AbsoluteHms,
                                playhead_frac: Some(0.5),
                                show_playhead_triangle: false,
                            },
                            colors,
                        );
                    }
                } else if let Some(ch) = frame.ch1.as_ref().or(frame.ch2.as_ref()) {
                    let is_ch1 = frame.ch1.is_some();
                    draw_eeg_channel(
                        ui,
                        eeg_area,
                        ch,
                        ChannelPlotOptions {
                            label: if is_ch1 { "CH1" } else { "CH2" },
                            subtitle: None,
                            color: if is_ch1 { colors.ch1 } else { colors.ch2 },
                            stroke_width: app.settings.wave_stroke_width,
                            show_guides: app.settings.show_voltage_guides,
                            show_time_axis: true,
                            time_label_mode: TimeLabelMode::AbsoluteHms,
                            playhead_frac: Some(0.5),
                            show_playhead_triangle: true,
                        },
                        colors,
                    );
                }

                if show_fft {
                    let fft_rect = egui::Rect::from_min_size(
                        egui::pos2(wave_area.left(), eeg_area.bottom() + 4.0),
                        vec2(wave_area.width(), (fft_h - 4.0).max(60.0)),
                    );
                    draw_fft_strip(
                        ui,
                        fft_rect,
                        FftStripOptions {
                            fft1: frame.fft1.as_ref(),
                            fft2: frame.fft2.as_ref(),
                            y_max: frame.fft_y_max,
                            show_ch1: app.view.ch_view.show_ch1(),
                            show_ch2: app.view.ch_view.show_ch2(),
                            stroke_width: app.settings.fft_stroke_width,
                            show_guides: app.settings.show_voltage_guides,
                        },
                        colors,
                    );
                }
            }

            ui.add_space(8.0);

            // Overview timeline scrubber
            if let Some(seek_t) = draw_overview_scrubber(
                ui,
                OverviewScrubberOptions {
                    width: ui.available_width(),
                    height: scrubber_h,
                    bins: &frame.overview,
                    events: &frame.events,
                    playhead_s: frame.playhead_s,
                    duration_s: frame.duration_s,
                    win_s: app.view.timebase_sec,
                },
                colors,
            ) {
                app.backend.replay.seek(seek_t);
            }

            ui.add_space(10.0);

            // Single-row transport bar (fixed 38px height, uniform 30px controls, zero overlap)
            let bar_w = ui.available_width();
            ui.allocate_ui_with_layout(
                vec2(bar_w, 38.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;

                    if surface_button(ui, "-10s", None, false, Some(40.0), 30.0, colors).clicked() {
                        app.backend.replay.jump_relative(-10.0);
                    }
                    if surface_button(ui, "-1s", None, false, Some(34.0), 30.0, colors).clicked() {
                        app.backend.replay.jump_relative(-1.0);
                    }

                    let playing = app.backend.replay.is_playing();
                    if circle_action_button(
                        ui,
                        36.0,
                        if playing { Icon::Pause } else { Icon::Play },
                        true,
                        colors,
                    )
                    .on_hover_text("再生 / 一時停止 (Space)")
                    .clicked()
                    {
                        app.backend.replay.toggle_play();
                    }

                    if surface_button(ui, "+1s", None, false, Some(34.0), 30.0, colors).clicked() {
                        app.backend.replay.jump_relative(1.0);
                    }
                    if surface_button(ui, "+10s", None, false, Some(40.0), 30.0, colors).clicked() {
                        app.backend.replay.jump_relative(10.0);
                    }

                    let spd_lbl = format!("{}×", app.backend.replay.speed());
                    borderless_dropdown(ui, "rep_speed", &spd_lbl, 52.0, 30.0, colors, |ui| {
                        for s in [0.5_f64, 1.0, 2.0, 4.0, 8.0] {
                            let lbl = format!("{s}×");
                            if ui
                                .selectable_label((app.backend.replay.speed() - s).abs() < 0.05, lbl)
                                .clicked()
                            {
                                app.backend.replay.set_speed(s);
                            }
                        }
                    });

                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format_hms_tenths(frame.playhead_s))
                            .monospace()
                            .size(15.0)
                            .color(colors.text_primary),
                    );
                    ui.label(
                        RichText::new(format!("/ {}", format_hms_tenths(frame.duration_s)))
                            .monospace()
                            .size(11.5)
                            .color(colors.text_secondary),
                    );

                    // Inline jump-sec input when wide enough (also available in Replay DSP popover)
                    if bar_w >= 720.0 {
                        let edit = TextEdit::singleline(&mut app.jump_sec_input)
                            .desired_width(44.0)
                            .hint_text("秒")
                            .font(egui::FontId::monospace(11.5))
                            .frame(false)
                            .margin(egui::Margin::ZERO);
                        let jump_resp = egui::Frame::new()
                            .fill(colors.l2)
                            .corner_radius(CornerRadius::same(7))
                            .inner_margin(egui::Margin::symmetric(8, 0))
                            .show(ui, |ui| {
                                ui.allocate_ui_with_layout(
                                    vec2(44.0, 30.0),
                                    Layout::left_to_right(Align::Center),
                                    |ui| ui.add(edit),
                                )
                                .inner
                            })
                            .inner;
                        if jump_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            if let Ok(sec) = app.jump_sec_input.trim().parse::<f64>() {
                                app.backend.replay.seek(sec);
                            }
                        }
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if surface_button(ui, "PNG", Some(Icon::Image), false, None, 30.0, colors)
                            .clicked()
                        {
                            app.save_replay_png();
                        }
                        draw_detail_dsp_popover(app, ui, "replay_dsp_pop", "DSP", false, colors);
                        if surface_button(
                            ui,
                            "FFT",
                            None,
                            app.show_replay_fft_strip,
                            Some(44.0),
                            30.0,
                            colors,
                        )
                        .on_hover_text("FFT スペクトル表示を切替")
                        .clicked()
                        {
                            app.show_replay_fft_strip = !app.show_replay_fft_strip;
                        }
                    });
                },
            );
        });
}
