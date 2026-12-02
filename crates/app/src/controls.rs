use egui::{
    Align, Align2, Area, Context, CursorIcon, FontId, Id, Order, Rect, RichText, ScrollArea, Sense,
    Ui, UiBuilder, pos2, vec2,
};
use smoke_settings::{PRESETS, PRESETS_3D, Preset, Quality, Settings, SimulationOptions};
use smoke_sim::Diagnostics;

use crate::diagnostics;
use crate::icons::{Icon, button};
use crate::pacing::Pacing;
use crate::theme::{FPS, TEXT, VALUE, VERSION, heading_family, panel_frame};
use crate::widgets::{divider, format_fps, pill, slider, toggle};

#[derive(Default)]
pub(crate) struct PanelAction {
    pub close: bool,
    pub reset: bool,
    pub reset_source: bool,
    pub reset_room: bool,
    pub editing: bool,
    pub vsync_changed: bool,
    pub mode_changed: bool,
    pub options_changed: bool,
}

pub(crate) struct PanelOutput {
    pub action: PanelAction,
    pub rect: Rect,
}

pub(crate) struct PanelState<'a> {
    pub pacing: &'a Pacing,
    pub diagnostics: Option<Diagnostics>,
    pub present_label: &'a str,
    pub show_diagnostics: &'a mut bool,
    pub settings: &'a mut Settings,
    pub options: &'a mut SimulationOptions,
    pub vsync: &'a mut bool,
    pub can_disable_vsync: bool,
    pub custom_source: bool,
    pub custom_room: bool,
}

pub(crate) fn panel(
    context: &Context,
    rect: Rect,
    opacity: f32,
    state: PanelState<'_>,
) -> PanelOutput {
    let blurred = state.options.backdrop_blur && !state.options.strict_original;
    let (position, pivot, width, height) = panel_layout(rect);
    let response = Area::new(Id::unique("appearance"))
        .fixed_pos(position)
        .pivot(pivot)
        .order(Order::Foreground)
        .fade_in(false)
        .default_size(vec2(width, height))
        .interactable(opacity > 0.05)
        .show(context, |ui| {
            ui.set_opacity(opacity);
            panel_frame(true, blurred)
                .show(ui, |ui| {
                    ui.set_width(width - 34.0);
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    ScrollArea::vertical()
                        .id_salt("appearance-scroll")
                        .auto_shrink([false, true])
                        .max_height((height - 34.0).max(1.0))
                        .show(ui, |ui| {
                            ui.set_width((width - 42.0).max(1.0));
                            panel_body(ui, state)
                        })
                        .inner
                })
                .inner
        });
    PanelOutput {
        action: response.inner,
        rect: response.response.rect,
    }
}

fn panel_body(ui: &mut Ui, state: PanelState<'_>) -> PanelAction {
    let is_3d = state.options.use_volumetric();
    let (close, toggle_diag) = heading(ui, is_3d, state.pacing.fps(), *state.show_diagnostics);
    if toggle_diag {
        *state.show_diagnostics = !*state.show_diagnostics;
    }
    ui.add_space(8.0);
    if *state.show_diagnostics {
        diagnostics::show(ui, state.pacing, state.diagnostics, state.present_label);
    }
    preset_bar(ui, state.settings, is_3d);
    ui.add_space(6.0);
    let mut action = PanelAction {
        close,
        editing: controls(ui, state.settings),
        ..PanelAction::default()
    };
    divider(ui);
    engine_section(ui, state, &mut action);
    action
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

fn heading(ui: &mut Ui, is_3d: bool, fps: Option<u32>, diag_open: bool) -> (bool, bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::hover());
    let center = rect.center().y;
    let title_font = FontId::new(16.0, heading_family(ui.ctx()));
    let badge = if is_3d {
        concat!("3D · v", env!("CARGO_PKG_VERSION"))
    } else {
        concat!("v", env!("CARGO_PKG_VERSION"))
    };
    let title = ui.painter().text(
        pos2(rect.left(), center),
        Align2::LEFT_CENTER,
        "Relaxing Smoke",
        title_font,
        TEXT,
    );
    ui.painter().text(
        pos2(title.right() + 6.0, center + 1.0),
        Align2::LEFT_CENTER,
        badge,
        FontId::proportional(10.5),
        VERSION,
    );
    let mut fps_buf = [0_u8; 16];
    let fps_text = match fps {
        Some(val) => format_fps(&mut fps_buf, val),
        None => "-- fps",
    };
    let fps_rect = Rect::from_min_max(
        pos2(rect.right() - 96.0, center - 12.0),
        pos2(rect.right() - 38.0, center + 12.0),
    );
    let fps_resp = ui
        .interact(fps_rect, ui.scope_id().with("fps-toggle"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("Toggle frame timing");
    ui.painter().text(
        pos2(rect.right() - 42.0, center),
        Align2::RIGHT_CENTER,
        fps_text,
        FontId::proportional(11.0),
        if diag_open || fps_resp.hovered() { TEXT } else { FPS },
    );
    let close_rect = Rect::from_center_size(pos2(rect.right() - 16.0, center), vec2(32.0, 32.0));
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(close_rect)
            .layout(egui::Layout::top_down(Align::Min)),
    );
    let closed = button(
        &mut child,
        Icon::Close,
        "Close appearance controls",
        "Close",
        None,
        32.0,
    )
    .clicked();
    (closed, fps_resp.clicked())
}

fn preset_bar(ui: &mut Ui, settings: &mut Settings, is_3d: bool) {
    let list: &[Preset] = if is_3d { &PRESETS_3D } else { &PRESETS };
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        for preset in list {
            let active = *settings == preset.settings;
            if pill(ui, preset.name, active).clicked() {
                *settings = preset.settings;
            }
        }
    });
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
    divider(ui);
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

fn engine_section(ui: &mut Ui, state: PanelState<'_>, action: &mut PanelAction) {
    let strict = state.options.strict_original;
    let vol = toggle(ui, "3D volumetric", &mut state.options.volumetric, !strict);
    action.mode_changed = vol.changed();
    action.options_changed |= vol.changed();
    action.editing |= vol.has_focus();
    let enh = toggle(ui, "Enhanced solver", &mut state.options.enhanced, !strict);
    action.options_changed |= enh.changed();
    action.editing |= enh.has_focus();
    if !state.options.transparent_background {
        let blk = toggle(ui, "Black backdrop", &mut state.options.black_background, true);
        action.options_changed |= blk.changed();
        action.editing |= blk.has_focus();
    }
    let vs = toggle(ui, "Vsync", state.vsync, state.can_disable_vsync);
    action.vsync_changed = vs.changed();
    action.editing |= vs.has_focus();

    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
        ui.label(RichText::new("Quality").size(12.0).color(TEXT));
        ui.add_space(8.0);
        for level in Quality::ALL {
            let active = state.options.quality == level;
            if !strict && pill(ui, level.label(), active).clicked() && !active {
                state.options.quality = level;
                action.options_changed = true;
            }
        }
    });
    ui.add_space(10.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        let reset_btn = ui.button("Reset to defaults");
        action.reset = reset_btn.clicked();
        action.editing |= reset_btn.has_focus();
        if state.custom_source && ui.button("Reset source").clicked() {
            action.reset_source = true;
        }
        if state.custom_room && ui.button("Default room").clicked() {
            action.reset_room = true;
        }
    });
    ui.add_space(6.0);
    ui.label(
        RichText::new("Shift+drag scene to place source • Drop image for room")
            .size(10.5)
            .color(VALUE),
    );
}
