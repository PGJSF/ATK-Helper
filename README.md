# ATK Helper

A lightweight Windows tray utility and settings UI for **ATK / VXE / VGN** wireless mice, built with Rust and `eframe`.

- **Live Battery Tray Icon** — Shows the battery percentage directly in the system tray with color-coded status:
  - 🔵 Blue: Wired
  - 🟢 Green: 55–100%
  - 🟡 Yellow: 30–54%
  - 🔴 Red: 0–29%
  - ⚪ Gray: Disconnected / Unknown
- **Quick Mouse Settings** — Adjust DPI stages, polling rate, sensor options, and sleep timeout from the tray popup.
- **Convenient & Customizable** — Supports 10 languages, Windows autostart, USB hotplug detection, and custom tray icon styling.
- **Lightweight** — Single executable (~3.3 MB); settings saved to `%APPDATA%\ATK_Helper\config.toml`.

## Screenshots

Place your screenshots in `docs/screenshots/` using the filenames below.

### Mouse
![Mouse Tab](docs/screenshots/mouse.png)

Configure DPI stages, active stage, per-stage RGB colors (with HSV palette), and polling rate.

### Advanced
![Advanced Tab](docs/screenshots/advanced.png)

Adjust lift-off distance (LOD), debounce time, motion sync, ripple control, angle snapping, and sleep timeout.

### App
![App Tab](docs/screenshots/app.png)

Change display language (10 languages), battery polling interval, Windows autostart, and tray icon appearance.

## Supported Models

| Brand | Model | Protocol | Max Polling |
| --- | --- | --- | --- |
| ATK | F1 Ultimate | P1 | 8,000 Hz |
| ATK | A9 Ultimate | P1 | 8,000 Hz |
| ATK | Zero | P2 | 8,000 Hz |
| VXE | MAD R | P1 | 8,000 Hz |
| VXE | MAD R Major+ | P1 | 8,000 Hz |
| VXE | R1 Pro Max | P1 | 1,000 Hz |
| VXE | R1 Pro (4K) | P1 | 4,000 Hz |
| VXE | R1 SE+ | P1 | 1,000 Hz |
| VGN | F1 Pro | P1 | 4,000 Hz |

> **Note:** Only the **VXE R1 Pro Max** has been physically tested so far, as it is the only model I own. Other Protocol 1 models are implemented based on the shared P1 protocol and community documentation; feedback and reports are welcome. (`ATK Zero` / P2 currently supports battery monitoring only.)

## Build

Requires Rust toolchain on Windows.

```powershell
cargo build --release
```

The compiled executable will be generated at `target\release\atk-helper.exe`.

## Acknowledgements

Protocol documentation in [`docs/PROTOCOL.md`](docs/PROTOCOL.md) is adapted from [`docs/PROTOCOL.md`](https://github.com/NasirA1991/atk-control/blob/main/docs/PROTOCOL.md) in [NasirA1991/atk-control](https://github.com/NasirA1991/atk-control) — Copyright (c) 2026 Nasir A. and ATK Control contributors, licensed under the [MIT License](https://github.com/NasirA1991/atk-control/blob/main/LICENSE). Many thanks to the maintainers and contributors for documenting the ATK/VXE HID protocols.
