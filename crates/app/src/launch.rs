use std::env;
use std::error::Error;
use std::path::PathBuf;

use egui::ViewportBuilder;
use smoke_settings::{Settings, SimulationOptions, find_preset};
use smoke_sim::RoomImage;

use crate::app::SmokeApp;
use crate::icons::app_icon;
use crate::profile::{Profile, Store, adapt_preset_on_mode_switch};
use crate::scene::{Backend, create_graphics, decode_room_file};

const HELP: &str = "Relaxing_Smoke\n\
    Usage: smoke[-3d] [--3d | --2d] [--preset NAME] [--fullscreen | --windowed]\n  \
    [--vsync | --no-vsync] [--classic | --enhanced] [--quality standard|fine|ultra]\n  \
    [--strict-original] [--photo PATH] [--black-background | --transparent-background]\n  \
    [--backend dx12|vulkan|metal] [--paused] [--no-save] [--fixedstep] [--simto SECONDS]\n  \
    [--SETTING VALUE ...]\n\
    Controls accept normalized values from 0 to 1. Example: --room-light 0.82.\n\
    Space pauses, R restarts, F11 or Alt+Enter switches fullscreen.\n\
    Shift+drag places the smoke source; drop an image onto the window for a custom room.";

#[derive(Default)]
pub(crate) struct Launch {
    pub settings: Settings,
    pub simulation: SimulationOptions,
    pub default_volumetric: bool,
    pub fullscreen: Option<bool>,
    pub vsync: Option<bool>,
    pub paused: bool,
    pub fixed_step: bool,
    pub advance_steps: u32,
    pub no_save: bool,
    pub custom_room: Option<RoomImage>,
    pub source_anchor: Option<[f32; 2]>,
    backend: Option<Backend>,
}

impl Launch {
    fn parse(
        args: impl IntoIterator<Item = String>,
        profile: &Profile,
        default_volumetric: bool,
    ) -> Result<Self, String> {
        let mut simulation = SimulationOptions::default();
        simulation.volumetric = profile.volumetric;
        simulation.enhanced = profile.enhanced;
        simulation.quality = profile.quality;
        let mut launch = Self {
            settings: profile.settings,
            simulation,
            default_volumetric,
            ..Self::default()
        };
        let mut args = args.into_iter().peekable();
        while let Some(argument) = args.next() {
            let flag = argument
                .strip_prefix("--")
                .ok_or_else(|| format!("Unexpected argument {argument}"))?;
            let (name, supplied) = flag
                .split_once('=')
                .map_or((flag, None), |(key, value)| (key, Some(value)));
            if supplied.is_none()
                && !args.peek().is_some_and(|next| !next.starts_with("--"))
                && launch.apply_bare_flag(name)
            {
                continue;
            }
            let value = match supplied {
                Some(value) => value.to_owned(),
                None if args.peek().is_some_and(|next| !next.starts_with("--")) => {
                    args.next().unwrap_or_default()
                }
                None if launch.apply_bare_flag(name) => continue,
                None => return Err(format!("--{name} needs a value. See --help.")),
            };
            launch.apply(name, &value)?;
        }
        Ok(launch)
    }

    fn apply_bare_flag(&mut self, name: &str) -> bool {
        match name {
            "fullscreen" => self.fullscreen = Some(true),
            "windowed" => self.fullscreen = Some(false),
            "vsync" => self.vsync = Some(true),
            "no-vsync" => self.vsync = Some(false),
            "paused" => self.paused = true,
            "fixedstep" => self.fixed_step = true,
            "no-save" => self.no_save = true,
            "strict-original" => self.simulation.strict_original = true,
            "3d" | "volumetric" => {
                self.simulation.volumetric = true;
                adapt_preset_on_mode_switch(&mut self.settings, true);
            }
            "2d" => {
                self.simulation.volumetric = false;
                adapt_preset_on_mode_switch(&mut self.settings, false);
            }
            "classic" => self.simulation.enhanced = false,
            "enhanced" => self.simulation.enhanced = true,
            "black-background" | "black" => self.simulation.black_background = true,
            "transparent-background" => self.simulation.transparent_background = true,
            "motion-interpolation" => self.simulation.motion_interpolation = true,
            _ => return false,
        }
        true
    }

    fn apply(&mut self, name: &str, value: &str) -> Result<(), String> {
        match name {
            "backend" => self.backend = Some(value.parse()?),
            "preset" => {
                let preset = find_preset(value, self.simulation.volumetric)
                    .ok_or_else(|| format!("Unknown preset {value:?}."))?;
                self.settings = preset.settings;
            }
            "vsync" => self.vsync = Some(parse_switch(name, value)?),
            "fullscreen" => self.fullscreen = Some(parse_switch(name, value)?),
            "fixedstep" => self.fixed_step = parse_switch(name, value)?,
            "paused" => self.paused = parse_switch(name, value)?,
            "photo" | "background" => self.custom_room = Some(decode_room_file(&PathBuf::from(value))?),
            "source-x" => {
                let x = parse_unit(name, value)?;
                let y = self.source_anchor.map_or(0.3822, |uv| uv[1]);
                self.source_anchor = Some([x, y]);
            }
            "source-y" => {
                let y = parse_unit(name, value)?;
                let x = self.source_anchor.map_or(0.4984, |uv| uv[0]);
                self.source_anchor = Some([x, y]);
            }
            "simto" => {
                let seconds = value
                    .parse::<f64>()
                    .ok()
                    .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
                    .ok_or_else(|| "--simto expects nonnegative seconds".to_owned())?;
                self.advance_steps = (seconds * 60.0).round().min(3600.0) as u32;
            }
            _ if self.settings.apply_override(name, value)? => (),
            _ if self.simulation.apply_override(name, value)? => (),
            _ => return Err(format!("Unknown option --{name}. See --help.")),
        }
        Ok(())
    }
}

fn parse_switch(name: &str, value: &str) -> Result<bool, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "on" | "yes" => Ok(true),
        "0" | "false" | "off" | "no" => Ok(false),
        _ => Err(format!("--{name} expects on/off or true/false, got {value:?}")),
    }
}

fn parse_unit(name: &str, value: &str) -> Result<f32, String> {
    value
        .trim()
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite())
        .map(|v| v.clamp(0.02, 0.96))
        .ok_or_else(|| format!("--{name} expects a number between 0 and 1"))
}

pub(crate) fn run(default_volumetric: bool) -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!("{HELP}");
        return Ok(());
    }
    if args.as_slice() == ["--version"] {
        let name = if default_volumetric {
            "Relaxing_Smoke 3D"
        } else {
            "Relaxing_Smoke"
        };
        println!("{name} {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let path = Store::path(default_volumetric)?;
    let profile = Profile::load(&path, default_volumetric);
    let launch = Launch::parse(args, &profile, default_volumetric)?;
    let title = if launch.simulation.use_volumetric() {
        "Relaxing Smoke 3D"
    } else {
        "Relaxing Smoke"
    };
    let (graphics, uncapped_mode) = create_graphics(launch.backend)?;
    let viewport = ViewportBuilder::default()
        .with_inner_size([1280.0, 720.0])
        .with_min_inner_size([280.0, 240.0])
        .with_clamp_size_to_monitor_size(true)
        .with_transparent(launch.simulation.transparent_background)
        .with_icon(app_icon());
    let options = eframe::NativeOptions {
        viewport,
        wgpu_options: graphics,
        persist_window: false,
        ..Default::default()
    };
    let store = (!launch.no_save)
        .then(|| Store::new(path, profile.clone()))
        .transpose()?;
    eframe::run_native(
        title,
        options,
        Box::new(move |context| {
            Ok(Box::new(SmokeApp::new(
                context,
                launch,
                profile,
                store,
                &uncapped_mode,
            )?))
        }),
    )?;
    Ok(())
}
