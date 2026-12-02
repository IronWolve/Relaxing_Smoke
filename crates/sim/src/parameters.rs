use std::f64::consts::TAU;

use bytemuck::cast_slice;
use smoke_settings::{Effective, Settings, SimulationOptions, Source};
use wgpu::util::{BufferInitDescriptor, DeviceExt};
use wgpu::{BufferUsages, CommandEncoder, Device, Queue};

use crate::gpu::Gpu;
use crate::types::{GlassRects, Viewport};

pub(crate) const PARAMETER_BYTES: u32 = 256;
pub(crate) const FIXED_SLOTS: u32 = 17;
pub(crate) const MAX_BATCH_SUBSTEPS: u32 = 32;
pub(crate) const PARAMETER_SLOTS: u32 = FIXED_SLOTS + MAX_BATCH_SUBSTEPS * 2;
pub(crate) const STEP_TIME: f64 = 1.0 / 60.0;

#[repr(u32)]
#[derive(Clone, Copy)]
pub(crate) enum FixedSlot {
    Zero = 0,
    Vorticity = 1,
    Divergence = 2,
    PressureRetention = 3,
    PressureBoundary = 4,
    GradientBoundary = 5,
    AdvectVelocity = 6,
    AdvectDye = 7,
    ReverseDye = 8,
    CorrectDye = 9,
    Display = 10,
    Broad = 11,
    Backdrop = 12,
    ResampleUnit = 13,
    ResampleVelocity = 14,
    VolPrep = 15,
    VolLight = 16,
}

pub(crate) fn buoyancy_slot(substep: u32) -> u32 {
    FIXED_SLOTS + substep * 2
}

pub(crate) fn splat_slot(substep: u32) -> u32 {
    FIXED_SLOTS + substep * 2 + 1
}

pub(crate) struct Parameters {
    stride: u32,
    bytes: Vec<u8>,
}

impl Parameters {
    pub(crate) fn new(stride: u32) -> Self {
        Self {
            stride,
            bytes: vec![0; (stride * PARAMETER_SLOTS) as usize],
        }
    }

    pub(crate) fn resize(&mut self, slots: u32) {
        let needed = (slots * self.stride) as usize;
        if self.bytes.len() < needed {
            self.bytes.resize(needed, 0);
        }
    }

    pub(crate) fn set(&mut self, slot: u32, values: &[[f32; 4]]) {
        let start = (slot * self.stride) as usize;
        let raw = cast_slice(values);
        self.bytes[start..start + raw.len()].copy_from_slice(raw);
        let tail = start + self.stride as usize;
        if start + raw.len() < tail {
            self.bytes[start + raw.len()..tail].fill(0);
        }
    }

    pub(crate) fn upload_range(&self, queue: &Queue, gpu: &Gpu, start_slot: u32, end_slot: u32) {
        let start = (start_slot * self.stride) as usize;
        let end = (end_slot * self.stride) as usize;
        queue.write_buffer(&gpu.params, start as u64, &self.bytes[start..end]);
    }

    pub(crate) fn stage_range(
        &self,
        device: &Device,
        encoder: &mut CommandEncoder,
        gpu: &Gpu,
        end_slot: u32,
    ) {
        let end = (end_slot * self.stride) as usize;
        let staged = device.create_buffer_init(&BufferInitDescriptor {
            label: Some("smoke parameter upload"),
            contents: &self.bytes[..end],
            usage: BufferUsages::COPY_SRC,
        });
        encoder.copy_buffer_to_buffer(&staged, 0, &gpu.params, 0, Some(end as u64));
    }
}

pub(crate) struct StepParameters<'a> {
    pub(crate) settings: &'a Settings,
    pub(crate) options: &'a SimulationOptions,
    pub(crate) effective: &'a Effective,
    pub(crate) source: &'a Source,
    pub(crate) aspect: f32,
    pub(crate) dye_scale: f32,
    pub(crate) sub_dt: f64,
    pub(crate) step_dt: f64,
    pub(crate) substeps_per_step: u32,
}

impl StepParameters<'_> {
    pub(crate) fn write_shared(&self, params: &mut Parameters) {
        let e = self.effective;
        let o = self.options;
        let dt = self.sub_dt as f32;
        let source_y = self.source.uv[1];
        let open = u8::from(self.settings.open_edges) as f32;
        let enhanced = u8::from(o.use_enhanced()) as f32;
        let open_enhanced = u8::from(self.settings.open_edges && o.use_enhanced()) as f32;
        let closed_enhanced = u8::from(!self.settings.open_edges && o.use_enhanced()) as f32;
        params.set(
            FixedSlot::Vorticity as u32,
            &[[e.curl_strength, dt, enhanced, 0.0]],
        );
        params.set(FixedSlot::Divergence as u32, &[[open, 0.0, 0.0, 0.0]]);
        params.set(FixedSlot::PressureRetention as u32, &[[0.8, 0.0, 0.0, 0.0]]);
        params.set(
            FixedSlot::PressureBoundary as u32,
            &[[open_enhanced, 0.0, 0.0, 0.0]],
        );
        params.set(
            FixedSlot::GradientBoundary as u32,
            &[[open_enhanced, closed_enhanced, 0.0, 0.0]],
        );
        let cubic_velocity = if o.use_enhanced() && o.quality == smoke_settings::Quality::Standard {
            0.22
        } else {
            0.0
        };
        params.set(
            FixedSlot::AdvectVelocity as u32,
            &[
                [dt, e.velocity_dissipation, 0.0, 0.0],
                [source_y, open, o.velocity_midpoint, 0.0],
                [cubic_velocity, 0.0, 1.0, 0.0],
            ],
        );
        self.write_dye_transport(params, [source_y, open, enhanced]);
    }

    pub(crate) fn write_substep(&self, params: &mut Parameters, substep: u32, elapsed: f64) {
        let e = self.effective;
        let o = self.options;
        let s = self.settings;
        let dt = self.sub_dt as f32;
        let precompute = u8::from(!o.strict_original) as f32;
        let waves = uniform_waves(elapsed, f64::from(s.randomness), f64::from(e.direction_bias));
        params.set(
            buoyancy_slot(substep),
            &[
                [elapsed as f32, dt, e.lift, e.drift],
                [self.aspect, self.source.uv[1], e.air_strength, o.air_phase],
                [e.curl_frequency, s.randomness, s.breakup, e.lateral_strength],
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
                [o.material_state_blend, o.thermal_lift_loss, precompute, 0.0],
                waves,
            ],
        );
        self.write_emitter(params, substep, elapsed);
    }

    fn write_emitter(&self, params: &mut Parameters, substep: u32, elapsed: f64) {
        let e = self.effective;
        let [source_x, source_y] = self.source.uv;
        let ramp = (elapsed / 4.5).min(1.0);
        let visible_density = ramp * ramp * (3.0 - 2.0 * ramp);
        let step_mass =
            STEP_TIME * (1.0 + f64::from(self.settings.speed) * 0.9) * f64::from(e.source_mass);
        let mass = step_mass / f64::from(self.substeps_per_step);
        params.set(
            splat_slot(substep),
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

    fn write_dye_transport(&self, params: &mut Parameters, [source_y, open, enhanced]: [f32; 3]) {
        let e = self.effective;
        let o = self.options;
        let dt = self.sub_dt as f32;
        let physical = [dt, e.dye_dissipation, e.dye_diffusion, o.top_outflow];
        let maturity_mix = if o.use_enhanced() { 0.65 } else { 0.0 };
        if o.transport_correction > 0.0 {
            params.set(
                FixedSlot::AdvectDye as u32,
                &[
                    [dt, 0.0, 0.0, 0.0],
                    [source_y, open, o.dye_midpoint, 0.0],
                    [0.0, 0.0, self.dye_scale, 0.0],
                ],
            );
            params.set(
                FixedSlot::ReverseDye as u32,
                &[
                    [-dt, 0.0, 0.0, 0.0],
                    [source_y, open, o.dye_midpoint, 0.0],
                    [0.0, 0.0, self.dye_scale, 0.0],
                ],
            );
            params.set(
                FixedSlot::CorrectDye as u32,
                &[
                    physical,
                    [
                        source_y,
                        open,
                        o.transport_correction,
                        o.temperature_cooling,
                    ],
                    [enhanced, maturity_mix, self.dye_scale, 0.0],
                ],
            );
        } else {
            params.set(
                FixedSlot::AdvectDye as u32,
                &[
                    physical,
                    [source_y, open, o.dye_midpoint, o.temperature_cooling],
                    [0.0, maturity_mix, self.dye_scale, 0.0],
                ],
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn write_frame(
        &self,
        params: &mut Parameters,
        viewport: Viewport,
        photo: [u32; 2],
        is_srgb: bool,
        window_transparent: bool,
        interpolation: f32,
        glass: GlassRects,
    ) -> [[f32; 4]; 8] {
        let o = self.options;
        let [width, height] = viewport.logical.map(|value| value as f32);
        let [photo_width, photo_height] = photo.map(|value| value as f32);
        let cover_scale = (width / photo_width).max(height / photo_height);
        let cover_x = width / (photo_width * cover_scale);
        let cover_y = height / (photo_height * cover_scale);
        let background = if o.transparent_background {
            if window_transparent { 3.0 } else { 2.0 }
        } else {
            u8::from(o.black_background) as f32
        };
        let [physical_width, physical_height] = viewport.physical.map(|value| value as f32);
        let strict = u8::from(o.strict_original) as f32;
        let enhanced = u8::from(o.use_enhanced()) as f32;
        let motion = u8::from(o.motion_interpolation && !o.strict_original) as f32;
        let glass_opacity = if o.backdrop_blur && !o.strict_original {
            glass.opacity
        } else {
            0.0
        };
        let head = [
            [
                self.effective.display_opacity,
                self.settings.warmth,
                o.debug_display,
                self.source.uv[1],
            ],
            [o.spread_start, o.spread_end, o.lower_center, o.lower_immediate],
            [o.lower_near, o.lower_veil, o.upper_visibility, self.settings.softness],
            [self.settings.room_light, self.source.room_shift / height, strict, enhanced],
            [cover_x, cover_y, u8::from(is_srgb) as f32, background],
            [physical_width, physical_height, glass_opacity, glass.corner_radius_px],
            glass.toolbar_px,
            glass.panel_px,
        ];
        params.set(FixedSlot::Display as u32, &head);
        self.write_broad_and_backdrop(
            params,
            [cover_x, cover_y, physical_width, physical_height],
            [height, strict, enhanced, motion],
            background,
            interpolation,
        );
        head
    }

    fn write_broad_and_backdrop(
        &self,
        params: &mut Parameters,
        [cover_x, cover_y, physical_width, physical_height]: [f32; 4],
        [height, strict, enhanced, motion]: [f32; 4],
        background: f32,
        interpolation: f32,
    ) {
        let o = self.options;
        params.set(
            FixedSlot::Broad as u32,
            &[
                [self.source.uv[0], self.source.uv[1], self.aspect, self.settings.softness],
                [o.spread_start, o.spread_end, o.lower_center, o.lower_immediate],
                [o.lower_near, o.lower_veil, interpolation, self.step_dt as f32],
                [motion, self.dye_scale, enhanced, 0.0],
            ],
        );
        params.set(
            FixedSlot::Backdrop as u32,
            &[
                [cover_x, cover_y, self.settings.room_light, self.source.room_shift / height],
                [physical_width, physical_height, strict, background],
            ],
        );
    }
}

pub(crate) fn uniform_waves(time: f64, randomness: f64, direction_bias: f64) -> [f32; 4] {
    let wrap = |phase: f64| phase.rem_euclid(TAU);
    let pulse = 0.72 + 0.28 * (wrap(time * 0.031) + wrap(time * 0.013).sin() * 1.9).sin();
    let breeze = (wrap(time * 0.085 + 0.82)
        + wrap(time * 0.021 + 1.7).sin() * (0.46 + randomness * 0.72))
        .sin()
        + wrap(time * -0.037 + 2.35).sin() * (0.16 + randomness * 0.34)
        + direction_bias * 1.35;
    let sweep =
        (wrap(time * 0.19 + 0.7) + wrap(time * 0.071).sin() * 0.83).sin()
            + wrap(time * -0.053 + 2.1).sin() * 0.24;
    let drift = (wrap(time * 0.12 + 0.9) + wrap(time * 0.043).sin() * 1.3).sin()
        + randomness * (wrap(time * 0.071 + 2.3).sin() * 0.34 + wrap(time * 0.019 + 4.1).sin() * 0.20);
    [pulse as f32, breeze as f32, sweep as f32, drift as f32]
}
