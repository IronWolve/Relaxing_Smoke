use crate::{Settings, SimulationOptions};

#[derive(Debug, Clone, Copy)]
pub struct Effective {
    pub curl_strength: f32,
    pub curl_activity: f32,
    pub curl_frequency: f32,
    pub lift: f32,
    pub drift: f32,
    pub air_strength: f32,
    pub lateral_strength: f32,
    pub vertical_strength: f32,
    pub fresh_air: f32,
    pub buoyancy_scale: f32,
    pub recirculation: f32,
    pub room_sweep: f32,
    pub breeze_strength: f32,
    pub direction_bias: f32,
    pub horizontal_drag: f32,
    pub flow_rate: f32,
    pub velocity_dissipation: f32,
    pub dye_dissipation: f32,
    pub dye_diffusion: f32,
    pub source_radius: f32,
    pub source_mass: f32,
    pub feeder_stretch: f32,
    pub display_opacity: f32,
    pub softness: f32,
}

impl Settings {
    pub fn effective(&self, options: &SimulationOptions) -> Effective {
        let s = self;
        let o = options;
        let scale = o.flow_scale();
        let curl_activity = ((s.curls - 0.5) * 0.42).exp2();
        let turbulence = s.breakup * s.randomness;
        let base_breeze = 1.0 + s.randomness.powf(1.15) * 5.0 + s.growth * 0.8;
        let base_lateral = overridden(
            o.lateral_strength,
            0.65 + s.growth.powf(1.35) * 1.55
                + s.thickness.powf(1.45) * 0.85
                + turbulence.powf(1.7) * 3.0,
        );
        let air = overridden(
            o.air_strength,
            3.0 + s.growth * 6.0 + s.curl.powf(1.4) * 8.0 + s.breakup.powf(1.25) * 34.0,
        );
        self.build_effective(
            o,
            scale,
            curl_activity,
            turbulence,
            base_breeze,
            base_lateral,
            air,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn build_effective(
        &self,
        o: &SimulationOptions,
        scale: f32,
        curl_activity: f32,
        turbulence: f32,
        base_breeze: f32,
        base_lateral: f32,
        air: f32,
    ) -> Effective {
        let s = self;
        Effective {
            curl_strength: (0.08 + s.curl.powf(1.55) * 4.35) * curl_activity * o.curl_scale * scale,
            curl_activity,
            curl_frequency: ((s.curls - 0.5) * 0.84).exp2(),
            lift: (16.0 + s.growth.powf(1.25) * 60.0) * s.rise * 2.0 * scale,
            drift: (2.0 + s.breakup.powf(1.3) * 22.0) * scale,
            air_strength: air * scale,
            lateral_strength: base_lateral * (0.5 + s.spread),
            vertical_strength: overridden(
                o.vertical_strength,
                0.62 + s.breakup * 0.34 + s.randomness * 0.12,
            ),
            fresh_air: overridden(o.fresh_air, 0.12 + s.breakup * 0.10 + s.randomness * 0.10),
            buoyancy_scale: overridden(
                o.buoyancy_scale,
                0.82 + s.growth * 0.24 - turbulence * 0.14,
            ),
            recirculation: overridden(
                o.recirculation,
                0.015 + s.breakup.powi(2) * s.randomness * 0.16,
            ),
            room_sweep: overridden(o.room_sweep, 0.0),
            breeze_strength: base_breeze * s.breeze * 2.0 * scale,
            direction_bias: (s.direction - 0.5) * 2.0,
            horizontal_drag: overridden(
                o.horizontal_drag,
                (0.38 + s.smoothness * 0.64 - s.breakup * 0.18 - s.randomness * 0.10).max(0.16),
            ),
            flow_rate: 0.05 + s.speed.powf(1.35) * 3.5,
            velocity_dissipation: 0.04 + s.smoothness * 0.21 + (scale - 1.0).max(0.0) * 0.32,
            dye_dissipation: overridden(
                o.dye_dissipation,
                0.001 + (1.0 - s.lifetime).powf(1.5) * 0.10,
            ),
            dye_diffusion: overridden(
                o.dye_diffusion,
                (0.16 + s.smoothness * 0.48) * (1.0 - s.curl * 0.62),
            ),
            source_radius: 0.000045 * (0.58 + s.thickness * 0.95),
            source_mass: s.density * 3.25,
            feeder_stretch: 1.42 * 0.5_f32.powf(s.feeder - 0.5),
            display_opacity: s.visibility,
            softness: s.softness,
        }
    }
}

fn overridden(value: f32, default: f32) -> f32 {
    if value >= 0.0 { value } else { default }
}

#[cfg(all(test, feature = "private-tests"))]
#[path = "effective.tests.rs"]
mod tests;
