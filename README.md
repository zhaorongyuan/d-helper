<div align="center">

# D-Helper

**Lightweight, zero-driver, native Rust hardware control center for Dell laptops**  
*Inspired by [seerge/g-helper](https://github.com/seerge/g-helper) — a ~1 MB single-file replacement for bloated Dell Optimizer / MyDell*

[![Release](https://img.shields.io/github/v/release/zhaorongyuan/d-helper?style=flat-square&color=06B48A)](https://github.com/zhaorongyuan/d-helper/releases)
[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-blue.svg?style=flat-square)](LICENSE)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%2F11%20x64-0078D6?style=flat-square)](#installation--quick-start)
[![Built with Rust](https://img.shields.io/badge/Built%20with-Rust-DEA584?style=flat-square)](#build-from-source)

**English** | **[简体中文](README_CN.md)**

</div>

---

## 📸 Screenshots

<table>
  <tr>
    <td align="center" width="50%">
      <img src="docs/screenshots/main-light-en.png" alt="D-Helper Home Panel (Light / English)" width="360"/><br/>
      <sub><b>Main Control Panel (Light · English)</b><br/>Thermal · dGPU Mode · Refresh Rate & Brightness · Charge Limit · Backlight & Anti-Lap Sensor</sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/screenshots/main-light-zh.png" alt="D-Helper Main Panel (Light / Chinese)" width="360"/><br/>
      <sub><b>Dynamic Hardware Adaptation (Inspiron 16 Plus 7620)</b><br/>Real-time Model · Temps & Fans · RTX 3060 D3(0W) Sleep Verification</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="docs/screenshots/auto-dark-zh.png" alt="D-Helper Power Automation (Dark)" width="360"/><br/>
      <sub><b>AC / DC Power Automation (Dark Mode)</b><br/>Per-item rules on Unplug (DC) & Plug-in (AC) with explicit "Keep Unchanged" & One-Click Dry Run</sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/screenshots/settings-dark-zh.png" alt="D-Helper Settings & BIOS Switches (Dark)" width="360"/><br/>
      <sub><b>Settings, Privacy Switches & NVRAM Telemetry (Dark)</b><br/>Theme/Language · Smart Fn+T · Safe BIOS Toggles · Service Monitor · Hidden Expert BIOS</sub>
    </td>
  </tr>
  <tr>
    <td align="center" colspan="2">
      <img src="docs/screenshots/restore-modal-dark-zh.png" alt="One-Click Pre-Uninstall Baseline Restore" width="360"/><br/>
      <sub><b>Pre-Uninstall Safety Net — One-Click Baseline Restore</b><br/>Snapshots your original hardware state on first launch and restores everything cleanly before uninstall</sub>
    </td>
  </tr>
</table>

---

## ✨ Why D-Helper?

| Metric | Official Dell Optimizer / MyDell | **D-Helper** |
| :--- | :---: | :---: |
| **Package / Binary Size** | ~779 MB (multi-service suite) | **~1.13 MB** (single portable `.exe`) |
| **Idle / Open Memory** | ~300 MB – 1,790 MB | **~5 MB (tray) / ~20 MB (panel open)** |
| **Extra Kernel Drivers** | Multiple background services | **Zero** (pure Dell ACPI/WMI + Win32 API) |
| **Discrete GPU Wake-Up** | Often wakes dGPU on UI open | **Never** (`Direct2D SOFTWARE` rendering, steady **`D3 0W`**) |
| **UI Responsiveness** | Heavy Electron / .NET lag | **Zero-block 3-thread async engine** (~3.9 ms brightness drag) |
| **CLI & Local HTTP API** | None | **19 CLI subcommands + `127.0.0.1:17620` JSON API** |

---

## 🎯 Core Features

### 1. Native BIOS Thermal & Performance Control
- Directly invokes Dell BIOS `BFn(17, 19)` thermal profiles (`Quiet` / `Cool` / `Optimized` / `Ultra Performance`) dynamically filtered by motherboard capability mask.
- Per-mode customizable **Windows Power Mode** slider (`Best Power Efficiency` / `Balanced` / `Best Performance`) and **CPU tuning** (Turbo Boost mode, E-Core / P-Core max frequency caps, EPP, Intel hybrid scheduling policy).
- **Smart `Fn + T` Memory Toggle**: Press `Fn + T` once to boost into Ultra Performance; press again to automatically restore your previous mode (`Quiet` / `Cool` / `Optimized`), accompanied by a focus-steal-free floating OSD.

### 2. Dedicated AC / DC Power Automation (`Auto` Tab)
- Visually configure independent rules for **On Battery (DC)** and **Plugged In (AC)**:
  - Thermal Mode (`Quiet` / `Cool` / `Optimized` / `Ultra` / `Keep Unchanged`)
  - Screen Refresh Rate (`Low Hz` / `High Hz` / `Keep Unchanged`)
  - Discrete GPU Policy (`D3 Sleep (0W)` / `Standard` / `Stop GPU Apps` / `Keep Unchanged`)
  - CPU Efficiency Preset (e.g., `P4 DC Sweetspot` vs stock `P0` / `Keep Unchanged`)
  - Keyboard Backlight Battery Timeout & Optional Target Brightness slider
- Every rule explicitly supports **Keep Unchanged** and includes a **Run Current Rule Now** test button.

### 3. GPU Dispatch Center & True D3 (0W) Sleep (`RTX` / `AMD RX` / `iGPU`)
- Automatically detects NVIDIA (`VEN_10DE`) and discrete AMD Radeon (`VEN_1002`) GPUs and adapts labels dynamically (e.g. `RTX 3050`, `RTX 3060`, `RTX 4060`).
- **iGPU-only laptops** automatically hide the GPU card and display `iGPU Only` in the header.
- **True Optimus D3 Sleep (0W)** (`v0.1.3+`): On Dell Optimus laptops without an EC physical power-cut rail, disabling the dGPU device in Device Manager unloads `nvlddmkm.sys` and actually *increases* idle battery drain by +15–20W (`31W` vs `10W` verified on Dell 7620!). D-Helper's **D3 Sleep (0W)** and **Optimized** modes keep the driver active so NVIDIA Optimus powers the GPU cleanly down to true **`D3cold (0W)`**.
- **Interactive GPU Dispatch Center** (`v0.2.0+`): Click **GPU Apps** (or the header GPU status) to inspect 3 tabs without ever waking a sleeping dGPU:
  - **dGPU Active** / **iGPU Active**: Groups multi-process apps (Chrome/Edge/VS Code) into clean single rows, filters Windows shell hosts, allows selective app termination, and 1-click 3-state switching (**Auto ↔ iGPU ↔ dGPU**).
  - **Configured Rules**: Lists all Windows Display Graphics (`HKCU\Software\Microsoft\DirectX\UserGpuPreferences`) entries (both Win32 `.exe` and UWP apps), preserves native flags like `AutoHDR` / `SwapEffectUpgradeEnable`, automatically backs up your original registry before the first edit (`gpu_prefs_backup.json`), and supports **1-click byte-exact registry restore** anytime.
- Forces `D2D1_RENDER_TARGET_TYPE_SOFTWARE` so opening the panel never wakes your dGPU out of `D3 (0W)` sleep.

### 4. Display Refresh Rate & Smooth WMI Brightness
- Auto-detects supported refresh rates (`60 / 120 / 144 / 165 / 240 Hz`) and hides the refresh row on 60Hz-only panels.
- Persistent WMI `BrightnessSession` on a dedicated coalescing worker thread eliminates UI stutter during rapid slider dragging.

### 5. Battery Charge Limit & Health Protection
- Native BIOS charging policies without entering BIOS Setup:
  - **Custom Threshold** (independent `Start` and `Stop` sliders, `50% – 100%`)
  - **100% Once (Travel Charge)** — temporarily charges to 100% and automatically returns to your custom limit once unplugged
  - **ExpressCharge** fast charging

### 6. Keyboard Backlight & Anti-Lap-Throttle Sensor Fix
- Instant keyboard backlight control (`Off` / `Dim` / `Bright`) + battery timeout configuration.
- **Anti-Lap-Throttle Switch** (auto-shown when `HID Sensor Collection V2` / gravity sensor is detected): Disable/re-enable the motion sensor without rebooting to fix Intel DPTF / Dell Lap Mode sudden power throttling when moving the laptop during gaming or heavy load.

### 7. Safe BIOS Switches, Hidden Expert BIOS & Safety Net
- Quick toggles for safe BIOS attributes: Power-on Lid Open, AC Power Recovery, Fn-Lock, Camera, Microphone, Bluetooth.
- **Dual Safety Net**:
  - **Reset App Settings (`config reset`)**: Resets only `config.json` without touching hardware settings.
  - **Restore Pre-Install State (`baseline.json`)**: Snapshots original hardware states and your original `UserGpuPreferences` registry on first launch, and restores thermal, charge threshold, refresh rate, brightness, GPU, sensor, safe BIOS toggles, GPU preferences registry, stock DC CPU (`P0`), and removes the autostart task in one click before uninstalling.
- **Hidden Expert BIOS Management**: Read-only NVRAM telemetry (`TCC Offset`, `ReBAR`, `S0ix`, `CFG Lock`) on verified profiles, plus full 100+ BIOS attribute viewer where dangerous items (`RemoteWipeInternalDrives`, `SecureBoot`, `EmbSataRaid`, `Password*`, etc.) are locked behind an in-panel red warning overlay and explicit CLI `--allow-danger` / HTTP API guard.

### 8. Universal Dell Core + Declarative `models/*.json`
- Runs out-of-the-box on modern Dell laptops via runtime hardware probing (`generic_dell.json` fallback).
- Model-specific quirks and verified NVRAM offsets live purely in [`models/*.json`](models/) — embedded at compile time via `build.rs` and hot-overridable at runtime via `./models/*.json` next to `d-helper.exe`.
- Contributing support for a new Dell model requires **1 JSON file and 0 lines of Rust code** (see [CONTRIBUTING.md](CONTRIBUTING.md)).

---

## 💻 Supported Dell Models

| Model | Dell SKU | Profile | Status | Notes |
| :--- | :---: | :--- | :---: | :--- |
| **Inspiron 16 Plus 7620** (3060 / 3050 / iGPU) | `0B71` / `0B72` | [`0B71_inspiron_16_plus_7620.json`](models/0B71_inspiron_16_plus_7620.json) | ✅ Verified | Full hardware verification (thermal, fans, NVRAM, anti-lap sensor, P4 DC sweetspot) |
| **XPS 15 9520** | `0B19` | [`0B19_xps_15_9520.json`](models/0B19_xps_15_9520.json) | 🧪 Community Template | Generic Dell WMI + ADL-H preset; PRs welcome to mark verified |
| **Inspiron 16 Plus 7630** | `0C06` | [`0C06_inspiron_16_plus_7630.json`](models/0C06_inspiron_16_plus_7630.json) | 🧪 Community Template | Generic Dell WMI + RPL-H preset |
| **Dell G15 5520** | `0B4F` | [`0B4F_g15_5520.json`](models/0B4F_g15_5520.json) | 🧪 Community Template | Standard thermal/battery/display control |
| **All Other Dell Laptops** | Any | [`generic_dell.json`](models/generic_dell.json) | ✅ Generic Fallback | Auto-probes model, dGPU, refresh rates & thermal mask; safely skips unverified NVRAM |

---

## 🚀 Installation & Quick Start

1. Download **`d-helper.exe`** from the [**Releases**](https://github.com/zhaorongyuan/d-helper/releases) page (portable single file, no installer needed).
2. Right-click → **Run as Administrator** (required for Dell ACPI/WMI hardware control and Task Scheduler autostart).
3. D-Helper runs silently in the system tray. Check **Run on Startup** in the footer to create a UAC-free Windows Scheduled Task (configured to run cleanly on both AC and battery power).

### Global Hotkeys
- `Ctrl + Alt + G` — Show / hide main panel
- `Ctrl + Alt + M` — Cycle thermal modes
- `Ctrl + Alt + R` — Toggle Low / High refresh rate
- `Ctrl + Alt + B` — Toggle Custom Charge Limit / 100% Once
- `Fn + T` — Smart Ultra Performance toggle with memory restore & OSD
- `Esc` — Close modal overlay or hide panel

---

## ⌨️ CLI & Local HTTP API

The same `d-helper.exe` binary supports full CLI scripting (`--json` supported) and a local HTTP API (`http://127.0.0.1:17620`):

```powershell
# Hardware & profile diagnostics (sanitized, safe to attach to GitHub PRs/Issues)
d-helper.exe probe

# Full hardware telemetry
d-helper.exe status
d-helper.exe --json status

# Thermal mode: quiet | cool | optimized | ultra
d-helper.exe thermal quiet --with-profile

# Battery charging policy
d-helper.exe charge custom --start 50 --stop 70
d-helper.exe charge full

# Display refresh rate & brightness
d-helper.exe refresh 60
d-helper.exe brightness 50

# GPU dispatch, dGPU/iGPU process inspector & lossless registry preference control
d-helper.exe gpu status | d3 | standard | apps --scope dgpu|igpu|all
d-helper.exe gpu prefs
d-helper.exe gpu pref "C:\Path\To\App.exe" auto|igpu|dgpu
d-helper.exe gpu restore-prefs
d-helper.exe gpu kill-apps | kill-pid <PID>
d-helper.exe sensor status | disable | enable

# Config reset & pre-uninstall baseline restore
d-helper.exe config show | reset
d-helper.exe baseline show | capture | restore

# UAC-free autostart task
d-helper.exe autostart status | install | remove
```

**Local HTTP API (`127.0.0.1:17620`)**:
- `GET`: `/api/probe`, `/api/status`, `/api/status?full=1`, `/api/nvram`, `/api/bios`, `/api/services`, `/api/config`, `/api/baseline`, `/api/gpu/apps?scope=dgpu|igpu|all`, `/api/gpu/prefs`
- `POST`: `/api/thermal`, `/api/charge`, `/api/refresh`, `/api/brightness`, `/api/kbd`, `/api/gpu`, `/api/gpu/pref`, `/api/gpu/restore-prefs`, `/api/sensor`, `/api/bios`, `/api/config/reset`, `/api/baseline/restore`

---

## 🏗️ Architecture

```text
domain (ModelProfile + DeviceCapabilities) ← hal (Probe + WMI + SetupAPI) ← service ← interfaces / ui ← main.rs
```

```text
d-helper/
├── build.rs                # Compile-time auto-embedding of models/*.json
├── models/                 # Declarative per-model JSON profiles (0-code PR extension)
├── docs/screenshots/       # README showcase images
└── src/
    ├── main.rs             # Thin entry point (50 lines)
    ├── domain/             # Pure models: gpu, model_profile, capabilities, config, baseline, i18n, types
    ├── hal/                # OS/Hardware adapters: pnp, gpu_dispatch, services, dell_wmi, wmi_client, power, display, nvram, probe
    ├── service/            # HardwareController facade, gpu_service, baseline_ops, automation, 3-thread UiWorker
    ├── interfaces/         # 19 CLI subcommands + local HTTP JSON API
    └── ui/                 # Software Direct2D GUI: mod, actions, render, tray, osd, views/{main,tuning,auto,extra,modals,gpu_modal}
```

---

## 🛠️ Build from Source

Requires Rust (`stable-x86_64-pc-windows-gnu` or `x86_64-pc-windows-msvc`):

```powershell
cargo test
cargo build --release
# Output: target/release/d-helper.exe
```

> **Tip**: You can test new model profiles without recompiling — drop a JSON file into `./models/` next to `d-helper.exe` and restart to hot-override embedded profiles.

---

## 🤝 Contributing

Want native verified support for your Dell laptop? Run `d-helper.exe probe` and submit a single JSON profile under `models/`. See [CONTRIBUTING.md](CONTRIBUTING.md) for the step-by-step guide.

---

## ⚠️ Disclaimer

- **Independent Open-Source Project**: D-Helper is an independent community project inspired by [seerge/g-helper](https://github.com/seerge/g-helper). It is **not affiliated with, endorsed by, or officially supported by Dell Technologies Inc.** All product names, trademarks, and registered trademarks are property of their respective owners.
- **Hardware & BIOS Risk Notice**: This software directly interacts with Dell ACPI/WMI interfaces, Windows power plans, PnP device states, and optional BIOS attributes. Although dangerous BIOS attributes are protected behind explicit confirmation dialogs and `--allow-danger` guards, modifying thermal limits, power policies, or BIOS settings always carries inherent risk.
- **Use at Your Own Risk**: This software is provided **"AS IS"**, without warranty of any kind, express or implied, in accordance with Sections 15–17 of the GNU General Public License v3.0. In no event shall the authors or contributors be liable for any hardware damage, data loss, overheating, warranty voiding, or system instability arising from the use or misuse of this software. Always back up important data before modifying BIOS settings.

---

## 📄 License

D-Helper is free and open-source software licensed under the **GNU General Public License v3.0 (GPL-3.0)** — see [LICENSE](LICENSE) for the full license text.
