use egui::{
    Align, Align2, Area, Color32, Context, CursorIcon, FontId, Id, Label, Order, Rect, RichText,
    Role, ScrollArea, Sense, Slider, Stroke, StrokeKind, Ui, UiBuilder, WidgetInfo, pos2, vec2,
};
use smoke_settings::Settings;

use crate::icons::{Icon, button};
use crate::theme::{
    ACCENT, FPS, HIGHLIGHT, TEXT, VALUE, VERSION, focus_ring, heading_family, panel_frame,
};

#[derive(Default)]
pub(crate) struct ToolbarAction {
    pub pause: bool,
    pub restart: bool,
    pub controls: bool,
    pub fullscreen: bool,
}

pub(crate) fn toolbar(
    context: &Context,
    rect: Rect,
    opacity: f32,
    paused: bool,
    expanded: bool,
    fullscreen: bool,
) -> ToolbarAction {
    let margin = if rect.width() <= 560.0 { 10.0 } else { 16.0 };
    let position = rect.right_top() + vec2(-margin, margin);
    Area::new(Id::unique("toolbar"))
        .fixed_pos(position)
        .pivot(Align2::RIGHT_TOP)
        .order(Order::Foreground)
        .default_size(vec2(174.0, 48.0))
        .interactable(opacity == 1.0)
        .show(context, |ui| {
            ui.set_opacity(opacity);
            panel_frame(false)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                    ui.horizontal(|ui| toolbar_buttons(ui, paused, expanded, fullscreen))
                        .inner
                })
                .inner
        })
        .inner
}

fn toolbar_buttons(ui: &mut Ui, paused: bool, expanded: bool, fullscreen: bool) -> ToolbarAction {
    let (pause, pause_label) = if paused {
        (Icon::Play, "Resume smoke")
    } else {
        (Icon::Pause, "Pause smoke")
    };
    let (mode, mode_label, mode_tip) = if fullscreen {
        (Icon::ExitFullscreen, "Exit fullscreen", "Exit fullscreen")
    } else {
        (Icon::EnterFullscreen, "Enter fullscreen", "Fullscreen")
    };
    ToolbarAction {
        pause: button(ui, pause, pause_label, pause_label, Some(paused), 36.0).clicked(),
        restart: button(
            ui,
            Icon::Restart,
            "Restart smoke",
            "Restart smoke",
            None,
            36.0,
        )
        .clicked(),
        controls: button(
            ui,
            Icon::Controls,
            "Open appearance controls",
            "Appearance controls",
            Some(expanded),
            36.0,
        )
        .clicked(),
        fullscreen: button(ui, mode, mode_label, mode_tip, None, 36.0).clicked(),
    }
}

#[derive(Default)]
pub(crate) struct PanelAction {
    pub close: bool,
    pub reset: bool,
    pub editing: bool,
    pub vsync_changed: bool,
}

pub(crate) fn panel(
    context: &Context,
    rect: Rect,
    opacity: f32,
    fps: u32,
    settings: &mut Settings,
    vsync: &mut bool,
    can_disable_vsync: bool,
) -> PanelAction {
    let (position, pivot, width, height) = panel_layout(rect);
    Area::new(Id::unique("appearance"))
        .fixed_pos(position)
        .pivot(pivot)
        .order(Order::Foreground)
        .default_size(vec2(width, height))
        .interactable(opacity == 1.0)
        .show(context, |ui| {
            ui.set_opacity(opacity);
            panel_frame(true)
                .show(ui, |ui| {
                    ui.set_width(width - 34.0);
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    ScrollArea::vertical()
                        .id_salt("appearance-scroll")
                        .auto_shrink([false, true])
                        .max_height((height - 34.0).max(1.0))
                        .show(ui, |ui| {
                            let close = heading(ui, fps);
                            ui.add_space(12.0);
                            let editing = controls(ui, settings);
                            ui.add_space(10.0);
                            let vsync_changed =
                                toggle(ui, "Vsync", vsync, can_disable_vsync).changed();
                            let reset = ui.button("Reset to defaults").clicked();
                            PanelAction {
                                close,
                                reset,
                                editing,
                                vsync_changed,
                            }
                        })
                        .inner
                })
                .inner
        })
        .inner
}

fn panel_layout(rect: Rect) -> (egui::Pos2, Align2, f32, f32) {
    if rect.width() <= 560.0 {
        (
            rect.right_bottom() - vec2(10.0, 10.0),
            Align2::RIGHT_BOTTOM,
            rect.width() - 20.0,
            rect.height() - 20.0,
        )
    } else {
        (
            rect.right_top() + vec2(-16.0, 68.0),
            Align2::RIGHT_TOP,
            292.0,
            rect.height() - 84.0,
        )
    }
}

fn heading(ui: &mut Ui, fps: u32) -> bool {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::hover());
    let center = rect.center().y;
    let title_font = FontId::new(21.0, heading_family(ui.ctx()));
    let title = ui.painter().text(
        pos2(rect.left(), center),
        Align2::LEFT_CENTER,
        "Incense",
        title_font,
        TEXT,
    );
    ui.painter().text(
        pos2(title.right() + 6.0, center),
        Align2::LEFT_CENTER,
        "v0.0.51",
        FontId::proportional(11.0),
        VERSION,
    );
    ui.painter().text(
        pos2(rect.right() - 42.0, center),
        Align2::RIGHT_CENTER,
        format!("{fps} fps"),
        FontId::proportional(11.0),
        FPS,
    );
    let close = Rect::from_center_size(pos2(rect.right() - 16.0, center), vec2(32.0, 32.0));
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(close)
            .layout(egui::Layout::top_down(Align::Min)),
    );
    button(
        &mut child,
        Icon::Close,
        "Close appearance controls",
        "Close",
        None,
        32.0,
    )
    .clicked()
}

fn controls(ui: &mut Ui, settings: &mut Settings) -> bool {
    let rows = [
        ("Flow", &mut settings.speed),
        ("Smoothness", &mut settings.smoothness),
        ("Growth", &mut settings.growth),
        ("Rise", &mut settings.rise),
        ("Feeder", &mut settings.feeder),
        ("Curl", &mut settings.curl),
        ("Curls", &mut settings.curls),
        ("Breakup", &mut settings.breakup),
        ("Randomness", &mut settings.randomness),
        ("Breeze", &mut settings.breeze),
        ("Direction", &mut settings.direction),
        ("Spread", &mut settings.spread),
        ("Lifetime", &mut settings.lifetime),
    ];
    let mut editing = false;
    for (label, value) in rows {
        editing |= slider(ui, label, value, 0.0);
    }
    editing |= toggle(ui, "Open edges", &mut settings.open_edges, true).has_focus();
    ui.add_space(4.0);
    let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter()
        .hline(line.x_range(), line.center().y, Stroke::new(1.0, HIGHLIGHT));
    ui.add_space(6.0);
    for (label, value, min) in [
        ("Thickness", &mut settings.thickness, 15.0),
        ("Body", &mut settings.density, 30.0),
        ("Visibility", &mut settings.visibility, 0.0),
        ("Softness", &mut settings.softness, 0.0),
        ("Warmth", &mut settings.warmth, 0.0),
        ("Room", &mut settings.room_light, 35.0),
    ] {
        editing |= slider(ui, label, value, min);
    }
    editing
}

pub(crate) fn normalize(settings: &mut Settings) {
    use smoke_settings::CONTROL_NAMES;

    for name in CONTROL_NAMES {
        if let Some(value) = settings.value(name) {
            let minimum: f32 = match name {
                "thickness" => 0.15,
                "density" => 0.30,
                "roomlight" => 0.35,
                _ => 0.0,
            };
            let normalized = ((value * 100.0).round() / 100.0).max(minimum);
            let _ = settings.apply_override(name, &normalized.to_string());
        }
    }
}

fn slider(ui: &mut Ui, text: &str, value: &mut f32, minimum: f64) -> bool {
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
    ui.painter().text(
        label_rect.right_center(),
        Align2::RIGHT_CENTER,
        format!("{percent:.0}"),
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

fn toggle(ui: &mut Ui, label: &str, checked: &mut bool, enabled: bool) -> egui::Response {
    let (rect, mut response) = ui.allocate_exact_size(
        vec2(ui.available_width(), 38.0),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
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
        ui.painter().add(egui::Shape::line(
            vec![
                c + vec2(-4.0, 0.0),
                c + vec2(-1.0, 3.0),
                c + vec2(5.0, -4.0),
            ],
            Stroke::new(1.8, Color32::from_rgb(18, 16, 14)),
        ));
    } else {
        ui.painter()
            .rect_stroke(check, 3, Stroke::new(1.0, VALUE), StrokeKind::Inside);
    }
    focus_ring(ui, &response, 4);
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response.on_hover_text("The display only supports Vsync")
    }
}
