<p align="center">
  <a href="https://minizalupa.github.io/gta6-launcher/">
    <img src="assets/banner.jpg" alt="GTA VI Launcher — NVIDIA Larp Edition (Works Even on Low-End PCs)" width="100%" />
  </a>
</p>

<h1 align="center">GTA VI Launcher — NVIDIA Larp Edition</h1>

<p align="center">
  <strong>Built even for low-end PCs (GTX 1650 · GTX 1660 Super · 4–6 GB VRAM · DXR 1.0)</strong><br/>
  Created by <strong>@refrakus</strong>
</p>

<p align="center">
  <a href="https://minizalupa.github.io/gta6-launcher/">🌐 <strong>Project Website (GitHub Pages)</strong></a> ·
  <a href="https://github.com/minizalupa/gta6-launcher/releases/latest">⬇️ <strong>Download Latest Setup (.exe)</strong></a> ·
  <a href="https://github.com/minizalupa/gta6-launcher/releases">📦 <strong>All Releases</strong></a>
</p>

---

A lightweight **native Rust + WebView2** (~4 MB) desktop launcher for configuring and running **Larp** on NVIDIA GPUs — specifically engineered so even budget 4–6 GB VRAM cards without DXR 1.1 (such as **GTX 1650** and **GTX 1660 Super**) run smoothly with clean lighting, zero antivirus false positives, silent Discord Rich Presence, and 1-click low-end presets.

## Legal & Anti-Piracy Notice

> **Important:** This repository contains **only** the open-source launcher interface, configuration helper, and Windows installer.
>
> - **We do NOT host, distribute, or link to any game files, copyrighted assets, or pirated builds.**
> - Piracy harms developers and violates copyright law. We strictly respect the intellectual property of **Rockstar Games** and **Take-Two Interactive**.
> - This project is an unofficial fan-made utility and is **not** affiliated with or endorsed by Rockstar Games, Take-Two Interactive, or NVIDIA.
> - Users must supply their own legally obtained files and runtime.

## Low-End PC Presets (1-Click)

| Preset | Target Hardware | Settings |
| --- | --- | --- |
| **Potato (Max FPS)** | Weak / Low-End GPUs | `1280×720`, `1 level down`, `1600 MB` stream budget, skips 10 heavy RT shadow/reflection shaders (`LARP_LEAVE_OUT`), minimizes shadows/volumetrics/lens flares, highlight roll-off `0.85` |
| **GTX 1650 (4 GB)** | 4 GB VRAM DXR 1.0 | `1280×720`, `1 level down`, `1600 MB` stream budget, `LARP_RT_NO_RAYQUERY=1`, Reflex Boost |
| **GTX 1660 Super (6 GB)** | 6 GB VRAM DXR 1.0 | `1920×1080`, `default` textures, `2600 MB` stream budget, `LARP_RT_NO_RAYQUERY=1`, C1 highlight roll-off `0.45` |
| **Auto-Detect PC** | Any GPU (DXGI) | Automatically reads your GPU model, VRAM, and DXR 1.1 capability via native Windows DXGI and picks the optimal tier |

## Features

- **Native Rust + WebView2 (~4 MB):** Zero Python/PyInstaller bloat, zero Windows Defender false positives, and WebView2 cache stored cleanly in `%LOCALAPPDATA%\GTA6-Launcher\WebView2`.
- **DXR 1.0 Lighting Patch (`LARP_RT_NO_RAYQUERY=1`):** Fixes pitch-black shadows on GTX 16-series GPUs via the engine's sky-ambient fallback + smooth luminance-based anti-glare roll-off.
- **In-App Runtime Downloader:** Download or update the patched NVIDIA Larp Runtime directly inside the launcher.
- **Silent Discord Rich Presence & Playtime Tracker:** Native Rust IPC with no console windows, automatic close on game exit, and live session playtime tracking.
- **Auto-Updates & Version Rollback:** Uses GitHub `releases.atom` (zero API rate limits) with 1-click updates and rollback to any previous release.
- **Bilingual UI:** English by default with instant switching to Russian (`Settings & Paths`).

## Installation

1. Download **`GTA6Launcher_Setup.exe`** from [Releases](https://github.com/minizalupa/gta6-launcher/releases/latest) (or visit the [Project Website](https://minizalupa.github.io/gta6-launcher/)).
2. Run the installer — `GTA6Launcher.exe` will be placed cleanly on your Desktop and Start Menu.
3. Choose your GPU preset (or click **Auto-Detect PC**), verify your local paths, and click **PLAY**.

## Building from Source

Requirements: [Rust toolchain](https://rustup.rs/) (MSVC x64) and PowerShell 5.1+.

```powershell
.\build_all.ps1
```

To pack the patched runtime archive:

```powershell
.\pack_runtime.ps1
```

To publish a new release:

```powershell
.\release.ps1 -Version "1.0.13" -Notes "Release notes"
```
