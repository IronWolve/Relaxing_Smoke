use std::f64::consts::TAU;

use crate::parameters::{
    FixedSlot, Parameters, STEP_TIME, StepParameters, buoyancy_slot, splat_slot,
};
use crate::volume_fields::VolumeSizes;

const KEY_DIR: [f32; 3] = [-0.848_875, 0.169_775, 0.500_230];
const SKY_DIR: [f32; 3] = [0.327_327, 0.900_149, -0.286_411];

impl StepParameters<'_> {
    pub(crate) fn write_volume_shared(&self, params: &mut Parameters, sizes: VolumeSizes) {
        let e = self.effective;
        let o = self.options;
        let s = self.settings;
        let dt = self.sub_dt as f32;
        let source_y = self.source.uv[1];
        let open = u8::from(s.open_edges) as f32;
        let enhanced = u8::from(o.use_enhanced()) as f32;
        let open_enhanced = u8::from(s.open_edges && o.use_enhanced()) as f32;
        let closed_enhanced = u8::from(!s.open_edges && o.use_enhanced()) as f32;
        let ratio = sizes.flow_scale() / o.flow_scale().max(0.01);
        let dye_scale = sizes.dye_scale();
        let vort = (0.04 + s.curl.powf(1.45) * 5.20)
            * e.curl_activity
            * o.curl_scale
            * o.flow_scale()
            * ratio.sqrt()
            * (1.30 - 0.44 * s.smoothness);
        let vel_diss = 0.02 + s.smoothness * 0.46 + (o.flow_scale() - 1.0).max(0.0) * 0.28;

        params.set(FixedSlot::Zero as u32, &[[0.0; 4]]);
        params.set(FixedSlot::Vorticity as u32, &[[vort, dt, enhanced, 0.0]]);
        params.set(FixedSlot::Divergence as u32, &[[open, 0.0, 0.0, 0.0]]);
        params.set(FixedSlot::PressureRetention as u32, &[[0.8, 0.0, 0.0, 0.0]]);
        params.set(FixedSlot::PressureBoundary as u32, &[[open_enhanced, 0.0, 0.0, 0.0]]);
        params.set(
            FixedSlot::GradientBoundary as u32,
            &[[open_enhanced, closed_enhanced, 0.0, 0.0]],
        );
        params.set(
            FixedSlot::AdvectVelocity as u32,
            &[
                [dt, vel_diss, 0.0, 0.0],
                [source_y, open, o.velocity_midpoint, 0.0],
                [0.0, 0.0, 1.0, 0.0],
            ],
        );
        for (slot, sign) in [(FixedSlot::AdvectDye, dt), (FixedSlot::ReverseDye, -dt)] {
            params.set(
                slot as u32,
                &[
                    [sign, 0.0, 0.0, 0.0],
                    [source_y, open, o.dye_midpoint, 0.0],
                    [0.0, 0.0, dye_scale, 0.0],
                ],
            );
        }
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
        let scale3d = sizes.flow_scale();
        let depth_ext = sizes.depth_extent();

        let lift = (14.5 + s.growth.powf(1.15) * 44.0) * (0.04 + s.rise * 1.96) * scale3d;
        let drift = (3.5 + s.breakup.powf(1.2) * 26.0) * scale3d;
        let air = select_override(
            o.air_strength,
            3.5 + s.growth * 9.0 + s.curl.powf(1.35) * 14.0 + s.breakup.powf(1.2) * 38.0,
        ) * scale3d;
        let curl_freq = ((s.curls - 0.5) * 1.45).exp2();
        let lateral = select_override(
            o.lateral_strength,
            0.55 + s.growth.powf(1.25) * 1.65 + s.thickness * 0.65,
        ) * (0.22 + s.spread * 2.18);
        let breeze_curve = 0.32 * s.breeze + 0.68 * s.breeze * s.breeze;
        let breeze_str = breeze_curve * (10.5 + s.randomness * 4.5 + s.growth * 2.5) * scale3d;
        let drag = select_override(
            o.horizontal_drag,
            ((0.22 + s.smoothness * 0.54) * (1.42 - s.spread * 0.82) * (1.0 - s.breeze * 0.45))
                .max(0.08),
        );
        let (waves, waves3) = volume_waves(
            elapsed,
            f64::from(s.randomness),
            f64::from(e.direction_bias),
            s.curls,
        );
        params.set(
            buoyancy_slot(substep),
            &[
                [elapsed as f32, dt, lift, drift],
                [self.aspect, self.source.uv[1], air, o.air_phase],
                [curl_freq, s.randomness, s.breakup, lateral],
                [e.vertical_strength, e.fresh_air, e.buoyancy_scale, e.recirculation],
                [s.feeder, breeze_str, e.direction_bias, drag],
                [o.material_state_blend, o.thermal_lift_loss, self.source.uv[0], depth_ext],
                waves,
                waves3,
                [s.spread, s.curl, s.growth, s.smoothness],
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
        let diss = select_override(o.dye_dissipation, 0.002 + (1.0 - s.lifetime).powf(1.85) * 1.35);
        let diff = select_override(
            o.dye_diffusion,
            s.smoothness.powf(1.3) * 1.45 * (1.0 - s.curl * 0.35),
        );

        let [sx, sy] = self.source.uv;
        let min_sigma = 0.92 / sizes.dye[1] as f32;
        let base_r = 0.0036 + s.thickness.powf(1.15) * 0.0115;
        let f_scale = 0.72 + 0.56 * s.feeder;
        let sigma_thin = (base_r * 0.54 * f_scale).max(min_sigma);
        let sigma_wide = (base_r * 1.48 * f_scale).max(min_sigma * 1.35);
        let sigma_y = (0.011 + 0.010 * s.feeder + 0.005 * s.thickness).max(min_sigma * 1.4);

        let ramp = (elapsed / 3.6).min(1.0);
        let vis = ramp * ramp * (3.0 - 2.0 * ramp);
        let thin_boost = (0.0068 / sigma_thin).sqrt().clamp(0.82, 1.65);
        let mass_base = (0.22 + 0.96 * s.density) * 3.55 * thin_boost;
        let step_mass = STEP_TIME * (1.0 + f64::from(s.speed) * 0.9) * f64::from(mass_base);
        let mass = step_mass / f64::from(self.substeps_per_step);

        let wrap = |ph: f64| ph.rem_euclid(TAU);
        let spin_rate = 0.20 + f64::from(s.curls) * 0.32;
        let theta = 0.52
            + 1.05 * (wrap(elapsed * spin_rate) + 0.55 * wrap(elapsed * 0.073).sin()).sin()
            + f64::from(s.randomness) * 0.58 * wrap(elapsed * 0.31 + 1.9).sin();
        let (sin_t, cos_t) = theta.sin_cos();

        params.set(
            splat_slot(substep),
            &[
                [dt, diss, diff, o.top_outflow],
                [sy, open, transport_param, o.temperature_cooling],
                [enhanced, maturity_mix, sizes.dye_scale(), 0.0],
                [self.aspect, base_r * base_r, sx, sy],
                [sigma_thin, sigma_wide, sizes.depth_extent(), sigma_y],
                [mass as f32, (mass * vis) as f32, mass as f32, 0.0],
                [cos_t as f32, sin_t as f32, min_sigma, 0.50],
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
        let ext_scale = 0.30 + 0.92 * s.density;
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

fn select_override(custom: f32, default: f32) -> f32 {
    if custom >= 0.0 { custom } else { default }
}

fn volume_waves(
    time: f64,
    randomness: f64,
    direction_bias: f64,
    curls: f32,
) -> ([f32; 4], [f32; 4]) {
    let wrap = |ph: f64| ph.rem_euclid(TAU);
    let pulse = 0.72 + 0.28 * (wrap(time * 0.045) + wrap(time * 0.019).sin() * 1.9).sin();

    // At neutral direction (bias == 0), keep a lively wandering wind instead of sitting at 0.
    let wander_weight = 1.0 - direction_bias.abs() * 0.65;
    let gust_x = (0.86 * wrap(time * 0.31 + 0.85).sin() + 0.44 * wrap(time * 0.14 + 0.35).cos())
        * wander_weight
        + randomness * 0.38 * wrap(time * 0.53 + 2.1).sin();
    let wind_x = direction_bias * 1.65 + gust_x;

    let wind_z = (0.58 * wrap(time * 0.27 + 1.45).sin()
        + randomness * 0.34 * wrap(time * 0.43 + 0.6).cos())
        - direction_bias * 0.22;

    let sweep = (wrap(time * 0.19 + 0.7) + wrap(time * 0.071).sin() * 0.83).sin();
    let drift_x = (wrap(time * 0.16 + 0.9) + wrap(time * 0.053).sin() * 1.3).sin()
        + randomness * wrap(time * 0.29 + 2.3).sin() * 0.42;
    let drift_z = (wrap(time * 0.19 + 2.4) + wrap(time * 0.067 + 1.1).sin() * 1.15).sin()
        + randomness * wrap(time * 0.33 + 0.8).sin() * 0.38;
    let swirl = (wrap(time * 0.21 + 0.4) + wrap(time * 0.063).sin() * 0.9).sin();
    (
        [pulse as f32, wind_x as f32, sweep as f32, drift_x as f32],
        [wind_z as f32, drift_z as f32, swirl as f32, curls],
    )
}
