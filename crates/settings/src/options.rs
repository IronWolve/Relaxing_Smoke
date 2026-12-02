use crate::controls::{boolean, canonical, finite};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Quality {
    #[default]
    Standard,
    Fine,
    Ultra,
}

impl Quality {
    pub const ALL: [Self; 3] = [Self::Standard, Self::Fine, Self::Ultra];

    pub fn label(self) -> &'static str {
        match self {
            Self::Standard => "Standard",
            Self::Fine => "Fine",
            Self::Ultra => "Ultra",
        }
    }

    pub fn parse(value: &str) -> Result<Self, String> {
        match value.trim().to_ascii_lowercase().as_str() {
            "standard" | "0" => Ok(Self::Standard),
            "fine" | "high" | "1" => Ok(Self::Fine),
            "ultra" | "2" => Ok(Self::Ultra),
            _ => Err(format!("quality expects standard, fine or ultra, got {value:?}")),
        }
    }

    pub fn grids(self) -> Option<(u32, u32)> {
        match self {
            Self::Standard => None,
            Self::Fine => Some((128, 464)),
            Self::Ultra => Some((144, 544)),
        }
    }
}

macro_rules! options {
    ($($field:ident => $name:literal = $default:literal $(, $bounds:expr)?;)+) => {
        #[derive(Debug, Clone, Copy, PartialEq)]
        pub struct SimulationOptions {
            pub sim_height: u32,
            pub dye_height: u32,
            pub pressure_iterations: u32,
            pub quality: Quality,
            pub volumetric: bool,
            pub enhanced: bool,
            pub backdrop_blur: bool,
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
                    quality: Quality::Standard,
                    volumetric: false,
                    enhanced: true,
                    backdrop_blur: true,
                    strict_original: false,
                    black_background: false,
                    transparent_background: false,
                    motion_interpolation: true,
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
                    "quality" => self.quality = Quality::parse(value)?,
                    "3d" | "volumetric" => self.volumetric = boolean(name, value)?,
                    "2d" => self.volumetric = !boolean(name, value)?,
                    "enhanced" => self.enhanced = boolean(name, value)?,
                    "classic" => self.enhanced = !boolean(name, value)?,
                    "backdropblur" => self.backdrop_blur = boolean(name, value)?,
                    "midpointmix" => {
                        let mix = number()?.clamp(0.0, 1.0) as f32;
                        self.velocity_midpoint = mix;
                        self.dye_midpoint = mix;
                    }
                    "strictoriginal" => self.strict_original = boolean(name, value)?,
                    "blackbackground" | "black" => self.black_background = boolean(name, value)?,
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

impl SimulationOptions {
    pub fn use_volumetric(&self) -> bool {
        self.volumetric && !self.strict_original
    }

    pub fn use_enhanced(&self) -> bool {
        self.enhanced && !self.strict_original
    }

    pub fn effective_sim_height(&self) -> u32 {
        if self.strict_original {
            return self.sim_height.clamp(64, 256);
        }
        self.quality
            .grids()
            .map_or(self.sim_height.clamp(64, 256), |(flow, _)| flow)
    }

    pub fn effective_dye_height(&self, viewport_height: u32) -> u32 {
        if !self.strict_original
            && let Some((_, dye)) = self.quality.grids()
        {
            return dye;
        }
        if self.dye_height == 0 {
            ((f64::from(viewport_height) * 0.54).round() as u32).clamp(280, 384)
        } else {
            self.dye_height.clamp(280, 640)
        }
    }

    pub fn flow_scale(&self) -> f32 {
        if self.strict_original || self.quality == Quality::Standard {
            return 1.0;
        }
        self.effective_sim_height() as f32 / 112.0
    }

    pub fn dye_scale(&self, dye_height: u32) -> f32 {
        if self.strict_original || self.quality == Quality::Standard {
            return 1.0;
        }
        (dye_height as f32 / 384.0).max(1.0)
    }

    pub fn effective_pressure_iterations(&self) -> u32 {
        let base = self.pressure_iterations.clamp(1, 32);
        if self.strict_original || self.quality == Quality::Standard {
            return base;
        }
        let scale = self.flow_scale();
        ((base as f32 * scale * scale).round() as u32).clamp(base, 32)
    }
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
