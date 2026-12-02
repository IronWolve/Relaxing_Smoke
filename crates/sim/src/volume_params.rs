use std::f64::consts::TAU;

use crate::parameters::{
    FixedSlot, Parameters, STEP_TIME, StepParameters, buoyancy_slot, splat_slot, uniform_waves,
};
use crate::volume_fields::VolumeSizes;

const KEY_DIR: [f32; 3] = [-0.848_875, 0.169_775, 0.500_230];
const SKY_DIR: [f32; 3] = [0.327_327, 0.900_149, -0.286_411];

impl StepParameters<'_> {
    pub(crate) fn write_volume_shared(&self, params: &mut Parameters, sizes: VolumeSizes) {
        let e = self.effective;
        let o = self.options;
        let dt = self.sub_dt as f32;
        let source_y = self.source.uv[1];
        let open = u8::from(self.settings.open_edges) as f32;
        let enhanced = u8::from(o.use_enhanced()) as f32;
        let open_enhanced = u8::from(self.settings.open_edges && o.use_enhanced()) as f32;
        let closed_enhanced = u8::from(!self.settings.open_edges && o.use_enhanced()) as f32;
        let ratio = sizes.flow_scale() / o.flow_scale().max(0.01);
        let dye_scale = sizes.dye_scale();

        params.set(FixedSlot::Zero as u32, &[[0.0; 4]]);
        params.set(
            FixedSlot::Vorticity as u32,
            &[[e.curl_strength * ratio.sqrt() * 2.15, dt, enhanced, 0.0]],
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
        params.set(
            FixedSlot::AdvectVelocity as u32,
            &[
                [dt, e.velocity_dissipation, 0.0, 0.0],
                [source_y, open, o.velocity_midpoint, 0.0],
                [0.0, 0.0, 1.0, 0.0],
            ],
        );
        params.set(
            FixedSlot::AdvectDye as u32,
            &[
                [dt, 0.0, 0.0, 0.0],
                [source_y, open, o.dye_midpoint, 0.0],
                [0.0, 0.0, dye_scale, 0.0],
            ],
        );
        params.set(
            FixedSlot::ReverseDye as u32,
            &[
                [-dt, 0.0, 0.0, 0.0],
                [source_y, open, o.dye_midpoint, 0.0],
                [0.0, 0.0, dye_scale, 0.0],
            ],
        );
    }

    pub(crate) fn write_volume_substep(
        &self,
        params: &mut Parameters,
        substep: u32,
        elapsed: f64,
        sizes: VolumeSizes,
    ) {
        let e = self.effective;
        let o = self.options;
        let s = self.settings;
        let dt = self.sub_dt as f32;
        let ratio = sizes.flow_scale() / o.flow_scale().max(0.01);
        let depth_ext = sizes.depth_extent();
        let waves = uniform_waves(elapsed, f64::from(s.randomness), f64::from(e.direction_bias));
        let waves3 = depth_waves(
            elapsed,
            f64::from(s.randomness),
            f64::from(e.direction_bias),
            s.curls,
        );
        params.set(
            buoyancy_slot(substep),
            &[
                [elapsed as f32, dt, e.lift * ratio, e.drift * ratio],
                [self.aspect, self.source.uv[1], e.air_strength * ratio, o.air_phase],
                [e.curl_frequency, s.randomness, s.breakup, e.lateral_strength],
                [
                    e.vertical_strength,
                    e.fresh_air,
                    e.buoyancy_scale,
                    e.recirculation,
                ],
                [
                    e.room_sweep,
                    e.breeze_strength * ratio,
                    e.direction_bias,
                    e.horizontal_drag,
                ],
                [o.material_state_blend, o.thermal_lift_loss, self.source.uv[0], depth_ext],
                waves,
                waves3,
            ],
        );
        self.write_volume_transport_splat(params, substep, elapsed, sizes);
    }

    fn write_volume_transport_splat(
        &self,
        params: &mut Parameters,
        substep: u32,
        elapsed: f64,
        sizes: VolumeSizes,
    ) {
        let e = self.effective;
        let o = self.options;
        let s = self.settings;
        let dt = self.sub_dt as f32;
        let open = u8::from(s.open_edges) as f32;
        let enhanced = u8::from(o.use_enhanced()) as f32;
        let maturity_mix = if o.use_enhanced() { 0.65 } else { 0.0 };
        let transport_param = if o.transport_correction > 0.0 {
            o.transport_correction.max(0.82)
        } else {
            o.dye_midpoint
        };

        let [sx, sy] = self.source.uv;
        let radius_sq = e.source_radius * 0.64;
        let max_thin = (radius_sq.sqrt() * sizes.dye[1] as f32 / 0.98).max(0.75);
        let stretch_thin = (e.feeder_stretch * 2.10).min(max_thin);
        let stretch_wide = (e.feeder_stretch * 0.68).min(stretch_thin);

        let ramp = (elapsed / 3.8).min(1.0);
        let vis = ramp * ramp * (3.0 - 2.0 * ramp);
        let step_mass = STEP_TIME * (1.0 + f64::from(s.speed) * 0.9) * f64::from(e.source_mass) * 1.32;
        let mass = step_mass / f64::from(self.substeps_per_step);

        let wrap = |ph: f64| ph.rem_euclid(TAU);
        let spin_rate = 0.21 + f64::from(s.curls) * 0.28;
        let theta = 0.52
            + 1.05 * (wrap(elapsed * spin_rate) + 0.55 * wrap(elapsed * 0.073).sin()).sin()
            + f64::from(s.randomness) * 0.52 * wrap(elapsed * 0.31 + 1.9).sin();
        let (sin_t, cos_t) = theta.sin_cos();

        params.set(
            splat_slot(substep),
            &[
                [dt, e.dye_dissipation, e.dye_diffusion, o.top_outflow],
                [sy, open, transport_param, o.temperature_cooling],
                [enhanced, maturity_mix, sizes.dye_scale(), 0.0],
                [self.aspect, radius_sq, sx, sy],
                [stretch_thin, stretch_wide, sizes.depth_extent(), 0.48],
                [mass as f32, (mass * vis) as f32, mass as f32, 0.0],
                [cos_t as f32, sin_t as f32, 0.000_012, 0.50],
            ],
        );
    }

    pub(crate) fn write_volume_frame(
        &self,
        params: &mut Parameters,
        sizes: VolumeSizes,
        interpolation: f32,
        display_head: [[f32; 4]; 8],
    ) {
        let o = self.options;
        let s = self.settings;
        let depth_ext = sizes.depth_extent();
        let motion = u8::from(o.motion_interpolation && !o.strict_original) as f32;
        let enhanced = u8::from(o.use_enhanced()) as f32;

        params.set(
            FixedSlot::VolPrep as u32,
            &[
                [self.source.uv[0], self.source.uv[1], self.aspect, s.softness],
                [interpolation, self.step_dt as f32, motion, enhanced],
                [depth_ext, sizes.dye_scale(), o.spread_start, o.spread_end],
            ],
        );

        self.write_volume_light(params, depth_ext);
        let [h0, h1, h2, h3, h4, h5, h6, h7] = display_head;
        params.set(
            FixedSlot::Display as u32,
            &[
                h0,
                h1,
                h2,
                h3,
                h4,
                h5,
                h6,
                h7,
                [self.aspect, depth_ext, self.source.uv[0], self.source.uv[1]],
                [KEY_DIR[0], KEY_DIR[1], KEY_DIR[2], s.density],
                [SKY_DIR[0], SKY_DIR[1], SKY_DIR[2], s.thickness],
            ],
        );
    }

    fn write_volume_light(&self, params: &mut Parameters, depth_ext: f32) {
        let s = self.settings;
        let ds_key = 0.011_f32;
        let ds_sky = 0.014_f32;
        let ext_scale = 0.68 + 0.52 * s.density;
        params.set(
            FixedSlot::VolLight as u32,
            &[
                [
                    KEY_DIR[0] * ds_key / self.aspect,
                    KEY_DIR[1] * ds_key,
                    KEY_DIR[2] * ds_key / depth_ext,
                    92.0 * ext_scale * ds_key,
                ],
                [
                    SKY_DIR[0] * ds_sky / self.aspect,
                    SKY_DIR[1] * ds_sky,
                    SKY_DIR[2] * ds_sky / depth_ext,
                    48.0 * ext_scale * ds_sky,
                ],
                [self.aspect, depth_ext, s.softness, s.warmth],
            ],
        );
    }
}

fn depth_waves(time: f64, randomness: f64, direction_bias: f64, curls: f32) -> [f32; 4] {
    let wrap = |ph: f64| ph.rem_euclid(TAU);
    let breeze_z = (wrap(time * 0.29 + 1.45)
        + wrap(time * 0.083 + 0.6).sin() * (0.48 + randomness * 0.65))
        .sin()
        * 0.58
        - direction_bias * 0.14;
    let drift_z = (wrap(time * 0.21 + 2.4) + wrap(time * 0.067 + 1.1).sin() * 1.15).sin()
        + randomness * wrap(time * 0.113 + 0.8).sin() * 0.34;
    let swirl = (wrap(time * 0.18 + 0.4) + wrap(time * 0.059).sin() * 0.9).sin();
    [breeze_z as f32, drift_z as f32, swirl as f32, curls]
}
