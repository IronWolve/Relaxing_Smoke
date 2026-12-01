use smoke_settings::{Settings, SimulationOptions, Source};
use wgpu::{CommandEncoder, Device, Queue, RenderPass, TextureFormat};

use crate::fields::{Fields, GridSizes};
use crate::gpu::{Gpu, draw, paint};
use crate::parameters::{
    FIXED_SLOTS, FixedSlot, MAX_BATCH_SUBSTEPS, Parameters, STEP_TIME, StepParameters,
};
use crate::room::{Room, RoomImage};
use crate::step::advance;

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
    pub source: [f32; 2],
    pub source_uv: [f32; 2],
    pub room_shift: f32,
    pub elapsed: f64,
    pub transport_frames: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct BackdropKey {
    logical: [u32; 2],
    physical: [u32; 2],
    room_light: u32,
    room_shift: u32,
    strict: bool,
    background: u8,
    room_revision: u64,
}

pub struct Simulation {
    gpu: Gpu,
    fields: Fields,
    params: Parameters,
    room: Room,
    options: SimulationOptions,
    source_anchor: Option<[f32; 2]>,
    backdrop_key: Option<BackdropKey>,
    size: [u32; 2],
    output_is_srgb: bool,
    elapsed: f64,
    transport_frames: u64,
}

impl Simulation {
    pub fn new(
        device: &Device,
        queue: &Queue,
        output_format: TextureFormat,
        room: &RoomImage,
        size: [u32; 2],
        options: SimulationOptions,
    ) -> Self {
        let size = nonzero_size(size);
        let gpu = Gpu::new(device, output_format);
        let params = Parameters::new(gpu.stride);
        let room = Room::new(device, queue, room);
        let grids = GridSizes::new(size, &options, device.limits().max_texture_dimension_2d);
        let fields = Fields::new(device, &gpu, &room.texture, grids, size);
        Self {
            gpu,
            fields,
            params,
            room,
            options,
            source_anchor: None,
            backdrop_key: None,
            size,
            output_is_srgb: output_format.is_srgb(),
            elapsed: 0.0,
            transport_frames: 0,
        }
    }

    pub fn set_room(&mut self, device: &Device, queue: &Queue, image: &RoomImage) {
        self.room = Room::new(device, queue, image);
        self.fields
            .rebuild_backdrop(device, &self.gpu, &self.room.texture, self.fields.backdrop_size);
        self.backdrop_key = None;
    }

    /// Encode fixed simulation steps and the parameters for the next paint.
    #[allow(clippy::too_many_arguments)]
    pub fn prepare(
        &mut self,
        device: &Device,
        queue: &Queue,
        encoder: &mut CommandEncoder,
        size: impl Into<Viewport>,
        settings: &Settings,
        steps: u32,
        interpolation: f32,
        restart: bool,
    ) {
        let options = self.options;
        let anchor = self.source_anchor;
        self.prepare_frame(
            device,
            queue,
            encoder,
            FrameInput {
                viewport: size.into(),
                settings,
                options: &options,
                source_anchor: anchor,
                glass: GlassRects::default(),
                steps,
                interpolation,
                restart,
                paint: true,
                window_transparent: false,
            },
        );
    }

    pub fn prepare_frame(
        &mut self,
        device: &Device,
        queue: &Queue,
        encoder: &mut CommandEncoder,
        mut frame: FrameInput<'_>,
    ) {
        frame.viewport.logical = nonzero_size(frame.viewport.logical);
        frame.viewport.physical = nonzero_size(frame.viewport.physical);
        self.options = *frame.options;
        self.source_anchor = frame.source_anchor;
        self.sync_targets(device, queue, encoder, frame.viewport, frame.restart);

        let options = self.options;
        let effective = frame.settings.effective(&options);
        let source = Source::resolve(frame.viewport.logical, self.source_anchor, None);
        let substeps_per_step = if options.use_enhanced() && effective.flow_rate > 1.35 {
            2
        } else {
            1
        };
        let step_dt = STEP_TIME * f64::from(effective.flow_rate);
        let inputs = StepParameters {
            settings: frame.settings,
            options: &options,
            effective: &effective,
            source: &source,
            aspect: frame.viewport.logical[0] as f32 / frame.viewport.logical[1] as f32,
            dye_scale: options.dye_scale(self.fields.grids.dye[1]),
            sub_dt: step_dt / f64::from(substeps_per_step),
            step_dt,
            substeps_per_step,
        };
        let total_substeps = frame.steps.saturating_mul(substeps_per_step);
        self.encode_batches(device, queue, encoder, &inputs, total_substeps, frame);
        self.transport_frames += u64::from(frame.steps);
    }

    fn encode_batches(
        &mut self,
        device: &Device,
        queue: &Queue,
        encoder: &mut CommandEncoder,
        inputs: &StepParameters<'_>,
        mut remaining: u32,
        frame: FrameInput<'_>,
    ) {
        let multi_batch = remaining > MAX_BATCH_SUBSTEPS;
        if remaining > 0 {
            inputs.write_shared(&mut self.params);
        }
        loop {
            let count = remaining.min(MAX_BATCH_SUBSTEPS);
            for substep in 0..count {
                self.elapsed += inputs.sub_dt;
                inputs.write_substep(&mut self.params, substep, self.elapsed);
            }
            remaining -= count;
            if remaining == 0 && frame.paint {
                inputs.write_frame(
                    &mut self.params,
                    frame.viewport,
                    self.room.size,
                    self.output_is_srgb,
                    frame.window_transparent,
                    frame.interpolation.clamp(0.0, 1.0),
                    frame.glass,
                );
            }
            self.upload_batch(device, queue, encoder, count, multi_batch, frame.paint);
            for substep in 0..count {
                advance(&mut self.fields, encoder, &self.gpu, &self.options, substep);
            }
            if remaining == 0 {
                break;
            }
        }
        if frame.paint {
            self.encode_display_prep(encoder, inputs);
        }
    }

    fn upload_batch(
        &self,
        device: &Device,
        queue: &Queue,
        encoder: &mut CommandEncoder,
        count: u32,
        multi_batch: bool,
        paint: bool,
    ) {
        let end_slot = if count > 0 {
            FIXED_SLOTS + count * 2
        } else {
            FixedSlot::Backdrop as u32 + 1
        };
        if count == 0 && !multi_batch {
            if paint {
                self.params.upload_range(
                    queue,
                    &self.gpu,
                    FixedSlot::Display as u32,
                    FixedSlot::Backdrop as u32 + 1,
                );
            }
        } else if multi_batch {
            self.params.stage_range(device, encoder, &self.gpu, end_slot);
        } else {
            self.params.upload_range(queue, &self.gpu, 0, end_slot);
        }
    }

    fn encode_display_prep(&mut self, encoder: &mut CommandEncoder, inputs: &StepParameters<'_>) {
        let o = &self.options;
        if !o.strict_original {
            let debug = o.debug_display;
            let needs_broad = debug <= 0.5 || (debug > 1.5 && !(debug > 2.5 && debug < 3.5));
            if needs_broad {
                draw(
                    encoder,
                    &self.fields.broad,
                    &self.gpu.pipelines.broad,
                    &self.fields.bindings.dye[self.fields.dye_front].broad,
                    FixedSlot::Broad as u32 * self.gpu.stride,
                );
            }
        }
        let bg_mode = if o.transparent_background {
            2
        } else {
            u8::from(o.black_background)
        };
        let key = BackdropKey {
            logical: self.size,
            physical: self.fields.backdrop_size,
            room_light: inputs.settings.room_light.to_bits(),
            room_shift: inputs.source.room_shift.to_bits(),
            strict: o.strict_original,
            background: bg_mode,
            room_revision: self.room.revision,
        };
        if bg_mode == 0 && self.backdrop_key != Some(key) {
            draw(
                encoder,
                &self.fields.backdrop,
                &self.gpu.pipelines.backdrop,
                &self.fields.bindings.backdrop,
                FixedSlot::Backdrop as u32 * self.gpu.stride,
            );
            self.backdrop_key = Some(key);
        }
    }

    pub fn paint(&self, pass: &mut RenderPass<'_>) {
        let inputs = &self.fields.bindings.dye[self.fields.dye_front].display;
        paint(
            pass,
            &self.gpu.pipelines.display,
            inputs,
            FixedSlot::Display as u32 * self.gpu.stride,
        );
    }

    pub fn diagnostics(&self) -> Diagnostics {
        let source = Source::resolve(self.size, self.source_anchor, None);
        Diagnostics {
            size: self.size,
            flow: self.fields.grids.flow,
            dye: self.fields.grids.dye,
            source: source.position,
            source_uv: source.uv,
            room_shift: source.room_shift,
            elapsed: self.elapsed,
            transport_frames: self.transport_frames,
        }
    }

    fn sync_targets(
        &mut self,
        device: &Device,
        queue: &Queue,
        encoder: &mut CommandEncoder,
        viewport: Viewport,
        restart: bool,
    ) {
        let reset_fields = restart || (self.size != viewport.logical && self.options.strict_original);
        let limit = device.limits().max_texture_dimension_2d;
        let grids = GridSizes::new(viewport.logical, &self.options, limit);
        if grids != self.fields.grids {
            let mut fields =
                Fields::new(device, &self.gpu, &self.room.texture, grids, viewport.physical);
            if reset_fields {
                fields.clear(encoder);
            } else {
                fields.resample_from(
                    device, queue, encoder, &self.gpu, &mut self.params, &self.room.texture, &self.fields,
                );
            }
            self.fields = fields;
            self.backdrop_key = None;
        } else {
            if self.fields.backdrop_size != viewport.physical {
                self.fields
                    .rebuild_backdrop(device, &self.gpu, &self.room.texture, viewport.physical);
                self.backdrop_key = None;
            }
            if reset_fields {
                self.fields.clear(encoder);
            }
        }
        self.size = viewport.logical;
        if reset_fields {
            self.transport_frames = 0;
        }
        if restart {
            self.elapsed = 0.0;
        }
    }
}

fn nonzero_size(size: [u32; 2]) -> [u32; 2] {
    size.map(|value| value.max(1))
}
