use crate::domain::gpu::{GpuPreference, GpuProcessScope};
use crate::domain::types::ThermalMode;
use crate::hal::wmi_client::ComGuard;
use crate::interfaces::http_api;
use crate::service::controller::HardwareController;
use clap::{Parser, Subcommand};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

#[derive(Parser)]
#[command(
    name = "d-helper",
    version,
    about = "Dell 全系轻量零驱动原生控制中心 (GUI + CLI + HTTP API)"
)]
pub struct Cli {
    /// Output machine-readable JSON
    #[arg(long, global = true)]
    pub json: bool,

    #[command(subcommand)]
    pub cmd: Option<Commands>,
}

#[derive(Subcommand)]
pub enum Commands {
    /// 启动托盘 GUI（默认无参数也启动 GUI；加 --show 启动后立即弹出卡片）
    Gui {
        #[arg(long)]
        show: bool,
        #[arg(long, hide = true)]
        no_elevate: bool,
    },
    /// 查看完整硬件、散热、风扇、电池、独显与屏幕状态
    Status,
    /// 输出脱敏机型能力诊断报告（含主板 SKU / 匹配配置 / 显卡 / 刷新率，便于向 GitHub 提交新机型 PR）
    Probe,
    /// 切换散热模式: quiet | cool | optimized | ultra
    Thermal {
        mode: String,
        /// 是否同步应用 config.json 中该模式的 CPU/滑块联动
        #[arg(long)]
        with_profile: bool,
    },
    /// 设置电池充放电策略: custom | standard | express | primac | adaptive | full
    Charge {
        mode: String,
        #[arg(long)]
        start: Option<u32>,
        #[arg(long)]
        stop: Option<u32>,
    },
    /// 设置屏幕刷新率: 60 | 165
    Refresh { hz: u32 },
    /// 设置屏幕亮度: 0..100
    Brightness { pct: u8 },
    /// 控制键盘背光: off | dim | bright
    Kbd { level: String },
    /// 控制键盘背光超时: ac|batt <5s|10s|15s|30s|1m|5m|15m|Never>
    KbdTimeout { source: String, timeout: String },
    /// 显卡控制与调度: status | d3 | standard | apps [--scope dgpu|igpu|all] | prefs | pref <target> <auto|igpu|dgpu> | restore-prefs | kill-apps | kill-pid <pid> | lock-igpu <exe> | unlock-igpu <exe> | eco
    Gpu {
        action: String,
        arg: Option<String>,
        value: Option<String>,
        /// For `gpu apps`: dgpu | igpu | all
        #[arg(long, default_value = "dgpu")]
        scope: String,
    },
    /// 重力传感器 (防晃动降频): status | disable | enable
    Sensor { action: String },
    /// 拔电 CPU 策略与 Windows 电源滑块: p4 | p0 | overlay <efficiency|balanced|performance>
    Power {
        action: String,
        arg: Option<String>,
    },
    /// BIOS 属性读写: list | get <name> | set <name> <val> [--allow-danger]
    Bios {
        action: String,
        name: Option<String>,
        value: Option<String>,
        #[arg(long)]
        allow_danger: bool,
    },
    /// 只读查看主板 UEFI NVRAM 隐藏信息 (TCC 温度墙 / ReBAR / CFG Lock / S0ix)
    Nvram,
    /// 后台服务管理: list | stop <name> | start <name>
    Service {
        action: String,
        name: Option<String>,
    },
    /// 计划任务免 UAC 开机自启: status | install | remove
    Autostart { action: String },
    /// 软件配置管理: show | reset（仅重置 config.json 软件默认配置，不动硬件基线）
    Config { action: String },
    /// 原始硬件基线快照（卸载前安全还原）: show | capture | restore
    Baseline { action: String },
    /// 仅运行本地 HTTP JSON API 服务（前台阻塞）
    Serve {
        #[arg(long)]
        bind: Option<String>,
    },
    /// 纯 CPU 满载测试风扇转速传感器 (DDV) 是否实时响应
    FanTest {
        #[arg(default_value_t = 30)]
        seconds: u64,
    },
}

pub fn run_cli(cmd: Commands, as_json: bool, ctrl: &HardwareController) -> Result<(), String> {
    let _com = ComGuard::init()?;
    match cmd {
        Commands::Status => {
            let st = ctrl.status_full();
            if as_json {
                println!("{}", serde_json::to_string_pretty(&st).unwrap());
            } else {
                let id = ctrl.system_identity();
                let prof = ctrl.model_profile();
                println!("=== D-Helper v{} · {} (SKU={} / Profile={}) ===", env!("CARGO_PKG_VERSION"), id.model, id.baseboard_sku, prof.id);
                println!(
                    "散热模式   : {} (0x{:02X} / 支持=0x{:02X}) | Win滑块={}",
                    st.thermal_zh, st.thermal_mask, st.supported_mask, st.power_overlay
                );
                let fans: Vec<String> = st
                    .fans
                    .iter()
                    .map(|f| format!("Fan{}={}rpm", f.id, f.rpm))
                    .collect();
                let temps: Vec<String> = st
                    .temps
                    .iter()
                    .map(|t| format!("0x{:02X}:{}°C", t.sensor_type, t.temp_c))
                    .collect();
                println!("双风扇转速 : {}", fans.join(", "));
                println!("主板温度   : {}", temps.join(", "));
                if let Some(b) = &st.battery {
                    let rate = if b.discharging {
                        format!("放电 {:.2}W", b.discharge_rate_mw as f64 / 1000.0)
                    } else if b.charging {
                        format!("充电 {:.2}W", b.charge_rate_mw as f64 / 1000.0)
                    } else {
                        "满电/维持".into()
                    };
                    println!(
                        "电池状态   : {}% ({}, {}) | 健康 {:.1}% ({:.2}/{:.2} Wh) | 策略={} ({}%~{}%)",
                        b.pct,
                        if b.power_online { "AC插电" } else { "DC电池" },
                        rate,
                        b.health_pct,
                        b.full_charged_mwh as f64 / 1000.0,
                        b.designed_mwh as f64 / 1000.0,
                        st.charge_mode,
                        st.charge_start,
                        st.charge_stop
                    );
                }
                if let Some(d) = &st.display {
                    println!(
                        "屏幕显示   : {}x{} @ {}Hz (支持 {:?}) | 亮度 {}%",
                        d.width, d.height, d.refresh_hz, d.supported_rates, st.brightness
                    );
                }
                println!("键盘背光   : {}", st.kbd_backlight);
                println!(
                    "独立显卡   : {} | 启用={} | 电源态={}",
                    st.gpu.name, st.gpu.enabled, st.gpu.power_state
                );
                println!(
                    "重力传感器 : {} | 启用={} ({})",
                    st.motion_sensor.name,
                    st.motion_sensor.enabled,
                    if st.motion_sensor.enabled {
                        "晃动会触发Lap降频"
                    } else {
                        "已防晃动降频"
                    }
                );
                println!(
                    "开机自启   : {}",
                    if st.autostart {
                        "已配置(免UAC)"
                    } else {
                        "未开启"
                    }
                );
            }
        }
        Commands::Probe => {
            let report = ctrl.build_probe_report();
            println!("{}", serde_json::to_string_pretty(&report).unwrap());
        }
        Commands::Thermal { mode, with_profile } => {
            let m = ThermalMode::from_str(&mode).ok_or_else(|| format!("无效模式: {mode}"))?;
            ctrl.set_thermal(m, with_profile, None)?;
            if as_json {
                println!(
                    "{}",
                    serde_json::json!({ "ok": true, "mode": m.key(), "mask": m.to_mask() })
                );
            } else {
                println!("OK: 散热模式已切换为 {} (0x{:02X})", m.zh_name(), m.to_mask());
            }
        }
        Commands::Charge { mode, start, stop } => {
            ctrl.set_charge_mode(&mode, start, stop)?;
            if as_json {
                println!(
                    "{}",
                    serde_json::json!({ "ok": true, "mode": mode, "start": start, "stop": stop })
                );
            } else {
                println!("OK: 充电策略已设为 {mode} (start={start:?}, stop={stop:?})");
            }
        }
        Commands::Refresh { hz } => {
            let actual = ctrl.set_refresh_rate(hz)?;
            if as_json {
                println!("{}", serde_json::json!({ "ok": true, "hz": actual }));
            } else {
                println!("OK: 屏幕刷新率已设为 {actual} Hz");
            }
        }
        Commands::Brightness { pct } => {
            ctrl.set_brightness(pct)?;
            if as_json {
                println!("{}", serde_json::json!({ "ok": true, "pct": pct }));
            } else {
                println!("OK: 屏幕亮度已设为 {pct}%");
            }
        }
        Commands::Kbd { level } => {
            ctrl.set_kbd_backlight(&level)?;
            if as_json {
                println!("{}", serde_json::json!({ "ok": true, "level": level }));
            } else {
                println!("OK: 键盘背光已设为 {level}");
            }
        }
        Commands::KbdTimeout { source, timeout } => {
            let attr = ctrl.set_kbd_timeout(&source, &timeout)?;
            if as_json {
                println!(
                    "{}",
                    serde_json::json!({ "ok": true, "attr": attr, "timeout": timeout })
                );
            } else {
                println!("OK: {attr} = {timeout}");
            }
        }
        Commands::Gpu { action, arg, value, scope } => match action.to_ascii_lowercase().as_str() {
            "status" => {
                println!("{}", serde_json::to_string_pretty(&ctrl.get_gpu_status()).unwrap());
            }
            "d3" | "d3_sleep" | "sleep" => {
                let (st, killed) = ctrl.enter_gpu_d3_sleep(false)?;
                println!(
                    "{}",
                    serde_json::json!({ "ok": true, "killed_apps": killed, "gpu": st })
                );
            }
            "eco" => {
                let st = ctrl.set_gpu_eco(true, false)?;
                println!("{}", serde_json::to_string_pretty(&st).unwrap());
            }
            "standard" => {
                let st = ctrl.set_gpu_eco(false, false)?;
                println!("{}", serde_json::to_string_pretty(&st).unwrap());
            }
            "apps" => {
                let sc = GpuProcessScope::from_str_arg(&scope)
                    .ok_or_else(|| format!("无效 scope: {scope}（可选 dgpu | igpu | all）"))?;
                println!("{}", serde_json::to_string_pretty(&ctrl.scan_gpu_apps(sc)).unwrap());
            }
            "prefs" => {
                let rules = ctrl.list_gpu_pref_rules();
                let backup_count = ctrl.gpu_prefs_backup_count();
                if as_json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&serde_json::json!({
                            "backup_count": backup_count,
                            "rules": rules,
                        }))
                        .unwrap()
                    );
                } else {
                    println!(
                        "=== Windows 显示卡偏好规则 (共 {} 项 · 原始注册表备份={:?}) ===",
                        rules.len(),
                        backup_count
                    );
                    for r in rules {
                        println!("  [{:<4}] {}  ({})", r.preference.key(), r.display_name, r.target);
                    }
                }
            }
            "pref" => {
                let target = arg
                    .as_deref()
                    .ok_or("用法: d-helper gpu pref <exe_path_or_aumid> <auto|igpu|dgpu>")?;
                let mode_s = value
                    .as_deref()
                    .ok_or("用法: d-helper gpu pref <exe_path_or_aumid> <auto|igpu|dgpu>")?;
                let pref = GpuPreference::from_str_arg(mode_s)
                    .ok_or_else(|| format!("无效偏好: {mode_s}（可选 auto | igpu | dgpu）"))?;
                ctrl.set_app_gpu_preference(target, pref)?;
                println!(
                    "{}",
                    serde_json::json!({
                        "ok": true,
                        "target": target,
                        "preference": pref.key(),
                        "backup_saved": ctrl.gpu_prefs_backup_count().is_some(),
                    })
                );
            }
            "restore-prefs" => {
                let (restored, removed) = ctrl.restore_gpu_prefs_registry()?;
                println!(
                    "{}",
                    serde_json::json!({
                        "ok": true,
                        "restored_entries": restored,
                        "removed_entries": removed,
                    })
                );
            }
            "kill-apps" => {
                println!("{}", serde_json::to_string_pretty(&ctrl.kill_gpu_apps()).unwrap());
            }
            "kill-pid" => {
                let pid: u32 = arg
                    .as_deref()
                    .ok_or("需要提供 PID: d-helper gpu kill-pid <pid>")?
                    .parse()
                    .map_err(|_| "无效 PID".to_string())?;
                ctrl.kill_gpu_app_by_pid(pid)?;
                println!("{}", serde_json::json!({ "ok": true, "killed_pid": pid }));
            }
            "lock-igpu" => {
                let exe = arg.as_deref().ok_or("需要提供可执行文件路径: d-helper gpu lock-igpu <exe_path>")?;
                ctrl.set_app_gpu_preference(exe, GpuPreference::PowerSaving)?;
                println!("{}", serde_json::json!({ "ok": true, "exe_path": exe, "preference": "igpu" }));
            }
            "unlock-igpu" => {
                let exe = arg.as_deref().ok_or("需要提供可执行文件路径: d-helper gpu unlock-igpu <exe_path>")?;
                ctrl.set_app_gpu_preference(exe, GpuPreference::Auto)?;
                println!("{}", serde_json::json!({ "ok": true, "exe_path": exe, "preference": "auto" }));
            }
            _ => {
                return Err("gpu action 必须是 status | d3 | standard | apps | prefs | pref | restore-prefs | kill-apps | kill-pid | lock-igpu | unlock-igpu | eco".into());
            }
        },
        Commands::Sensor { action } => match action.to_ascii_lowercase().as_str() {
            "status" => {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&ctrl.get_motion_sensor_status()).unwrap()
                );
            }
            "disable" => {
                let st = ctrl.set_motion_sensor_enabled(false)?;
                println!("{}", serde_json::to_string_pretty(&st).unwrap());
            }
            "enable" => {
                let st = ctrl.set_motion_sensor_enabled(true)?;
                println!("{}", serde_json::to_string_pretty(&st).unwrap());
            }
            _ => return Err("sensor action 必须是 status | disable | enable".into()),
        },
        Commands::Power { action, arg } => match action.to_ascii_lowercase().as_str() {
            "p4" => {
                ctrl.apply_p4_dc_sweetspot()?;
                println!("OK: 已应用 P4 拔电甜点档");
            }
            "p0" => {
                ctrl.apply_p0_dc_default()?;
                println!("OK: 已恢复 P0 Win11 出厂拔电档");
            }
            "overlay" => {
                if let Some(m) = arg {
                    ctrl.set_power_overlay(&m)?;
                    println!("OK: Windows 电源模式已设为 {m}");
                } else {
                    println!("当前 Windows 电源模式: {}", ctrl.get_power_overlay());
                }
            }
            _ => {
                return Err(
                    "power action 必须是 p4 | p0 | overlay [efficiency|balanced|performance]".into(),
                );
            }
        },
        Commands::Bios {
            action,
            name,
            value,
            allow_danger,
        } => match action.to_ascii_lowercase().as_str() {
            "list" => {
                let list = ctrl.list_bios_attrs_with_risk()?;
                if as_json {
                    println!("{}", serde_json::to_string_pretty(&list).unwrap());
                } else {
                    println!("总计 {} 项 BIOS 属性（高危项已标 [DANGER]）：", list.len());
                    for item in list {
                        let tag = if item.danger { "[DANGER]" } else { "[SAFE]  " };
                        println!(
                            "  {tag} {:30} = {:20} ({})",
                            item.attr.name, item.attr.current, item.attr.kind
                        );
                    }
                }
            }
            "get" => {
                let n = name.ok_or("缺少属性名")?;
                let (v, d) = ctrl.get_bios_attr(&n)?;
                if as_json {
                    println!("{}", serde_json::json!({"name": n, "value": v, "danger": d}));
                } else {
                    println!("{n} = {v} (danger={d})");
                }
            }
            "set" => {
                let n = name.ok_or("缺少属性名")?;
                let v = value.ok_or("缺少属性值")?;
                ctrl.set_bios_attr_guarded(&n, &v, allow_danger)?;
                if as_json {
                    println!("{}", serde_json::json!({"ok": true, "name": n, "value": v}));
                } else {
                    println!("OK: BIOS {n} = {v}");
                }
            }
            _ => return Err("bios action 必须是 list | get | set".into()),
        },
        Commands::Nvram => {
            println!("{}", serde_json::to_string_pretty(&ctrl.read_nvram()).unwrap());
        }
        Commands::Service { action, name } => match action.to_ascii_lowercase().as_str() {
            "list" => {
                println!("{}", serde_json::to_string_pretty(&ctrl.list_services()).unwrap());
            }
            "stop" => {
                let n = name.ok_or("缺少服务名")?;
                ctrl.control_service(&n, false)?;
                println!("OK: 已停止服务 {n}");
            }
            "start" => {
                let n = name.ok_or("缺少服务名")?;
                ctrl.control_service(&n, true)?;
                println!("OK: 已启动服务 {n}");
            }
            _ => return Err("service action 必须是 list | stop | start".into()),
        },
        Commands::Autostart { action } => match action.to_ascii_lowercase().as_str() {
            "status" => println!("autostart = {}", ctrl.autostart_status()),
            "install" => {
                ctrl.autostart_install()?;
                println!("OK: 已创建免 UAC 登录自启计划任务");
            }
            "remove" => {
                ctrl.autostart_remove()?;
                println!("OK: 已移除自启计划任务");
            }
            _ => return Err("autostart action 必须是 status | install | remove".into()),
        },
        Commands::Config { action } => match action.to_ascii_lowercase().as_str() {
            "show" => {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&ctrl.config_snapshot()).unwrap()
                );
            }
            "reset" => {
                let def = ctrl.reset_config_to_defaults()?;
                if as_json {
                    println!("{}", serde_json::json!({"ok": true, "config": def}));
                } else {
                    println!("OK: 已恢复软件所有默认配置 (config.json)");
                }
            }
            _ => return Err("config action 必须是 show | reset".into()),
        },
        Commands::Baseline { action } => match action.to_ascii_lowercase().as_str() {
            "show" => match ctrl.load_baseline() {
                Some(b) => println!("{}", serde_json::to_string_pretty(&b).unwrap()),
                None => return Err("尚未生成 baseline.json，请先运行 `d-helper baseline capture`".into()),
            },
            "capture" => {
                let b = ctrl.capture_baseline()?;
                if as_json {
                    println!("{}", serde_json::to_string_pretty(&b).unwrap());
                } else {
                    println!("OK: 已抓拍原始硬件基线 -> {}", b.summary_line(false));
                }
            }
            "restore" => {
                let summary = ctrl.restore_baseline()?;
                if as_json {
                    println!("{}", serde_json::json!({"ok": true, "restored": summary}));
                } else {
                    println!("OK: 已一键还原所有初始硬件与系统状态 ({summary})");
                }
            }
            _ => return Err("baseline action 必须是 show | capture | restore".into()),
        },
        Commands::Serve { bind } => {
            let addr = bind.unwrap_or_else(|| ctrl.config_snapshot().api.bind);
            let stop = Arc::new(AtomicBool::new(false));
            ctrl.refresh_charge_cache_async();
            println!("D-Helper HTTP API listening on http://{addr}");
            http_api::start_http_api(addr, ctrl.clone(), stop, Arc::new(|_| {}));
            loop {
                std::thread::sleep(std::time::Duration::from_secs(3600));
            }
        }
        Commands::FanTest { seconds } => {
            ctrl.run_fan_test(seconds, |label, fans, temps| {
                println!(
                    "{label:>14}: Fans={:?} | Temps={:?}",
                    fans.iter()
                        .map(|x| format!("Fan{}={}rpm", x.id, x.rpm))
                        .collect::<Vec<_>>(),
                    temps
                        .iter()
                        .map(|x| format!("0x{:02X}:{}C", x.sensor_type, x.temp_c))
                        .collect::<Vec<_>>()
                );
            })?;
        }
        Commands::Gui { .. } => unreachable!(),
    }
    Ok(())
}
