# Incense

Incense is a standalone desktop smoke scene. A live fluid simulation moves smoke above an incense photograph. The appearance panel controls motion, plume shape, density, warmth, and room lighting.

## Run

On Windows x64, run `smoke.exe`. On Linux, run `smoke`. Use a current graphics driver with Direct3D 12 or Vulkan on Windows and Vulkan on Linux.

- **Space** pauses or resumes. **R** restarts the smoke with the current settings.
- **F11**, **Alt+Enter**, or a double-click on the scene switches between fullscreen and windowed mode. **Esc** closes the appearance panel or exits fullscreen.
- The appearance panel has 19 sliders, an Open Edges toggle, an FPS readout, and a reset action.

Preferences and window placement are stored in `data/` beside the executable. Copy that folder along with the program to move your settings. `--no-save` disables preference writes for a run.

Run `smoke --help` for launch options. For example, `smoke --fullscreen --no-vsync --room-light 0.60` starts fullscreen with a dimmer room. `--strict-original` selects the original sampling and resize behavior.

## Build and capture

Build from the source root with the stable toolchain version in `Cargo.toml` or newer. On Windows, use the x64 MSVC toolchain and its build tools. On Linux, install the development and runtime libraries for your display system and graphics driver.

```sh
cargo build --release --locked
```

The output directory contains the desktop app and the optional PNG capture tool. The room photograph is embedded in both binaries.

```sh
smoke-capture --output scene.png --seconds 4,8,14 --size 1280x720
```

Multiple capture times produce filenames suffixed by the fixed-step frame number. Run `smoke-capture --help` for capture options.

See [NOTICE](NOTICE) for third-party notices.
