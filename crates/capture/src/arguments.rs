use std::ffi::OsString;
use std::path::PathBuf;

use smoke_settings::{PRESETS_3D, Settings, SimulationOptions, find_preset};
use wgpu::Backends;

pub const HELP: &str = "Usage: smoke-capture --output FILE.png [--size 1280x720] [--seconds 4,8,14]
    --3d | --2d              Choose 3D volumetric or 2D sheet mode
    --preset NAME            Apply a named 2D or 3D preset
    --strict-original        Use the original display reconstruction and solver
    --classic                Use the baseline 2D solver with cubic display
    --quality standard|fine|ultra  Choose simulation grid quality
    --black-background       Composite smoke onto black
    --transparent-background Save smoke as straight-alpha PNG
    --backend vulkan|dx12|metal  Choose a graphics backend
    --NAME VALUE             Apply a setting or simulation override";

pub struct Arguments {
    pub size: [u32; 2],
    pub frames: Vec<u32>,
    pub output: PathBuf,
    pub settings: Settings,
    pub options: SimulationOptions,
    pub backend: Option<Backends>,
}

impl Arguments {
    pub fn parse(args: impl Iterator<Item = OsString>) -> Result<Option<Self>, String> {
        let mut args = args.peekable();
        if args.peek().is_none() {
            return Ok(None);
        }
        let mut result = Self {
            size: [1280, 720],
            frames: vec![480],
            output: PathBuf::new(),
            settings: Settings::default(),
            options: SimulationOptions::default(),
            backend: None,
        };

        let mut touched_settings = false;
        while let Some(arg) = args.next() {
            let text = arg.to_str().ok_or("option names must be valid text")?;
            if matches!(text, "--help" | "-h") {
                return Ok(None);
            }
            let option = text
                .strip_prefix("--")
                .ok_or_else(|| format!("unexpected argument {text:?}"))?;
            let (name, inline) = option
                .split_once('=')
                .map_or((option, None), |(key, value)| (key, Some(value)));
            if inline.is_none() && matches!(name, "output" | "out") {
                result.output = PathBuf::from(args.next().ok_or("--output needs a path")?);
                continue;
            }
            let value = next_option_value(name, inline, &mut args)?;
            result.apply(name, &value, &mut touched_settings)?;
        }
        if result.options.use_volumetric() && !touched_settings {
            result.settings = PRESETS_3D[0].settings;
        }

        if result.output.extension().and_then(|ext| ext.to_str()) != Some("png") {
            return Err("--output requires a .png path".into());
        }
        if result.options.black_background && result.options.transparent_background {
            return Err("choose either a black background or a transparent background".into());
        }
        Ok(Some(result))
    }

    fn apply(&mut self, name: &str, value: &str, touched_settings: &mut bool) -> Result<(), String> {
        match name {
            "output" | "out" => self.output = PathBuf::from(value),
            "size" => self.size = size(value)?,
            "seconds" | "simto" => self.frames = frames(value)?,
            "preset" => {
                let preset = find_preset(value, self.options.volumetric)
                    .ok_or_else(|| format!("unknown preset {value:?}"))?;
                self.settings = preset.settings;
                *touched_settings = true;
            }
            "backend" => {
                self.backend = Some(match value {
                    "vulkan" => Backends::VULKAN,
                    "dx12" => Backends::DX12,
                    "metal" => Backends::METAL,
                    _ => return Err(format!("unknown backend {value:?}")),
                });
            }
            _ if self.settings.apply_override(name, value)? => *touched_settings = true,
            _ if self.options.apply_override(name, value)? => {}
            _ => return Err(format!("unknown option --{name}")),
        }
        Ok(())
    }

    pub fn output_for_frame(&self, frame: u32) -> PathBuf {
        if self.frames.len() == 1 {
            return self.output.clone();
        }
        let mut name = self.output.file_stem().unwrap_or_default().to_os_string();
        name.push(format!("-{frame:04}.png"));
        self.output.with_file_name(name)
    }
}

fn next_option_value<I: Iterator<Item = OsString>>(
    name: &str,
    inline: Option<&str>,
    args: &mut std::iter::Peekable<I>,
) -> Result<String, String> {
    let flag_default = matches!(
        name,
        "strict-original"
            | "black-background"
            | "black"
            | "transparent-background"
            | "motion-interpolation"
            | "classic"
            | "enhanced"
            | "backdrop-blur"
            | "3d"
            | "volumetric"
            | "2d"
    );
    let raw = match (inline, flag_default) {
        (Some(value), _) => OsString::from(value),
        (None, true) => {
            if args
                .peek()
                .and_then(|next| next.to_str())
                .is_some_and(|next| !next.starts_with("--"))
            {
                args.next().unwrap_or_default()
            } else {
                OsString::from("true")
            }
        }
        (None, false) => args
            .next()
            .ok_or_else(|| format!("--{name} needs a value"))?,
    };
    raw.into_string()
        .map_err(|_| format!("invalid text for --{name}"))
}

fn size(value: &str) -> Result<[u32; 2], String> {
    let error = || format!("--size needs a width and height such as 1280x720, got {value:?}");
    let (width, height) = value.split_once('x').ok_or_else(error)?;
    let limit = |part: &str| part.parse::<u32>().ok().filter(|n| (1..=8192).contains(n));
    Ok([
        limit(width).ok_or_else(error)?,
        limit(height).ok_or_else(error)?,
    ])
}

fn frames(value: &str) -> Result<Vec<u32>, String> {
    let mut frames = Vec::new();
    for time in value.split(',') {
        let seconds = time
            .parse::<f64>()
            .ok()
            .filter(|second| (0.0..=60.0).contains(second))
            .ok_or_else(|| {
                format!("capture times must be between 0 and 60 seconds, got {time:?}")
            })?;
        frames.push((seconds * 60.0).round() as u32);
    }
    frames.sort_unstable();
    frames.dedup();
    Ok(frames)
}
