#![windows_subsystem = "windows"]

mod app;
mod controls;
mod diagnostics;
mod icons;
mod input;
mod launch;
mod pacing;
mod placement;
mod profile;
mod scene;
mod theme;
mod toolbar;
mod widgets;

use std::process::ExitCode;

fn main() -> ExitCode {
    match launch::run(false) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Relaxing_Smoke: {error}");
            ExitCode::FAILURE
        }
    }
}
