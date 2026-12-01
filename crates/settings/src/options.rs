use crate::controls::{boolean, canonical, finite};

macro_rules! options {
    ($($field:ident => $name:literal = $default:literal $(, $bounds:expr)?;)+) => {
        #[derive(Debug, Clone, Copy, PartialEq)]
        pub struct SimulationOptions {
            pub sim_height: u32,
            pub dye_height: u32,
            pub pressure_iterations: u32,
            pub strict_original: bool,
            pub black_background: bool,
            pub transparent_background: bool,
            pub motion_interpolation: bool,
            $(pub $field: f32,)+
        }

        impl Default for SimulationOptions {
            fn default() -> Self {
                Self {
                    sim_height: 112,
                    dye_height: 0,
                    pressure_iterations: 8,
                    strict_original: false,
                    black_background: false,
                    transparent_background: false,
                    motion_interpolation: false,
                    $($field: $default,)+
                }
            }
        }

        impl SimulationOptions {
            pub fn apply_override(&mut self, name: &str, value: &str) -> Result<bool, String> {
                let number = || finite(name, value);
                match canonical(name).as_str() {
                    "simheight" => self.sim_height = number()?.round().clamp(64.0, 256.0) as u32,
                    "dyeheight" => self.dye_height = number()?.round().clamp(0.0, 640.0) as u32,
                    "pressureiterations" => {
                        self.pressure_iterations = number()?.round().clamp(1.0, 32.0) as u32;
                    }
                    "midpointmix" => {
                        let mix = number()?.clamp(0.0, 1.0) as f32;
                        self.velocity_midpoint = mix;
                        self.dye_midpoint = mix;
                    }
                    "strictoriginal" => self.strict_original = boolean(name, value)?,
                    "blackbackground" => self.black_background = boolean(name, value)?,
                    "transparentbackground" => self.transparent_background = boolean(name, value)?,
                    "motioninterpolation" => self.motion_interpolation = boolean(name, value)?,
                    $($name => {
                        let number = number()?;
                        $(let (minimum, maximum) = $bounds;
                        let number = number.clamp(minimum, maximum);)?
                        let narrowed = number as f32;
                        if !narrowed.is_finite() {
                            return Err(format!("{name} is outside the supported numeric range"));
                        }
                        self.$field = narrowed;
                    })+
                    _ => return Ok(false),
                }
                Ok(true)
            }
        }
    };
}

options! {
    velocity_midpoint => "velocitymidpoint" = 1.0, (0.0, 1.0);
    dye_midpoint => "dyemidpoint" = 0.0, (0.0, 1.0);
    transport_correction => "transportcorrection" = 0.65, (0.0, 1.0);
    material_state_blend => "materialstateblend" = 0.75, (0.0, 1.0);
    temperature_cooling => "temperaturecooling" = 0.35, (0.0, f32::MAX as f64);
    thermal_lift_loss => "thermalliftloss" = 0.0, (0.0, 0.9);
    curl_scale => "curlscale" = 1.0;
    air_strength => "airstrength" = -1.0;
    lateral_strength => "lateralstrength" = -1.0;
    vertical_strength => "verticalstrength" = -1.0;
    fresh_air => "freshair" = -1.0;
    buoyancy_scale => "buoyancyscale" = -1.0;
    recirculation => "recirculation" = -1.0;
    room_sweep => "roomsweep" = -1.0;
    horizontal_drag => "horizontaldrag" = -1.0;
    air_phase => "airphase" = 0.31;
    dye_dissipation => "dyedissipation" = -1.0;
    dye_diffusion => "dyediffusion" = -1.0;
    top_outflow => "topoutflow" = 4.0;
    debug_display => "debugdisplay" = 0.0;
    spread_start => "spreadstart" = 0.22;
    spread_end => "spreadend" = 0.46;
    lower_center => "lowercenter" = 0.26;
    lower_immediate => "lowerimmediate" = 0.10;
    lower_near => "lowernear" = 0.0;
    lower_veil => "lowerveil" = 0.0;
    upper_visibility => "uppervisibility" = 1.4;
}
