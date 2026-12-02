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
