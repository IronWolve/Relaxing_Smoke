use std::f32::consts::PI;

use egui::{
    Color32, CursorIcon, IconData, Painter, Pos2, Rect, Response, Role, Sense, Stroke, Ui,
    WidgetInfo, pos2, vec2,
};

use crate::theme::{HIGHLIGHT, ICON, focus_ring};

#[derive(Clone, Copy)]
pub(crate) enum Icon {
    Play,
    Pause,
    Restart,
    Controls,
    EnterFullscreen,
    ExitFullscreen,
    Close,
}

pub(crate) fn button(
    ui: &mut Ui,
    icon: Icon,
    name: &str,
    tooltip: &str,
    pressed: Option<bool>,
    side: f32,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(side, side), Sense::click());
    let response = response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tooltip);
    response.widget_info(|| match pressed {
        Some(pressed) => WidgetInfo::selected(Role::Button, ui.is_enabled(), pressed, name),
        None => WidgetInfo::labeled(Role::Button, ui.is_enabled(), name),
    });
    let highlighted = response.hovered() || response.has_focus() || pressed == Some(true);
    let color = if highlighted { Color32::WHITE } else { ICON };
    if highlighted {
        ui.painter().rect_filled(rect, 6, HIGHLIGHT);
    }
    draw_icon(ui.painter(), rect, icon, color);
    focus_ring(ui, &response, 6);
    response
}

fn draw_icon(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let center = rect.center();
    let stroke = Stroke::new(1.275, color);
    let point = |x, y| pos2(center.x + x, center.y + y);
    let segment = |a: (f32, f32), b: (f32, f32)| {
        painter.line_segment([point(a.0, a.1), point(b.0, b.1)], stroke);
    };
    match icon {
        Icon::Play => {
            segment((-4.5, -6.75), (6.0, 0.0));
            segment((6.0, 0.0), (-4.5, 6.75));
            segment((-4.5, 6.75), (-4.5, -6.75));
        }
        Icon::Pause => {
            for x in [-3.0, 3.0] {
                painter.rect_stroke(
                    Rect::from_center_size(point(x, 0.0), vec2(3.0, 12.0)),
                    1,
                    stroke,
                    egui::StrokeKind::Middle,
                );
            }
        }
        Icon::Restart => restart(painter, center, stroke),
        Icon::Controls => {
            for (y, left_end, right_start, knob) in [
                (-6.0, -1.5, 1.5, 1.5),
                (0.0, -3.0, 0.0, -3.0),
                (6.0, 0.0, 3.0, 3.0),
            ] {
                segment((-6.75, y), (left_end, y));
                segment((right_start, y), (6.75, y));
                segment((knob, y - 1.5), (knob, y + 1.5));
            }
        }
        Icon::EnterFullscreen | Icon::ExitFullscreen => {
            let (tip, end) = if matches!(icon, Icon::EnterFullscreen) {
                (6.8, 2.7)
            } else {
                (3.1, 7.0)
            };
            for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                segment((x * end, y * tip), (x * tip, y * tip));
                segment((x * tip, y * tip), (x * tip, y * end));
            }
        }
        Icon::Close => {
            segment((-4.5, -4.5), (4.5, 4.5));
            segment((4.5, -4.5), (-4.5, 4.5));
        }
    }
}

fn restart(painter: &Painter, center: Pos2, stroke: Stroke) {
    let mut prev = center + vec2((-2.53_f32).cos(), (-2.53_f32).sin()) * 6.35;
    for step in 1..=20 {
        let angle = -2.53 + 1.77 * PI * (step as f32 / 20.0);
        let next = center + vec2(angle.cos(), angle.sin()) * 6.35;
        painter.line_segment([prev, next], stroke);
        prev = next;
    }
    let corner = center + vec2(-5.4, -3.4);
    painter.line_segment([center + vec2(-5.4, -7.0), corner], stroke);
    painter.line_segment([corner, center + vec2(-1.8, -3.4)], stroke);
}

pub(crate) fn app_icon() -> IconData {
    let side = 32_u32;
    let mut rgba = vec![0_u8; (side * side * 4) as usize];
    for y in 0..side {
        for x in 0..side {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let dx = (fx - 16.0).abs() - 10.0;
            let dy = (fy - 16.0).abs() - 10.0;
            let box_dist = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - 5.0;
            if box_dist > 0.5 {
                continue;
            }
            let edge_alpha = (0.5 - box_dist).clamp(0.0, 1.0);
            let t = (26.0 - fy) / 20.0;
            let curve_x = 16.0 + (t * 4.2).sin() * (2.6 * t.clamp(0.0, 1.0));
            let wisp = if (0.0..=1.05).contains(&t) {
                let width = 1.2 + t * 2.1;
                (-((fx - curve_x) / width).powi(2)).exp() * (1.0 - 0.35 * t)
            } else {
                0.0
            };
            let ember = (-((fx - 16.0).powi(2) + (fy - 26.5).powi(2)) / 3.2).exp();
            let r = (18.0 + wisp * 204.0 + ember * 235.0).clamp(0.0, 255.0) as u8;
            let g = (16.0 + wisp * 214.0 + ember * 124.0).clamp(0.0, 255.0) as u8;
            let b = (14.0 + wisp * 222.0 + ember * 56.0).clamp(0.0, 255.0) as u8;
            let idx = ((y * side + x) * 4) as usize;
            rgba[idx..idx + 4].copy_from_slice(&[r, g, b, (edge_alpha * 255.0) as u8]);
        }
    }
    IconData {
        rgba,
        width: side,
        height: side,
    }
}
