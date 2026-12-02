# Relaxing_Smoke

**Version 1.0.1**

Relaxing_Smoke is a standalone native desktop smoke generator featuring both a real-time **3D volumetric** fluid simulation with perspective raymarching (`smoke-3d`) and a classic/enhanced **2D sheet** fluid simulation (`smoke`).

## Features

- **3D Volumetric Mode (`smoke-3d` / `--3d`)**: Full 3D Navier-Stokes compute solver, strain-gated 3D vorticity confinement, monotonic 8-corner MacCormack density transport, precessing thin-sheet silk emitter, dual-light candle/sky self-shadowing, multiple scattering, Tyndall tinting, and focal-plane depth-of-field raymarching.
- **6 3D Showcase Presets & 5 2D Presets**: Switch instantly between *Silk Veil*, *Candle Spiral*, *Zen Thread*, *Cross-Breeze*, *Deep Billows*, and *Misty Tendrils* in 3D, or *Incense*, *Still Air*, *Temple Draft*, *Silk Curls*, and *Breezy* in 2D.
- **19 Live Controls & Interactive Scene**: Tune flow speed, smoothness, growth, rise, feeder stem length, curl, curl scale, breakup, randomness, breeze, wind direction, spread, lifetime, open/closed edges, thickness, body, visibility, optical softness, light warmth, and room illumination.

## Run

On Windows x64, launch `smoke-3d.exe` (3D volumetric) or `smoke.exe` (2D). On Linux, launch `smoke-3d` or `smoke`. Requires Direct3D 12 or Vulkan on Windows and Vulkan on Linux.

- **Space** pauses or resumes. **R** restarts the plume with the current settings.
- **F11**, **Alt+Enter**, or double-clicking the scene toggles fullscreen. **Esc** closes the appearance panel or exits fullscreen.
- **Shift+drag** on the scene places the smoke source anywhere; dropping an image file onto the window sets a custom room backdrop.

Settings and window placement are saved beside the executable in `data/profile-3d.ini` and `data/profile.ini`. Pass `--no-save` to disable saving for a session, or run `smoke-3d --help` for all command-line flags.

## Build and Capture

Build from the workspace root with the stable toolchain version in `Cargo.toml` or newer:

```sh
cargo build --release --locked
```

The release output includes `smoke`, `smoke-3d`, and the headless frame-capture tool `smoke-capture` (with the default room photograph embedded):

```sh
smoke-capture --3d --preset "Silk Veil" --output scene-3d.png --seconds 4,8,14 --size 1280x720
```

See [NOTICE](NOTICE) for third-party notices.
