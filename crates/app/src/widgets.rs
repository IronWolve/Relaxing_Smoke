use std::io::Write as _;

use egui::{
    Align, Align2, Color32, CursorIcon, FontId, Label, Rect, RichText, Role, Sense, Slider, Stroke,
    StrokeKind, Ui, UiBuilder, WidgetInfo, pos2, vec2,
};

use crate::theme::{ACCENT, BORDER, HIGHLIGHT, TEXT, VALUE, focus_ring};

pub(crate) fn divider(ui: &mut Ui) {
    ui.add_space(4.0);
    let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter()
        .hline(line.x_range(), line.center().y, Stroke::new(1.0, HIGHLIGHT));
    ui.add_space(6.0);
}

pub(crate) fn pill(ui: &mut Ui, label: &str, active: bool) -> egui::Response {
    let font = FontId::proportional(11.0);
    let width = ui.fonts_mut(|f| f.layout_no_wrap(label.to_owned(), font.clone(), TEXT).size().x);
    let (rect, response) = ui.allocate_exact_size(vec2(width + 14.0, 22.0), Sense::click());
    let fill = if active {
        ACCENT
    } else if response.hovered() {
        HIGHLIGHT
    } else {
        Color32::from_white_alpha(10)
    };
    let text_color = if active {
        Color32::from_rgb(18, 16, 14)
    } else {
        TEXT
    };
    ui.painter().rect_filled(rect, 4, fill);
    if !active {
        ui.painter()
            .rect_stroke(rect, 4, Stroke::new(1.0, BORDER), StrokeKind::Inside);
    }
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, label, font, text_color);
    focus_ring(ui, &response, 4);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

pub(crate) fn slider(ui: &mut Ui, text: &str, value: &mut f32, minimum: f64) -> bool {
    ui.add_space(9.0);
    let width = ui.available_width();
    let (label_rect, _) = ui.allocate_exact_size(vec2(width, 12.0), Sense::hover());
    let mut label_ui = ui.new_child(
        UiBuilder::new()
            .max_rect(label_rect)
            .layout(egui::Layout::left_to_right(Align::Center)),
    );
    let label = label_ui.add(Label::new(RichText::new(text).size(12.0)).sense(Sense::CLICK));
    ui.add_space(7.0);
    let mut percent = (f64::from(*value) * 100.0).round();
    let response = ui
        .scope(|ui| {
            let spacing = ui.spacing_mut();
            spacing.slider_width = width;
            spacing.interact_size.y = 18.0;
            ui.set_opacity(0.0);
            ui.add(
                Slider::new(&mut percent, minimum..=100.0)
                    .show_value(false)
                    .step_by(1.0)
                    .smart_aim(false),
            )
        })
        .inner
        .labelled_by(label.id)
        .on_hover_cursor(CursorIcon::PointingHand);
    if response.changed() {
        *value = percent as f32 / 100.0;
    }
    let mut digits = [0_u8; 8];
    ui.painter().text(
        label_rect.right_center(),
        Align2::RIGHT_CENTER,
        format_int(&mut digits, percent as i32),
        FontId::proportional(12.0),
        VALUE,
    );
    if label.clicked() {
        response.request_focus();
    }
    draw_slider(
        ui,
        response.rect,
        ((percent - minimum) / (100.0 - minimum)) as f32,
    );
    focus_ring(ui, &response, 4);
    ui.add_space(9.0);
    response.has_focus()
}

fn draw_slider(ui: &Ui, rect: Rect, fraction: f32) {
    let radius = rect.height() / 2.5;
    let center = pos2(
        rect.left() + radius + fraction * (rect.width() - 2.0 * radius),
        rect.center().y,
    );
    let rail = Rect::from_center_size(rect.center(), vec2(rect.width(), 4.0));
    ui.painter()
        .rect_filled(rail, 2, Color32::from_white_alpha(46));
    ui.painter().rect_filled(
        Rect::from_min_max(rail.min, pos2(center.x, rail.max.y)),
        2,
        ACCENT,
    );
    ui.painter().circle_filled(center, radius, ACCENT);
}

pub(crate) fn toggle(ui: &mut Ui, label: &str, checked: &mut bool, enabled: bool) -> egui::Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, mut response) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), sense);
    if response.clicked() {
        *checked = !*checked;
        response.mark_changed();
    }
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled, *checked, label));
    ui.painter().text(
        rect.left_center(),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.0),
        if enabled { TEXT } else { VALUE },
    );
    let check = Rect::from_center_size(rect.right_center() - vec2(9.0, 0.0), vec2(18.0, 18.0));
    if *checked {
        ui.painter()
            .rect_filled(check, 3, if enabled { ACCENT } else { VALUE });
        let c = check.center();
        let dark = Stroke::new(1.8, Color32::from_rgb(18, 16, 14));
        ui.painter()
            .line_segment([c + vec2(-4.0, 0.0), c + vec2(-1.0, 3.0)], dark);
        ui.painter()
            .line_segment([c + vec2(-1.0, 3.0), c + vec2(5.0, -4.0)], dark);
    } else {
        ui.painter()
            .rect_stroke(check, 3, Stroke::new(1.0, VALUE), StrokeKind::Inside);
    }
    focus_ring(ui, &response, 4);
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

pub(crate) fn format_int(buf: &mut [u8; 8], value: i32) -> &str {
    let mut cursor = &mut buf[..];
    let _ = write!(cursor, "{value}");
    let written = 8 - cursor.len();
    std::str::from_utf8(&buf[..written]).unwrap_or("0")
}

pub(crate) fn format_fps(buf: &mut [u8; 16], fps: u32) -> &str {
    let mut cursor = &mut buf[..];
    let _ = write!(cursor, "{fps} fps");
    let written = 16 - cursor.len();
    std::str::from_utf8(&buf[..written]).unwrap_or("-- fps")
}
