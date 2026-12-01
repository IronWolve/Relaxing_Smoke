use egui::{Align2, Area, Context, Id, Order, Rect, Ui, vec2};

use crate::icons::{Icon, button};
use crate::theme::panel_frame;

#[derive(Default)]
pub(crate) struct ToolbarAction {
    pub pause: bool,
    pub restart: bool,
    pub controls: bool,
    pub fullscreen: bool,
}

pub(crate) struct ToolbarOutput {
    pub action: ToolbarAction,
    pub rect: Rect,
}

pub(crate) fn show(
    context: &Context,
    rect: Rect,
    opacity: f32,
    blurred: bool,
    paused: bool,
    expanded: bool,
    fullscreen: bool,
) -> ToolbarOutput {
    let margin = if rect.width() <= 560.0 { 10.0 } else { 16.0 };
    let position = rect.right_top() + vec2(-margin, margin);
    let response = Area::new(Id::unique("toolbar"))
        .fixed_pos(position)
        .pivot(Align2::RIGHT_TOP)
        .order(Order::Middle)
        .fade_in(false)
        .default_size(vec2(174.0, 48.0))
        .interactable(opacity > 0.05)
        .show(context, |ui| {
            ui.set_opacity(opacity);
            panel_frame(false, blurred)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                    ui.horizontal(|ui| buttons(ui, paused, expanded, fullscreen))
                        .inner
                })
                .inner
        });
    ToolbarOutput {
        action: response.inner,
        rect: response.response.rect,
    }
}

fn buttons(ui: &mut Ui, paused: bool, expanded: bool, fullscreen: bool) -> ToolbarAction {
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
