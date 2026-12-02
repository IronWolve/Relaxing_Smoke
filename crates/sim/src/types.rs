use smoke_settings::{Settings, SimulationOptions};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Viewport {
    pub logical: [u32; 2],
    pub physical: [u32; 2],
}

impl From<[u32; 2]> for Viewport {
    fn from(size: [u32; 2]) -> Self {
        Self {
            logical: size,
            physical: size,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GlassRects {
    pub opacity: f32,
    pub corner_radius_px: f32,
    pub toolbar_px: [f32; 4],
    pub panel_px: [f32; 4],
}

#[derive(Clone, Copy)]
pub struct FrameInput<'a> {
    pub viewport: Viewport,
    pub settings: &'a Settings,
    pub options: &'a SimulationOptions,
    pub source_anchor: Option<[f32; 2]>,
    pub glass: GlassRects,
    pub steps: u32,
    pub interpolation: f32,
    pub restart: bool,
    pub paint: bool,
    pub window_transparent: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Diagnostics {
    pub size: [u32; 2],
    pub flow: [u32; 2],
    pub dye: [u32; 2],
    pub depth: [u32; 2],
    pub source: [f32; 2],
    pub source_uv: [f32; 2],
    pub room_shift: f32,
    pub elapsed: f64,
    pub transport_frames: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct BackdropKey {
    pub(crate) logical: [u32; 2],
    pub(crate) physical: [u32; 2],
    pub(crate) room_light: u32,
    pub(crate) room_shift: u32,
    pub(crate) strict: bool,
    pub(crate) background: u8,
    pub(crate) room_revision: u64,
}

pub(crate) fn nonzero_size(size: [u32; 2]) -> [u32; 2] {
    size.map(|value| value.max(1))
}
