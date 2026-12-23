# D-Helper

> Lightweight, zero-driver, native Rust hardware control center for Dell laptops (tested on **Dell Inspiron 16 Plus 7620 / 0B71**), inspired by [seerge/g-helper](https://github.com/seerge/g-helper).  
> 面向 Dell 笔记本的轻量、零驱动原生 Rust 控制中心（实机验证于 **Dell Inspiron 16 Plus 7620**），灵感源自 [G-Helper](https://github.com/seerge/g-helper)，单文件绿色版不到 **1 MB**，全面替代臃肿的 Dell Optimizer / MyDell。

---

## ✨ Highlights / 核心特性

- **Single Portable Executable (~950 KB) / 单文件绿色版**：零运行库依赖、零第三方内核驱动、零反作弊冲突。
- **100% Zero dGPU Wake-Up / 绝不唤醒独显**：强制纯 CPU `Direct2D SOFTWARE` 渲染 + Win11 原生 DWM 圆角，常驻展开全程保持 **RTX 3060 `D3 (0W)`**。
- **Silky Zero-Block UI / 零阻塞丝滑交互**：三线程异步引擎（持久化 WMI 长连接合并去重亮度线程 + 异步命令线程 + 可见性门控后台遥测线程），UI 主线程 **0 ms 硬件 I/O**，高刷屏幕拖动丝滑跟手。
- **Dark / Light / System Theme & Bilingual UI / 深浅双色与中英双语**：支持跟随 Windows 主题、深色、浅色实时热切换，支持中文 / English / 自动实时切换。
- **Native Dell BIOS Controls / 原生硬件控制**：
  - 4 档 BIOS 原生散热模式（静音 / 冷却 / 优化 / 极速），独立自定义 Windows 电源滑块与 `i7-12700H` 大小核睿频 / EPP / 频限调校；
  - **Smart `Fn + T` 记忆回切**：按一次 `Fn + T` 进入超高性能（极速），再按一次自动恢复此前所在的静音/冷却/优化模式（弥补 Dell BIOS 默认只切回优化的不足），附带无焦点浮层 OSD；
  - **可视化 AC / DC 电源自动化页**：分别配置插电与拔电触发动作（散热 / 刷新率 / 独显 / CPU 预设 / 键盘背光超时 / 亮度），每一项均可显式设为 **「保持不变」**，支持一键试运行；
  - **电池充放电护电**：自定义启停阈值（`50%~100%`）、出差「临时满充 100%」（拔电自动恢复护电）、ExpressCharge 快充；
  - **7620 防晃动降频一键开关**：免重启禁/启 `HID Sensor Collection V2`，彻底根治游戏时轻微晃动触发 Intel DPTF Lap Mode 掉至 10W 的问题；
  - **RTX 3060 显卡模式**：`Eco` 纯核显 / `Standard` 混合 / `自动优化` + 一键释放唤醒独显的用户进程；
  - **安全防误改双保险**：
    - **恢复软件默认配置**：仅重置 `config.json`，不触动硬件；
    - **一键还原初始状态（卸载前用）**：首次运行自动抓拍 `baseline.json`，卸载前一键将散热、充电、刷新率、亮度、独显、重力传感器、安全 BIOS 项与 CPU 恢复至修改前原始状态并移除自启计划任务；
    - **隐藏高危 BIOS 管理**：高危项（`RemoteWipeInternalDrives` / `SecureBoot` / `EmbSataRaid` / `Password*` 等）默认隐藏，进入需内嵌红框二次确认，写入强校验 `--allow-danger`。
- **3-in-1 Interface / 三合一形态**：托盘紧凑 GUI（单实例防多开） + 全量命令行 CLI（支持 `--json`） + 本地 HTTP JSON API (`127.0.0.1:17620`)。

---

## 🏗️ Architecture / 5 层单向低耦合架构

```text
domain  ←  hal  ←  service  ←  interfaces / ui  ←  main.rs
```

| Layer | Modules | Responsibility |
| --- | --- | --- |
| **Domain** | `domain/{types, config, baseline, i18n}` | Pure data models, config & baseline persistence, bilingual dictionary (zero Win32 coupling) |
| **HAL** | `hal/{wmi_client, dell_wmi, nvram, power, display, device}` | COM/WMI `BFn` & `DDV` & `BIOSAttributes`, persistent `BrightnessSession`, UEFI NVRAM, `powrprof`, `SetupAPI/CfgMgr32` |
| **Service** | `service/{controller, automation, worker}` | Single-source `HardwareController`, lock-free SMM/autostart cache, Smart `Fn+T` memory, AC/DC engine, 3-thread async `UiWorker` |
| **Interfaces** | `interfaces/{cli, http_api}` | Thin `clap` CLI (18 commands) & zero-dep localhost HTTP/1.1 JSON router |
| **UI** | `ui/{mod, render, views, tray, osd}` | Pure software Direct2D + DirectWrite, Win11 DWM rounded corners, Dark/Light palettes, single-instance guard |

---

## 🚀 Usage / 快速上手

Double-click `d-helper.exe` (Run as Administrator for full BIOS/WMI/SetupAPI access) to launch the tray UI, or use the built-in CLI:

```powershell
# Launch tray GUI & open panel
d-helper.exe gui --show

# Full hardware status (JSON supported on all commands)
d-helper.exe status
d-helper.exe --json status

# Thermal modes: quiet | cool | optimized | ultra
d-helper.exe thermal quiet --with-profile

# Battery charge limits & one-time full charge
d-helper.exe charge custom --start 50 --stop 70
d-helper.exe charge full

# Display refresh rate & brightness
d-helper.exe refresh 60
d-helper.exe brightness 50

# GPU & Anti-Lap Motion Sensor
d-helper.exe gpu eco        # eco | standard | apps | kill-apps
d-helper.exe sensor disable # disable | enable | status

# Pre-uninstall baseline snapshot & software config reset
d-helper.exe baseline show
d-helper.exe baseline restore
d-helper.exe config reset

# UAC-free Task Scheduler autostart
d-helper.exe autostart install
```

### Local HTTP JSON API (`http://127.0.0.1:17620`)

- `GET /api/status` (fast cached) · `GET /api/status?full=1` (live SMM sync) · `GET /api/nvram` · `GET /api/bios` · `GET /api/services` · `GET /api/config` · `GET /api/baseline`
- `POST /api/thermal` · `POST /api/charge` · `POST /api/refresh` · `POST /api/brightness` · `POST /api/kbd` · `POST /api/gpu` · `POST /api/sensor` · `POST /api/bios` · `POST /api/config/reset` · `POST /api/baseline/restore`

---

## 🛠️ Build from Source / 从源码编译

Requires Rust (`stable-x86_64-pc-windows-gnu` or `msvc`):

```powershell
cargo test
cargo build --release
# Output: target/release/d-helper.exe
```

## ⚠️ Disclaimer / 免责声明

This project communicates directly with Dell ACPI WMI (`BFn`, `DDV`, `root\dcim\sysman\biosattributes`) and Windows power/device APIs. High-risk BIOS attributes are blocked by default; use `--allow-danger` only if you fully understand the consequences.

## 📄 License

MIT License — see [LICENSE](LICENSE).
