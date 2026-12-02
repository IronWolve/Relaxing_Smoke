use smoke_settings::{Settings, SimulationOptions, Source};
use wgpu::{CommandEncoder, Device, Queue, RenderPass, TextureFormat};

use crate::fields::{Fields, GridSizes};
use crate::gpu::{Gpu, draw, paint};
use crate::parameters::{
    FIXED_SLOTS, FixedSlot, MAX_BATCH_SUBSTEPS, Parameters, STEP_TIME, StepParameters,
};
use crate::room::{Room, RoomImage};
use crate::step::advance;
use crate::types::{BackdropKey, Diagnostics, FrameInput, GlassRects, Viewport, nonzero_size};
use crate::volume_step::VolumeState;

pub struct Simulation {
    gpu: Gpu,
    fields: Fields,
    volume: Option<VolumeState>,
    params: Parameters,
    room: Room,
    options: SimulationOptions,
    source_anchor: Option<[f32; 2]>,
    backdrop_key: Option<BackdropKey>,
    size: [u32; 2],
    output_format: TextureFormat,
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
        let volume = options.use_volumetric().then(|| {
            VolumeState::new(device, &gpu, output_format, size, &options, &fields.backdrop, &room.texture)
        });
        Self {
            gpu,
            fields,
            volume,
            params,
            room,
            options,
            source_anchor: None,
            backdrop_key: None,
            size,
            output_format,
            output_is_srgb: output_format.is_srgb(),
            elapsed: 0.0,
            transport_frames: 0,
        }
    }

    pub fn set_room(&mut self, device: &Device, queue: &Queue, image: &RoomImage) {
        self.room = Room::new(device, queue, image);
        self.fields
            .rebuild_backdrop(device, &self.gpu, &self.room.texture, self.fields.backdrop_size);
        if let Some(vol) = &mut self.volume {
            vol.fields
                .rebuild_raymarch(device, &self.gpu, &vol.gpu, &self.fields.backdrop, &self.room.texture);
        }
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
        frame.restart |= self.options.use_volumetric() != frame.options.use_volumetric();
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
        let vol_sizes = self
            .options
            .use_volumetric()
            .then(|| self.volume.as_ref().map(|v| v.fields.sizes))
            .flatten();
        if remaining > 0 {
            if let Some(sizes) = vol_sizes {
                inputs.write_volume_shared(&mut self.params, sizes);
            } else {
                inputs.write_shared(&mut self.params);
            }
        }
        loop {
            let count = remaining.min(MAX_BATCH_SUBSTEPS);
            for substep in 0..count {
                self.elapsed += inputs.sub_dt;
                if let Some(sizes) = vol_sizes {
                    inputs.write_volume_substep(&mut self.params, substep, self.elapsed, sizes);
                } else {
                    inputs.write_substep(&mut self.params, substep, self.elapsed);
                }
            }
            remaining -= count;
            if remaining == 0 && frame.paint {
                let interp = frame.interpolation.clamp(0.0, 1.0);
                let head = inputs.write_frame(
                    &mut self.params,
                    frame.viewport,
                    self.room.size,
                    self.output_is_srgb,
                    frame.window_transparent,
                    interp,
                    frame.glass,
                );
                if let Some(sizes) = vol_sizes {
                    inputs.write_volume_frame(&mut self.params, sizes, interp, head);
                }
            }
            self.upload_batch(device, queue, encoder, count, multi_batch, frame.paint);
            self.step_batch(encoder, count);
            if remaining == 0 {
                break;
            }
        }
        if frame.paint {
            self.encode_display_prep(encoder, inputs);
        }
    }

    fn step_batch(&mut self, encoder: &mut CommandEncoder, count: u32) {
        if self.options.use_volumetric()
            && let Some(vol) = &mut self.volume
        {
            for substep in 0..count {
                vol.advance(encoder, &self.gpu, &self.options, substep);
            }
        } else {
            for substep in 0..count {
                advance(&mut self.fields, encoder, &self.gpu, &self.options, substep);
            }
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
            FIXED_SLOTS
        };
        if count == 0 && !multi_batch {
            if paint {
                self.params
                    .upload_range(queue, &self.gpu, FixedSlot::Display as u32, FIXED_SLOTS);
            }
        } else if multi_batch {
            self.params.stage_range(device, encoder, &self.gpu, end_slot);
        } else {
            self.params.upload_range(queue, &self.gpu, 0, end_slot);
        }
    }

    fn encode_display_prep(&mut self, encoder: &mut CommandEncoder, inputs: &StepParameters<'_>) {
        let o = &self.options;
        if o.use_volumetric() {
            if let Some(vol) = &self.volume {
                vol.prepare_display(encoder, &self.gpu);
            }
        } else if !o.strict_original {
            let debug = o.debug_display;
            if debug <= 0.5 || (debug > 1.5 && !(debug > 2.5 && debug < 3.5)) {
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
        if self.options.use_volumetric()
            && let Some(vol) = &self.volume
        {
            vol.paint(pass, &self.gpu);
            return;
        }
        paint(
            pass,
            &self.gpu.pipelines.display,
            &self.fields.bindings.dye[self.fields.dye_front].display,
            FixedSlot::Display as u32 * self.gpu.stride,
        );
    }

    pub fn diagnostics(&self) -> Diagnostics {
        let source = Source::resolve(self.size, self.source_anchor, None);
        let (flow, dye, depth) = if self.options.use_volumetric()
            && let Some(vol) = &self.volume
        {
            let s = vol.fields.sizes;
            ([s.flow[0], s.flow[1]], [s.dye[0], s.dye[1]], [s.flow[2], s.dye[2]])
        } else {
            (self.fields.grids.flow, self.fields.grids.dye, [0, 0])
        };
        Diagnostics {
            size: self.size,
            flow,
            dye,
            depth,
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
        let reset = restart || (self.size != viewport.logical && self.options.strict_original);
        let grids = GridSizes::new(
            viewport.logical,
            &self.options,
            device.limits().max_texture_dimension_2d,
        );
        let mut rebind = false;
        if grids != self.fields.grids {
            let mut fields =
                Fields::new(device, &self.gpu, &self.room.texture, grids, viewport.physical);
            if reset || self.options.use_volumetric() {
                fields.clear(encoder);
            } else {
                fields.resample_from(
                    device, queue, encoder, &self.gpu, &mut self.params, &self.room.texture, &self.fields,
                );
            }
            self.fields = fields;
            self.backdrop_key = None;
            rebind = true;
        } else {
            if self.fields.backdrop_size != viewport.physical {
                self.fields
                    .rebuild_backdrop(device, &self.gpu, &self.room.texture, viewport.physical);
                self.backdrop_key = None;
                rebind = true;
            }
            if reset {
                self.fields.clear(encoder);
            }
        }
        VolumeState::ensure(
            &mut self.volume,
            device,
            encoder,
            &self.gpu,
            self.output_format,
            viewport.logical,
            &self.options,
            &self.fields.backdrop,
            &self.room.texture,
            reset,
            rebind,
        );
        self.size = viewport.logical;
        if reset {
            self.transport_frames = 0;
        }
        if restart {
            self.elapsed = 0.0;
        }
    }
}
