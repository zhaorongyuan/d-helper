# D-Helper (`d-helper.exe`) — Dell Inspiron 16 Plus 7620 (`0B71`) 原生控制中心设计方案 v2.0

> **定位**：参考 [G-Helper](https://g-helper.com/zh/) 的极简设计哲学，使用 **纯 Rust + 微软原生 Win32 / COM / Direct2D 软件渲染** 打造的单文件绿色控制中心，全面替代 779 MB / +1.79 GB 内存的官方 Dell Optimizer / MyDell。  
> **核心指标**：单个绿色 `.exe`（约 `1.5 ~ 3 MB`）、托盘常驻约 `5 ~ 10 MB`、隐藏面板 `0%` CPU、**零第三方内核驱动、零反作弊冲突、100% 不唤醒 RTX 3060 (`D3 0W`)**。

---

## 一、对用户 4 个关键问题的明确方案

1. **隐藏的高级/危险 BIOS 管理模式（默认隐藏，点击二次红警告）**
   - 主面板与常规设置区绝不出现高危项；
   - 在 `⚙️ 额外设置` 底部放置隐藏折叠入口 **「⚠️ 高级 BIOS 管理（危险）」**，首次进入必须弹出 **红色高危警告确认框**，并且修改 `RemoteWipeInternalDrives`、`SecureBoot`、`WirelessLan`、`EmbSataRaid`、`M2PcieSsd0`、`Password*` 等高危项前再弹二次确认；
   - 自动化测试时严格仅对高危项做**只读枚举验证**，绝不执行写入测试。
2. **渲染方式与多分辨率/高 DPI 完美适配**
   - 采用 **Win32 原生窗口 + Direct2D 强制纯软件渲染 (`D2D1_RENDER_TARGET_TYPE_SOFTWARE`) + DirectWrite 矢量文字**；
   - **绝不创建任何 OpenGL / DX11 硬件 GPU 上下文**，物理杜绝唤醒 NVIDIA RTX 3060；
   - 启用 **`DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2`**，所有坐标、字体、圆角、滑块均按 `GetDpiForWindow(hwnd) / 96.0` 动态等比矢量缩放，窗口弹出位置依据当前显示器工作区 (`SPI_GETWORKAREA` / `MonitorFromPoint`) 自动贴边防裁切，完美适配 `1080p 100%`、`2560×1600 150%`、`4K 200%` 及多显示器环境。
3. **三合一交互模式：托盘 GUI + 命令行 CLI + 本地 HTTP JSON API**
   - **无参数启动**：常驻右下角托盘 + G-Helper 风格紧凑弹出卡片 + `Fn + T` 浮层 OSD + 插拔电自动联动；
   - **命令行 CLI**（同 `.exe` 直接调用，支持 `--json` 输出）：
     - `d-helper.exe status [--json]`
     - `d-helper.exe thermal quiet|cool|optimized|ultra`
     - `d-helper.exe charge custom <start> <stop> | standard | express | primac | adaptive | full`
     - `d-helper.exe refresh 60|165|auto`
     - `d-helper.exe brightness <0-100>`
     - `d-helper.exe kbd off|dim|bright` / `d-helper.exe kbd-timeout ac|batt <5s|10s|...|Never>`
     - `d-helper.exe gpu status|eco|standard|kill-apps`
     - `d-helper.exe sensor status|disable|enable`（一键禁用/启用 `HID Sensor Collection V2` 根治游戏晃动降频）
     - `d-helper.exe power-profile p4|p0|overlay <efficiency|balanced|performance>`
     - `d-helper.exe bios list|get <attr>|set <attr> <val> [--allow-danger]`
     - `d-helper.exe service list|stop <name>|start <name>`
     - `d-helper.exe autostart install|remove|status`（创建高权限登录计划任务，开机静默自启免弹 UAC）
   - **本地 HTTP JSON API（默认绑定 `127.0.0.1:17620`，可在 `config.json` 开关与改端口）**：
     - `GET /api/status` — 一次性返回散热档位、风扇 RPM、7 路温度、电池功率/健康度、显卡电源态、屏幕刷新率/亮度、键盘灯、重力传感器状态；
     - `POST /api/thermal`、`POST /api/charge`、`POST /api/refresh`、`POST /api/brightness`、`POST /api/kbd`、`POST /api/gpu`、`POST /api/sensor`、`POST /api/bios`；
     - 方便外部脚本、快捷方式、StreamDeck 或任意第三方程序无缝联动。
4. **关于「释放独显 / Eco 模式」的硬件澄清**
   - Inspiron 16 Plus 7620 **配有独立显卡 NVIDIA RTX 3060 Laptop GPU**，只是主板未焊硬件独显直连开关（MUX Switch，内屏固定由核显输出）；
   - 因此 **可以完整支持**：① **`Eco`（Win32 `CfgMgr32` 禁用 RTX 3060 彻底零偷电）↔ `Standard`（启用混合自动）**；② **`Optimized`（拔电自动 Eco 或自动清理独显进程，插电恢复）**；③ **「释放独显进程」**（实时显示 `D3 0W / D0 唤醒中`，唤醒时列出并一键结束占用独显的进程）。仅不支持无硬件基础的 `Ultimate` 独显直连。

---

## 二、低耦合高内聚 5 层单向模块架构（纯 Rust `d-helper` 工程）

严格遵循 **单向依赖**（禁止循环引用、禁止界面/接口层越级调硬件、所有写操作与安全门禁单一收口）：

```text
domain  ←  hal  ←  service  ←  interfaces / ui  ←  main.rs
```

```text
d-helper/
├── Cargo.toml
├── DESIGN.md                        # 本架构与设计方案
├── TEST_LOG.md                      # 实机逐项测试与重构回归记录
└── src/
    ├── main.rs                      # 极薄入口（37 行）：CLI 解析 → 构造 HardwareController → 分流 CLI / GUI
    ├── domain/                      # Layer 1：纯领域模型（零 Windows API 依赖，可独立单测）
    │   ├── mod.rs
    │   ├── types.rs                 # ThermalMode、高危 BIOS 判定表、全部状态/传感器/NVRAM DTO
    │   └── config.rs                # AppConfig 持久化（config.json 全量可自定义配置）
    ├── hal/                         # Layer 2：硬件抽象层（仅依赖 domain + windows）
    │   ├── mod.rs
    │   ├── wmi_client.rs            # 通用 COM/WMI 封装（ComGuard、安全属性读写、SAFEARRAY 封装）
    │   ├── dell_wmi.rs              # Dell 专用协议（BFn 32KB、DDV 风扇/温度、BIOSAttr、Brightness、Battery、BIOSEvent）
    │   ├── nvram.rs                 # 只读 UEFI NVRAM 隐藏参数快照（TCC 温度墙、ReBAR、CFG Lock、S0ix）
    │   ├── power.rs                 # powrprof.dll（Overlay 滑块、P4/P0、SUB_PROCESSOR 调校、计划任务免 UAC 自启）
    │   ├── display.rs               # 屏幕刷新率 60/165Hz（ChangeDisplaySettingsExW）、一键熄屏
    │   └── device.rs                # SetupAPI/CfgMgr32（RTX 3060 Eco/Standard、重力传感器、独显进程、服务巡检）
    ├── service/                     # Layer 3：核心业务服务层（唯一状态与写操作真源）
    │   ├── mod.rs
    │   ├── controller.rs            # HardwareController（统一编排硬件读写、无锁 SMM/自启缓存、高危拦截与配置落盘）
    │   ├── automation.rs            # AutomationEngine（AC/DC 电源切换自动联动引擎，与 GUI 完全解耦）
    │   └── worker.rs                # UiWorker 三线程异步引擎（防抖合并持久化亮度线程 + 异步命令线程 + 门控遥测线程）
    ├── interfaces/                  # Layer 4：外部接口层（仅依赖 domain + service）
    │   ├── mod.rs
    │   ├── cli.rs                   # clap 全功能 CLI（16 个子命令 + --json，全部委托 HardwareController）
    │   └── http_api.rs              # 零依赖本地 HTTP/1.1 JSON API（127.0.0.1:17620，全部委托 HardwareController）
    └── ui/                          # Layer 5：纯软件渲染桌面界面层（绝不唤醒 RTX 3060）
        ├── mod.rs                   # UiApp 窗口生命周期、Per-Monitor V2 DPI 适配、快捷键与事件分发
        ├── render.rs                # Direct2D SOFTWARE + DirectWrite 矢量绘制原语与命中测试表
        ├── views.rs                 # 无状态 4 页紧凑视图布局（主控 / CPU 调校 / 额外设置 / 高危 BIOS）
        ├── tray.rs                  # 内存矢量托盘图标、动态提示与右键菜单动作映射
        └── osd.rs                   # 原生透明分层浮层 OSD（Fn+T / 电源切换 / API 操作实时提示）
```

---

## 三、开发与测试验证清单（每项实机实测并记录）

1. **前置核验**：实测 `DDV FanSensorInformation` 在 CPU 负载升温后的真实风扇转速（验证是否为冷机停转 `0 RPM` 而非接口失效）。
2. **开发机编译**：安装 `rustup`（`x86_64-pc-windows-gnu` 自包含工具链），编译纯 Rust 绿色单文件 `d-helper.exe`。
3. **全接口自动化测试（`mydell` 实机，全部测试后还原原值）**：
   - 散热 4 档 (`Quiet / Cool / Optimized / Ultra`) 写→读→还原
   - 双风扇 RPM + 7 路主板温度 + 电池实时功耗/健康度读取
   - 电池充电策略 (`Custom ↔ Express ↔ Custom`) + `CustomChargeStart / Stop` 写→读→还原
   - 键盘背光 (`Disabled / Dim / Bright`) + 电池超时写→读→还原
   - 屏幕刷新率 (`165Hz → 60Hz → 165Hz`) + 屏幕亮度 (`70% → 40% → 70%`) 写→读→还原
   - 电源滑块 Overlay + `P4 / P0` 处理器参数读写还原
   - RTX 3060 状态检测（全程 `D3 0W`）+ `Eco ↔ Standard` 安全验证
   - 重力传感器 (`HID Sensor Collection V2`) 状态读取与禁用/恢复验证
   - 高危 BIOS 属性仅做**只读枚举 + 阻断未授权写入保护测试**
   - 本地 HTTP JSON API (`GET /api/status`, `POST /api/...`) 端到端测试
   - 托盘 GUI 启动、高 DPI 渲染截屏核验、常驻内存占用、RTX 3060 零唤醒核验、物理 `Fn + T` 浮层 OSD 验证
4. **全程记录与归档**：所有开发问题、坑点与测试数据实时写入 `TEST_LOG.md` 并同步归档到 `mydell` 的 `D:\mydell_tuning_log_20261222\`。
