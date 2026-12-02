# Relaxing_Smoke

A calm, real-time desktop smoke scene for **Windows, macOS, and Linux** — with both a **3D volumetric** simulation and a **2D sheet** simulation.

**Version 1.0.1**

## Screenshots

### 3D Volumetric Plume (*Silk Veil*)

![Relaxing Smoke 3D volumetric plume rising above an incense holder](media/screenshots/silk-veil-3d.png)

### Live Presets and Controls (*Cross-Breeze*)

![Relaxing Smoke 3D showing the frosted-glass appearance panel and six 3D presets](media/screenshots/controls-3d.png)

## Highlights

- **3D Volumetric & 2D Modes**: True 3D volumetric fluid solver with self-shadowed candle/skylight raymarching and focal-plane depth of field, plus a fast 2D classic/enhanced mode — switchable live in the panel.
- **Built-in Presets**: 6 3D showcase styles (*Silk Veil*, *Candle Spiral*, *Zen Thread*, *Cross-Breeze*, *Deep Billows*, *Misty Tendrils*) and 5 2D presets.
- **19 Live Controls**: Adjust flow speed, smoothness, rise, feeder stem, curl, breeze, wind direction, spread, lifetime, thickness, body, softness, warmth, and room lighting in real time.
- **Interactive Scene**: **Shift + drag** anywhere on the scene to move the smoke source, or **drag and drop any image** onto the window for a custom room backdrop.

## Download and Run

Grab the package for your system from the **Releases** page:

| Platform | Package | Getting started |
| --- | --- | --- |
| **Windows x64** | `Relaxing_Smoke-1.0.1-Windows-x64.zip` | Extract the ZIP and open `smoke-3d.exe` (3D) or `smoke.exe` (2D). |
| **macOS (Apple Silicon)** | `Relaxing_Smoke-1.0.1-macOS-arm64.zip` | Extract the ZIP and open `Relaxing Smoke.app` (macOS 13+). If Gatekeeper warns on first launch, right-click → **Open**. |
| **Linux x86-64** | `Relaxing_Smoke-1.0.1-x86_64.AppImage` | `chmod +x Relaxing_Smoke-1.0.1-x86_64.AppImage` and run it. Compatible with Ubuntu 22.04 LTS (`glibc 2.35`) and newer. |

Settings and window placement are saved in a portable `data/` folder next to the application.

## Shortcuts

- **Space** — Pause or resume
- **R** — Restart the smoke plume
- **F11** / **Alt + Enter** / **Double-click** — Toggle fullscreen
- **Esc** — Close the controls panel or exit fullscreen
- **Shift + Drag** — Place the smoke source

## Building from Source

From the workspace root with a current stable toolchain (`1.95` or newer):

```sh
cargo build --release --locked
```

## Notices

Relaxing_Smoke — **all rights reserved**. Third-party software retains its own license; see [NOTICE](NOTICE).
