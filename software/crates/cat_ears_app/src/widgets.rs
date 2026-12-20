//! Custom borderless Fluent widgets and crisp 1.5px vector icons.

use std::f32::consts::TAU;

use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Response, Sense,
    Shape, Stroke, Ui,
};

use crate::theme::UiColors;

/// Crisp vector icon types drawn directly with `egui::Painter`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Sun,
    Moon,
    Flash,
    Minimize,
    Maximize,
    Close,
    Play,
    Pause,
    RecordDot,
    StopSquare,
    Refresh,
    Camera,
    Image,
    Folder,
    Send,
    ChevronDown,
}

/// Draw a vector icon centered in `rect` at `color`.
pub fn draw_icon(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.40;
    let stroke = Stroke::new(1.4_f32, color);

    match icon {
        Icon::Sun => {
            painter.circle_stroke(c, r * 0.45, stroke);
            for i in 0..8 {
                let a = i as f32 * TAU / 8.0;
                let dir = vec2(a.cos(), a.sin());
                painter.line_segment([c + dir * (r * 0.72), c + dir * r], stroke);
            }
        }
        Icon::Moon => {
            painter.circle_stroke(c, r * 0.72, stroke);
            // Draw crescent cutout highlight by arcing a slightly shifted line
            let pts: Vec<Pos2> = (0..=16)
                .map(|i| {
                    let a = -1.1 + (i as f32 / 16.0) * 4.1;
                    c + vec2(a.cos(), a.sin()) * (r * 0.56) + vec2(r * 0.22, -r * 0.14)
                })
                .collect();
            painter.add(Shape::line(pts, stroke));
        }
        Icon::Flash => {
            // Upload / firmware arrow inside tray
            let pts = [
                pos2(c.x - r * 0.75, c.y + r * 0.35),
                pos2(c.x - r * 0.75, c.y + r * 0.75),
                pos2(c.x + r * 0.75, c.y + r * 0.75),
                pos2(c.x + r * 0.75, c.y + r * 0.35),
            ];
            painter.add(Shape::line(pts.to_vec(), stroke));
            painter.line_segment([pos2(c.x, c.y + r * 0.35), pos2(c.x, c.y - r * 0.72)], stroke);
            painter.line_segment([pos2(c.x - r * 0.42, c.y - r * 0.28), pos2(c.x, c.y - r * 0.72)], stroke);
            painter.line_segment([pos2(c.x + r * 0.42, c.y - r * 0.28), pos2(c.x, c.y - r * 0.72)], stroke);
        }
        Icon::Minimize => {
            painter.line_segment([pos2(c.x - r * 0.75, c.y), pos2(c.x + r * 0.75, c.y)], Stroke::new(1.2_f32, color));
        }
        Icon::Maximize => {
            let sq = Rect::from_center_size(c, vec2(r * 1.45, r * 1.45));
            painter.rect_stroke(sq, CornerRadius::ZERO, Stroke::new(1.2_f32, color), egui::StrokeKind::Inside);
        }
        Icon::Close => {
            let d = r * 0.7;
            painter.line_segment([pos2(c.x - d, c.y - d), pos2(c.x + d, c.y + d)], Stroke::new(1.3_f32, color));
            painter.line_segment([pos2(c.x + d, c.y - d), pos2(c.x - d, c.y + d)], Stroke::new(1.3_f32, color));
        }
        Icon::Play => {
            let pts = vec![
                pos2(c.x - r * 0.48, c.y - r * 0.72),
                pos2(c.x + r * 0.74, c.y),
                pos2(c.x - r * 0.48, c.y + r * 0.72),
            ];
            painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        Icon::Pause => {
            let bw = r * 0.36;
            let bh = r * 1.32;
            let left = Rect::from_center_size(pos2(c.x - r * 0.36, c.y), vec2(bw, bh));
            let right = Rect::from_center_size(pos2(c.x + r * 0.36, c.y), vec2(bw, bh));
            painter.rect_filled(left, CornerRadius::same(1), color);
            painter.rect_filled(right, CornerRadius::same(1), color);
        }
        Icon::RecordDot => {
            painter.circle_filled(c, r * 0.62, color);
        }
        Icon::StopSquare => {
            let sq = Rect::from_center_size(c, vec2(r * 1.05, r * 1.05));
            painter.rect_filled(sq, CornerRadius::same(2), color);
        }
        Icon::Refresh => {
            let rr = r * 0.74;
            let pts: Vec<Pos2> = (0..=20)
                .map(|i| {
                    let a = -0.35 + (i as f32 / 20.0) * (TAU * 0.80);
                    c + vec2(a.cos(), a.sin()) * rr
                })
                .collect();
            if let Some(&tip) = pts.last() {
                painter.add(Shape::line(pts, stroke));
                painter.line_segment([tip, tip + vec2(-r * 0.1, -r * 0.45)], stroke);
                painter.line_segment([tip, tip + vec2(r * 0.42, -r * 0.08)], stroke);
            }
        }
        Icon::Camera => {
            let body = Rect::from_center_size(pos2(c.x, c.y + r * 0.1), vec2(r * 1.7, r * 1.18));
            painter.rect_stroke(body, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
            painter.circle_stroke(pos2(c.x, c.y + r * 0.12), r * 0.34, stroke);
            let hump = Rect::from_center_size(pos2(c.x, c.y - r * 0.52), vec2(r * 0.65, r * 0.28));
            painter.rect_stroke(hump, CornerRadius::same(1), stroke, egui::StrokeKind::Inside);
        }
        Icon::Image => {
            let box_r = Rect::from_center_size(c, vec2(r * 1.6, r * 1.3));
            painter.rect_stroke(box_r, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
            painter.circle_filled(pos2(c.x - r * 0.38, c.y - r * 0.25), r * 0.16, color);
            let mountain = vec![
                pos2(c.x - r * 0.62, c.y + r * 0.46),
                pos2(c.x - r * 0.12, c.y - r * 0.02),
                pos2(c.x + r * 0.18, c.y + r * 0.28),
                pos2(c.x + r * 0.42, c.y + r * 0.06),
                pos2(c.x + r * 0.66, c.y + r * 0.46),
            ];
            painter.add(Shape::line(mountain, stroke));
        }
        Icon::Folder => {
            let pts = vec![
                pos2(c.x - r * 0.82, c.y + r * 0.6),
                pos2(c.x - r * 0.82, c.y - r * 0.55),
                pos2(c.x - r * 0.15, c.y - r * 0.55),
                pos2(c.x + r * 0.05, c.y - r * 0.30),
                pos2(c.x + r * 0.82, c.y - r * 0.30),
                pos2(c.x + r * 0.82, c.y + r * 0.6),
                pos2(c.x - r * 0.82, c.y + r * 0.6),
            ];
            painter.add(Shape::line(pts, stroke));
        }
        Icon::Send => {
            let pts = vec![
                pos2(c.x - r * 0.72, c.y - r * 0.62),
                pos2(c.x + r * 0.78, c.y),
                pos2(c.x - r * 0.72, c.y + r * 0.62),
                pos2(c.x - r * 0.36, c.y),
                pos2(c.x - r * 0.72, c.y - r * 0.62),
            ];
            painter.add(Shape::line(pts, stroke));
        }
        Icon::ChevronDown => {
            let pts = vec![
                pos2(c.x - r * 0.6, c.y - r * 0.25),
                pos2(c.x, c.y + r * 0.35),
                pos2(c.x + r * 0.6, c.y - r * 0.25),
            ];
            painter.add(Shape::line(pts, Stroke::new(1.4_f32, color)));
        }
    }
}

/// Borderless tab button with a short centered orange underline bar when selected.
pub fn tab_button(ui: &mut Ui, label: &str, selected: bool, colors: &UiColors) -> Response {
    let font = FontId::proportional(13.5);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font.clone(), colors.text_primary);
    let desired = vec2(galley.size().x + 16.0, 30.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);

    let text_col = if selected {
        colors.primary
    } else if resp.hovered() {
        colors.text_primary
    } else {
        colors.text_secondary
    };
    ui.painter().text(rect.center() - vec2(0.0, 2.0), Align2::CENTER_CENTER, label, font, text_col);

    if selected {
        let bar = Rect::from_center_size(
            pos2(rect.center().x, rect.bottom() - 2.0),
            vec2(18.0_f32.min(rect.width() - 8.0), 2.5),
        );
        ui.painter().rect_filled(bar, CornerRadius::same(2), colors.primary);
    }
    resp
}

/// Compact Windows 11 Fluent toggle switch (36x20px, orange when ON).
pub fn toggle_switch(ui: &mut Ui, on: &mut bool, colors: &UiColors) -> Response {
    let desired = vec2(36.0, 20.0);
    let (rect, mut resp) = ui.allocate_exact_size(desired, Sense::click());
    resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }

    let t = ui.ctx().animate_bool(resp.id, *on);
    let r = rect.height() * 0.5;
    if *on {
        let fill = if resp.hovered() {
            colors.primary_hover
        } else {
            colors.primary
        };
        ui.painter().rect_filled(rect, CornerRadius::same(r as u8), fill);
    } else {
        let fill = if resp.hovered() { colors.l3 } else { colors.l2 };
        ui.painter().rect_filled(rect, CornerRadius::same(r as u8), fill);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(r as u8),
            Stroke::new(1.0_f32, colors.switch_off_border),
            egui::StrokeKind::Inside,
        );
    }

    let knob_x = egui::lerp((rect.left() + r)..=(rect.right() - r), t);
    let knob_col = if *on {
        Color32::WHITE
    } else {
        colors.switch_knob_off
    };
    ui.painter()
        .circle_filled(pos2(knob_x, rect.center().y), r - 3.5, knob_col);
    resp
}

/// Borderless L2 surface button (optional leading icon & active orange text).
pub fn surface_button(
    ui: &mut Ui,
    label: &str,
    icon: Option<Icon>,
    active: bool,
    width: Option<f32>,
    height: f32,
    colors: &UiColors,
) -> Response {
    surface_button_enabled(ui, label, icon, active, true, width, height, colors)
}

/// Borderless L2 surface button with explicit enabled state so disabled buttons still show hover tooltips.
#[allow(clippy::too_many_arguments)]
pub fn surface_button_enabled(
    ui: &mut Ui,
    label: &str,
    icon: Option<Icon>,
    active: bool,
    enabled: bool,
    width: Option<f32>,
    height: f32,
    colors: &UiColors,
) -> Response {
    let font = FontId::proportional(12.5);
    let text_w = if label.is_empty() {
        0.0
    } else {
        ui.painter()
            .layout_no_wrap(label.to_string(), font.clone(), colors.text_primary)
            .size()
            .x
    };
    let icon_w = if icon.is_some() { 16.0 } else { 0.0 };
    let gap = if icon.is_some() && !label.is_empty() {
        6.0
    } else {
        0.0
    };
    let calc_w = width.unwrap_or(text_w + icon_w + gap + 22.0);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(vec2(calc_w, height), sense);
    let resp = resp.on_hover_cursor(if enabled {
        egui::CursorIcon::PointingHand
    } else {
        egui::CursorIcon::NotAllowed
    });

    let bg = if enabled && (resp.is_pointer_button_down_on() || resp.hovered()) {
        colors.l3
    } else {
        colors.l2
    };
    ui.painter().rect_filled(rect, CornerRadius::same(7), bg);

    let fg = if !enabled {
        colors.text_secondary.linear_multiply(0.55)
    } else if active {
        colors.primary
    } else {
        colors.text_primary
    };
    let content_w = icon_w + gap + text_w;
    let start_x = rect.center().x - content_w * 0.5;
    if let Some(ic) = icon {
        let ir = Rect::from_center_size(pos2(start_x + icon_w * 0.5, rect.center().y), vec2(15.0, 15.0));
        draw_icon(ui.painter(), ir, ic, fg);
    }
    if !label.is_empty() {
        ui.painter().text(
            pos2(start_x + icon_w + gap, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            font,
            fg,
        );
    }
    resp
}

/// Transparent icon-only button with subtle L3 hover highlight.
pub fn ghost_icon_button(ui: &mut Ui, icon: Icon, size: f32, active: bool, colors: &UiColors) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(6), colors.l3);
    }
    let fg = if active {
        colors.primary
    } else if resp.hovered() {
        colors.text_primary
    } else {
        colors.text_secondary
    };
    let ir = Rect::from_center_size(rect.center(), vec2(size * 0.55, size * 0.55));
    draw_icon(ui.painter(), ir, icon, fg);
    resp
}

/// Orange primary CTA button (rounded 7px or full pill 999px).
pub fn primary_button(
    ui: &mut Ui,
    label: &str,
    width: f32,
    height: f32,
    pill: bool,
    enabled: bool,
    colors: &UiColors,
) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), sense);
    let resp = if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    };

    let bg = if !enabled {
        colors.l2
    } else if resp.hovered() {
        colors.primary_hover
    } else {
        colors.primary
    };
    let cr = if pill {
        CornerRadius::same((height * 0.5) as u8)
    } else {
        CornerRadius::same(7)
    };
    ui.painter().rect_filled(rect, cr, bg);
    let fg = if enabled {
        Color32::WHITE
    } else {
        colors.text_secondary
    };
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(13.0),
        fg,
    );
    resp
}

/// Circular main action button (Record/Stop, Pause/Play, Camera toggle).
pub fn circle_action_button(
    ui: &mut Ui,
    diameter: f32,
    icon: Icon,
    filled_primary: bool,
    colors: &UiColors,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(diameter, diameter), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let r = diameter * 0.5;
    let c = rect.center();

    if filled_primary {
        let fill = if resp.hovered() {
            colors.primary_hover
        } else {
            colors.primary
        };
        ui.painter().circle_filled(c, r, fill);
        let ir = Rect::from_center_size(c, vec2(diameter * 0.42, diameter * 0.42));
        draw_icon(ui.painter(), ir, icon, Color32::WHITE);
    } else {
        let fill = if resp.hovered() { colors.l3 } else { colors.l2 };
        ui.painter().circle_filled(c, r, fill);
        ui.painter()
            .circle_stroke(c, r - 0.5, Stroke::new(1.0_f32, colors.primary.linear_multiply(0.32)));
        let ir = Rect::from_center_size(c, vec2(diameter * 0.44, diameter * 0.44));
        draw_icon(ui.painter(), ir, icon, colors.text_primary);
    }
    resp
}

/// Borderless segmented group (`両ch | CH1 | CH2`) returning the clicked index if any.
pub fn segmented_control(ui: &mut Ui, labels: &[&str], selected: Option<usize>, colors: &UiColors) -> Option<usize> {
    let mut clicked = None;
    let total_w: f32 = labels.len() as f32 * 44.0;
    let (track, _) = ui.allocate_exact_size(vec2(total_w, 28.0), Sense::hover());
    ui.painter().rect_filled(track, CornerRadius::same(7), colors.l2);

    let seg_w = track.width() / labels.len() as f32;
    for (i, label) in labels.iter().enumerate() {
        let seg = Rect::from_min_size(
            pos2(track.left() + seg_w * i as f32, track.top()),
            vec2(seg_w, track.height()),
        );
        let resp = ui
            .interact(seg, ui.id().with(("seg", i, *label)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let is_sel = selected == Some(i);
        if is_sel || resp.hovered() {
            ui.painter()
                .rect_filled(seg.shrink(2.0), CornerRadius::same(5), colors.l3);
        }
        let fg = if is_sel {
            colors.primary
        } else {
            colors.text_primary
        };
        ui.painter()
            .text(seg.center(), Align2::CENTER_CENTER, *label, FontId::proportional(11.5), fg);
        if resp.clicked() {
            clicked = Some(i);
        }
    }
    clicked
}

/// Compact pair of independent hold toggles (`D8 | D9`). Returns `(left_clicked, right_clicked)`.
pub fn toggle_pair(
    ui: &mut Ui,
    left: &str,
    left_on: bool,
    right: &str,
    right_on: bool,
    colors: &UiColors,
) -> (bool, bool) {
    let (track, _) = ui.allocate_exact_size(vec2(88.0, 28.0), Sense::hover());
    ui.painter().rect_filled(track, CornerRadius::same(7), colors.l2);

    let mut out = (false, false);
    for (i, (label, is_on)) in [(left, left_on), (right, right_on)].into_iter().enumerate() {
        let seg = Rect::from_min_size(
            pos2(track.left() + 44.0 * i as f32, track.top()),
            vec2(44.0, track.height()),
        );
        let resp = ui
            .interact(seg, ui.id().with(("tp", i, label)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if is_on || resp.hovered() {
            ui.painter()
                .rect_filled(seg.shrink(2.0), CornerRadius::same(5), colors.l3);
        }
        let fg = if is_on {
            colors.primary
        } else {
            colors.text_primary
        };
        ui.painter()
            .text(seg.center(), Align2::CENTER_CENTER, label, FontId::monospace(11.5), fg);
        if resp.clicked() {
            if i == 0 {
                out.0 = true;
            } else {
                out.1 = true;
            }
        }
    }
    out
}

/// Borderless dropdown button with right-aligned chevron and clean floating popup menu.
pub fn borderless_dropdown<R>(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash,
    current_label: &str,
    width: f32,
    height: f32,
    colors: &UiColors,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    let id = ui.make_persistent_id(id_salt);
    let is_open = ui.memory(|m| m.is_popup_open(id));
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);

    let bg = if is_open || resp.hovered() {
        colors.l3
    } else {
        colors.l2
    };
    ui.painter().rect_filled(rect, CornerRadius::same(7), bg);
    ui.painter().text(
        pos2(rect.left() + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        current_label,
        FontId::proportional(12.0),
        colors.text_primary,
    );
    let chev_rect = Rect::from_center_size(pos2(rect.right() - 12.0, rect.center().y), vec2(12.0, 12.0));
    draw_icon(ui.painter(), chev_rect, Icon::ChevronDown, colors.text_secondary);

    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(id));
    }

    let mut result = None;
    egui::popup_below_widget(
        ui,
        id,
        &resp,
        egui::PopupCloseBehavior::CloseOnClick,
        |ui| {
            ui.set_min_width(width.max(120.0));
            result = Some(add_contents(ui));
        },
    );
    result
}

/// Selectable Fluent card item with `3px` orange left bar when selected.
pub fn fluent_list_card(
    ui: &mut Ui,
    time_str: &str,
    label: &str,
    trailing_icon: Option<Icon>,
    selected: bool,
    colors: &UiColors,
) -> Response {
    let desired = vec2(ui.available_width(), 38.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);

    let bg = if resp.hovered() || selected {
        colors.l3
    } else {
        colors.l2
    };
    ui.painter().rect_filled(rect, CornerRadius::same(8), bg);

    if selected {
        let bar = Rect::from_min_size(
            pos2(rect.left() + 1.0, rect.top() + 7.0),
            vec2(3.0, rect.height() - 14.0),
        );
        ui.painter().rect_filled(bar, CornerRadius::same(2), colors.primary);
    }

    ui.painter().text(
        pos2(rect.left() + 12.0, rect.center().y),
        Align2::LEFT_CENTER,
        time_str,
        FontId::monospace(11.0),
        colors.text_secondary,
    );
    ui.painter().text(
        pos2(rect.left() + 62.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.5),
        colors.text_primary,
    );

    if let Some(ic) = trailing_icon {
        let ir = Rect::from_center_size(pos2(rect.right() - 18.0, rect.center().y), vec2(15.0, 15.0));
        draw_icon(ui.painter(), ir, ic, colors.text_secondary);
    }
    resp
}

/// Small uppercase/secondary section heading (`11px`).
pub fn section_heading(ui: &mut Ui, text: &str, colors: &UiColors) {
    ui.label(
        egui::RichText::new(text)
            .size(11.0)
            .color(colors.text_secondary),
    );
}

/// Compact circular `?` help indicator showing an explanatory tooltip on hover.
pub fn help_tip(ui: &mut Ui, tip: &str, colors: &UiColors) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(15.0, 15.0), Sense::hover());
    let resp = resp
        .on_hover_cursor(egui::CursorIcon::Help)
        .on_hover_text(tip);
    let bg = if resp.hovered() {
        colors.l3
    } else {
        colors.l2
    };
    let fg = if resp.hovered() {
        colors.primary
    } else {
        colors.text_secondary
    };
    ui.painter().circle_filled(rect.center(), 7.5, bg);
    ui.painter().text(
        rect.center() + vec2(0.0, 0.2),
        Align2::CENTER_CENTER,
        "?",
        FontId::proportional(10.0),
        fg,
    );
    resp
}
