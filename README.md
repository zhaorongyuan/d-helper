# D-Helper (`v0.1.0`)

> **Lightweight, zero-driver, native Rust hardware control center for Dell laptops**, inspired by [seerge/g-helper](https://github.com/seerge/g-helper).  
> **Dell 全系轻量零驱动原生 Rust 控制中心**（灵感源自 [G-Helper](https://github.com/seerge/g-helper)），单文件绿色版约 **1 MB**，全面替代臃肿的官方 Dell Optimizer / MyDell。

---

## ✨ Why D-Helper? / 为什么选择 D-Helper？

- **Universal Dell Core + Model Profiles / 通用核心 + 声明式机型扩展**：
  - 核心硬件能力（散热档位、风扇转速、电池充电限制、屏幕刷新率、亮度、键盘背光、独显 Eco/Standard、BIOS 属性）全部通过 **Dell 标准 ACPI/WMI + Windows 原生接口**运行时自动探测；
  - 无论是 **RTX 3050 / 3060 / 4060 / AMD RX 独显本**，还是 **纯核显（无独显）轻薄本**、**60Hz / 120Hz / 144Hz / 165Hz / 240Hz** 屏幕，界面均自动适配并动态隐藏不存在的硬件模块；
  - 机型专属差异收敛在 [`models/*.json`](models/) 声明式配置文件中，社区贡献新机型 PR **只需新增 1 个 JSON 文件，无需改动任何 Rust 核心代码**（详见 [CONTRIBUTING.md](CONTRIBUTING.md)）。
- **Zero Drivers & Zero dGPU Wake-Up / 零内核驱动 & 绝不唤醒独显**：
  - 不安装任何第三方驱动、零反作弊冲突；
  - 强制纯 CPU `Direct2D SOFTWARE` 渲染 + Win11 原生 DWM 圆角投影，面板常驻展开时独立显卡稳定保持 **`D3 (0W)` 休眠**。
- **Silky Zero-Block Async UI / 零阻塞丝滑交互**：
  - 三线程异步架构（持久化 WMI 长连接合并去重亮度线程 + 异步命令线程 + 可见性门控后台遥测线程），UI 主线程 **0 ms 硬件 I/O**，高刷屏拖动亮度与切页丝滑跟手。
- **Dark / Light / System Theme & Bilingual UI / 深浅双色与中英双语**：
  - 实时热切换 `跟随系统 / 深色 / 浅色` 主题与 `自动 / 简体中文 / English` 语言，支持单实例防多开唤起与 `Esc` 快捷关闭。
- **Full Safety Net / 安全防误改双保险**：
  - **恢复软件默认配置**：仅重置本软件 `config.json`，不动任何硬件设置；
  - **一键还原初始状态（卸载前用）**：首次启动自动抓拍 `baseline.json`，卸载前一键还原散热、充电阈值、刷新率、亮度、独显、重力传感器、安全 BIOS 开关、拔电 CPU(P0) 并移除自启计划任务；
  - **隐藏高危 BIOS 管理**：高危项（`RemoteWipeInternalDrives` / `SecureBoot` / `EmbSataRaid` / `Password*` 等）默认隐藏，进入需内嵌红框二次确认，命令行/API 写入强制校验 `--allow-danger`。

---

## 💻 Supported Dell Models / 机型支持矩阵

> 绝大多数现代 Dell 笔记本（Inspiron / XPS / Vostro / Latitude / Precision / G15 / G16）无需配置文件即可通过通用引擎直接运行；以下为已内置的机型配置文件：

| Model / 机型 | Motherboard SKU | Profile File | Status | Notes |
| --- | :---: | --- | :---: | --- |
| **Inspiron 16 Plus 7620** (3060 / 3050 / iGPU) | `0B71` / `0B72` | `models/0B71_inspiron_16_plus_7620.json` | ✅ Verified | 全功能真机验证（含 NVRAM 只读参数、防晃动降频、P4 拔电甜点档） |
| **XPS 15 9520** | `0B19` | `models/0B19_xps_15_9520.json` | 🧪 Community Template | 基于通用 Dell WMI + ADL-H 预设，欢迎实机 PR 标记 verified |
| **Inspiron 16 Plus 7630** | `0C06` | `models/0C06_inspiron_16_plus_7630.json` | 🧪 Community Template | 基于通用 Dell WMI + RPL-H 预设 |
| **Dell G15 5520** | `0B4F` | `models/0B4F_g15_5520.json` | 🧪 Community Template | 标准散热/电池/显示控制，预留 G-Mode 标识 |
| **All Other Dell Laptops** | Any | `models/generic_dell.json` | ✅ Generic Fallback | 自动探测型号/独显/刷新率/散热掩码，安全跳过未知 NVRAM 偏移 |

---

## 🎯 Core Features / 核心功能一览

- **散热与性能（BIOS 原生档位）**：自动按主板掩码呈现 `静音 / 冷却 / 优化 / 极速`，每档独立自定义 Windows 电源滑块与 CPU 睿频 / 大小核调度 / EPP / 频限。
- **Smart `Fn + T` 记忆回切**：按一次 `Fn + T` 进入超高性能（极速），再按一次自动恢复此前所在的静音/冷却/优化模式，附带无焦点浮层 OSD。
- **独立「电源自动」配置页**：分别可视化配置 **拔电时 (DC)** 与 **插电时 (AC)** 触发动作（散热 / 刷新率 / 独显 / CPU 预设 / 键盘背光超时 / 自动亮度），每项均支持显式设为 **「保持不变」** 并支持一键试运行。
- **电池充电护电**：自定义启停阈值（`50%~100%`）、出差「临时满充 100%」（拔电自动恢复护电）、ExpressCharge 快充。
- **独立显卡模式（有独显时自动显示）**：`Eco` 纯核显（免重启禁用独显）/ `Standard` 混合 / `自动优化` + 一键释放唤醒独显的用户进程。
- **防晃动降频开关（检测到重力传感器时自动显示）**：免重启禁用/恢复 `HID Sensor Collection V2`，根治游戏时轻微晃动触发 Intel DPTF Lap Mode 掉功耗的问题。
- **免 UAC 开机自启**：基于标准 Windows Task Scheduler XML（兼容电池下开机启动、无 72 小时自动终止限制）。

---

## 🏗️ Architecture / 通用核心 + 声明式机型配置架构

```text
domain (ModelProfile + DeviceCapabilities)  ←  hal (Probe + WMI + SetupAPI)  ←  service  ←  interfaces / ui  ←  main.rs
```

```text
d-helper/
├── build.rs                      # 编译期自动扫描 models/*.json 嵌入单文件 exe
├── models/                       # 👈 机型专属配置区（社区 PR 只需新增 1 个 JSON）
│   ├── generic_dell.json
│   ├── 0B71_inspiron_16_plus_7620.json
│   ├── 0B19_xps_15_9520.json
│   ├── 0C06_inspiron_16_plus_7630.json
│   └── 0B4F_g15_5520.json
└── src/
    ├── main.rs                   # 极薄入口（37 行）
    ├── domain/                   # 通用领域模型、ModelProfile 匹配引擎、DeviceCapabilities、双语词典、基线模型
    ├── hal/                      # 通用硬件抽象层（probe、WMI/BFn/DDV、持久化 BrightnessSession、通用 dGPU/Sensor、NVRAM）
    ├── service/                  # HardwareController 单一真源、AC/DC 自动化引擎、三线程异步 UiWorker
    ├── interfaces/               # 全量 CLI（19 条子命令含 probe）与本地 HTTP JSON API (:17620)
    └── ui/                       # 自适应纯软件 Direct2D GUI、深浅双主题、Win11 DWM 圆角、单实例托盘与 OSD
```

---

## 🚀 Usage / 使用说明

### 1. 托盘桌面版（推荐）
直接以管理员身份双击运行 `d-helper.exe`（默认常驻右下角托盘，支持 `Ctrl+Alt+G` 随时呼出面板，`Ctrl+Alt+M` 循环散热，`Ctrl+Alt+R` 切高低刷新率，`Ctrl+Alt+B` 切护电/临时满充，`Esc` 关闭浮层或收起面板）。

### 2. 命令行 CLI（同 `.exe` 直接调用，支持 `--json`）

```powershell
# 查看本机型号、SKU、匹配配置与硬件能力诊断（提 PR / Issue 必用）
d-helper.exe probe

# 查看全量硬件状态（支持 --json）
d-helper.exe status
d-helper.exe --json status

# 散热模式: quiet | cool | optimized | ultra
d-helper.exe thermal quiet --with-profile

# 电池充放电策略
d-helper.exe charge custom --start 50 --stop 70
d-helper.exe charge full

# 显示刷新率与亮度
d-helper.exe refresh 60
d-helper.exe brightness 50

# 独立显卡与重力传感器
d-helper.exe gpu status | eco | standard | apps | kill-apps
d-helper.exe sensor status | disable | enable

# 卸载前基线还原 & 仅重置软件配置
d-helper.exe baseline show | capture | restore
d-helper.exe config show | reset

# 免 UAC 登录自启（插电与电池开机均生效）
d-helper.exe autostart status | install | remove
```

### 3. 本地 HTTP JSON API（默认 `http://127.0.0.1:17620`）

- **GET**：`/api/probe` · `/api/status` · `/api/status?full=1` · `/api/nvram` · `/api/bios` · `/api/services` · `/api/config` · `/api/baseline`
- **POST**：`/api/thermal` · `/api/charge` · `/api/refresh` · `/api/brightness` · `/api/kbd` · `/api/gpu` · `/api/sensor` · `/api/bios` · `/api/config/reset` · `/api/baseline/restore`

---

## 🛠️ Build from Source / 从源码编译

Requires Rust (`stable-x86_64-pc-windows-gnu` or `x86_64-pc-windows-msvc`):

```powershell
cargo test
cargo build --release
# Output: target/release/d-helper.exe
```

> **提示**：你也可以无需重新编译，直接在 `d-helper.exe` 同目录新建 `models/<your_model>.json`，启动时会自动热加载覆盖内置配置，测试通过后再提交 PR！

## 🤝 Contributing / 贡献新机型

请阅读 [CONTRIBUTING.md](CONTRIBUTING.md)——只需运行 `d-helper.exe probe` 并在 `models/` 目录提交 1 个 JSON 文件即可让你的 Dell 机型获得原生深度适配！

## ⚠️ Disclaimer & License

本项目直接调用 Dell 官方 ACPI/WMI 与 Windows 原生电源/设备接口，高危 BIOS 项默认受强门禁保护。请确认知晓风险后再使用 `--allow-danger`。  
Licensed under the **MIT License** — see [LICENSE](LICENSE).
