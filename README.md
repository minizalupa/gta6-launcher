<p align="center">
  <a href="https://minizalupa.github.io/gta6-launcher/">
    <img src="assets/banner.jpg" alt="GTA VI Launcher — NVIDIA Larp Edition" width="100%" />
  </a>
</p>

# GTA VI Launcher — NVIDIA Larp Edition

By **@refrakus** · [Website (GitHub Pages)](https://minizalupa.github.io/gta6-launcher/) · [Download Latest Release](https://github.com/minizalupa/gta6-launcher/releases/latest)

Small native **Rust + WebView2** (~4 MB) launcher for configuring and running **Larp** on NVIDIA GPUs — tuned to work even on 4–6 GB VRAM cards without DXR 1.1 (`GTX 1650`, `GTX 1660 Super`, etc.).

## Legal & Anti-Piracy Notice

> This repository contains **only** the open-source launcher UI, configuration helper, and Windows installer.
>
> - **We do NOT host, distribute, or link to any game files, copyrighted assets, or pirated builds.**
> - We respect the intellectual property of **Rockstar Games** and **Take-Two Interactive**.
> - Unofficial fan-made utility; not affiliated with Rockstar Games, Take-Two Interactive, or NVIDIA.
> - Users must supply their own legally obtained files and runtime.

## Presets

| Preset | Resolution / VRAM | Details |
| --- | --- | --- |
| **Potato (Max FPS)** | `1280×720`, `1600 MB` | Skips 10 heavy RT shadow/reflection shaders (`LARP_LEAVE_OUT`), minimizes shadows/volumetrics/lens flares |
| **GTX 1650 (4 GB)** | `1280×720`, `1600 MB` | `1 level down` textures, `LARP_RT_NO_RAYQUERY=1`, Reflex Boost |
| **GTX 1660 Super (6 GB)** | `1920×1080`, `2600 MB` | `default` textures, `LARP_RT_NO_RAYQUERY=1`, highlight roll-off `0.45` |
| **Auto-Detect PC** | Auto (DXGI) | Detects GPU model, VRAM, and DXR 1.1 support automatically |

## Features

- Native Rust binary (~4 MB) — no PyInstaller/Defender false positives; WebView2 cache stored in `%LOCALAPPDATA%\GTA6-Launcher\WebView2`.
- `LARP_RT_NO_RAYQUERY=1` sky-ambient fallback for DXR 1.0 cards + glare roll-off.
- In-app `LarpRuntime_NVIDIA.zip` downloader.
- Silent Discord Rich Presence and playtime counter.
- Auto-updates and version rollback via GitHub `releases.atom`.
- English / Russian UI switch.

## Install

1. Download **`GTA6Launcher_Setup.exe`** from [Releases](https://github.com/minizalupa/gta6-launcher/releases/latest).
2. Run the installer (`GTA6Launcher.exe` will be placed on your Desktop and Start Menu).
3. Pick a preset in **Graphics**, verify paths, and click **PLAY**.

## Build from Source

Requires Rust (MSVC x64) and PowerShell 5.1+:

```powershell
.\build_all.ps1
```
