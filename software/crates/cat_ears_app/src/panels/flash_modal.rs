//! Borderless modal dialog for flashing embedded (or external) UF2 firmware to XIAO RP2350.

use egui::{vec2, Align, CornerRadius, Layout, RichText};

use crate::app::CatEarsApp;
use crate::theme::UiColors;
use crate::widgets::{ghost_icon_button, primary_button, section_heading, surface_button, Icon};

pub fn draw_flash_modal(app: &mut CatEarsApp, ctx: &egui::Context, colors: &UiColors) {
    if !app.flash_modal_open {
        return;
    }

    // Subtle dimming scrim behind modal (blocks background clicks)
    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new("flash_scrim"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .interactable(true)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
            ui.painter().rect_filled(
                rect,
                CornerRadius::ZERO,
                egui::Color32::from_black_alpha(if colors.is_dark { 150 } else { 90 }),
            );
        });

    egui::Window::new("flash_modal_win")
        .order(egui::Order::Foreground)
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .fixed_size(vec2(460.0, 340.0))
        .frame(
            egui::Frame::new()
                .fill(colors.l1)
                .corner_radius(CornerRadius::same(12))
                .inner_margin(egui::Margin::same(20))
                .shadow(egui::epaint::Shadow {
                    offset: [0, 12],
                    blur: 32,
                    spread: 0,
                    color: egui::Color32::from_black_alpha(if colors.is_dark { 180 } else { 60 }),
                }),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("RP2350 ファームウェア書き込み")
                        .size(15.0)
                        .color(colors.text_primary),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ghost_icon_button(ui, Icon::Close, 28.0, false, colors).clicked()
                        && !app.flash_in_progress
                    {
                        app.close_flash_modal();
                    }
                });
            });

            ui.add_space(12.0);
            section_heading(ui, "書き込み対象 UF2", colors);
            ui.add_space(4.0);

            egui::Frame::new()
                .fill(colors.l2)
                .corner_radius(CornerRadius::same(8))
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let src_name = app
                        .flash_uf2_override
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "内蔵: cat_ears_eeg.ino.uf2".to_string());
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(src_name).size(12.5).color(colors.text_primary));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if surface_button(ui, "外部選択", Some(Icon::Folder), false, None, 26.0, colors)
                                .clicked()
                                && !app.flash_in_progress
                            {
                                if let Some(path) = app
                                    .file_dialog()
                                    .add_filter("UF2 Firmware", &["uf2"])
                                    .pick_file()
                                {
                                    app.flash_uf2_override = Some(path);
                                    app.refresh_flash_info();
                                }
                            }
                            if app.flash_uf2_override.is_some()
                                && surface_button(ui, "内蔵へ", None, false, None, 26.0, colors)
                                    .clicked()
                                && !app.flash_in_progress
                            {
                                app.flash_uf2_override = None;
                                app.refresh_flash_info();
                            }
                        });
                    });
                    if let Some(info) = &app.flash_uf2_info {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(format!(
                                "{} bytes · {} blocks · RP2350: {}",
                                info.byte_len,
                                info.block_count,
                                if info.is_rp2350_compatible { "OK" } else { "NG" }
                            ))
                            .monospace()
                            .size(11.0)
                            .color(colors.text_secondary),
                        );
                        ui.label(
                            RichText::new(format!("SHA-256: {}", &info.sha256_hex[..24.min(info.sha256_hex.len())]))
                                .monospace()
                                .size(10.5)
                                .color(colors.text_secondary),
                        );
                    }
                });

            ui.add_space(12.0);
            section_heading(ui, "進捗 / ステータス", colors);
            ui.add_space(4.0);

            // Progress bar
            let (bar_rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), egui::Sense::hover());
            ui.painter()
                .rect_filled(bar_rect, CornerRadius::same(3), colors.l2);
            let fill_w = bar_rect.width() * app.flash_progress.clamp(0.0, 1.0);
            if fill_w > 0.0 {
                let fill_rect = egui::Rect::from_min_size(bar_rect.min, vec2(fill_w, bar_rect.height()));
                ui.painter()
                    .rect_filled(fill_rect, CornerRadius::same(3), colors.primary);
            }

            ui.add_space(6.0);
            ui.label(
                RichText::new(&app.flash_status_text)
                    .size(12.0)
                    .color(colors.text_secondary),
            );

            ui.add_space(14.0);
            ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                ui.horizontal(|ui| {
                    let btn_w = (ui.available_width() - 108.0).max(160.0);
                    if primary_button(
                        ui,
                        if app.flash_in_progress {
                            "書き込み中..."
                        } else {
                            "書き込み開始"
                        },
                        btn_w,
                        36.0,
                        true,
                        !app.flash_in_progress,
                        colors,
                    )
                    .clicked()
                    {
                        app.start_flash_firmware();
                    }
                    if surface_button(ui, "閉じる", None, false, Some(100.0), 36.0, colors).clicked()
                        && !app.flash_in_progress
                    {
                        app.close_flash_modal();
                    }
                });
            });
        });
}
