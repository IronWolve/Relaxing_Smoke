mod app;
mod controls;
mod icons;
mod launch;
mod pacing;
mod placement;
mod profile;
mod scene;
mod theme;

use std::process::ExitCode;

fn main() -> ExitCode {
    match launch::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Incense: {error}");
            ExitCode::FAILURE
        }
    }
}
