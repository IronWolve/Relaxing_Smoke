use std::sync::Arc;

use egui::{Context, Event, Id, Key, PointerButton, Rect, Sense, Ui};
use smoke_sim::{GlassRects, RoomImage};

use crate::scene;

#[derive(Default)]
pub(crate) struct Keys {
    pub pause: bool,
    pub restart: bool,
    pub close: bool,
    pub fullscreen: bool,
}

impl Keys {
    pub(crate) fn read(context: &Context) -> Self {
        let mut keys = Self::default();
        context.input(|input| {
            for event in &input.events {
                if let Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } = event
                {
                    match key {
                        Key::Space => keys.pause = true,
                        Key::R => keys.restart = true,
                        Key::Escape => keys.close = true,
                        Key::F11 => keys.fullscreen = true,
                        Key::Enter if modifiers.alt => keys.fullscreen = true,
                        _ => (),
                    }
                }
            }
        });
        keys
    }
}

pub(crate) enum SceneInput {
    None,
    ToggleFullscreen,
    Anchor(Option<[f32; 2]>),
}

pub(crate) fn scene_pointer(ui: &mut Ui, rect: Rect) -> SceneInput {
    let response = ui.interact(rect, Id::unique("scene"), Sense::click_and_drag());
    let shift = ui.ctx().input(|input| input.modifiers.shift);
    if shift && response.double_clicked() {
        return SceneInput::Anchor(None);
    }
    if shift
        && (response.clicked() || response.dragged_by(PointerButton::Primary))
        && let Some(pos) = response.interact_pointer_pos()
    {
        let u = ((pos.x - rect.left()) / rect.width().max(1.0)).clamp(0.02, 0.98);
        let v = (1.0 - (pos.y - rect.top()) / rect.height().max(1.0)).clamp(0.02, 0.96);
        return SceneInput::Anchor(Some([u, v]));
    }
    if !shift && response.double_clicked() {
        SceneInput::ToggleFullscreen
    } else {
        SceneInput::None
    }
}

pub(crate) fn dropped_room(context: &Context) -> Option<Arc<RoomImage>> {
    let dropped = context.input(|input| input.raw.dropped_files.clone());
    for file in dropped {
        match file.bytes().and_then(|bytes| scene::decode_room_bytes(&bytes)) {
            Ok(room) => return Some(Arc::new(room)),
            Err(error) => eprintln!("Could not load dropped image: {error}"),
        }
    }
    None
}

pub(crate) fn glass_rects(context: &Context, opacity: f32, bar: Rect, panel: Rect) -> GlassRects {
    let scale = context.pixels_per_point();
    let to_px = |r: Rect| {
        if r.width() <= 0.0 || r.height() <= 0.0 {
            [0.0; 4]
        } else {
            [r.min.x * scale, r.min.y * scale, r.max.x * scale, r.max.y * scale]
        }
    };
    GlassRects {
        opacity: opacity * 0.92,
        corner_radius_px: 8.0 * scale,
        toolbar_px: to_px(bar),
        panel_px: to_px(panel),
    }
}

pub(crate) fn user_active(context: &Context) -> bool {
    context.input(|input| {
        !input.raw.dropped_files.is_empty()
            || input.events.iter().any(|event| {
                matches!(
                    event,
                    Event::PointerMoved(_)
                        | Event::PointerButton { pressed: true, .. }
                        | Event::Key { pressed: true, .. }
                )
            })
    })
}
