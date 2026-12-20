//! Fixed-width right side panel for the Live view (`記録` / `HW` / `カメラ` / `高速捕捉`).

use cat_ears_core::{
    AcquisitionMode, CaptureRateKsps, ChannelId, DecimMode, DeviceCommand, LedMode, OversampleRate,
    SampleRate,
};
use egui::{vec2, Align, CornerRadius, Layout, RichText, Sense, TextEdit};

use crate::app::{CameraZoomSource, CatEarsApp, LiveSideTab};
use crate::settings::{VIDEO_BITRATE_OPTIONS, VIDEO_FPS_OPTIONS};
use crate::theme::UiColors;
use crate::waveform::format_timer_hms;
use crate::widgets::{
    borderless_dropdown, circle_action_button, help_tip, primary_button, section_heading,
    segmented_control, surface_button, surface_button_enabled, tab_button, toggle_pair,
    toggle_switch, Icon,
};

pub fn draw_live_side(app: &mut CatEarsApp, ctx: &egui::Context, colors: &UiColors) {
    let side_frame = egui::Frame::new()
        .fill(colors.l1)
        .inner_margin(egui::Margin {
            left: 16,
            right: 16,
            top: 10,
            bottom: 16,
        });

    egui::SidePanel::right("live_side_panel")
        .exact_width(304.0)
        .resizable(false)
        .frame(side_frame)
        .show(ctx, |ui| {
            // Sub-tab bar
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (tab, label) in [
                    (LiveSideTab::Record, "記録"),
                    (LiveSideTab::Hw, "HW"),
                    (LiveSideTab::Camera, "カメラ"),
                    (LiveSideTab::Scope, "高速捕捉"),
                ] {
                    if tab_button(ui, label, app.live_side_tab == tab, colors).clicked() {
                        app.live_side_tab = tab;
                        if tab == LiveSideTab::Hw {
                            app.refresh_ports();
                        } else if tab == LiveSideTab::Camera {
                            app.camera.refresh_devices();
                        }
                    }
                }
            });

            ui.add_space(14.0);

            match app.live_side_tab {
                LiveSideTab::Record => draw_record_tab(app, ui, colors),
                LiveSideTab::Hw => draw_hw_tab(app, ui, colors),
                LiveSideTab::Camera => draw_camera_tab(app, ctx, ui, colors),
                LiveSideTab::Scope => draw_scope_tab(app, ui, colors),
            }
        });
}

fn draw_record_tab(app: &mut CatEarsApp, ui: &mut egui::Ui, colors: &UiColors) {
    let rec = app.backend.recorder.status();
    let is_rec = rec.active;

    // Compact data directory bar (shows current folder & opens folder picker)
    let cur_dir_full = app.backend.recorder.output_dir().display().to_string();
    let short_dir = app.short_recordings_dir_label();
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("保存先: {short_dir}"))
                .monospace()
                .size(10.5)
                .color(colors.text_secondary),
        )
        .on_hover_text(&cur_dir_full);
        help_tip(
            ui,
            "録音ボタンでセッション記録を開始/停止します。\n記録中に下のマーカーやメモを送ると、リプレイ画面からその時刻へ一発ジャンプできます。",
            colors,
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let clicked = ui
                .add_enabled_ui(!is_rec, |ui| {
                    surface_button(ui, "", Some(Icon::Folder), false, Some(26.0), 26.0, colors)
                })
                .inner
                .on_hover_text(format!("データ保存・参照フォルダを変更\n現在: {cur_dir_full}"))
                .clicked();
            if clicked {
                app.pick_recordings_dir();
            }
        });
    });
    ui.add_space(6.0);

    // Bottom section pinned using bottom-up layout, with an inner top-down container
    // so horizontal rows keep exact deterministic vertical gaps.
    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        let avail_w = ui.available_width();
        ui.allocate_ui_with_layout(
            vec2(avail_w, 126.0),
            Layout::top_down(Align::Min),
            |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;

                // 6 preset event markers (2 rows x 3 cols with clear 12px gaps)
                let presets = [
                    ["開眼", "閉眼", "瞬き"],
                    ["噛み締め", "安静", "暗算"],
                ];
                let full_markers = [
                    ["開眼 (Open)", "閉眼 (Close)", "瞬き (Blink)"],
                    ["噛み締め (EMG)", "安静・脱力 (Rest)", "暗算・集中 (Beta)"],
                ];
                let gap_x = 12.0;
                let col_w = (avail_w - gap_x * 2.0) / 3.0;
                for row_idx in 0..2 {
                    ui.allocate_ui_with_layout(
                        vec2(avail_w, 32.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.spacing_mut().item_spacing.x = gap_x;
                            for col_idx in 0..3 {
                                let lbl = presets[row_idx][col_idx];
                                let full = full_markers[row_idx][col_idx];
                                let resp = ui
                                    .add_enabled_ui(is_rec, |ui| {
                                        surface_button(ui, lbl, None, false, Some(col_w), 32.0, colors)
                                    })
                                    .inner;
                                if resp.clicked() {
                                    app.send_marker(full);
                                }
                            }
                        },
                    );
                    if row_idx == 0 {
                        ui.add_space(12.0);
                    }
                }

                ui.add_space(14.0);

                // Memo input + send button (properly account for inner Frame margins)
                let send_w = 34.0;
                let memo_gap = 10.0;
                let input_frame_w = (avail_w - send_w - memo_gap).max(100.0);
                ui.allocate_ui_with_layout(
                    vec2(avail_w, 34.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = memo_gap;
                        let edit = TextEdit::singleline(&mut app.memo_input)
                            .desired_width((input_frame_w - 20.0).max(60.0))
                            .hint_text("メモを入力...")
                            .frame(false)
                            .margin(egui::Margin::ZERO);
                        let resp = egui::Frame::new()
                            .fill(colors.l2)
                            .corner_radius(CornerRadius::same(7))
                            .inner_margin(egui::Margin::symmetric(10, 7))
                            .show(ui, |ui| {
                                ui.set_width((input_frame_w - 20.0).max(60.0));
                                ui.add_enabled(is_rec, edit)
                            })
                            .inner;
                        let enter =
                            resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        let clicked = surface_button(
                            ui,
                            "",
                            Some(Icon::Send),
                            false,
                            Some(send_w),
                            34.0,
                            colors,
                        )
                        .on_hover_text("任意マーカーを記録")
                        .clicked();
                        if is_rec && (enter || clicked) && !app.memo_input.trim().is_empty() {
                            let text = app.memo_input.trim().to_string();
                            app.memo_input.clear();
                            app.send_marker(&text);
                        }
                    },
                );
            },
        );

        // Remaining upper space: centered circular Record/Stop button & tabular timer
        let avail_h = ui.available_height().max(160.0);
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), avail_h),
            Layout::top_down(Align::Center),
            |ui| {
                ui.add_space((avail_h * 0.28).max(20.0));
                let icon = if is_rec {
                    Icon::StopSquare
                } else {
                    Icon::RecordDot
                };
                if circle_action_button(ui, 68.0, icon, true, colors)
                    .on_hover_text(if is_rec {
                        "セッション記録停止"
                    } else {
                        "セッション記録開始"
                    })
                    .clicked()
                {
                    app.toggle_recording();
                }
                ui.add_space(16.0);
                ui.label(
                    RichText::new(format_timer_hms(rec.elapsed_s))
                        .monospace()
                        .size(20.0)
                        .color(if is_rec {
                            colors.text_primary
                        } else {
                            colors.text_secondary
                        }),
                );
                if is_rec {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(format!("{} pts · {} markers", rec.samples, rec.events))
                            .monospace()
                            .size(11.0)
                            .color(colors.text_secondary),
                    );
                } else if let Some(name) = rec.session_name {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(format!("保存済み: {name}"))
                            .monospace()
                            .size(10.5)
                            .color(colors.text_secondary),
                    );
                }
            },
        );
    });
}

fn draw_hw_tab(app: &mut CatEarsApp, ui: &mut egui::Ui, colors: &UiColors) {
    let st = app.backend.engine.status();

    // --- 接続 ---
    section_heading(ui, "接続", colors);
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let current_port = if app.selected_port.is_empty() {
            "(未選択)".to_string()
        } else {
            app.selected_port.clone()
        };
        let port_w = (ui.available_width() - 32.0 - 84.0 - 12.0).max(96.0);
        borderless_dropdown(ui, "hw_port_sel", &current_port, port_w, 30.0, colors, |ui| {
            if app.ports.is_empty() {
                ui.label(RichText::new("(COMポートなし)").color(colors.text_secondary));
            } else {
                for p in &app.ports {
                    let lbl = if p.recommended {
                        format!("{} ★", p.device)
                    } else {
                        p.device.clone()
                    };
                    if ui
                        .selectable_label(app.selected_port == p.device, lbl)
                        .clicked()
                    {
                        app.selected_port = p.device.clone();
                    }
                }
            }
        });
        if surface_button(ui, "", Some(Icon::Refresh), false, Some(32.0), 30.0, colors)
            .on_hover_text("ポート一覧を更新")
            .clicked()
        {
            app.refresh_ports();
        }
        let connected = st.mode == AcquisitionMode::Serial;
        if primary_button(
            ui,
            if connected { "切断" } else { "接続" },
            84.0,
            30.0,
            false,
            true,
            colors,
        )
        .clicked()
        {
            if connected {
                app.prev_serial_port_before_demo = None;
                app.backend.engine.disconnect();
                app.set_toast("切断しました");
            } else {
                let port = app.selected_port.clone();
                app.connect_serial_async(port);
            }
        }
    });

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(RichText::new("デモ信号").size(12.5).color(colors.text_primary));
        help_tip(
            ui,
            "PCアプリ内部で疑似2ch脳波を生成します。\n実機を繋がずに波形・フィルタ・録画・リプレイを試せます。",
            colors,
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let mut demo_on = st.mode == AcquisitionMode::Demo;
            if toggle_switch(ui, &mut demo_on, colors).changed() {
                app.toggle_demo(demo_on);
            }
        });
    });

    ui.add_space(2.0);
    ui.label(
        RichText::new(format!(
            "{} · {:.1} SPS",
            match st.mode {
                AcquisitionMode::Idle => "待機中".to_string(),
                AcquisitionMode::Demo => "DEMO".to_string(),
                AcquisitionMode::Serial => st.port.clone(),
            },
            st.sps_actual
        ))
        .monospace()
        .size(11.0)
        .color(colors.text_secondary),
    );

    ui.add_space(18.0);

    // --- 復帰 ---
    section_heading(ui, "復帰", colors);
    ui.add_space(6.0);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        ui.label(RichText::new("復帰 500ms:").size(12.0).color(colors.text_secondary));
        help_tip(
            ui,
            "波形が上下に張り付いた(SAT)とき、基板のフォトリレーを0.5秒開放してDCサーボを高速復帰させます。",
            colors,
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if let Some(idx) = segmented_control(ui, &["両ch", "CH1", "CH2"], Some(0), colors) {
                let cmd = match idx {
                    0 => DeviceCommand::SettleBoth,
                    1 => DeviceCommand::SettleCh1,
                    _ => DeviceCommand::SettleCh2,
                };
                app.send_device_cmd(cmd);
            }
        });
    });

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        ui.label(RichText::new("ホールド:").size(12.0).color(colors.text_secondary));
        help_tip(
            ui,
            "CH1(D8)・CH2(D9)の復帰状態を手動で保持し続けます。\n電極の貼り直し中などに入力を抑えたいときに使います。",
            colors,
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let (d8, d9) = toggle_pair(ui, "D8", st.hold_ch1, "D9", st.hold_ch2, colors);
            if d8 {
                app.send_device_cmd(DeviceCommand::HoldCh1(!st.hold_ch1));
            }
            if d9 {
                app.send_device_cmd(DeviceCommand::HoldCh2(!st.hold_ch2));
            }
        });
    });

    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(RichText::new("自動飽和復帰").size(12.5).color(colors.text_primary));
        help_tip(
            ui,
            "飽和(SAT)が約1.5秒続いたときに、自動で500ms復帰を実行します。",
            colors,
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let mut auto_on = st.auto_settle;
            if toggle_switch(ui, &mut auto_on, colors).changed() {
                app.send_device_cmd(DeviceCommand::AutoSettle(auto_on));
            }
        });
    });

    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(RichText::new("テスト正弦波").size(12.5).color(colors.text_primary));
        help_tip(
            ui,
            "接続中のRP2350マイコン側で合成した正弦波(10/11/20Hz)を、実ADCの代わりにUSB送信します。\nUSB通信やPC側フィルタが正常か、アナログ回路側と切り分ける用途です。",
            colors,
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let mut test_on = st.test_mode;
            if toggle_switch(ui, &mut test_on, colors).changed() {
                app.send_device_cmd(DeviceCommand::McuTest(test_on));
            }
        });
    });

    ui.add_space(18.0);

    // --- ADC・ボード (2x2 dropdown grid) ---
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        section_heading(ui, "ADC・ボード", colors);
        help_tip(
            ui,
            "通常は 250 Hz / 2ch連続(Hann) のままで問題ありません。\n・OSR: バースト時の平均回数\n・2ch連続(Hann): Core1連続デシメーション(標準)\n・CH1/CH2 500k: 単ch高密度取得\n・LED: 基板LEDの点灯モード",
            colors,
        );
    });
    ui.add_space(6.0);
    let cell_w = (ui.available_width() - 8.0) * 0.5;

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let fs_lbl = format!("{} Hz", st.fs);
        borderless_dropdown(ui, "hw_rate", &fs_lbl, cell_w, 30.0, colors, |ui| {
            for r in [SampleRate::Hz250, SampleRate::Hz500, SampleRate::Hz1000] {
                if ui
                    .selectable_label(st.fs == r.as_hz(), format!("{} Hz", r.as_hz()))
                    .clicked()
                {
                    app.send_device_cmd(DeviceCommand::SampleRate(r));
                }
            }
        });
        let osr_lbl = format!("OSR {}×", st.osr);
        borderless_dropdown(ui, "hw_osr", &osr_lbl, cell_w, 30.0, colors, |ui| {
            for o in [OversampleRate::X32, OversampleRate::X1] {
                if ui
                    .selectable_label(st.osr == o.as_u8(), format!("OSR {}×", o.as_u8()))
                    .clicked()
                {
                    app.send_device_cmd(DeviceCommand::Oversample(o));
                }
            }
        });
    });

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let dm_lbl = match st.decim_mode {
            DecimMode::TwoCh => "2ch連続",
            DecimMode::Ch1_500k => "CH1 500k",
            DecimMode::Ch2_500k => "CH2 500k",
            DecimMode::Burst => "バースト",
        };
        borderless_dropdown(ui, "hw_decim", dm_lbl, cell_w, 30.0, colors, |ui| {
            for (dm, lbl) in [
                (DecimMode::TwoCh, "2ch連続 (Hann)"),
                (DecimMode::Ch1_500k, "CH1 500k"),
                (DecimMode::Ch2_500k, "CH2 500k"),
                (DecimMode::Burst, "バースト"),
            ] {
                if ui.selectable_label(st.decim_mode == dm, lbl).clicked() {
                    app.send_device_cmd(DeviceCommand::DecimMode(dm));
                }
            }
        });
        let led_lbl = match st.led_mode {
            LedMode::Off => "LED: 消灯",
            LedMode::Dim => "LED: 微灯",
            LedMode::Blink => "LED: 点滅",
        };
        borderless_dropdown(ui, "hw_led", led_lbl, cell_w, 30.0, colors, |ui| {
            for (lm, lbl) in [
                (LedMode::Off, "LED: 消灯"),
                (LedMode::Dim, "LED: 微灯"),
                (LedMode::Blink, "LED: 点滅"),
            ] {
                if ui.selectable_label(st.led_mode == lm, lbl).clicked() {
                    app.send_device_cmd(DeviceCommand::LedMode(lm));
                }
            }
        });
    });
}

fn draw_camera_tab(
    app: &mut CatEarsApp,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    colors: &UiColors,
) {
    // 16:9 preview box (click to zoom modal)
    let prev_w = ui.available_width();
    let prev_h = (prev_w * 9.0 / 16.0).round();
    let is_running = app.camera.is_running();
    let (prev_rect, prev_resp) = ui.allocate_exact_size(
        vec2(prev_w, prev_h),
        if is_running {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    ui.painter()
        .rect_filled(prev_rect, CornerRadius::same(8), colors.l0);

    if let Some(tex) = app.camera.update_texture(ctx) {
        let tex_sz = tex.size_vec2();
        let draw_rect = if tex_sz.x > 0.0 && tex_sz.y > 0.0 {
            let scale = (prev_rect.width() / tex_sz.x).min(prev_rect.height() / tex_sz.y);
            egui::Rect::from_center_size(prev_rect.center(), tex_sz * scale)
        } else {
            prev_rect
        };
        let img = egui::Image::new(tex).corner_radius(CornerRadius::same(8));
        img.paint_at(ui, draw_rect);
    } else {
        ui.painter().text(
            prev_rect.center(),
            egui::Align2::CENTER_CENTER,
            if is_running {
                "映像待機中..."
            } else {
                "カメラ停止中"
            },
            egui::FontId::proportional(12.0),
            colors.text_secondary,
        );
    }
    if is_running {
        let prev_resp = prev_resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("クリックで拡大表示");
        if prev_resp.clicked() {
            app.camera_zoom = Some(CameraZoomSource::Live);
        }
    }

    if app.camera.is_running() {
        let is_rec = app.backend.recorder.status().active;
        let badge_txt = if is_rec { "● REC" } else { "● LIVE" };
        let badge_rect = egui::Rect::from_min_size(prev_rect.min + vec2(8.0, 8.0), vec2(54.0, 18.0));
        ui.painter().rect_filled(
            badge_rect,
            CornerRadius::same(4),
            egui::Color32::from_black_alpha(150),
        );
        ui.painter().text(
            badge_rect.center(),
            egui::Align2::CENTER_CENTER,
            badge_txt,
            egui::FontId::monospace(10.0),
            if is_rec { colors.danger } else { colors.primary },
        );
    }

    ui.add_space(10.0);

    // Device selector + circular orange start/stop button
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let sel_label = app
            .camera
            .devices()
            .get(app.camera.selected_idx())
            .map(|d| d.label.clone())
            .unwrap_or_else(|| "(カメラ未検出)".to_string());
        let short_lbl: String = sel_label.chars().take(18).collect();
        let drop_w = (ui.available_width() - 36.0 - 8.0).max(120.0);
        borderless_dropdown(ui, "cam_device_sel", &short_lbl, drop_w, 32.0, colors, |ui| {
            let devs = app.camera.devices().to_vec();
            if devs.is_empty() {
                ui.label(RichText::new("(カメラ未検出)").color(colors.text_secondary));
            } else {
                for (idx, d) in devs.iter().enumerate() {
                    if ui
                        .selectable_label(app.camera.selected_idx() == idx, &d.label)
                        .clicked()
                    {
                        app.camera.set_selected_idx(idx);
                        if app.camera.is_running() {
                            app.start_camera_synced();
                        }
                    }
                }
            }
        });
        let running = app.camera.is_running();
        if circle_action_button(
            ui,
            34.0,
            if running {
                Icon::StopSquare
            } else {
                Icon::Camera
            },
            true,
            colors,
        )
        .on_hover_text(if running {
            "カメラを停止"
        } else {
            "カメラプレビューを開始\n（このボタンだけでは保存されません。「記録」タブで記録開始すると録画・撮影が連動します）"
        })
        .clicked()
        {
            if running {
                app.stop_camera_synced();
            } else {
                app.start_camera_synced();
            }
        }
    });

    ui.add_space(4.0);
    let rec_active = app.backend.recorder.status().active;
    let cam_running = app.camera.is_running();
    let cam_vid_rec = app.camera.is_video_recording();
    let status_guide = if !cam_running {
        "停止中 · カメラでプレビュー開始（保存は「記録」連動）"
    } else if !rec_active {
        "プレビュー中 · 「記録」タブで記録開始すると保存"
    } else if cam_vid_rec {
        "記録連動中 · camera.mp4 を録画中"
    } else {
        "記録連動中 · 静止画のみ保存"
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        ui.label(
            RichText::new(status_guide)
                .size(10.5)
                .color(if cam_vid_rec {
                    colors.primary
                } else {
                    colors.text_secondary
                }),
        );
        help_tip(
            ui,
            "カメラ開始ボタンはプレビューを表示するだけです。\n「記録」タブで記録を始めると、自動で動画録画や静止画保存が連動します（記録中にカメラを途中開始しても連動します）。",
            colors,
        );
    });

    ui.add_space(8.0);

    // 2-col labeled row: video recording FPS | video bitrate
    let half_w = (ui.available_width() - 8.0) * 0.5;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.allocate_ui_with_layout(
            vec2(half_w, 16.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(RichText::new("動画FPS").size(10.5).color(colors.text_secondary));
                help_tip(
                    ui,
                    "「動画逐次録画」で保存される camera.mp4 の記録フレームレートです。\n高いほど滑らかになりますがファイル容量と負荷が増えます（次回録画開始時から反映）。",
                    colors,
                );
            },
        );
        ui.allocate_ui_with_layout(
            vec2(half_w, 16.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(RichText::new("動画画質").size(10.5).color(colors.text_secondary));
                help_tip(
                    ui,
                    "「動画逐次録画」で保存される camera.mp4 のビットレートです。\n高いほど高画質ですがファイル容量が増えます。",
                    colors,
                );
            },
        );
    });
    ui.add_space(3.0);
    let mut settings_changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let fps_lbl = format!("{} fps", app.settings.cam_video_fps);
        borderless_dropdown(ui, "cam_fps_sel", &fps_lbl, half_w, 30.0, colors, |ui| {
            for &fps in &VIDEO_FPS_OPTIONS {
                if ui
                    .selectable_label(app.settings.cam_video_fps == fps, format!("{fps} fps"))
                    .clicked()
                {
                    app.settings.cam_video_fps = fps;
                    settings_changed = true;
                }
            }
        });
        let bps_lbl = if app.settings.cam_bitrate_kbps >= 1000 {
            format!("{} Mbps", app.settings.cam_bitrate_kbps / 1000)
        } else {
            format!("{} kbps", app.settings.cam_bitrate_kbps)
        };
        borderless_dropdown(ui, "cam_bps_sel", &bps_lbl, half_w, 30.0, colors, |ui| {
            for &kbps in &VIDEO_BITRATE_OPTIONS {
                let lbl = if kbps >= 1000 {
                    format!("{} Mbps", kbps / 1000)
                } else {
                    format!("{kbps} kbps")
                };
                if ui
                    .selectable_label(app.settings.cam_bitrate_kbps == kbps, lbl)
                    .clicked()
                {
                    app.settings.cam_bitrate_kbps = kbps;
                    settings_changed = true;
                }
            }
        });
    });
    if settings_changed {
        app.save_settings();
    }

    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(RichText::new("動画逐次録画").size(12.5).color(colors.text_primary));
        help_tip(
            ui,
            "ONの状態でカメラ稼働中に「記録」タブで記録を開始すると、自動で camera.mp4 を録画します。",
            colors,
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            toggle_switch(ui, &mut app.cam_video_enabled, colors);
        });
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(RichText::new("情報焼き込み").size(12.5).color(colors.text_primary));
        help_tip(
            ui,
            "録画動画やスナップショットの左上に、経過時間・サンプル番号・マーカー名を焼き込みます。",
            colors,
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            toggle_switch(ui, &mut app.cam_overlay_enabled, colors);
        });
    });

    if let Some(err) = app.camera.last_error() {
        ui.add_space(6.0);
        ui.label(RichText::new(err).size(11.0).color(colors.danger));
    }

    ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
        let cam_on = app.camera.is_running();
        let rec_on = app.backend.recorder.status().active;
        let can_snap = cam_on && rec_on;
        let tip = match (cam_on, rec_on) {
            (true, true) => {
                "記録中の現在のカメラ映像を、経過時刻付き静止画(JPEG)として frames/ に保存します"
            }
            (true, false) => {
                "今すぐ撮影を使う条件:\n・「記録」タブでセッション記録を開始してください\n（カメラは稼働中です）"
            }
            (false, true) => {
                "今すぐ撮影を使う条件:\n・上のカメラボタンでカメラを開始してください\n（記録は稼働中です）"
            }
            (false, false) => {
                "今すぐ撮影を使う条件（未達）:\n・上のカメラボタンでカメラを開始する\n・「記録」タブでセッション記録を開始する"
            }
        };
        let resp = surface_button_enabled(
            ui,
            "今すぐ1枚撮影",
            Some(Icon::Camera),
            false,
            can_snap,
            Some(ui.available_width()),
            34.0,
            colors,
        )
        .on_hover_text(tip);
        if can_snap && resp.clicked() {
            app.take_camera_snapshot("MANUAL");
        }
    });
}

fn draw_scope_tab(app: &mut CatEarsApp, ui: &mut egui::Ui, colors: &UiColors) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        section_heading(ui, "高速オシロ捕捉", colors);
        help_tip(
            ui,
            "1ch 4096点を高速サンプリング(20〜500 kSPS)する簡易オシロです。\n電源リップルや高周波ノイズの回路確認に使います。",
            colors,
        );
    });
    ui.add_space(6.0);

    let ch_lbl = format!("対象: CH{}", app.scope_ch.as_u8());
    borderless_dropdown(ui, "scope_ch_sel", &ch_lbl, ui.available_width(), 32.0, colors, |ui| {
        for ch in [ChannelId::Ch1, ChannelId::Ch2] {
            if ui
                .selectable_label(app.scope_ch == ch, format!("CH{}", ch.as_u8()))
                .clicked()
            {
                app.scope_ch = ch;
            }
        }
    });

    ui.add_space(6.0);
    let rate_lbl = format!("レート: {} kSPS", app.scope_ksps.as_u32());
    borderless_dropdown(ui, "scope_rate_sel", &rate_lbl, ui.available_width(), 32.0, colors, |ui| {
        for r in [
            CaptureRateKsps::Ksps20,
            CaptureRateKsps::Ksps100,
            CaptureRateKsps::Ksps500,
        ] {
            if ui
                .selectable_label(app.scope_ksps == r, format!("{} kSPS", r.as_u32()))
                .clicked()
            {
                app.scope_ksps = r;
            }
        }
    });

    ui.add_space(12.0);
    if primary_button(
        ui,
        if app.scope_busy {
            "捕捉中..."
        } else {
            "ワンショット捕捉"
        },
        ui.available_width(),
        36.0,
        true,
        !app.scope_busy,
        colors,
    )
    .clicked()
    {
        app.start_scope_capture();
    }

    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("縦軸自動拡大").size(12.5).color(colors.text_primary));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            toggle_switch(ui, &mut app.scope_auto_zoom, colors);
        });
    });

    if let Some(err) = &app.scope_last_error {
        ui.add_space(8.0);
        ui.label(RichText::new(err).size(11.0).color(colors.danger));
    }

    if let Some(cap) = app.backend.engine.last_capture() {
        ui.add_space(18.0);
        section_heading(ui, "計測値", colors);
        ui.add_space(4.0);
        for (k, v) in [
            ("Vpp", format!("{:.4} V", cap.vpp)),
            ("Vavg", format!("{:.4} V", cap.vavg)),
            ("AC RMS", format!("{:.2} mV", cap.vrms * 1000.0)),
            (
                "Peak",
                cap.fft
                    .as_ref()
                    .map(|f| format!("{:.2} kHz", f.peak_hz / 1000.0))
                    .unwrap_or_else(|| "--".to_string()),
            ),
        ] {
            ui.horizontal(|ui| {
                ui.label(RichText::new(k).size(11.5).color(colors.text_secondary));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(v).monospace().size(11.5).color(colors.text_primary));
                });
            });
        }
    }

    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        let avail_w = ui.available_width();
        let half_w = (avail_w - 8.0) * 0.5;
        let has_cap = app.backend.engine.last_capture().is_some();
        ui.allocate_ui_with_layout(
            vec2(avail_w, 34.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if ui
                    .add_enabled_ui(has_cap, |ui| {
                        surface_button(ui, "CSV保存", None, false, Some(half_w), 34.0, colors)
                    })
                    .inner
                    .clicked()
                {
                    app.save_scope_csv();
                }
                if ui
                    .add_enabled_ui(has_cap, |ui| {
                        surface_button(ui, "PNG保存", None, false, Some(half_w), 34.0, colors)
                    })
                    .inner
                    .clicked()
                {
                    app.save_scope_png();
                }
            },
        );
    });
}
