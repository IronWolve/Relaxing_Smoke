macro_rules! controls {
    ($($field:ident => $name:literal = $default:literal),+ $(,)?) => {
        pub const CONTROL_NAMES: [&str; 19] = [$($name),+];

        #[derive(Debug, Clone, Copy, PartialEq)]
        pub struct Settings {
            $(pub $field: f32,)+
            pub open_edges: bool,
        }

        impl Default for Settings {
            fn default() -> Self {
                Self { $($field: $default,)+ open_edges: true }
            }
        }

        impl Settings {
            pub fn value(&self, name: &str) -> Option<f32> {
                match canonical(name).as_str() {
                    $($name => Some(self.$field),)+
                    _ => None,
                }
            }

            pub fn apply_override(&mut self, name: &str, value: &str) -> Result<bool, String> {
                match canonical(name).as_str() {
                    $($name => self.$field = finite(name, value)?.clamp(0.0, 1.0) as f32,)+
                    "openedges" => self.open_edges = boolean(name, value)?,
                    _ => return Ok(false),
                }
                Ok(true)
            }

            pub fn normalize(&mut self) {
                for name in CONTROL_NAMES {
                    if let Some(value) = self.value(name) {
                        let floor = control_floor(name);
                        let quantized = ((value * 100.0).round() / 100.0).clamp(floor, 1.0);
                        let _ = self.apply_override(name, &quantized.to_string());
                    }
                }
            }
        }
    };
}

controls! {
    speed => "speed" = 0.24,
    smoothness => "smoothness" = 0.78,
    growth => "growth" = 0.68,
    rise => "rise" = 0.50,
    curl => "curl" = 0.84,
    curls => "curls" = 0.50,
    breakup => "breakup" = 0.50,
    randomness => "randomness" = 0.58,
    breeze => "breeze" = 0.50,
    direction => "direction" = 0.50,
    spread => "spread" = 0.50,
    lifetime => "lifetime" = 0.80,
    feeder => "feeder" = 0.50,
    thickness => "thickness" = 0.80,
    density => "density" = 0.92,
    visibility => "visibility" = 0.92,
    softness => "softness" = 0.50,
    warmth => "warmth" = 0.38,
    room_light => "roomlight" = 0.82,
}

#[derive(Debug, Clone, Copy)]
pub struct Preset {
    pub name: &'static str,
    pub settings: Settings,
}

pub const PRESETS: [Preset; 5] = [
    Preset {
        name: "Incense",
        settings: Settings {
            speed: 0.24,
            smoothness: 0.78,
            growth: 0.68,
            rise: 0.50,
            curl: 0.84,
            curls: 0.50,
            breakup: 0.50,
            randomness: 0.58,
            breeze: 0.50,
            direction: 0.50,
            spread: 0.50,
            lifetime: 0.80,
            feeder: 0.50,
            thickness: 0.80,
            density: 0.92,
            visibility: 0.92,
            softness: 0.50,
            warmth: 0.38,
            room_light: 0.82,
            open_edges: true,
        },
    },
    Preset {
        name: "Still Air",
        settings: Settings {
            speed: 0.18,
            smoothness: 0.86,
            growth: 0.56,
            rise: 0.48,
            curl: 0.78,
            curls: 0.46,
            breakup: 0.32,
            randomness: 0.34,
            breeze: 0.12,
            direction: 0.50,
            spread: 0.34,
            lifetime: 0.86,
            feeder: 0.56,
            thickness: 0.70,
            density: 0.88,
            visibility: 0.90,
            softness: 0.54,
            warmth: 0.42,
            room_light: 0.82,
            open_edges: true,
        },
    },
    Preset {
        name: "Temple Draft",
        settings: Settings {
            speed: 0.26,
            smoothness: 0.76,
            growth: 0.72,
            rise: 0.52,
            curl: 0.86,
            curls: 0.54,
            breakup: 0.56,
            randomness: 0.64,
            breeze: 0.68,
            direction: 0.66,
            spread: 0.62,
            lifetime: 0.84,
            feeder: 0.48,
            thickness: 0.82,
            density: 0.94,
            visibility: 0.92,
            softness: 0.52,
            warmth: 0.58,
            room_light: 0.74,
            open_edges: true,
        },
    },
    Preset {
        name: "Silk Curls",
        settings: Settings {
            speed: 0.24,
            smoothness: 0.80,
            growth: 0.66,
            rise: 0.50,
            curl: 0.90,
            curls: 0.72,
            breakup: 0.48,
            randomness: 0.56,
            breeze: 0.40,
            direction: 0.46,
            spread: 0.48,
            lifetime: 0.82,
            feeder: 0.54,
            thickness: 0.74,
            density: 0.90,
            visibility: 0.92,
            softness: 0.44,
            warmth: 0.36,
            room_light: 0.80,
            open_edges: true,
        },
    },
    Preset {
        name: "Breezy",
        settings: Settings {
            speed: 0.34,
            smoothness: 0.68,
            growth: 0.78,
            rise: 0.56,
            curl: 0.84,
            curls: 0.58,
            breakup: 0.70,
            randomness: 0.74,
            breeze: 0.82,
            direction: 0.34,
            spread: 0.74,
            lifetime: 0.78,
            feeder: 0.46,
            thickness: 0.84,
            density: 0.92,
            visibility: 0.90,
            softness: 0.56,
            warmth: 0.34,
            room_light: 0.84,
            open_edges: true,
        },
    },
];

pub fn control_floor(name: &str) -> f32 {
    match name {
        "thickness" => 0.15,
        "density" => 0.30,
        "roomlight" => 0.35,
        _ => 0.0,
    }
}

pub(crate) fn canonical(name: &str) -> String {
    name.chars()
        .filter(|character| !matches!(character, '-' | '_'))
        .map(|character| character.to_ascii_lowercase())
        .collect()
}

pub(crate) fn finite(name: &str, value: &str) -> Result<f64, String> {
    value
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|number| number.is_finite())
        .ok_or_else(|| format!("{name} needs a finite number, got {value:?}"))
}

pub(crate) fn boolean(name: &str, value: &str) -> Result<bool, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "on" | "yes" => Ok(true),
        "false" | "off" | "no" => Ok(false),
        _ => Ok(finite(name, value)? >= 0.5),
    }
}
