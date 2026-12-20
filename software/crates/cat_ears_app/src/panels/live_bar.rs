//! Bottom 52px single-row control bar for live waveform & DSP controls.

use cat_ears_core::{ChannelView, FilterMode, NotchFreq, YScale};
use egui::{vec2, Align, Layout};

use crate::app::CatEarsApp;
use crate::theme::UiColors;
use crate::widgets::{
    borderless_dropdown, circle_action_button, help_tip, surface_button, toggle_switch, Icon,
};

pub fn draw_live_bar(app: &mut CatEarsApp, ui: &mut egui::Ui, colors: &UiColors) {
    let bar_frame = egui::Frame::new()
        .fill(colors.l0)
        .inner_margin(egui::Margin {
            left: 58,
            right: 18,
            top: 6,
            bottom: 2,
        });

    bar_frame.show(ui, |ui| {
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), 36.0),
            Layout::left_to_right(Align::Center),
            |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;

            // Circular Pause / Resume button (Space)
            let paused = app.backend.engine.is_paused();
            let icon = if paused { Icon::Play } else { Icon::Pause };
            if circle_action_button(ui, 36.0, icon, paused, colors)
                .on_hover_text("一時停止 / 再開 (Space)")
                .clicked()
            {
                app.toggle_live_pause();
            }

            // Channel view dropdown
            let ch_label = match app.view.ch_view {
                ChannelView::Both => "2ch",
                ChannelView::Ch1Only => "CH1",
                ChannelView::Ch2Only => "CH2",
            };
            borderless_dropdown(ui, "live_ch_view", ch_label, 68.0, 30.0, colors, |ui| {
                for (val, lbl) in [
                    (ChannelView::Both, "2ch (CH1+CH2)"),
                    (ChannelView::Ch1Only, "CH1 のみ"),
                    (ChannelView::Ch2Only, "CH2 のみ"),
                ] {
                    if ui.selectable_label(app.view.ch_view == val, lbl).clicked() {
                        app.view.ch_view = val;
                    }
                }
            });

            // Timebase dropdown
            let tb_label = format!("{:.0}秒", app.view.timebase_sec);
            borderless_dropdown(ui, "live_timebase", &tb_label, 68.0, 30.0, colors, |ui| {
                for sec in [2.0_f64, 5.0, 10.0, 30.0] {
                    let lbl = format!("{sec:.0}秒");
                    if ui
                        .selectable_label((app.view.timebase_sec - sec).abs() < 0.1, lbl)
                        .clicked()
                    {
                        app.view.timebase_sec = sec;
                    }
                }
            });

            // Y scale dropdown
            let y_label = match app.view.y_scale {
                YScale::Auto => "Auto".to_string(),
                YScale::FixedUv(v) => format!("±{v:.0}"),
            };
            borderless_dropdown(ui, "live_yscale", &y_label, 74.0, 30.0, colors, |ui| {
                if ui
                    .selectable_label(matches!(app.view.y_scale, YScale::Auto), "自動 (Auto)")
                    .clicked()
                {
                    app.view.y_scale = YScale::Auto;
                }
                for v in [10.0, 25.0, 50.0, 100.0, 250.0, 500.0, 2000.0] {
                    let lbl = format!("±{v:.0} µV");
                    let selected = matches!(app.view.y_scale, YScale::FixedUv(cur) if (cur - v).abs() < 0.1);
                    if ui.selectable_label(selected, lbl).clicked() {
                        app.view.y_scale = YScale::FixedUv(v);
                    }
                }
            });

            // BPF mode dropdown
            let bpf_short = match app.live_dsp.filter_mode {
                FilterMode::Eeg => "BPF: 脳波",
                FilterMode::EegFast => "BPF: 低遅延",
                FilterMode::Alpha => "BPF: α波",
                FilterMode::Beta => "BPF: β波",
                FilterMode::Wide => "BPF: 広帯域",
                FilterMode::Hpf => "BPF: HPF",
                FilterMode::Raw => "生ADC (V)",
            };
            borderless_dropdown(ui, "live_bpf", bpf_short, 104.0, 30.0, colors, |ui| {
                for mode in [
                    FilterMode::Eeg,
                    FilterMode::EegFast,
                    FilterMode::Alpha,
                    FilterMode::Beta,
                    FilterMode::Wide,
                    FilterMode::Hpf,
                    FilterMode::Raw,
                ] {
                    if ui
                        .selectable_label(app.live_dsp.filter_mode == mode, mode.label_ja())
                        .clicked()
                    {
                        app.live_dsp.filter_mode = mode;
                        app.backend.engine.set_dsp_config(app.live_dsp);
                    }
                }
            });

            // Detailed DSP popover (`詳細DSP ▾`)
            draw_detail_dsp_popover(app, ui, "live_detail_dsp", "詳細DSP", true, colors);

            // PNG export button
            if surface_button(ui, "PNG", Some(Icon::Image), false, None, 30.0, colors).clicked() {
                app.save_live_png();
            }
            },
        );
    });
}

/// Shared `詳細DSP ▾` / `DSP ▾` popover containing notch, harmonic, moving average, invert, and FFT toggle.
pub fn draw_detail_dsp_popover(
    app: &mut CatEarsApp,
    ui: &mut egui::Ui,
    id_salt: &str,
    label: &str,
    is_live: bool,
    colors: &UiColors,
) {
    let id = ui.make_persistent_id(id_salt);
    let is_open = ui.memory(|m| m.is_popup_open(id));
    let btn_w = if label.len() > 6 { 88.0 } else { 64.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(btn_w, 30.0), egui::Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let bg = if is_open || resp.hovered() {
        colors.l3
    } else {
        colors.l2
    };
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(7), bg);
    ui.painter().text(
        egui::pos2(rect.left() + 10.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(12.0),
        if is_open {
            colors.primary
        } else {
            colors.text_primary
        },
    );
    crate::widgets::draw_icon(
        ui.painter(),
        egui::Rect::from_center_size(egui::pos2(rect.right() - 12.0, rect.center().y), vec2(12.0, 12.0)),
        Icon::ChevronDown,
        colors.text_secondary,
    );
    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(id));
    }

    egui::popup_above_or_below_widget(
        ui,
        id,
        &resp,
        egui::AboveOrBelow::Above,
        egui::PopupCloseBehavior::CloseOnClickOutside,
        |ui| {
            ui.set_min_width(256.0);
            ui.spacing_mut().item_spacing.y = 10.0;
            let cfg = if is_live {
                &mut app.live_dsp
            } else {
                &mut app.replay_dsp
            };
            let mut changed = false;

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                ui.label(egui::RichText::new("ノッチ").size(12.0).color(colors.text_secondary));
                help_tip(
                    ui,
                    "商用電源由来のハムノイズを除去します（東日本 50Hz / 西日本 60Hz）。",
                    colors,
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    for (nf, txt) in [
                        (NotchFreq::Off, "OFF"),
                        (NotchFreq::Hz60, "60Hz"),
                        (NotchFreq::Hz50, "50Hz"),
                    ] {
                        let active = cfg.notch_freq == nf;
                        if surface_button(ui, txt, None, active, Some(48.0), 26.0, colors).clicked()
                        {
                            cfg.notch_freq = nf;
                            changed = true;
                        }
                    }
                });
            });

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                ui.label(
                    egui::RichText::new("2倍高調波 (100/120Hz)")
                        .size(12.0)
                        .color(colors.text_primary),
                );
                help_tip(
                    ui,
                    "電源ノイズの2倍周波数成分もあわせて除去します。",
                    colors,
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if toggle_switch(ui, &mut cfg.use_harmonic, colors).changed() {
                        changed = true;
                    }
                });
            });

            if is_live {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    ui.label(
                        egui::RichText::new("移動平均")
                            .size(12.0)
                            .color(colors.text_secondary),
                    );
                    help_tip(
                        ui,
                        "前後サンプルの平均で波形を滑らかにします（数値が大きいほど滑らか）。",
                        colors,
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        for (sz, txt) in [(9, "9"), (5, "5"), (3, "3"), (1, "OFF")] {
                            let active = cfg.ma_size == sz;
                            if surface_button(ui, txt, None, active, Some(36.0), 26.0, colors)
                                .clicked()
                            {
                                cfg.ma_size = sz;
                                changed = true;
                            }
                        }
                    });
                });
            }

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                ui.label(
                    egui::RichText::new("反転補正 (U2B/U5A)")
                        .size(12.0)
                        .color(colors.text_primary),
                );
                help_tip(
                    ui,
                    "アナログ反転増幅回路による上下反転をソフト側で元に戻します（通常ON）。",
                    colors,
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if toggle_switch(ui, &mut cfg.invert_polarity, colors).changed() {
                        changed = true;
                    }
                });
            });

            if !is_live {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("BPF").size(12.0).color(colors.text_secondary));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let bpf_lbl = match cfg.filter_mode {
                            FilterMode::Eeg => "脳波",
                            FilterMode::EegFast => "低遅延",
                            FilterMode::Alpha => "α波",
                            FilterMode::Beta => "β波",
                            FilterMode::Wide => "広帯域",
                            FilterMode::Hpf => "HPF",
                            FilterMode::Raw => "生ADC",
                        };
                        borderless_dropdown(ui, "rep_pop_bpf", bpf_lbl, 112.0, 26.0, colors, |ui| {
                            for mode in [
                                FilterMode::Eeg,
                                FilterMode::EegFast,
                                FilterMode::Alpha,
                                FilterMode::Beta,
                                FilterMode::Wide,
                                FilterMode::Hpf,
                                FilterMode::Raw,
                            ] {
                                if ui.selectable_label(cfg.filter_mode == mode, mode.label_ja()).clicked() {
                                    cfg.filter_mode = mode;
                                    changed = true;
                                }
                            }
                        });
                    });
                });

                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("窓時間").size(12.0).color(colors.text_secondary));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        for (sec, txt) in [(30.0_f64, "30s"), (10.0, "10s"), (5.0, "5s"), (2.0, "2s")] {
                            let active = (app.view.timebase_sec - sec).abs() < 0.1;
                            if surface_button(ui, txt, None, active, Some(38.0), 26.0, colors).clicked() {
                                app.view.timebase_sec = sec;
                            }
                        }
                    });
                });

                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("縦軸").size(12.0).color(colors.text_secondary));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let y_lbl = match app.view.y_scale {
                            YScale::Auto => "Auto".to_string(),
                            YScale::FixedUv(v) => format!("±{v:.0} µV"),
                        };
                        borderless_dropdown(ui, "rep_pop_yscale", &y_lbl, 112.0, 26.0, colors, |ui| {
                            if ui
                                .selectable_label(matches!(app.view.y_scale, YScale::Auto), "自動 (Auto)")
                                .clicked()
                            {
                                app.view.y_scale = YScale::Auto;
                            }
                            for v in [10.0, 25.0, 50.0, 100.0, 250.0, 500.0, 2000.0] {
                                let lbl = format!("±{v:.0} µV");
                                let selected = matches!(app.view.y_scale, YScale::FixedUv(cur) if (cur - v).abs() < 0.1);
                                if ui.selectable_label(selected, lbl).clicked() {
                                    app.view.y_scale = YScale::FixedUv(v);
                                }
                            }
                        });
                    });
                });
            }

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                ui.label(
                    egui::RichText::new("FFT スペクトル表示")
                        .size(12.0)
                        .color(colors.text_primary),
                );
                help_tip(
                    ui,
                    "波形の下に周波数スペクトル(δ/θ/α/β/γ帯域)を表示します。",
                    colors,
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let fft_flag = if is_live {
                        &mut app.show_fft_strip
                    } else {
                        &mut app.show_replay_fft_strip
                    };
                    toggle_switch(ui, fft_flag, colors);
                });
            });

            if !is_live {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("秒ジャンプ").size(12.0).color(colors.text_secondary));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let go = surface_button(ui, "移動", None, false, Some(48.0), 26.0, colors)
                            .clicked();
                        let edit = egui::TextEdit::singleline(&mut app.jump_sec_input)
                            .desired_width(60.0)
                            .hint_text("秒")
                            .font(egui::FontId::monospace(11.5))
                            .frame(false)
                            .margin(egui::Margin::symmetric(8, 5));
                        let resp = egui::Frame::new()
                            .fill(colors.l2)
                            .corner_radius(egui::CornerRadius::same(6))
                            .show(ui, |ui| ui.add(edit))
                            .inner;
                        if go || (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                            if let Ok(sec) = app.jump_sec_input.trim().parse::<f64>() {
                                app.backend.replay.seek(sec);
                            }
                        }
                    });
                });
            }

            if changed {
                if is_live {
                    app.backend.engine.set_dsp_config(app.live_dsp);
                } else {
                    app.backend.replay.set_dsp_config(app.replay_dsp);
                }
            }
        },
    );
}
