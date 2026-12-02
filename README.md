# Incense

Incense is a standalone desktop smoke scene. A live fluid simulation moves smoke above an incense photograph. The appearance panel controls motion, plume shape, density, warmth, and room lighting.

## Run

On Windows x64, run `smoke.exe` (2D classic/enhanced) or `smoke-3d.exe` (3D volumetric). On Linux, run `smoke` or `smoke-3d`. Use a current graphics driver with Direct3D 12 or Vulkan on Windows and Vulkan on Linux.

- **Space** pauses or resumes. **R** restarts the smoke with the current settings.
- **F11**, **Alt+Enter**, or a double-click on the scene switches between fullscreen and windowed mode. **Esc** closes the appearance panel or exits fullscreen.
- **Shift+drag** on the scene moves the smoke source; dropping an image onto the window sets a custom room backdrop.
- The appearance panel has preset pills (5 presets in 2D, 6 showcase presets in 3D), 19 sliders, 3D volumetric / Enhanced solver / Vsync toggles, Quality levels, a collapsible frame-timing graph, and a reset action.

Preferences and window placement are stored in `data/profile.ini` (and `data/profile-3d.ini` for `smoke-3d`) beside the executable. Copy that folder along with the program to move your settings. `--no-save` disables preference writes for a run.

Run `smoke --help` for launch options. For example, `smoke-3d --preset "Candle Spiral" --fullscreen` starts the 3D volumetric solver with the Candle Spiral preset in fullscreen. `--strict-original` selects the original sampling and resize behavior.

## Build and capture

Build from the source root with the stable toolchain version in `Cargo.toml` or newer. On Windows, use the x64 MSVC toolchain and its build tools. On Linux, install the development and runtime libraries for your display system and graphics driver.

```sh
cargo build --release --locked
```

The output directory contains `smoke`, `smoke-3d`, and the optional PNG capture tool `smoke-capture`. The room photograph is embedded in the binaries.

```sh
smoke-capture --3d --preset "Silk Veil" --output scene-3d.png --seconds 4,8,14 --size 1280x720
```

Multiple capture times produce filenames suffixed by the fixed-step frame number. Run `smoke-capture --help` for capture options.

See [NOTICE](NOTICE) for third-party notices.
