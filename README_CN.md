<div align="center">

# D-Helper

**Dell 全系轻量、零驱动、原生 Rust 硬件控制中心**  
*灵感源自 [seerge/g-helper](https://github.com/seerge/g-helper) — 仅约 1 MB 的单文件绿色版，全面替代臃肿的 Dell Optimizer / MyDell*

[![Release](https://img.shields.io/github/v/release/zhaorongyuan/d-helper?style=flat-square&color=06B48A)](https://github.com/zhaorongyuan/d-helper/releases)
[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-blue.svg?style=flat-square)](LICENSE)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%2F11%20x64-0078D6?style=flat-square)](#安装与快速上手)
[![Built with Rust](https://img.shields.io/badge/Built%20with-Rust-DEA584?style=flat-square)](#从源码编译)

**[English](README.md)** | **简体中文**

</div>

---

## 📸 界面演示

<table>
  <tr>
    <td align="center" width="50%">
      <img src="docs/screenshots/main-light-zh.png" alt="D-Helper 主控面板（浅色中文）" width="360"/><br/>
      <sub><b>主控面板（浅色 · 简体中文）</b><br/>自动识别机型/温控/风扇转速 · RTX 3060 稳居 D3(0W) 休眠 · 60/165Hz 与电池护电</sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/screenshots/main-light-en.png" alt="D-Helper 主控面板（浅色英文）" width="360"/><br/>
      <sub><b>中英双语即时切换（English UI）</b><br/>无须重启秒切语言与深浅色主题，支持 Eco 纯核显免重启切换</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="docs/screenshots/auto-dark-zh.png" alt="D-Helper 电源自动规则（深色模式）" width="360"/><br/>
      <sub><b>电源自动联动页（深色模式）</b><br/>独立可视化配置拔电(DC)与插电(AC)规则，每项支持「保持不变」与一键试运行</sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/screenshots/settings-dark-zh.png" alt="D-Helper 设置与隐私开关（深色模式）" width="360"/><br/>
      <sub><b>系统设置、安全 BIOS 开关与 NVRAM 遥测</b><br/>深浅主题 · Smart Fn+T · 开盖开机/摄像头隐私开关 · 后台服务巡检 · 隐藏高危管理</sub>
    </td>
  </tr>
  <tr>
    <td align="center" colspan="2">
      <img src="docs/screenshots/restore-modal-dark-zh.png" alt="卸载前一键还原初始状态" width="360"/><br/>
      <sub><b>卸载前安全兜底 — 一键还原初始状态</b><br/>首次启动自动抓拍原始硬件快照，卸载前一键完整恢复所有改动并移除自启任务</sub>
    </td>
  </tr>
</table>

---

## ✨ 为什么选择 D-Helper？

| 对比项 | 官方 Dell Optimizer / MyDell | **D-Helper** |
| :--- | :---: | :---: |
| **安装包 / 成品体积** | 约 779 MB（多服务全家桶） | **约 1.13 MB**（单文件绿色 `.exe`） |
| **后台常驻内存占用** | ~300 MB – 1,790 MB | **约 5 MB（托盘）/ 约 20 MB（展开面板）** |
| **额外内核驱动** | 依赖多个常驻后台服务 | **零驱动**（纯 Dell 标准 ACPI/WMI + Win32 原生接口） |
| **独显唤醒情况** | 打开界面常唤醒独显增加功耗 | **绝不唤醒**（纯 CPU Direct2D 软件渲染，全程 **`D3 0W`**） |
| **界面流畅度** | Electron / .NET 偶发掉帧卡顿 | **三线程零阻塞异步引擎**（亮度高频拖动平均 **3.9 ms**） |
| **自动化集成** | 无 | **19 条 CLI 命令 + 本地 `127.0.0.1:17620` HTTP JSON API** |

---

## 🎯 核心功能介绍

### 1. 原生 BIOS 散热档位与智能 `Fn + T` 记忆回切
- 通过 Dell 原生 ACPI/WMI `BFn(17, 19)` 接口切换 **静音 (Quiet) / 冷却 (Cool) / 优化 (Optimized) / 极速 (Ultra)**，自动按主板能力掩码展示支持档位。
- 每档支持独立自定义 **Windows 电源滑块** 与 **CPU 调度参数**（睿频策略、大小核频率上限、EPP、混合核心调度）。
- **Smart `Fn + T` 智能记忆**：按一次 `Fn + T` 切入极速超高性能，再按一次自动恢复此前所处的静音/冷却/优化模式，附带无焦点抢占浮层 OSD。

### 2. 独立「电源自动」配置页（DC / AC 场景联动）
- 分别可视化配置 **拔电时 (DC 省电规则)** 与 **插电时 (AC 性能规则)**：
  - 散热性能模式 / 屏幕刷新率（低刷 / 高刷）/ 独立显卡策略 / CPU 功耗预设（如 12 代 P4 拔电甜点档）/ 键盘背光超时 / 自动亮度调节。
- 每一项均支持显式选择 **「保持不变」**（绝不乱改你不想动的设置），并提供 **「立即试运行当前规则」** 按钮随时预览效果。

### 3. 显卡进程与调度中心 & 真 `D3 (0W)` 休眠（RTX / AMD RX / 纯核显自适应）
- 自动识别 NVIDIA (`VEN_10DE`) 与 AMD Radeon (`VEN_1002`) 独显并动态展示简称（如 `RTX 3050` / `RTX 3060` / `RTX 4060`）。
- **纯核显轻薄本** 自动隐藏独立显卡控制卡片，抬头清晰显示 `iGPU Only`。
- **针对 Dell Optimus 实测优化（`v0.1.3+`）**：由于戴尔 Optimus 机型没有物理断电 EC 开关，直接在设备管理器禁用独显会卸载 `nvlddmkm.sys` 导致独显失去电源管理反而多耗 **+15~20W**（7620 实测禁用 `31.28W` vs `D3 休眠 10.33W`）。D-Helper 的 **「D3 休眠 (0W)」** 与 **「自动优化」** 会确保驱动在线以进入真正的 **`D3cold (0W)`** 深度休眠。
- **「显卡进程与调度中心」弹窗（`v0.2.0+`）**：点击主面板 **`显卡调度`** 或顶栏显卡状态即可打开，全程零唤醒独显：
  - **独显运行 / 核显运行**：只读扫描正在使用独显或核显的用户应用（按 exe 自动聚合多进程、过滤 Windows 桌面外壳进程），支持精准单应用结束与一键三态偏好切换（**自动 ↔ 核显 ↔ 独显**，重启对应软件生效）。
  - **已配置规则 + 原始注册表无损还原**：完整读取 Windows 官方 `HKCU\Software\Microsoft\DirectX\UserGpuPreferences`（兼容传统 `.exe` 与微软商店 UWP 应用），保真保留 `AutoHDR` 等原生字段；首次修改前自动备份原始注册表（`gpu_prefs_backup.json`），支持**随时一键字节级精确还原**。
- 强制使用 `Direct2D SOFTWARE` 纯软件渲染 + Win11 原生 DWM 圆角与投影，打开面板或扫描核显进程时独显稳居 **`D3 (0W)` 深度休眠**。

### 4. 屏幕刷新率自适应 & 丝滑亮度调节
- 自动探测面板支持的刷新率集合（`60 / 120 / 144 / 165 / 240 Hz`），并在 60Hz 单刷新率屏幕上自动隐藏刷新率切换行。
- 独立线程维护持久化 WMI `BrightnessSession` 并做高频事件合并，彻底根治拖动亮度滑块卡顿掉帧问题。

### 5. 电池充放电护电
- 无需重启进 BIOS，即时写入主板充电策略：
  - **自定义护电**：独立调节开始/停止充电阈值（`50% ~ 100%`）；
  - **临时满充 100%（出差模式）**：临时充至 100%，拔电后自动恢复护电策略；
  - **ExpressCharge 快充**。

### 6. 键盘背光 & 防晃动降频开关
- 实时切换键盘背光（`关` / `暗` / `亮`）与电池下背光超时时间。
- **防晃动降频开关**（检测到重力传感器 `HID Sensor Collection V2` 时自动出现）：免重启禁用/恢复机身姿态传感器，根治打游戏或高负载时轻微晃动机身触发 Intel DPTF Lap Mode 掉功耗卡顿的顽疾。

### 7. 双重安全防误改兜底 & 隐藏高危 BIOS 管理
- **安全 BIOS 快捷开关**：开盖开机、通电开机、Fn 键锁定、摄像头/麦克风/蓝牙硬件隐私开关。
- **配置重置 vs 卸载前一键还原**：
  - **恢复软件默认配置**：仅重置本软件 `config.json`，不触碰硬件状态；
  - **一键还原初始状态（卸载前用）**：首次运行自动记录 `baseline.json` 与原始显卡偏好注册表，卸载前一键还原散热、充电限制、刷新率、亮度、独显、重力传感器、安全 BIOS 开关、`UserGpuPreferences` 显卡注册表、出厂 DC CPU 策略 (`P0`) 并清除开机自启任务。
- **隐藏高危 BIOS 管理**：已验证机型支持只读展示主板 NVRAM 底层参数（`TCC 温度墙`、`ReBAR`、`S0ix`、`CFG Lock`）；100+ 项全量 BIOS 属性管理默认隐藏，进入强制弹出面板内嵌红框警告确认，命令行/API 写入高危项必须显式携带 `--allow-danger`。

### 8. 通用内核 + `models/*.json` 零代码扩展架构
- 绝大多数现代 Dell 笔记本（Inspiron / XPS / Vostro / Latitude / Precision / G15 / G16）均可通过 `generic_dell.json` 兜底直接运行。
- 机型专属特性与 NVRAM 偏移全部收敛在 [`models/*.json`](models/)，编译期由 `build.rs` 自动打包进单文件 exe，运行期也支持同目录 `./models/*.json` 热加载覆盖。
- 社区为新机型贡献适配 **只需提交 1 个 JSON 文件，无需改动任何 Rust 核心代码**（详见 [CONTRIBUTING.md](CONTRIBUTING.md)）。

---

## 💻 Dell 机型支持矩阵

| 机型 | 主板 SKU | 配置文件 | 验证状态 | 说明 |
| :--- | :---: | :--- | :---: | :--- |
| **Inspiron 16 Plus 7620**（3060 / 3050 / 纯核显） | `0B71` / `0B72` | [`0B71_inspiron_16_plus_7620.json`](models/0B71_inspiron_16_plus_7620.json) | ✅ 已实机验证 | 全功能真机验证（散热/风扇/NVRAM/防晃动降频/P4 甜点档） |
| **XPS 15 9520** | `0B19` | [`0B19_xps_15_9520.json`](models/0B19_xps_15_9520.json) | 🧪 社区模板 | 通用 Dell WMI + ADL-H 预设，欢迎实机 PR 标记 verified |
| **Inspiron 16 Plus 7630** | `0C06` | [`0C06_inspiron_16_plus_7630.json`](models/0C06_inspiron_16_plus_7630.json) | 🧪 社区模板 | 通用 Dell WMI + RPL-H 预设 |
| **Dell G15 5520** | `0B4F` | [`0B4F_g15_5520.json`](models/0B4F_g15_5520.json) | 🧪 社区模板 | 标准散热/电池/显示控制 |
| **其余所有 Dell 笔记本** | 任意 | [`generic_dell.json`](models/generic_dell.json) | ✅ 通用兜底 | 运行时自动探测型号/独显/刷新率/散热掩码，自动跳过未知 NVRAM 偏移 |

---

## 🚀 安装与快速上手

1. 前往 [**Releases 页面**](https://github.com/zhaorongyuan/d-helper/releases) 下载单文件绿色版 **`d-helper.exe`**（免安装）。
2. 右键选择 **以管理员身份运行**（调用 Dell ACPI/WMI 接口与配置免 UAC 自启所需）。
3. 程序默认常驻系统托盘，可在面板底部勾选 **「开机自启(免UAC)」**（基于 Windows 计划任务 XML，插电与电池开机均正常自启）。

### 全局快捷键
- `Ctrl + Alt + G`：呼出 / 收起主面板
- `Ctrl + Alt + M`：循环切换散热模式
- `Ctrl + Alt + R`：一键切换低 / 高刷新率
- `Ctrl + Alt + B`：一键切换自定义护电 / 临时满充 100%
- `Fn + T`：智能记忆切换极速超高性能（带浮层 OSD）
- `Esc`：关闭确认浮层或快速收起面板

---

## ⌨️ 命令行 CLI 与本地 HTTP API

同一个 `d-helper.exe` 可直接用于脚本自动化（支持 `--json`）并内建本地 HTTP API（`http://127.0.0.1:17620`）：

```powershell
# 查看本机型号、SKU、匹配配置与硬件能力（提 PR / Issue 必用，不含序列号隐私）
d-helper.exe probe

# 查看全量硬件状态
d-helper.exe status
d-helper.exe --json status

# 散热模式: quiet | cool | optimized | ultra
d-helper.exe thermal quiet --with-profile

# 电池充电限制
d-helper.exe charge custom --start 50 --stop 70
d-helper.exe charge full

# 显示刷新率与亮度
d-helper.exe refresh 60
d-helper.exe brightness 50

# 显卡状态、独显/核显进程扫描、三态偏好切换与注册表无损还原
d-helper.exe gpu status | d3 | standard | apps --scope dgpu|igpu|all
d-helper.exe gpu prefs
d-helper.exe gpu pref "C:\Path\To\App.exe" auto|igpu|dgpu
d-helper.exe gpu restore-prefs
d-helper.exe gpu kill-apps | kill-pid <PID>
d-helper.exe sensor status | disable | enable

# 重置软件配置 & 卸载前还原初始状态
d-helper.exe config show | reset
d-helper.exe baseline show | capture | restore

# 免 UAC 登录自启
d-helper.exe autostart status | install | remove
```

**本地 HTTP JSON API（`127.0.0.1:17620`）**：
- `GET`：`/api/probe` · `/api/status` · `/api/status?full=1` · `/api/nvram` · `/api/bios` · `/api/services` · `/api/config` · `/api/baseline` · `/api/gpu/apps?scope=dgpu|igpu|all` · `/api/gpu/prefs`
- `POST`：`/api/thermal` · `/api/charge` · `/api/refresh` · `/api/brightness` · `/api/kbd` · `/api/gpu` · `/api/gpu/pref` · `/api/gpu/restore-prefs` · `/api/sensor` · `/api/bios` · `/api/config/reset` · `/api/baseline/restore`

---

## 🛠️ 从源码编译

需要 Rust 环境（`stable-x86_64-pc-windows-gnu` 或 `x86_64-pc-windows-msvc`）：

```powershell
cargo test
cargo build --release
# 产物位置: target/release/d-helper.exe
```

> **零编译调试技巧**：只需在 `d-helper.exe` 同目录新建 `models/<你的机型>.json`，重启软件即可热加载覆盖内置配置，验证无误后直接提交 PR！

---

## 🤝 贡献新机型

想让你的 Dell 笔记本获得官方级深度适配？运行 `d-helper.exe probe` 并在 `models/` 目录提交 1 个 JSON 配置文件即可，详见 [CONTRIBUTING.md](CONTRIBUTING.md)。

---

## ⚠️ 免责声明 (Disclaimer)

- **独立开源项目声明**：D-Helper 是受 [seerge/g-helper](https://github.com/seerge/g-helper) 启发开发的独立社区开源工具，**与戴尔科技集团（Dell Technologies Inc.）无任何关联、隶属、授权或官方支持关系**。文中提及的所有品牌、商标与型号名称均归其各自所有者所有。
- **硬件与 BIOS 操作风险提示**：本软件会直接调用 Dell ACPI/WMI 接口、Windows 电源策略、PnP 设备启停以及可选的 BIOS 属性设置。尽管程序已对高危 BIOS 项实施了默认隐藏、红框二次确认与 `--allow-danger` 强门禁保护，但修改散热策略、功耗限制或 BIOS 参数本身仍存在固有风险。
- **风险自担原则**：依据 GNU 通用公共许可证第 3 版（GPL-3.0）第 15–17 条，本软件按 **“现状（AS IS）”** 提供，不附带任何明示或暗示的担保（包括但不限于适销性及特定用途适用性担保）。在任何情况下，作者及贡献者均不对因使用或误用本软件而导致的硬件损坏、过热、数据丢失、系统异常或失去厂商保修承担任何法律或经济责任。修改高级 BIOS 项前请务必备份重要数据。

---

## 📄 开源协议

本项目采用 **GNU General Public License v3.0 (GPL-3.0)** 开源协议，完整条款请参阅 [LICENSE](LICENSE)。
