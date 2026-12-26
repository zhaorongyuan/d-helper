# D-Helper (`d-helper.exe`) — Dell 全系通用轻量原生控制中心架构设计 (`v0.2.0`)

> **定位**：参考 [seerge/g-helper](https://github.com/seerge/g-helper) 的极简设计哲学，使用 **纯 Rust + 微软原生 Win32 / COM / Direct2D 软件渲染** 打造的 Dell 全系通用单文件绿色控制中心，全面替代臃肿的官方 Dell Optimizer / MyDell。  
> **核心架构原则**：**通用核心（运行时动态探测 85%） + 声明式机型配置（`models/*.json` + `build.rs` 自动嵌入 + 外部热覆盖 15%）**，社区为新 Dell 机型提交 PR 只需新增 1 个 JSON 文件，零改动核心代码。  
> **核心指标**：单个绿色 `.exe`（约 `1 MB`）、托盘常驻约 `5 ~ 22 MB`、隐藏面板 `0%` CPU、**零第三方内核驱动、零反作弊冲突、100% 不唤醒独立显卡 (`D3 0W`)**。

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
4. **关于「D3 休眠 (0W) / 显卡进程调度中心」的硬件与架构设计（`v0.2.0`）**
   - Inspiron 16 Plus 7620 **配有独立显卡 NVIDIA RTX 3060 Laptop GPU**，采用无硬件 MUX 的 Optimus 架构：实测禁用 PCIe 设备会卸载 `nvlddmkm.sys` 反而增加 **+15~20W** 功耗；保持驱动在线并让驱动送入 **`D3cold (0W)`** 才是真正 0W 省电态；
   - 因此提供完整的 **显卡调度中心**：① **独显/核显运行进程查看**（只读 ToolHelp 模块快照，按 exe 聚合、过滤系统外壳，零唤醒 3060）；② **三态 Windows 显示卡偏好一键切换**（`Auto / iGPU / dGPU`，保真保留原生标志位，首次改前自动快照 `gpu_prefs_backup.json` 支持字节级无损还原）；③ **精准结束单应用 / 全部结束独显**。

---

## 二、低耦合高内聚 5 层单向模块架构（纯 Rust `d-helper` 工程）

严格遵循 **单向依赖**（禁止循环引用、禁止界面/接口层越级调硬件、所有写操作与安全门禁单一收口）：

```text
domain  ←  hal  ←  service  ←  interfaces / ui  ←  main.rs
```

```text
d-helper/
├── build.rs                         # 编译期自动扫描 models/*.json 嵌入单文件 exe
├── Cargo.toml
├── README.md / CONTRIBUTING.md / LICENSE
├── DESIGN.md                        # 本架构与设计方案
├── TEST_LOG.md                      # 实机逐项测试与演进回归记录
├── models/                          # 👈 社区 PR 专属声明式机型配置区（零改核心代码）
│   ├── generic_dell.json            # 通用安全兜底配置
│   ├── 0B71_inspiron_16_plus_7620.json # 7620 实机验证版（覆盖 3060 / 3050 / 集显）
│   ├── 0B19_xps_15_9520.json        # XPS 15 9520 社区模板
│   ├── 0C06_inspiron_16_plus_7630.json # 7630 社区模板
│   └── 0B4F_g15_5520.json           # G15 5520 社区模板
└── src/
    ├── main.rs                      # 极薄入口（50 行）：CLI 解析 → 构造 HardwareController → 分流 CLI / GUI
    ├── domain/                      # Layer 1：纯领域模型（零 Windows API 依赖，可独立单测）
    │   ├── mod.rs
    │   ├── gpu.rs                   # GpuPreference/GpuEngine/GpuAppGroup/GpuPrefsBackup 与保真解析/聚合纯函数
    │   ├── model_profile.rs         # ModelProfile 声明式配置 + SKU/Model/Generic 匹配 + 外部热加载
    │   ├── capabilities.rs          # SystemIdentity / DeviceCapabilities / ProbeReport（动态驱动 UI 自适应）
    │   ├── baseline.rs              # 首次运行基线快照模型（含 UserGpuPreferences 注册表备份）
    │   ├── i18n.rs                  # 零依赖中英双语词典与系统语言探测
    │   ├── types.rs                 # ThermalMode、高危 BIOS 判定表、全部状态/传感器/NVRAM DTO
    │   └── config.rs                # AppConfig 持久化（config.json 全量可自定义配置）
    ├── hal/                         # Layer 2：按 OS 子系统拆分的硬件抽象层（仅依赖 domain + windows）
    │   ├── mod.rs
    │   ├── pnp.rs                   # SetupAPI / CfgMgr32：dGPU 电源态(D0/D3)与启停、重力传感器启停
    │   ├── gpu_dispatch.rs          # dGPU/iGPU 进程只读扫描、组终止、UserGpuPreferences 保真读写与精确还原
    │   ├── services.rs              # Windows SCM 后台服务状态与启停
    │   ├── probe.rs                 # Win32_ComputerSystem / BaseBoard SKU / BIOS 身份探测器
    │   ├── wmi_client.rs            # 通用 COM/WMI 封装（ComGuard、安全属性读写、SAFEARRAY 封装）
    │   ├── dell_wmi.rs              # Dell 专用协议（BFn 32KB、DDV、BIOSAttr 批量查、持久化 BrightnessSession、BIOSEvent）
    │   ├── nvram.rs                 # 按 ModelProfile.nvram_offsets 驱动的只读 UEFI NVRAM 快照（未知机型安全跳过）
    │   ├── power.rs                 # powrprof.dll（Overlay、Profile 甜点档/P0、电池安全 XML 免 UAC 自启）
    │   └── display.rs               # 屏幕刷新率自适应切换（ChangeDisplaySettingsExW）、一键熄屏
    ├── service/                     # Layer 3：通用业务服务层（唯一状态与写操作真源）
    │   ├── mod.rs
    │   ├── controller.rs            # HardwareController 门面（核心状态、散热、电池、BIOS 安全门禁、配置）
    │   ├── gpu_service.rs           # GPU 调度与注册表自动备份/无损还原服务
    │   ├── baseline_ops.rs          # 基线抓拍与卸载前全量还原（含注册表）
    │   ├── automation.rs            # AutomationEngine（AC/DC 电源切换自动联动引擎）
    │   └── worker.rs                # UiWorker 三线程异步引擎（防抖合并持久化亮度 + 异步命令 + 门控遥测）
    ├── interfaces/                  # Layer 4：外部接口层（仅依赖 domain + service）
    │   ├── mod.rs
    │   ├── cli.rs                   # clap 全功能 CLI（含 gpu apps/prefs/pref/restore-prefs + --json）
    │   └── http_api.rs              # 零依赖本地 HTTP/1.1 JSON API（127.0.0.1:17620，含 /api/gpu/*）
    └── ui/                          # Layer 5：纯软件渲染全动态自适应桌面界面层（绝不唤醒独显）
        ├── mod.rs                   # UiApp 窗口生命周期、Per-Monitor V2 DPI、托盘、热键、消息循环
        ├── actions.rs               # UiApp 点击路由、滑块提交、Worker 事件状态机
        ├── render.rs                # Direct2D SOFTWARE + DirectWrite、柔和深浅双主题、Win11 DWM 圆角
        ├── tray.rs                  # 内存矢量托盘图标、动态刷新率/双语右键菜单
        ├── osd.rs                   # 随主题联动的原生透明分层浮层 OSD
        └── views/                   # 按页面/弹窗拆分的高内聚视图目录
            ├── mod.rs               # 顶栏、Tab 导航、底栏编排
            ├── main_tab.rs          # 主控页
            ├── tuning_tab.rs        # 散热与 CPU 调校页
            ├── auto_tab.rs          # 电源自动联动页
            ├── extra_tab.rs         # 设置与高级 BIOS 页
            ├── modals.rs            # 高危 BIOS / 重置配置 / 基线还原 确认浮层
            └── gpu_modal.rs         # 显卡进程与调度中心三页签浮层（独显 / 核显 / 已配置规则）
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
