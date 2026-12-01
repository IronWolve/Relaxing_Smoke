use std::env;
use std::error::Error;

use egui::{IconData, ViewportBuilder};
use smoke_settings::{Settings, SimulationOptions};

use crate::app::Incense;
use crate::profile::{Profile, Store};
use crate::scene::{Backend, create_graphics};

const HELP: &str = "Incense\n\
    Usage: smoke [--fullscreen | --windowed] [--vsync | --no-vsync]\n  \
    [--strict-original] [--backend dx12|vulkan] [--paused] [--no-save]\n  \
    [--fixedstep] [--simto SECONDS] [--black-background]\n  \
    [--SETTING VALUE ...]\n\
    Controls accept normalized values from 0 to 1. Example: --room-light 0.82.\n\
    Space pauses, R restarts, F11 or Alt+Enter switches fullscreen.";

#[derive(Default)]
pub(crate) struct Launch {
    pub settings: Settings,
    pub simulation: SimulationOptions,
    pub fullscreen: Option<bool>,
    pub vsync: Option<bool>,
    pub paused: bool,
    pub fixed_step: bool,
    pub advance_steps: u32,
    pub no_save: bool,
    backend: Option<Backend>,
}

impl Launch {
    fn parse(args: impl IntoIterator<Item = String>, settings: Settings) -> Result<Self, String> {
        let mut launch = Self {
            settings,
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
            match (name, supplied) {
                ("fullscreen", None) => launch.fullscreen = Some(true),
                ("windowed", None) => launch.fullscreen = Some(false),
                ("vsync", None) => launch.vsync = Some(true),
                ("no-vsync", None) => launch.vsync = Some(false),
                ("paused", None) => launch.paused = true,
                ("fixedstep", None) => launch.fixed_step = true,
                ("no-save", None) => launch.no_save = true,
                ("strict-original", None) => launch.simulation.strict_original = true,
                ("black-background", None) => launch.simulation.black_background = true,
                ("motion-interpolation", None) => launch.simulation.motion_interpolation = true,
                (name, supplied) => {
                    let value = match supplied {
                        Some(value) => value.to_owned(),
                        None if args.peek().is_some_and(|next| !next.starts_with("--")) => {
                            args.next().unwrap_or_default()
                        }
                        None => return Err(format!("--{name} needs a value. See --help.")),
                    };
                    launch.apply(name, &value)?;
                }
            }
        }
        Ok(launch)
    }

    fn apply(&mut self, name: &str, value: &str) -> Result<(), String> {
        match name {
            "backend" => self.backend = Some(value.parse()?),
            "fixedstep" => self.fixed_step = value == "1" || value == "true",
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

pub(crate) fn run() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!("{HELP}");
        return Ok(());
    }
    if args.as_slice() == ["--version"] {
        println!("Incense {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let path = Store::path()?;
    let profile = Profile::load(&path);
    let launch = Launch::parse(args, profile.settings)?;
    let (graphics, uncapped_mode) = create_graphics(launch.backend)?;
    let viewport = ViewportBuilder::default()
        .with_inner_size([1280.0, 720.0])
        .with_min_inner_size([280.0, 240.0])
        .with_clamp_size_to_monitor_size(true)
        .with_icon(IconData::default());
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
        "Incense",
        options,
        Box::new(move |context| {
            Ok(Box::new(Incense::new(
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
