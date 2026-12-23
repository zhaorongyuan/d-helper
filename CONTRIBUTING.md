# Contributing to D-Helper / 为 D-Helper 贡献新机型

感谢你参与 D-Helper！本项目的核心架构已经把 **通用 Dell 硬件逻辑** 与 **机型专属配置** 彻底解耦。为你的 Dell 笔记本添加原生支持 **不需要修改任何 Rust 核心代码**，只需 3 步提交 1 个 JSON 文件！

---

## 🚀 3 分钟提交新机型适配 PR

### 第 1 步：采集本机脱敏诊断报告

在目标 Dell 笔记本上以管理员身份运行：

```powershell
d-helper.exe probe
```

你会得到一份不含任何序列号/隐私信息的 JSON 报告，重点关注这几个字段：
- `identity.model`（例如 `"XPS 15 9530"`）
- `identity.baseboard_sku`（Dell 主板 4 位十六进制 SKU，例如 `"0B71"`）
- `thermal_supported_mask`（如 `15` = `0x0F` 表示支持全部 4 档）
- `dgpu_present` / `dgpu_name`（独立显卡自动识别，**无需写进机型 JSON**）
- `refresh_low_hz` / `refresh_high_hz`（屏幕刷新率自动识别，**无需写进机型 JSON**）
- `motion_sensor_present` / `motion_sensor_name`（重力传感器）

### 第 2 步：免编译本地热测试新机型配置

1. 在 `d-helper.exe` 同目录新建 `models/` 文件夹；
2. 复制 [models/generic_dell.json](models/generic_dell.json) 为 `models/<SKU>_<model_slug>.json`（例如 `models/0C12_xps_15_9530.json`）；
3. 填写以下字段：
   - `id`：全小写下划线唯一标识
   - `display_name`：简称显示名
   - `match_skus`：`["0C12"]`（优先精确匹配）
   - `match_models`：`["XPS 15 9530"]`（兜底关键词匹配）
   - `verified`：在你真机验证通过后设为 `true`
   - `nvram_offsets`：**除非你反编译核实过该主板 BIOS 的 IFR 变量偏移，否则请保持 `null`**（安全跳过，防止误读错误字节！）
4. 重新运行 `d-helper.exe probe`，确认 `matched_profile_id` 与 `match_method: "sku"` 生效，并逐项核验散热切换、充电阈值、键盘背光、刷新率与独显休眠。

### 第 3 步：提交 Pull Request

1. 将验证通过的 `models/<SKU>_<model_slug>.json` 放入仓库 `models/` 目录；
2. 在 `README.md` 的支持矩阵表中补充一行你的机型；
3. 运行 `cargo test`（`build.rs` 会自动扫描并校验 `models/` 下全部 JSON 语法与字段，**无需改动任何 `.rs` 代码**！）；
4. 提交 PR 并在描述中粘贴 `d-helper.exe probe` 输出即可！

---

## 🧩 核心代码贡献规范

如果你计划贡献新协议（例如 Alienware / G15 AWCC G-Mode 协议）或 UI 增强，请遵循项目 5 层单向依赖边界：

```text
domain  ←  hal  ←  service  ←  interfaces / ui  ←  main.rs
```

- 禁止在 UI 线程执行同步 WMI/SMM/设备 I/O（所有硬件调用必须经由 `service/worker.rs` 异步派发）；
- 禁止在 UI 中引入任何硬件 GPU 渲染上下文（必须保持 `D2D1_RENDER_TARGET_TYPE_SOFTWARE` 确保独立显卡 `D3 0W` 零唤醒）；
- 提交前确保 `cargo test` 全部通过且 `cargo build --release` 保持 **0 Warning**。
