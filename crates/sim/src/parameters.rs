use bytemuck::cast_slice;
use smoke_settings::{Effective, Settings, SimulationOptions, Source};
use wgpu::util::{BufferInitDescriptor, DeviceExt};
use wgpu::{BufferUsages, CommandEncoder, Device};

use crate::gpu::Gpu;
use crate::simulation::Viewport;

pub(crate) const PARAMETER_BYTES: u32 = 256;
pub(crate) const MAX_BATCH_STEPS: u32 = 8;
pub(crate) const STEP_SLOTS: u32 = 10;
pub(crate) const PARAMETER_SLOTS: u32 = MAX_BATCH_STEPS * STEP_SLOTS;
pub(crate) const STEP_TIME: f64 = 1.0 / 60.0;

#[repr(u32)]
#[derive(Clone, Copy)]
pub(crate) enum Slot {
    Unused,
    Vorticity,
    Buoyancy,
    Divergence,
    PressureRetention,
    AdvectVelocity,
    AdvectDye,
    ReverseDye,
    CorrectDye,
    Splat,
}

impl Slot {
    pub(crate) fn index(self, step: u32) -> u32 {
        step * STEP_SLOTS + self as u32
    }
}

pub(crate) struct Parameters {
    stride: u32,
    bytes: Vec<u8>,
}

impl Parameters {
    pub(crate) fn new(stride: u32, count: u32) -> Self {
        Self {
            stride,
            bytes: vec![0; (stride * count) as usize],
        }
    }

    pub(crate) fn set(&mut self, slot: u32, values: &[[f32; 4]]) {
        let start = (slot * self.stride) as usize;
        let raw = cast_slice(values);
        self.bytes[start..start + raw.len()].copy_from_slice(raw);
    }

    pub(crate) fn upload(&self, device: &Device, encoder: &mut CommandEncoder, gpu: &Gpu) {
        // Encode the upload before its draws so multiple batches in one submission keep their own values.
        let staged = device.create_buffer_init(&BufferInitDescriptor {
            label: Some("smoke parameter upload"),
            contents: &self.bytes,
            usage: BufferUsages::COPY_SRC,
        });
        encoder.copy_buffer_to_buffer(&staged, 0, &gpu.params, 0, Some(self.bytes.len() as u64));
    }
}

pub(crate) struct StepParameters<'a> {
    pub(crate) settings: &'a Settings,
    pub(crate) options: &'a SimulationOptions,
    pub(crate) effective: &'a Effective,
    pub(crate) source: &'a Source,
    pub(crate) aspect: f32,
    pub(crate) dt: f64,
}

impl StepParameters<'_> {
    pub(crate) fn write(&self, params: &mut Parameters, step: u32, elapsed: f64) {
        let e = self.effective;
        let o = self.options;
        let s = self.settings;
        let dt = self.dt as f32;
        let source_y = self.source.uv[1];
        let open = u8::from(s.open_edges) as f32;
        params.set(
            Slot::Vorticity.index(step),
            &[[e.curl_strength, dt, 0.0, 0.0]],
        );
        params.set(
            Slot::Buoyancy.index(step),
            &[
                [elapsed as f32, dt, e.lift, e.drift],
                [self.aspect, source_y, e.air_strength, o.air_phase],
                [
                    e.curl_frequency,
                    s.randomness,
                    s.breakup,
                    e.lateral_strength,
                ],
                [
                    e.vertical_strength,
                    e.fresh_air,
                    e.buoyancy_scale,
                    e.recirculation,
                ],
                [
                    e.room_sweep,
                    e.breeze_strength,
                    e.direction_bias,
                    e.horizontal_drag,
                ],
                [o.material_state_blend, o.thermal_lift_loss, 0.0, 0.0],
            ],
        );
        params.set(Slot::Divergence.index(step), &[[open, 0.0, 0.0, 0.0]]);
        params.set(Slot::PressureRetention.index(step), &[[0.8, 0.0, 0.0, 0.0]]);
        params.set(
            Slot::AdvectVelocity.index(step),
            &[
                [dt, e.velocity_dissipation, 0.0, 0.0],
                [source_y, open, o.velocity_midpoint, 0.0],
            ],
        );
        self.write_dye_transport(params, step, [source_y, open]);
        self.write_emitter(params, step, elapsed);
    }

    fn write_emitter(&self, params: &mut Parameters, step: u32, elapsed: f64) {
        let e = self.effective;
        let [source_x, source_y] = self.source.uv;
        let ramp = (elapsed / 4.5).min(1.0);
        let visible_density = ramp * ramp * (3.0 - 2.0 * ramp);
        let mass =
            STEP_TIME * (1.0 + f64::from(self.settings.speed) * 0.9) * f64::from(e.source_mass);
        params.set(
            Slot::Splat.index(step),
            &[
                [self.aspect, e.source_radius * 1.08, source_x, source_y],
                [e.feeder_stretch, 0.56, 0.0, 0.0],
                [
                    mass as f32,
                    (mass * visible_density) as f32,
                    mass as f32,
                    0.0,
                ],
            ],
        );
    }

    fn write_dye_transport(&self, params: &mut Parameters, step: u32, [source_y, open]: [f32; 2]) {
        let e = self.effective;
        let o = self.options;
        let dt = self.dt as f32;
        let physical = [dt, e.dye_dissipation, e.dye_diffusion, o.top_outflow];
        if o.transport_correction > 0.0 {
            params.set(
                Slot::AdvectDye.index(step),
                &[[dt, 0.0, 0.0, 0.0], [source_y, open, o.dye_midpoint, 0.0]],
            );
            params.set(
                Slot::ReverseDye.index(step),
                &[[-dt, 0.0, 0.0, 0.0], [source_y, open, o.dye_midpoint, 0.0]],
            );
            params.set(
                Slot::CorrectDye.index(step),
                &[
                    physical,
                    [
                        source_y,
                        open,
                        o.transport_correction,
                        o.temperature_cooling,
                    ],
                ],
            );
        } else {
            params.set(
                Slot::AdvectDye.index(step),
                &[
                    physical,
                    [source_y, open, o.dye_midpoint, o.temperature_cooling],
                ],
            );
        }
    }

    pub(crate) fn write_display(
        &self,
        params: &mut Parameters,
        viewport: Viewport,
        photo: [u32; 2],
        is_srgb: bool,
        interpolation: f32,
    ) {
        let o = self.options;
        let [width, height] = viewport.logical.map(|value| value as f32);
        let [photo_width, photo_height] = photo.map(|value| value as f32);
        let cover_scale = (width / photo_width).max(height / photo_height);
        let cover_x = width / (photo_width * cover_scale);
        let cover_y = height / (photo_height * cover_scale);
        let background = if o.transparent_background {
            2.0
        } else {
            u8::from(o.black_background) as f32
        };
        let [physical_width, physical_height] = viewport.physical.map(|value| value as f32);
        params.set(
            0,
            &[
                [
                    self.effective.display_opacity,
                    self.settings.warmth,
                    o.debug_display,
                    self.source.uv[1],
                ],
                [
                    o.spread_start,
                    o.spread_end,
                    o.lower_center,
                    o.lower_immediate,
                ],
                [
                    o.lower_near,
                    o.lower_veil,
                    o.upper_visibility,
                    self.settings.softness,
                ],
                [
                    self.settings.room_light,
                    self.source.room_shift / height,
                    u8::from(o.strict_original) as f32,
                    interpolation,
                ],
                [cover_x, cover_y, u8::from(is_srgb) as f32, background],
                [
                    physical_width,
                    physical_height,
                    self.dt as f32,
                    u8::from(o.motion_interpolation) as f32,
                ],
            ],
        );
    }
}
