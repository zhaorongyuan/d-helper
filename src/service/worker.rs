use crate::domain::baseline::HardwareBaseline;
use crate::domain::gpu::{GpuAppGroup, GpuPrefRule, GpuPreference, GpuProcessScope};
use crate::domain::i18n::thermal_full;
use crate::domain::types::{
    BiosAttrWithRisk, FullStatusSnapshot, GpuStatus, SensorStatus, ServiceInfo, ThermalMode,
};
use crate::hal::dell_wmi::BrightnessSession;
use crate::hal::wmi_client::ComGuard;
use crate::service::automation::AutomationEngine;
use crate::service::controller::HardwareController;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::time::Duration;

pub enum WorkerCmd {
    RefreshStatus,
    SetThermal { mode: ThermalMode, on_ac: bool, show_osd: bool },
    PrepareGpuD3Sleep,
    SetGpuEco(bool),
    LoadGpuDispatch { scope: GpuProcessScope },
    KillGpuAppGroup { pids: Vec<u32>, name: String, reload_scope: GpuProcessScope },
    SetAppGpuPreference { target: String, name: String, pref: GpuPreference, reload_scope: GpuProcessScope },
    RestoreGpuPrefsRegistry { reload_scope: GpuProcessScope },
    KillGpuApps,
    SetRefresh(u32),
    SetChargeCustom(u32, u32),
    SetChargeTempFull,
    SetChargeExpress,
    SetKbd(String),
    SetMotionSensor(bool),
    SetAutostart(bool),
    ApplyP4,
    ApplyP0,
    ApplyAutoPreset(bool),
    ToggleSafeBios(String),
    LoadServices,
    ControlService { name: String, start: bool },
    LoadAllBiosAttrs,
    PowerStatusChanged,
    HandleFnT { ultra_on: bool },
    ResetConfig,
    RestoreBaseline,
    RefreshBaselineInfo,
}

pub enum WorkerEvent {
    StatusUpdated(FullStatusSnapshot),
    GpuUpdated(GpuStatus, String),
    GpuDispatchLoaded {
        gpu: GpuStatus,
        apps: Vec<GpuAppGroup>,
        rules: Vec<GpuPrefRule>,
        backup_count: Option<usize>,
    },
    GpuD3Prepared {
        gpu: GpuStatus,
        apps: Vec<GpuAppGroup>,
        rules: Vec<GpuPrefRule>,
        backup_count: Option<usize>,
        msg: String,
    },
    SensorUpdated(SensorStatus, String),
    ServicesLoaded(Vec<ServiceInfo>),
    BiosAttrsLoaded(Result<Vec<BiosAttrWithRisk>, String>),
    BaselineLoaded(Option<HardwareBaseline>),
    Toast(String),
    Osd { text: String, accent: (f32, f32, f32) },
}

struct BrightnessSlot {
    pending: Mutex<Option<u8>>,
    cv: Condvar,
}

/// Zero-UI-block background worker pool:
/// 1. Dedicated coalescing brightness thread (persistent WMI session, latest-value-only -> 165 FPS drag)
/// 2. Dedicated command thread (handles all clicks, smart Fn+T, baseline restore, BIOS 100+ enumeration)
/// 3. Dedicated telemetry poller thread (0% CPU while hidden; never blocks UI paint)
pub struct UiWorker {
    cmd_tx: mpsc::Sender<WorkerCmd>,
    brightness: Arc<BrightnessSlot>,
    events: Arc<Mutex<VecDeque<WorkerEvent>>>,
    visible: Arc<AtomicBool>,
    dragging: Arc<AtomicBool>,
}

impl UiWorker {
    pub fn spawn(
        ctrl: HardwareController,
        initial_power_online: bool,
        stop_flag: Arc<AtomicBool>,
        on_wake: Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel::<WorkerCmd>();
        let events = Arc::new(Mutex::new(VecDeque::new()));
        let visible = Arc::new(AtomicBool::new(false));
        let dragging = Arc::new(AtomicBool::new(false));
        let brightness = Arc::new(BrightnessSlot {
            pending: Mutex::new(None),
            cv: Condvar::new(),
        });

        let push_event = {
            let events = events.clone();
            let on_wake = on_wake.clone();
            Arc::new(move |ev: WorkerEvent| {
                events.lock().unwrap().push_back(ev);
                on_wake();
            })
        };

        // 1. Coalescing persistent-WMI Brightness Worker
        {
            let slot = brightness.clone();
            let stop = stop_flag.clone();
            std::thread::spawn(move || {
                let _com = ComGuard::init();
                let mut session: Option<BrightnessSession> = BrightnessSession::open().ok();
                let mut last_applied: Option<u8> = None;

                while !stop.load(Ordering::Relaxed) {
                    let target = {
                        let mut guard = slot.pending.lock().unwrap();
                        while guard.is_none() && !stop.load(Ordering::Relaxed) {
                            let (g, _) = slot
                                .cv
                                .wait_timeout(guard, Duration::from_millis(500))
                                .unwrap();
                            guard = g;
                        }
                        guard.take()
                    };
                    let Some(pct) = target else {
                        continue;
                    };
                    if last_applied == Some(pct) {
                        continue;
                    }
                    if session.is_none() {
                        session = BrightnessSession::open().ok();
                    }
                    if let Some(ref s) = session {
                        if s.set(pct).is_err() {
                            session = BrightnessSession::open().ok();
                            if let Some(ref s2) = session {
                                if s2.set(pct).is_ok() {
                                    last_applied = Some(pct);
                                }
                            }
                        } else {
                            last_applied = Some(pct);
                        }
                    }
                }
            });
        }

        // 2. Async Command Worker
        {
            let ctrl_c = ctrl.clone();
            let push = push_event.clone();
            std::thread::spawn(move || {
                let _com = ComGuard::init();
                let mut automation = AutomationEngine::new(ctrl_c.clone(), initial_power_online);

                while let Ok(cmd) = cmd_rx.recv() {
                    let lang = ctrl_c.current_lang();
                    let en = lang.is_en();
                    match cmd {
                        WorkerCmd::RefreshStatus => {
                            push(WorkerEvent::StatusUpdated(ctrl_c.status_cached()));
                        }
                        WorkerCmd::SetThermal { mode, on_ac, show_osd } => {
                            match ctrl_c.set_thermal(mode, true, Some(on_ac)) {
                                Ok(()) => {
                                    let name = thermal_full(lang, mode);
                                    push(WorkerEvent::Toast(if en {
                                        format!("Thermal mode: {name}")
                                    } else {
                                        format!("已切换散热: {name}")
                                    }));
                                    if show_osd {
                                        let accent = match mode {
                                            ThermalMode::Quiet => (0.024, 0.706, 0.541),
                                            ThermalMode::Ultra => (1.0, 0.165, 0.165),
                                            _ => (0.227, 0.682, 0.937),
                                        };
                                        push(WorkerEvent::Osd {
                                            text: if en {
                                                format!("Thermal: {name}")
                                            } else {
                                                format!("散热模式: {name}")
                                            },
                                            accent,
                                        });
                                    }
                                    push(WorkerEvent::StatusUpdated(ctrl_c.status_cached()));
                                }
                                Err(e) => push(WorkerEvent::Toast(e)),
                            }
                        }
                        WorkerCmd::SetGpuEco(eco) => match ctrl_c.set_gpu_eco(eco, true) {
                            Ok(st) => {
                                let msg = if eco {
                                    if en { "GPU Mode: Eco (iGPU Only)" } else { "显卡已切换: Eco 纯核显" }
                                } else if en {
                                    "GPU Mode: Standard (Hybrid)"
                                } else {
                                    "显卡已切换: Standard 混合"
                                };
                                push(WorkerEvent::GpuUpdated(st, msg.into()));
                            }
                            Err(e) => push(WorkerEvent::Toast(e)),
                        },
                        WorkerCmd::PrepareGpuD3Sleep => match ctrl_c.prepare_gpu_d3_sleep(true) {
                            Ok((st, apps)) => {
                                let rules = ctrl_c.list_gpu_pref_rules();
                                let backup_count = ctrl_c.gpu_prefs_backup_count();
                                let msg = if apps.is_empty() {
                                    if en {
                                        "D3 Sleep (0W): driver active for true D3cold sleep".into()
                                    } else {
                                        "D3 休眠省电: 当前无占用进程，驱动将维持 D3 (0W)".into()
                                    }
                                } else if en {
                                    format!("Found {} active dGPU app(s) — stop or switch GPU preference", apps.len())
                                } else {
                                    format!("发现 {} 款应用占用独显，可选择结束或切换核显", apps.len())
                                };
                                push(WorkerEvent::GpuD3Prepared {
                                    gpu: st,
                                    apps,
                                    rules,
                                    backup_count,
                                    msg,
                                });
                                push(WorkerEvent::StatusUpdated(ctrl_c.status_cached()));
                            }
                            Err(e) => push(WorkerEvent::Toast(e)),
                        },
                        WorkerCmd::LoadGpuDispatch { scope } => {
                            let gpu = ctrl_c.get_gpu_status();
                            let apps = ctrl_c.scan_gpu_apps(scope);
                            let rules = ctrl_c.list_gpu_pref_rules();
                            let backup_count = ctrl_c.gpu_prefs_backup_count();
                            push(WorkerEvent::GpuDispatchLoaded {
                                gpu,
                                apps,
                                rules,
                                backup_count,
                            });
                        }
                        WorkerCmd::KillGpuAppGroup { pids, name, reload_scope } => {
                            let killed = ctrl_c.kill_gpu_app_group(&pids);
                            if !killed.is_empty() {
                                std::thread::sleep(Duration::from_millis(350));
                            }
                            let gpu = ctrl_c.get_gpu_status();
                            let apps = ctrl_c.scan_gpu_apps(reload_scope);
                            let rules = ctrl_c.list_gpu_pref_rules();
                            let backup_count = ctrl_c.gpu_prefs_backup_count();
                            push(WorkerEvent::GpuDispatchLoaded {
                                gpu,
                                apps,
                                rules,
                                backup_count,
                            });
                            let msg = if killed.is_empty() {
                                if en {
                                    format!("Could not stop {name} (access denied or already exited)")
                                } else {
                                    format!("未能结束 {name}（可能已退出或权限受限）")
                                }
                            } else if en {
                                format!("Stopped {name} ({} proc)", killed.len())
                            } else {
                                format!("已结束 {name}（共 {} 个进程）", killed.len())
                            };
                            push(WorkerEvent::Toast(msg));
                            push(WorkerEvent::StatusUpdated(ctrl_c.status_cached()));
                        }
                        WorkerCmd::SetAppGpuPreference { target, name, pref, reload_scope } => {
                            match ctrl_c.set_app_gpu_preference(&target, pref) {
                                Ok(()) => {
                                    let gpu = ctrl_c.get_gpu_status();
                                    let apps = ctrl_c.scan_gpu_apps(reload_scope);
                                    let rules = ctrl_c.list_gpu_pref_rules();
                                    let backup_count = ctrl_c.gpu_prefs_backup_count();
                                    push(WorkerEvent::GpuDispatchLoaded {
                                        gpu,
                                        apps,
                                        rules,
                                        backup_count,
                                    });
                                    let lbl = pref.label(en);
                                    push(WorkerEvent::Toast(if en {
                                        format!("{name} -> {lbl} (restart app to apply; backup saved)")
                                    } else {
                                        format!("{name} 已设为「{lbl}」（重启该软件生效，已自动备份原注册表）")
                                    }));
                                }
                                Err(e) => push(WorkerEvent::Toast(e)),
                            }
                        }
                        WorkerCmd::RestoreGpuPrefsRegistry { reload_scope } => {
                            match ctrl_c.restore_gpu_prefs_registry() {
                                Ok((restored, removed)) => {
                                    let gpu = ctrl_c.get_gpu_status();
                                    let apps = ctrl_c.scan_gpu_apps(reload_scope);
                                    let rules = ctrl_c.list_gpu_pref_rules();
                                    let backup_count = ctrl_c.gpu_prefs_backup_count();
                                    push(WorkerEvent::GpuDispatchLoaded {
                                        gpu,
                                        apps,
                                        rules,
                                        backup_count,
                                    });
                                    push(WorkerEvent::Toast(if en {
                                        format!("Restored GPU registry (reverted {restored}, removed {removed})")
                                    } else {
                                        format!("已还原原始显卡注册表（恢复 {restored} 项，清理新增 {removed} 项）")
                                    }));
                                }
                                Err(e) => push(WorkerEvent::Toast(e)),
                            }
                        }
                        WorkerCmd::KillGpuApps => {
                            let st_now = ctrl_c.get_gpu_status();
                            let killed = ctrl_c.kill_gpu_apps();
                            if !killed.is_empty() {
                                std::thread::sleep(Duration::from_millis(350));
                            }
                            let gpu = ctrl_c.get_gpu_status();
                            let apps = ctrl_c.scan_gpu_apps(GpuProcessScope::Discrete);
                            let rules = ctrl_c.list_gpu_pref_rules();
                            let backup_count = ctrl_c.gpu_prefs_backup_count();
                            push(WorkerEvent::GpuDispatchLoaded {
                                gpu,
                                apps,
                                rules,
                                backup_count,
                            });
                            let msg = if killed.is_empty() {
                                if st_now.is_awake {
                                    if en { "No user dGPU apps found to stop".into() } else { "未发现可安全结束的用户级独显进程".into() }
                                } else if en {
                                    "Discrete GPU is already sleeping in D3 (0W)".into()
                                } else {
                                    "独立显卡当前已处于 D3 休眠 (0W)".into()
                                }
                            } else if en {
                                format!("Stopped {} dGPU app(s)", killed.len())
                            } else {
                                format!("已结束 {} 款占用独显的应用", killed.len())
                            };
                            push(WorkerEvent::Toast(msg));
                            push(WorkerEvent::StatusUpdated(ctrl_c.status_cached()));
                        }
                        WorkerCmd::SetRefresh(hz) => match ctrl_c.set_refresh_rate(hz) {
                            Ok(actual) => {
                                push(WorkerEvent::Toast(if en {
                                    format!("Display refresh set to {actual} Hz")
                                } else {
                                    format!("屏幕刷新率已设为 {actual} Hz")
                                }));
                                push(WorkerEvent::StatusUpdated(ctrl_c.status_cached()));
                            }
                            Err(e) => push(WorkerEvent::Toast(e)),
                        },
                        WorkerCmd::SetChargeCustom(st, sp) => {
                            match ctrl_c.set_charge_mode("custom", Some(st), Some(sp)) {
                                Ok(()) => {
                                    push(WorkerEvent::Toast(if en {
                                        format!("Charge limit: Custom ({st}% ~ {sp}%)")
                                    } else {
                                        format!("充电模式: 自定义 ({st}% ~ {sp}%)")
                                    }));
                                    push(WorkerEvent::StatusUpdated(ctrl_c.status_cached()));
                                }
                                Err(e) => push(WorkerEvent::Toast(e)),
                            }
                        }
                        WorkerCmd::SetChargeTempFull => match ctrl_c.enable_temp_full_charge() {
                            Ok(()) => {
                                push(WorkerEvent::Toast(if en {
                                    "100% Once Charge enabled (auto-restores on unplug)".into()
                                } else {
                                    "已开启临时满充 100%（出差模式，拔电自动恢复护电）".into()
                                }));
                                push(WorkerEvent::StatusUpdated(ctrl_c.status_cached()));
                            }
                            Err(e) => push(WorkerEvent::Toast(e)),
                        },
                        WorkerCmd::SetChargeExpress => {
                            match ctrl_c.set_charge_mode("express", None, None) {
                                Ok(()) => {
                                    push(WorkerEvent::Toast(if en {
                                        "Charge mode: ExpressCharge".into()
                                    } else {
                                        "充电模式: Express 快速充电".into()
                                    }));
                                    push(WorkerEvent::StatusUpdated(ctrl_c.status_cached()));
                                }
                                Err(e) => push(WorkerEvent::Toast(e)),
                            }
                        }
                        WorkerCmd::SetKbd(lv) => match ctrl_c.set_kbd_backlight(&lv) {
                            Ok(()) => {
                                push(WorkerEvent::Toast(if en {
                                    format!("Keyboard backlight: {lv}")
                                } else {
                                    format!("键盘背光: {lv}")
                                }));
                                push(WorkerEvent::StatusUpdated(ctrl_c.status_cached()));
                            }
                            Err(e) => push(WorkerEvent::Toast(e)),
                        },
                        WorkerCmd::SetMotionSensor(enable) => {
                            match ctrl_c.set_motion_sensor_enabled(enable) {
                                Ok(st) => {
                                    let msg = if enable {
                                        if en { "Motion sensor enabled (Lap detection ON)" } else { "重力传感器已启用 (恢复膝上检测)" }
                                    } else if en {
                                        "Motion sensor disabled (Anti-throttle ON)"
                                    } else {
                                        "重力传感器已禁用 (彻底根治游戏晃动降频)"
                                    };
                                    push(WorkerEvent::SensorUpdated(st, msg.into()));
                                }
                                Err(e) => push(WorkerEvent::Toast(e)),
                            }
                        }
                        WorkerCmd::SetAutostart(install) => {
                            let res = if install {
                                ctrl_c.autostart_install().map(|()| {
                                    if en { "UAC-free logon autostart installed".to_string() } else { "已配置开机静默自启 (免 UAC)".to_string() }
                                })
                            } else {
                                ctrl_c.autostart_remove().map(|()| {
                                    if en { "Logon autostart task removed".to_string() } else { "已移除开机免 UAC 自启".to_string() }
                                })
                            };
                            match res {
                                Ok(m) => push(WorkerEvent::Toast(m)),
                                Err(e) => push(WorkerEvent::Toast(e)),
                            }
                            push(WorkerEvent::StatusUpdated(ctrl_c.status_cached()));
                        }
                        WorkerCmd::ApplyP4 => match ctrl_c.apply_p4_dc_sweetspot() {
                            Ok(()) => push(WorkerEvent::Toast(if en {
                                "Applied P4 DC Sweetspot profile".into()
                            } else {
                                "已应用实测胜出 P4 拔电高响应甜点档".into()
                            })),
                            Err(e) => push(WorkerEvent::Toast(e)),
                        },
                        WorkerCmd::ApplyP0 => match ctrl_c.apply_p0_dc_default() {
                            Ok(()) => push(WorkerEvent::Toast(if en {
                                "Restored P0 Windows factory DC profile".into()
                            } else {
                                "已恢复 Win11 出厂默认 P0 拔电档".into()
                            })),
                            Err(e) => push(WorkerEvent::Toast(e)),
                        },
                        WorkerCmd::ApplyAutoPreset(on_ac) => {
                            let _ = ctrl_c.apply_power_auto_preset(on_ac, true);
                            push(WorkerEvent::Toast(if on_ac {
                                if en { "Applied AC Preset now".into() } else { "已立即试运行插电 (AC) 预设".into() }
                            } else if en {
                                "Applied DC Power-Save Preset now".into()
                            } else {
                                "已立即试运行拔电 (DC) 省电预设".into()
                            }));
                            push(WorkerEvent::StatusUpdated(ctrl_c.status_cached()));
                        }
                        WorkerCmd::ToggleSafeBios(attr) => match ctrl_c.toggle_safe_bios_attr(&attr) {
                            Ok(next) => push(WorkerEvent::Toast(format!("BIOS {attr} -> {next}"))),
                            Err(e) => push(WorkerEvent::Toast(e)),
                        },
                        WorkerCmd::LoadServices => {
                            push(WorkerEvent::ServicesLoaded(ctrl_c.list_services()));
                        }
                        WorkerCmd::ControlService { name, start } => {
                            let _ = ctrl_c.control_service(&name, start);
                            push(WorkerEvent::ServicesLoaded(ctrl_c.list_services()));
                            push(WorkerEvent::Toast(if en {
                                format!("Service {name} updated")
                            } else {
                                format!("服务 {name} 操作已执行")
                            }));
                        }
                        WorkerCmd::LoadAllBiosAttrs => {
                            push(WorkerEvent::BiosAttrsLoaded(ctrl_c.list_bios_attrs_with_risk()));
                        }
                        WorkerCmd::PowerStatusChanged => {
                            if let Some(out) = automation.on_power_status_changed() {
                                push(WorkerEvent::Osd {
                                    text: out.osd_message,
                                    accent: out.osd_accent,
                                });
                                push(WorkerEvent::StatusUpdated(ctrl_c.status_cached()));
                            }
                        }
                        WorkerCmd::HandleFnT { ultra_on } => {
                            let (txt, accent) = ctrl_c.handle_fnt_event(ultra_on);
                            if ctrl_c.config_snapshot().osd.show_on_fn_t {
                                push(WorkerEvent::Osd { text: txt, accent });
                            }
                            push(WorkerEvent::StatusUpdated(ctrl_c.status_cached()));
                        }
                        WorkerCmd::ResetConfig => match ctrl_c.reset_config_to_defaults() {
                            Ok(_) => {
                                push(WorkerEvent::Toast(if en {
                                    "Software config.json reset to defaults".into()
                                } else {
                                    "已恢复软件所有默认配置 (config.json)".into()
                                }));
                                push(WorkerEvent::StatusUpdated(ctrl_c.status_cached()));
                            }
                            Err(e) => push(WorkerEvent::Toast(e)),
                        },
                        WorkerCmd::RestoreBaseline => match ctrl_c.restore_baseline() {
                            Ok(summary) => {
                                push(WorkerEvent::Toast(if en {
                                    format!("Restored pre-mod baseline ({summary})")
                                } else {
                                    format!("已一键还原初始硬件/系统状态 ({summary})")
                                }));
                                push(WorkerEvent::StatusUpdated(ctrl_c.status_cached()));
                            }
                            Err(e) => push(WorkerEvent::Toast(e)),
                        },
                        WorkerCmd::RefreshBaselineInfo => {
                            push(WorkerEvent::BaselineLoaded(ctrl_c.load_baseline()));
                        }
                    }
                }
            });
        }

        // 3. Visibility-Gated Telemetry Poller Thread (0% CPU when hidden!)
        {
            let ctrl_p = ctrl;
            let stop = stop_flag;
            let vis = visible.clone();
            let drag = dragging.clone();
            let push = push_event;
            std::thread::spawn(move || {
                let _com = ComGuard::init();
                while !stop.load(Ordering::Relaxed) {
                    let poll_ms = ctrl_p.config_snapshot().ui.poll_ms.clamp(1000, 10000);
                    let mut waited = 0u32;
                    while waited < poll_ms && !stop.load(Ordering::Relaxed) {
                        std::thread::sleep(Duration::from_millis(120));
                        waited += 120;
                    }
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    if vis.load(Ordering::Relaxed) && !drag.load(Ordering::Relaxed) {
                        push(WorkerEvent::StatusUpdated(ctrl_p.status_cached()));
                    }
                }
            });
        }

        Self {
            cmd_tx,
            brightness,
            events,
            visible,
            dragging,
        }
    }

    pub fn send(&self, cmd: WorkerCmd) {
        let _ = self.cmd_tx.send(cmd);
    }

    /// Coalescing brightness dispatch — returns in <1 microsecond, never blocks UI!
    pub fn set_brightness_coalesced(&self, pct: u8) {
        *self.brightness.pending.lock().unwrap() = Some(pct.clamp(5, 100));
        self.brightness.cv.notify_one();
    }

    pub fn set_visible(&self, vis: bool) {
        self.visible.store(vis, Ordering::Relaxed);
    }

    pub fn set_dragging(&self, drag: bool) {
        self.dragging.store(drag, Ordering::Relaxed);
    }

    pub fn drain_events(&self) -> Vec<WorkerEvent> {
        let mut q = self.events.lock().unwrap();
        q.drain(..).collect()
    }
}
