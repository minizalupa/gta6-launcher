# GTA VI Launcher — NVIDIA Larp Edition

Created by **@refrakus**.

A lightweight desktop launcher UI for configuring and running **Larp** on NVIDIA GPUs (including GTX 16-series / DXR 1.0 cards), featuring quick graphics presets, silent Discord Rich Presence, a standalone Windows installer, and automatic updates via GitHub Releases.

## Legal & Anti-Piracy Notice

> **Important:** This repository contains **only** the open-source launcher interface, configuration helper, and installer scripts.
>
> - **We do NOT host, distribute, or link to any game files, copyrighted assets, or pirated builds.**
> - Piracy harms developers and violates copyright law. We strictly respect the intellectual property of **Rockstar Games** and **Take-Two Interactive**.
> - This project is an unofficial fan-made utility and is **not** affiliated with or endorsed by Rockstar Games, Take-Two Interactive, or NVIDIA.
> - Users must supply their own legally obtained files and runtime.

## Features

- **Vice City–Inspired Interface:** Clean frameless WebView2 UI with quick profile switching (`Series S` / `Series X`) and intro skip (`-skipToIIS`).
- **NVIDIA / GTX 1660 Super Preset:** Safe `[picture]` settings (`resolution`, `texture_detail`, `reflex`, `motion_blur`), `LARP_RT_NO_RAYQUERY` toggle for DXR 1.0 GPUs, and bloom/shadow tone controls.
- **Silent Discord Rich Presence:** Runs invisibly in the background and exits automatically when the process closes.
- **Standalone Installer:** Places `GTA6Launcher.exe` on your Desktop and Start Menu, with clean Windows uninstallation support.
- **Auto-Updates:** Checks GitHub Releases and installs new versions automatically.

## Installation

1. Download **`GTA6Launcher_Setup.exe`** from [Releases](https://github.com/minizalupa/gta6-launcher/releases/latest).
2. Run the installer — `GTA6Launcher.exe` will be placed on your Desktop and Start Menu.
3. Open **Paths** inside the launcher to verify your local `larp.exe` and game executable directories.

## Building from Source

Requirements: Python 3.11+, `pywebview`, `pypresence`, `requests`, `pyinstaller`.

```powershell
.\build_all.ps1
```

To publish a new release:

```powershell
.\release.ps1 -Version "1.0.2" -Notes "Release notes"
```
