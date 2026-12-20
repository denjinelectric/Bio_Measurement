//! Integrated 44px borderless header / titlebar (main tabs, theme toggle, FW flash, caption controls).

use cat_ears_core::Theme;
use egui::{vec2, Align, Layout, Sense, ViewportCommand};

use crate::app::{CatEarsApp, MainTab};
use crate::theme::UiColors;
use crate::widgets::{ghost_icon_button, surface_button, tab_button, Icon};

pub fn draw_header(app: &mut CatEarsApp, ctx: &egui::Context, colors: &UiColors) {
    let header_frame = egui::Frame::new()
        .fill(colors.l1)
        .inner_margin(egui::Margin {
            left: 16,
            right: 8,
            top: 0,
            bottom: 0,
        });

    egui::TopBottomPanel::top("header_bar")
        .exact_height(44.0)
        .frame(header_frame)
        .show(ctx, |ui| {
            let full_rect = ui.max_rect();
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;

                // Left main tabs
                if tab_button(ui, "ライブ", app.main_tab == MainTab::Live, colors).clicked() {
                    app.main_tab = MainTab::Live;
                }
                if tab_button(ui, "リプレイ", app.main_tab == MainTab::Replay, colors).clicked() {
                    app.main_tab = MainTab::Replay;
                    app.refresh_sessions_if_empty();
                }
                if tab_button(ui, "設定", app.main_tab == MainTab::Settings, colors).clicked() {
                    app.main_tab = MainTab::Settings;
                }

                // Right-aligned utilities & window caption buttons
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;

                    if ghost_icon_button(ui, Icon::Close, 32.0, false, colors).clicked() {
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                    if ghost_icon_button(ui, Icon::Maximize, 32.0, false, colors).clicked() {
                        let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                        ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_max));
                    }
                    if ghost_icon_button(ui, Icon::Minimize, 32.0, false, colors).clicked() {
                        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                    }

                    ui.add_space(6.0);

                    if surface_button(ui, "FW書込", Some(Icon::Flash), false, None, 28.0, colors)
                        .clicked()
                    {
                        app.open_flash_modal();
                    }

                    let theme_icon = if colors.is_dark {
                        Icon::Sun
                    } else {
                        Icon::Moon
                    };
                    if ghost_icon_button(ui, theme_icon, 30.0, false, colors)
                        .on_hover_text(if colors.is_dark {
                            "ライトテーマ (印刷用) へ切替"
                        } else {
                            "ダークテーマ (夜間用) へ切替"
                        })
                        .clicked()
                    {
                        app.theme = match app.theme {
                            Theme::Dark => Theme::Light,
                            Theme::Light => Theme::Dark,
                        };
                        app.settings.theme = app.theme;
                        app.save_settings();
                        app.set_toast(if app.theme == Theme::Dark {
                            "テーマ: ダーク (夜間用)"
                        } else {
                            "テーマ: ライト (印刷用)"
                        });
                    }

                    // Remaining center space: toast + native window drag area
                    let avail = ui.available_width().max(16.0);
                    let (drag_rect, drag_resp) =
                        ui.allocate_exact_size(vec2(avail, full_rect.height()), Sense::click_and_drag());
                    if let Some(msg) = app.active_toast() {
                        ui.painter().text(
                            drag_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            msg,
                            egui::FontId::proportional(11.5),
                            colors.text_secondary,
                        );
                    }
                    if drag_resp.drag_started() {
                        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                    }
                    if drag_resp.double_clicked() {
                        let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                        ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_max));
                    }
                });
            });
        });
}
