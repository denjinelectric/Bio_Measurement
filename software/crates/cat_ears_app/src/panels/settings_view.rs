//! Full-panel Settings view (`設定` tab next to `リプレイ`) with live preview and persistence.

use std::f32::consts::TAU;

use cat_ears_core::Theme;
use egui::{pos2, vec2, Align, Color32, CornerRadius, Layout, Pos2, RichText, Sense, Shape, Stroke};

use crate::app::CatEarsApp;
use crate::settings::{AppSettings, VIDEO_BITRATE_OPTIONS, VIDEO_FPS_OPTIONS};
use crate::theme::UiColors;
use crate::waveform::draw_dashed_hline;
use crate::widgets::{help_tip, section_heading, surface_button, toggle_switch, Icon};

const ACCENT_PRESETS: [([u8; 3], &str); 8] = [
    ([0xFF, 0x6B, 0x00], "オレンジ"),
    ([0x00, 0xB4, 0xD8], "シアン"),
    ([0x10, 0xB9, 0x81], "エメラルド"),
    ([0x3B, 0x82, 0xF6], "ブルー"),
    ([0x63, 0x66, 0xF1], "インディゴ"),
    ([0xA8, 0x55, 0xF7], "パープル"),
    ([0xF4, 0x3F, 0x5E], "ローズ"),
    ([0xF5, 0x9E, 0x0B], "アンバー"),
];

pub fn draw_settings_view(app: &mut CatEarsApp, ctx: &egui::Context, colors: &UiColors) {
    let before = app.settings.clone();

    let frame = egui::Frame::new().fill(colors.l0).inner_margin(egui::Margin {
        left: 24,
        right: 24,
        top: 20,
        bottom: 24,
    });

    egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let content_w = ui.available_width().min(740.0);
                let side_pad = ((ui.available_width() - content_w) * 0.5).max(0.0);
                ui.horizontal(|ui| {
                    if side_pad > 0.0 {
                        ui.add_space(side_pad);
                    }
                    ui.allocate_ui_with_layout(
                        vec2(content_w, ui.available_height()),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;

                            ui.label(
                                RichText::new("設定")
                                    .size(18.0)
                                    .color(colors.text_primary),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("外観・波形表示・録画の既定値・保存先フォルダを調整できます（自動保存）。")
                                    .size(12.0)
                                    .color(colors.text_secondary),
                            );
                            ui.add_space(16.0);

                            // 1. Live preview card
                            settings_card(ui, colors, |ui| {
                                section_heading(ui, "ライブプレビュー", colors);
                                ui.add_space(8.0);
                                draw_settings_preview(ui, app, colors);
                            });

                            ui.add_space(16.0);

                            // 2. Appearance & UI colors
                            settings_card(ui, colors, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    section_heading(ui, "外観・UI カラー", colors);
                                    help_tip(
                                        ui,
                                        "ヘッダのテーマ切替ボタンとも連動します。\nカスタム色を選ぶと Windows テーマカラー連動が自動で OFF になります。",
                                        colors,
                                    );
                                });
                                ui.add_space(12.0);

                                // Theme row
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("テーマ").size(12.5).color(colors.text_primary));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.spacing_mut().item_spacing.x = 8.0;
                                        if surface_button(
                                            ui,
                                            "ライト (白・印刷用)",
                                            Some(Icon::Sun),
                                            app.theme == Theme::Light,
                                            None,
                                            30.0,
                                            colors,
                                        )
                                        .clicked()
                                        {
                                            app.theme = Theme::Light;
                                            app.settings.theme = Theme::Light;
                                        }
                                        if surface_button(
                                            ui,
                                            "ダーク (夜間用)",
                                            Some(Icon::Moon),
                                            app.theme == Theme::Dark,
                                            None,
                                            30.0,
                                            colors,
                                        )
                                        .clicked()
                                        {
                                            app.theme = Theme::Dark;
                                            app.settings.theme = Theme::Dark;
                                        }
                                    });
                                });

                                ui.add_space(12.0);

                                // System accent toggle
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    ui.label(
                                        RichText::new("Windows テーマカラーに自動連動")
                                            .size(12.5)
                                            .color(colors.text_primary),
                                    );
                                    help_tip(
                                        ui,
                                        "ON のときは PC のアクセントカラーを UI や CH1 波形へ自動反映します。",
                                        colors,
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        toggle_switch(ui, &mut app.settings.use_system_accent, colors);
                                    });
                                });

                                ui.add_space(10.0);

                                // Accent color swatches + picker
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("アクセント / CH1 色")
                                            .size(12.5)
                                            .color(colors.text_primary),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        let prev_rgb = app.settings.custom_accent_rgb;
                                        if ui
                                            .color_edit_button_srgb(&mut app.settings.custom_accent_rgb)
                                            .changed()
                                            && app.settings.custom_accent_rgb != prev_rgb
                                        {
                                            app.settings.use_system_accent = false;
                                        }
                                        for (rgb, name) in ACCENT_PRESETS.iter().rev() {
                                            let selected = !app.settings.use_system_accent
                                                && app.settings.custom_accent_rgb == *rgb;
                                            let col = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                                            let (sr, resp) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
                                            let resp = resp
                                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                                .on_hover_text(*name);
                                            ui.painter().circle_filled(sr.center(), 8.0, col);
                                            if selected {
                                                ui.painter().circle_stroke(
                                                    sr.center(),
                                                    10.0,
                                                    Stroke::new(1.5_f32, colors.text_primary),
                                                );
                                            }
                                            if resp.clicked() {
                                                app.settings.use_system_accent = false;
                                                app.settings.custom_accent_rgb = *rgb;
                                            }
                                        }
                                    });
                                });

                                ui.add_space(12.0);

                                // CH2 custom color
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    ui.label(
                                        RichText::new("CH2 サブ波形の色を個別に指定")
                                            .size(12.5)
                                            .color(colors.text_primary),
                                    );
                                    help_tip(
                                        ui,
                                        "OFF のときはアクセント色から自動で見やすい配色を導出します。",
                                        colors,
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.spacing_mut().item_spacing.x = 10.0;
                                        if app.settings.use_custom_ch2 {
                                            ui.color_edit_button_srgb(&mut app.settings.custom_ch2_rgb);
                                        }
                                        toggle_switch(ui, &mut app.settings.use_custom_ch2, colors);
                                    });
                                });
                            });

                            ui.add_space(16.0);

                            // 3. Graph rendering
                            settings_card(ui, colors, |ui| {
                                section_heading(ui, "グラフ描画", colors);
                                ui.add_space(12.0);

                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("波形線の太さ").size(12.5).color(colors.text_primary));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.spacing_mut().item_spacing.x = 8.0;
                                        ui.label(
                                            RichText::new(format!("{:.1} px", app.settings.wave_stroke_width))
                                                .monospace()
                                                .size(11.5)
                                                .color(colors.text_secondary),
                                        );
                                        ui.add(
                                            egui::Slider::new(&mut app.settings.wave_stroke_width, 0.8..=4.0)
                                                .step_by(0.1)
                                                .show_value(false),
                                        );
                                    });
                                });

                                ui.add_space(10.0);

                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("FFT 線の太さ").size(12.5).color(colors.text_primary));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.spacing_mut().item_spacing.x = 8.0;
                                        ui.label(
                                            RichText::new(format!("{:.1} px", app.settings.fft_stroke_width))
                                                .monospace()
                                                .size(11.5)
                                                .color(colors.text_secondary),
                                        );
                                        ui.add(
                                            egui::Slider::new(&mut app.settings.fft_stroke_width, 0.8..=4.0)
                                                .step_by(0.1)
                                                .show_value(false),
                                        );
                                    });
                                });

                                ui.add_space(12.0);

                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("水平電圧ガイド点線を表示")
                                            .size(12.5)
                                            .color(colors.text_primary),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        toggle_switch(ui, &mut app.settings.show_voltage_guides, colors);
                                    });
                                });

                                ui.add_space(10.0);

                                ui.add_enabled_ui(app.settings.show_voltage_guides, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new("ガイド点線の濃さ")
                                                .size(12.5)
                                                .color(colors.text_primary),
                                        );
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            ui.spacing_mut().item_spacing.x = 8.0;
                                            ui.label(
                                                RichText::new(format!("{:.1}×", app.settings.guide_opacity_scale))
                                                    .monospace()
                                                    .size(11.5)
                                                    .color(colors.text_secondary),
                                            );
                                            ui.add(
                                                egui::Slider::new(&mut app.settings.guide_opacity_scale, 0.3..=2.5)
                                                    .step_by(0.1)
                                                    .show_value(false),
                                            );
                                        });
                                    });
                                });
                            });

                            ui.add_space(16.0);

                            // 4. Camera recording defaults
                            settings_card(ui, colors, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    section_heading(ui, "カメラ録画の既定値", colors);
                                    help_tip(
                                        ui,
                                        "「記録」開始時に録画される camera.mp4 のフレームレートとビットレートです。\n「カメラ」タブ側と同じ設定値に連動します。",
                                        colors,
                                    );
                                });
                                ui.add_space(12.0);

                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("動画フレームレート").size(12.5).color(colors.text_primary));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        for &fps in VIDEO_FPS_OPTIONS.iter().rev() {
                                            if surface_button(
                                                ui,
                                                &format!("{fps} fps"),
                                                None,
                                                app.settings.cam_video_fps == fps,
                                                Some(58.0),
                                                28.0,
                                                colors,
                                            )
                                            .clicked()
                                            {
                                                app.settings.cam_video_fps = fps;
                                            }
                                        }
                                    });
                                });

                                ui.add_space(10.0);

                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("動画画質 (ビットレート)").size(12.5).color(colors.text_primary));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        for &kbps in VIDEO_BITRATE_OPTIONS.iter().rev() {
                                            let lbl = if kbps >= 1000 {
                                                format!("{} Mbps", kbps / 1000)
                                            } else {
                                                format!("{kbps} kbps")
                                            };
                                            if surface_button(
                                                ui,
                                                &lbl,
                                                None,
                                                app.settings.cam_bitrate_kbps == kbps,
                                                Some(74.0),
                                                28.0,
                                                colors,
                                            )
                                            .clicked()
                                            {
                                                app.settings.cam_bitrate_kbps = kbps;
                                            }
                                        }
                                    });
                                });
                            });

                            ui.add_space(16.0);

                            // 5. Data directory & reset
                            settings_card(ui, colors, |ui| {
                                section_heading(ui, "データ保存先 / リセット", colors);
                                ui.add_space(12.0);

                                let cur_dir = app.backend.recorder.output_dir().display().to_string();
                                let is_rec = app.backend.recorder.status().active;
                                ui.label(
                                    RichText::new(cur_dir)
                                        .monospace()
                                        .size(11.0)
                                        .color(colors.text_secondary),
                                );
                                ui.add_space(10.0);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    ui.add_enabled_ui(!is_rec, |ui| {
                                        if surface_button(
                                            ui,
                                            "フォルダ変更",
                                            Some(Icon::Folder),
                                            false,
                                            None,
                                            30.0,
                                            colors,
                                        )
                                        .clicked()
                                        {
                                            app.pick_recordings_dir();
                                        }
                                        if surface_button(ui, "既定に戻す", None, false, None, 30.0, colors)
                                            .on_hover_text("実行ファイルと同じ階層の recordings/ へ戻します")
                                            .clicked()
                                        {
                                            app.reset_recordings_dir_to_default();
                                        }
                                    });

                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if surface_button(
                                            ui,
                                            "表示設定を初期値に戻す",
                                            None,
                                            false,
                                            None,
                                            30.0,
                                            colors,
                                        )
                                        .clicked()
                                        {
                                            app.settings = AppSettings::default();
                                            app.theme = app.settings.theme;
                                            app.set_toast("設定を初期値に戻しました");
                                        }
                                    });
                                });
                            });

                            ui.add_space(16.0);
                        },
                    );
                });
            });
    });

    if app.settings != before {
        app.settings = app.settings.clone().normalized();
        app.save_settings();
    }
}

fn settings_card(ui: &mut egui::Ui, colors: &UiColors, add_contents: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(colors.l1)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::same(18))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add_contents(ui);
        });
}

fn draw_settings_preview(ui: &mut egui::Ui, app: &CatEarsApp, colors: &UiColors) {
    let w = ui.available_width();
    let h = 92.0;
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::same(8), colors.l0);

    let plot = rect.shrink2(vec2(16.0, 12.0));
    if app.settings.show_voltage_guides {
        for i in 0..=2 {
            let y = plot.top() + (i as f32 / 2.0) * plot.height();
            let col = if i == 1 {
                colors.guide_zero
            } else {
                colors.guide_normal
            };
            draw_dashed_hline(&painter, plot.left(), plot.right(), y, col);
        }
    }

    let steps = 160usize;
    let stroke_w = app.settings.wave_stroke_width.clamp(0.8, 4.0);
    let cy = plot.center().y;
    let amp = plot.height() * 0.34;
    let pts1: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let y = cy - amp * ((t * 4.0 * TAU).sin() * 0.72 + (t * 9.0 * TAU).sin() * 0.28);
            pos2(plot.left() + t * plot.width(), y)
        })
        .collect();
    let pts2: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let y = cy - amp * 0.75 * ((t * 3.0 * TAU + 1.1).sin() * 0.78 + (t * 7.0 * TAU).sin() * 0.22);
            pos2(plot.left() + t * plot.width(), y)
        })
        .collect();

    painter.add(Shape::line(pts2, Stroke::new(stroke_w, colors.ch2)));
    painter.add(Shape::line(pts1, Stroke::new(stroke_w, colors.ch1)));
    painter.text(
        pos2(plot.left() + 4.0, plot.top() + 2.0),
        egui::Align2::LEFT_TOP,
        "CH1",
        egui::FontId::proportional(10.5),
        colors.ch1,
    );
    painter.text(
        pos2(plot.left() + 34.0, plot.top() + 2.0),
        egui::Align2::LEFT_TOP,
        "CH2",
        egui::FontId::proportional(10.5),
        colors.ch2,
    );
}
