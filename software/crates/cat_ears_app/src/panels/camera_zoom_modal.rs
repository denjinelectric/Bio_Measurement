//! Borderless click-to-zoom modal overlay for Live camera preview and Replay video/snapshot.

use egui::{vec2, Align, CornerRadius, Layout, RichText};

use crate::app::{CameraZoomSource, CatEarsApp};
use crate::theme::UiColors;
use crate::widgets::{ghost_icon_button, Icon};

pub fn draw_camera_zoom_modal(app: &mut CatEarsApp, ctx: &egui::Context, colors: &UiColors) {
    let Some(source) = app.camera_zoom else {
        return;
    };

    let screen = ctx.screen_rect();

    // Dimmed backdrop (click outside to dismiss)
    egui::Area::new(egui::Id::new("camera_zoom_scrim"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .interactable(true)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
            ui.painter().rect_filled(
                rect,
                CornerRadius::ZERO,
                egui::Color32::from_black_alpha(if colors.is_dark { 175 } else { 110 }),
            );
            if resp.clicked() {
                app.camera_zoom = None;
            }
        });

    let modal_w = (screen.width() * 0.86).clamp(480.0, 1120.0);
    let modal_h = (screen.height() * 0.86).clamp(320.0, 680.0);
    let mut should_close = false;

    egui::Window::new("camera_zoom_modal_win")
        .order(egui::Order::Foreground)
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .fixed_size(vec2(modal_w, modal_h))
        .frame(
            egui::Frame::new()
                .fill(colors.l1)
                .corner_radius(CornerRadius::same(12))
                .inner_margin(egui::Margin::same(16))
                .shadow(egui::epaint::Shadow {
                    offset: [0, 14],
                    blur: 36,
                    spread: 0,
                    color: egui::Color32::from_black_alpha(if colors.is_dark { 190 } else { 70 }),
                }),
        )
        .show(ctx, |ui| {
            let (title, badge_txt, badge_col) = match source {
                CameraZoomSource::Live => {
                    let is_rec = app.backend.recorder.status().active;
                    let txt = if is_rec { "● REC" } else { "● LIVE" };
                    let col = if is_rec { colors.danger } else { colors.primary };
                    ("カメラ拡大表示", txt, col)
                }
                CameraZoomSource::Replay => {
                    let has_vid = app.replay_video.has_video();
                    (
                        "リプレイ映像拡大表示",
                        if has_vid { "VIDEO" } else { "SNAP" },
                        if has_vid { colors.primary } else { colors.text_primary },
                    )
                }
            };

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(RichText::new(title).size(14.5).color(colors.text_primary));
                let br = ui.allocate_exact_size(vec2(52.0, 18.0), egui::Sense::hover()).0;
                ui.painter().rect_filled(br, CornerRadius::same(4), colors.l2);
                ui.painter().text(
                    br.center(),
                    egui::Align2::CENTER_CENTER,
                    badge_txt,
                    egui::FontId::monospace(9.5),
                    badge_col,
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ghost_icon_button(ui, Icon::Close, 28.0, false, colors).clicked() {
                        should_close = true;
                    }
                    ui.label(
                        RichText::new("Esc / 外側クリックで閉じる")
                            .size(11.0)
                            .color(colors.text_secondary),
                    );
                });
            });

            ui.add_space(10.0);

            let img_size = ui.available_size();
            let (img_rect, _) = ui.allocate_exact_size(img_size, egui::Sense::hover());
            ui.painter()
                .rect_filled(img_rect, CornerRadius::same(8), colors.l0);

            let tex_opt = match source {
                CameraZoomSource::Live => app.camera.update_texture(ctx),
                CameraZoomSource::Replay => {
                    let playhead = app.backend.replay.playhead_s();
                    if app.replay_video.has_video() {
                        app.replay_video.update_for_playhead(playhead, ctx)
                    } else {
                        app.replay_snap_texture.as_ref()
                    }
                }
            };

            if let Some(tex) = tex_opt {
                let tex_sz = tex.size_vec2();
                let draw_rect = if tex_sz.x > 0.0 && tex_sz.y > 0.0 {
                    let scale = (img_rect.width() / tex_sz.x).min(img_rect.height() / tex_sz.y);
                    egui::Rect::from_center_size(img_rect.center(), tex_sz * scale)
                } else {
                    img_rect
                };
                egui::Image::new(tex)
                    .corner_radius(CornerRadius::same(8))
                    .paint_at(ui, draw_rect);
            } else {
                ui.painter().text(
                    img_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "映像がありません",
                    egui::FontId::proportional(13.0),
                    colors.text_secondary,
                );
            }
        });

    if should_close {
        app.camera_zoom = None;
    }
}
