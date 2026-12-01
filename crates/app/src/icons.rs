use std::f32::consts::PI;

use egui::{
    Color32, CursorIcon, Painter, Pos2, Rect, Response, Role, Sense, Shape, Stroke, Ui, WidgetInfo,
    pos2, vec2,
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
    let line = |points: &[(f32, f32)]| {
        painter.add(Shape::line(
            points.iter().map(|&(x, y)| point(x, y)).collect(),
            stroke,
        ));
    };
    match icon {
        Icon::Play => line(&[(-4.5, -6.4), (5.5, 0.0), (-4.5, 6.4), (-4.5, -6.4)]),
        Icon::Pause => {
            for x in [-3.0, 3.0] {
                painter.rect_stroke(
                    Rect::from_center_size(point(x, 0.0), vec2(2.8, 11.5)),
                    1,
                    stroke,
                    egui::StrokeKind::Middle,
                );
            }
        }
        Icon::Restart => restart(painter, center, stroke),
        Icon::Controls => {
            for (y, stop) in [(-6.0, 1.5), (0.0, -2.8), (6.0, 3.0)] {
                line(&[(-6.8, y), (stop - 0.8, y)]);
                line(&[(stop + 0.8, y), (6.8, y)]);
                line(&[(stop, y - 1.6), (stop, y + 1.6)]);
            }
        }
        Icon::EnterFullscreen | Icon::ExitFullscreen => {
            let (tip, end) = if matches!(icon, Icon::EnterFullscreen) {
                (6.8, 2.7)
            } else {
                (3.1, 7.0)
            };
            for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                line(&[(x * end, y * tip), (x * tip, y * tip), (x * tip, y * end)]);
            }
        }
        Icon::Close => {
            line(&[(-4.1, -4.1), (4.1, 4.1)]);
            line(&[(4.1, -4.1), (-4.1, 4.1)]);
        }
    }
}

fn restart(painter: &Painter, center: Pos2, stroke: Stroke) {
    let points = (0..=24)
        .map(|step| {
            let angle = -2.53 + 1.77 * PI * (step as f32 / 24.0);
            center + vec2(angle.cos(), angle.sin()) * 6.35
        })
        .collect();
    painter.add(Shape::line(points, stroke));
    painter.add(Shape::line(
        vec![
            center + vec2(-5.4, -7.0),
            center + vec2(-5.4, -3.4),
            center + vec2(-1.8, -3.4),
        ],
        stroke,
    ));
}
