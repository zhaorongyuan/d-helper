use crate::domain::gpu::{GpuPreference, GpuProcessScope};
use crate::domain::types::ThermalMode;
use crate::service::worker::{WorkerCmd, WorkerEvent};
use crate::ui::tray::TrayAction;
use crate::ui::views::{GpuModalTab, ModalKind, Tab};
use crate::ui::UiApp;

impl UiApp {
    pub(super) fn current_gpu_scope(&self) -> GpuProcessScope {
        match self.gpu_modal_tab {
            GpuModalTab::Discrete => GpuProcessScope::Discrete,
            GpuModalTab::Integrated => GpuProcessScope::Integrated,
            GpuModalTab::Rules => GpuProcessScope::Discrete,
        }
    }

    pub(super) fn gpu_modal_item_count(&self) -> usize {
        match self.gpu_modal_tab {
            GpuModalTab::Rules => self.gpu_rules.len(),
            _ => self.gpu_apps.len(),
        }
    }

    pub(super) fn drain_worker_events(&mut self) {
        let evs = self.worker.drain_events();
        if evs.is_empty() {
            return;
        }
        let mut need_repaint = false;
        for ev in evs {
            match ev {
                WorkerEvent::StatusUpdated(mut st) => {
                    if let Some(ref sid) = self.dragging_slider {
                        match sid.as_str() {
                            "sl_brightness" => st.brightness = self.status.brightness,
                            "sl_charge_start" | "sl_charge_stop" => {
                                st.charge_start = self.status.charge_start;
                                st.charge_stop = self.status.charge_stop;
                            }
                            _ => {}
                        }
                    }
                    self.status = st;
                    self.caps = self.ctrl.derive_capabilities(&self.status);
                    self.sync_theme();
                    self.sync_tray_tip();
                    need_repaint = true;
                }
                WorkerEvent::GpuUpdated(gpu, msg) => {
                    self.status.gpu = gpu;
                    self.toast_msg = msg;
                    self.sync_tray_tip();
                    need_repaint = true;
                }
                WorkerEvent::GpuDispatchLoaded {
                    gpu,
                    apps,
                    rules,
                    backup_count,
                } => {
                    self.status.gpu = gpu;
                    self.gpu_apps_loading = false;
                    self.gpu_apps = apps;
                    self.gpu_rules = rules;
                    self.gpu_backup_count = backup_count;
                    if self.gpu_apps_scroll >= self.gpu_modal_item_count() {
                        self.gpu_apps_scroll = 0;
                    }
                    self.sync_tray_tip();
                    need_repaint = true;
                }
                WorkerEvent::GpuD3Prepared {
                    gpu,
                    apps,
                    rules,
                    backup_count,
                    msg,
                } => {
                    self.status.gpu = gpu;
                    self.gpu_apps_loading = false;
                    self.toast_msg = msg;
                    self.gpu_apps = apps;
                    self.gpu_rules = rules;
                    self.gpu_backup_count = backup_count;
                    self.gpu_modal_tab = GpuModalTab::Discrete;
                    self.gpu_apps_scroll = 0;
                    if !self.gpu_apps.is_empty() {
                        self.modal = ModalKind::GpuDispatch;
                    }
                    self.sync_tray_tip();
                    need_repaint = true;
                }
                WorkerEvent::SensorUpdated(sens, msg) => {
                    self.status.motion_sensor = sens;
                    self.toast_msg = msg;
                    need_repaint = true;
                }
                WorkerEvent::ServicesLoaded(svcs) => {
                    self.services = svcs;
                    need_repaint = true;
                }
                WorkerEvent::BiosAttrsLoaded(res) => {
                    self.expert_loading = false;
                    let en = self.lang().is_en();
                    match res {
                        Ok(list) => {
                            self.toast_msg = if en {
                                format!("Loaded {} BIOS attributes", list.len())
                            } else {
                                format!("已读取 {} 项主板 BIOS 属性", list.len())
                            };
                            self.bios_all = list;
                        }
                        Err(e) => self.toast_msg = e,
                    }
                    need_repaint = true;
                }
                WorkerEvent::BaselineLoaded(b) => {
                    self.baseline = b;
                    need_repaint = true;
                }
                WorkerEvent::Toast(msg) => {
                    self.toast_msg = msg;
                    need_repaint = true;
                }
                WorkerEvent::Osd { text, accent } => {
                    self.pop_osd(&text, accent);
                }
            }
        }
        if need_repaint && self.visible {
            self.invalidate();
        }
    }

    pub(super) fn apply_slider_at(&mut self, id: &str, lx: f32) {
        let Some(sl) = self.surface.sliders.iter().find(|s| s.id == id).cloned() else {
            return;
        };
        let t = ((lx - sl.rect.left) / (sl.rect.right - sl.rect.left).max(1.0)).clamp(0.0, 1.0);
        let val = sl.min + t * (sl.max - sl.min);
        let mode_key = self.tuning_mode.key();
        let edit_ac = self.auto_edit_ac;
        match id {
            "sl_brightness" => {
                let pct = (val.round() as u8).clamp(5, 100);
                if self.status.brightness != pct {
                    self.status.brightness = pct;
                    self.worker.set_brightness_coalesced(pct);
                    self.invalidate();
                }
                return;
            }
            "sl_auto_brightness" => {
                let pct = ((val / 5.0).round() as u8 * 5).clamp(10, 100);
                self.ctrl.mutate_config_in_memory(|c| {
                    let rule = if edit_ac { &mut c.ac_auto } else { &mut c.dc_auto };
                    rule.set_brightness = true;
                    rule.brightness = pct;
                });
            }
            "sl_charge_start" => {
                let st = ((val / 5.0).round() as u32 * 5).clamp(50, 95);
                let stop = self.status.charge_stop.max(st + 5).min(100);
                self.status.charge_start = st;
                self.status.charge_stop = stop;
            }
            "sl_charge_stop" => {
                let sp = ((val / 5.0).round() as u32 * 5).clamp(55, 100);
                let start = self.status.charge_start.min(sp.saturating_sub(5)).max(50);
                self.status.charge_start = start;
                self.status.charge_stop = sp;
            }
            "sl_epp" => {
                let epp = ((val / 5.0).round() as u32 * 5).clamp(0, 100);
                self.ctrl.mutate_config_in_memory(|c| {
                    if let Some(p) = c.thermal_profiles.get_mut(mode_key) {
                        p.epp = epp;
                    }
                });
            }
            "sl_emax" => {
                let mhz = ((val / 200.0).round() as u32 * 200).min(3600);
                self.ctrl.mutate_config_in_memory(|c| {
                    if let Some(p) = c.thermal_profiles.get_mut(mode_key) {
                        p.e_max_mhz = mhz;
                    }
                });
            }
            "sl_pmax" => {
                let mhz = ((val / 200.0).round() as u32 * 200).min(4800);
                self.ctrl.mutate_config_in_memory(|c| {
                    if let Some(p) = c.thermal_profiles.get_mut(mode_key) {
                        p.p_max_mhz = mhz;
                    }
                });
            }
            _ => {}
        }
        self.invalidate();
    }

    pub(super) fn commit_slider(&mut self, id: &str) {
        let en = self.lang().is_en();
        match id {
            "sl_charge_start" | "sl_charge_stop" => {
                let st = self.status.charge_start;
                let sp = self.status.charge_stop;
                self.status.charge_mode = "Custom".into();
                self.toast_msg = if en {
                    format!("Applying charge limit {st}% ~ {sp}%...")
                } else {
                    format!("正在写入充电阈值 {st}% ~ {sp}%...")
                };
                self.worker.send(WorkerCmd::SetChargeCustom(st, sp));
            }
            "sl_epp" | "sl_emax" | "sl_pmax" | "sl_auto_brightness" => {
                let _ = self.ctrl.save_config();
                self.toast_msg = if en {
                    "Saved to config.json".into()
                } else {
                    "已自动保存至 config.json".into()
                };
            }
            _ => {}
        }
        self.invalidate();
    }

    pub(super) fn handle_click(&mut self, id: &str) {
        let en = self.lang().is_en();
        let on_ac = self.status.battery.as_ref().map(|b| b.power_online).unwrap_or(true);
        let edit_ac = self.auto_edit_ac;
        match id {
            "tab_main" => self.tab = Tab::Main,
            "tab_tuning" => self.tab = Tab::Tuning,
            "tab_auto" => self.tab = Tab::Auto,
            "tab_extra" => {
                self.tab = Tab::Extra;
                self.worker.send(WorkerCmd::LoadServices);
                self.worker.send(WorkerCmd::RefreshBaselineInfo);
            }

            // Confirm Modals
            "btn_expert_bios" => self.modal = ModalKind::ExpertBios,
            "btn_reset_cfg" => self.modal = ModalKind::ResetConfig,
            "btn_restore_base" => {
                self.baseline = self.ctrl.load_baseline();
                self.modal = ModalKind::RestoreBaseline;
            }
            "modal_cancel" => self.modal = ModalKind::None,
            "modal_expert_confirm" => {
                self.modal = ModalKind::None;
                self.expert_unlocked = true;
                self.tab = Tab::ExpertBios;
                if self.bios_all.is_empty() && !self.expert_loading {
                    self.expert_loading = true;
                    self.toast_msg = if en {
                        "Loading 100+ BIOS attributes in background...".into()
                    } else {
                        "正在后台枚举主板全部 BIOS 属性...".into()
                    };
                    self.worker.send(WorkerCmd::LoadAllBiosAttrs);
                }
            }
            "modal_reset_cfg_confirm" => {
                self.modal = ModalKind::None;
                self.toast_msg = if en {
                    "Resetting config.json...".into()
                } else {
                    "正在恢复软件默认配置...".into()
                };
                self.worker.send(WorkerCmd::ResetConfig);
            }
            "modal_restore_base_confirm" => {
                self.modal = ModalKind::None;
                self.toast_msg = if en {
                    "Restoring hardware, OS & GPU registry baseline...".into()
                } else {
                    "正在一键还原硬件、系统与显卡注册表初始状态...".into()
                };
                self.worker.send(WorkerCmd::RestoreBaseline);
            }

            // Main Tab
            "th_quiet" | "th_cool" | "th_optimized" | "th_ultra" => {
                let m = match id {
                    "th_quiet" => ThermalMode::Quiet,
                    "th_cool" => ThermalMode::Cool,
                    "th_optimized" => ThermalMode::Optimized,
                    _ => ThermalMode::Ultra,
                };
                self.status.thermal_mode = m.key().into();
                self.status.thermal_zh = m.zh_name().into();
                let show_osd = self.ctrl.config_snapshot().osd.show_on_mode_change;
                self.worker.send(WorkerCmd::SetThermal {
                    mode: m,
                    on_ac,
                    show_osd,
                });
            }
            "gpu_d3" => self.worker.send(WorkerCmd::PrepareGpuD3Sleep),
            "gpu_eco" => self.worker.send(WorkerCmd::SetGpuEco(true)),
            "gpu_std" => self.worker.send(WorkerCmd::SetGpuEco(false)),
            "gpu_opt" => {
                self.ctrl.enable_gpu_auto_optimized();
                self.toast_msg = if en {
                    "GPU Auto-Optimize: D3 Sleep (0W) on Battery / Standard on AC".into()
                } else {
                    "已开启显卡自动优化 (拔电 D3 休眠 0W / 插电混合)".into()
                };
            }

            // GPU Dispatch Center Modal
            "gpu_kill" => {
                self.modal = ModalKind::GpuDispatch;
                self.gpu_modal_tab = if self.status.gpu.is_awake {
                    GpuModalTab::Discrete
                } else {
                    GpuModalTab::Integrated
                };
                self.gpu_apps_loading = true;
                self.gpu_apps_scroll = 0;
                self.worker.send(WorkerCmd::LoadGpuDispatch {
                    scope: self.current_gpu_scope(),
                });
            }
            "gpu_tab_dgpu" => {
                self.gpu_modal_tab = GpuModalTab::Discrete;
                self.gpu_apps_loading = true;
                self.gpu_apps_scroll = 0;
                self.worker.send(WorkerCmd::LoadGpuDispatch {
                    scope: GpuProcessScope::Discrete,
                });
            }
            "gpu_tab_igpu" => {
                self.gpu_modal_tab = GpuModalTab::Integrated;
                self.gpu_apps_loading = true;
                self.gpu_apps_scroll = 0;
                self.worker.send(WorkerCmd::LoadGpuDispatch {
                    scope: GpuProcessScope::Integrated,
                });
            }
            "gpu_tab_rules" => {
                self.gpu_modal_tab = GpuModalTab::Rules;
                self.gpu_apps_loading = true;
                self.gpu_apps_scroll = 0;
                self.worker.send(WorkerCmd::LoadGpuDispatch {
                    scope: GpuProcessScope::Discrete,
                });
            }
            "gpu_modal_refresh" => {
                self.gpu_apps_loading = true;
                self.worker.send(WorkerCmd::LoadGpuDispatch {
                    scope: self.current_gpu_scope(),
                });
            }
            "gpu_modal_kill_all" => {
                if self.gpu_modal_tab == GpuModalTab::Discrete && !self.gpu_apps.is_empty() {
                    self.gpu_apps_loading = true;
                    self.worker.send(WorkerCmd::KillGpuApps);
                }
            }
            "gpu_modal_restore_reg" => {
                if self.gpu_backup_count.is_some() {
                    self.gpu_apps_loading = true;
                    self.worker.send(WorkerCmd::RestoreGpuPrefsRegistry {
                        reload_scope: self.current_gpu_scope(),
                    });
                } else {
                    self.toast_msg = if en {
                        "No GPU registry edits made by D-Helper yet".into()
                    } else {
                        "D-Helper 尚未修改过注册表，无需还原".into()
                    };
                }
            }
            "gpu_apps_prev" => {
                self.gpu_apps_scroll = self.gpu_apps_scroll.saturating_sub(6);
            }
            "gpu_apps_next" => {
                if self.gpu_apps_scroll + 6 < self.gpu_modal_item_count() {
                    self.gpu_apps_scroll += 6;
                }
            }

            // Screen / Charge / Keyboard / Sensor / Footer
            "hz_low" => {
                let target = self.caps.refresh_low_hz;
                if let Some(d) = self.status.display.as_mut() {
                    d.refresh_hz = target;
                }
                self.worker.send(WorkerCmd::SetRefresh(target));
            }
            "hz_high" => {
                let target = self.caps.refresh_high_hz;
                if let Some(d) = self.status.display.as_mut() {
                    d.refresh_hz = target;
                }
                self.worker.send(WorkerCmd::SetRefresh(target));
            }
            "hz_auto" => {
                let low = self.caps.refresh_low_hz;
                let high = self.caps.refresh_high_hz;
                let enabled = self.ctrl.update_config(|c| {
                    c.ui.refresh_auto = !c.ui.refresh_auto;
                    c.ac_auto.set_refresh = c.ui.refresh_auto;
                    c.ac_auto.refresh_hz = high;
                    c.dc_auto.set_refresh = c.ui.refresh_auto;
                    c.dc_auto.refresh_hz = low;
                    c.ui.refresh_auto
                });
                self.toast_msg = if enabled {
                    if en {
                        format!("Auto Refresh ON (AC {high}Hz / DC {low}Hz)")
                    } else {
                        format!("已开启自动刷新率 (插电 {high}Hz / 拔电 {low}Hz)")
                    }
                } else if en {
                    "Auto Refresh OFF".into()
                } else {
                    "已关闭自动刷新率".into()
                };
            }
            "btn_screen_off" => {
                self.hide_panel(false);
                self.ctrl.turn_off_display();
                return;
            }
            "chg_custom" => {
                let b = self.ctrl.config_snapshot().battery;
                self.status.charge_mode = "Custom".into();
                self.worker.send(WorkerCmd::SetChargeCustom(b.custom_start, b.custom_stop));
            }
            "chg_full" => {
                self.status.charge_mode = "Standard".into();
                self.worker.send(WorkerCmd::SetChargeTempFull);
            }
            "chg_express" => {
                self.status.charge_mode = "Express".into();
                self.worker.send(WorkerCmd::SetChargeExpress);
            }
            "kbd_off" | "kbd_dim" | "kbd_bright" => {
                let lv = &id[4..];
                self.status.kbd_backlight = match lv {
                    "off" => "Disabled",
                    "dim" => "Dim",
                    _ => "Bright",
                }
                .into();
                self.worker.send(WorkerCmd::SetKbd(lv.to_string()));
            }
            "btn_sensor_toggle" => {
                let target = !self.status.motion_sensor.enabled;
                self.status.motion_sensor.enabled = target;
                self.worker.send(WorkerCmd::SetMotionSensor(target));
            }
            "btn_autostart" => {
                let install = !self.status.autostart;
                self.status.autostart = install;
                self.worker.send(WorkerCmd::SetAutostart(install));
            }
            "btn_quit" => {
                self.request_quit();
                return;
            }

            // Tuning Tab
            "tune_quiet" => self.tuning_mode = ThermalMode::Quiet,
            "tune_cool" => self.tuning_mode = ThermalMode::Cool,
            "tune_optimized" => self.tuning_mode = ThermalMode::Optimized,
            "tune_ultra" => self.tuning_mode = ThermalMode::Ultra,
            "tune_toggle_cpu" => {
                let key = self.tuning_mode.key();
                self.ctrl.update_config(|c| {
                    if let Some(p) = c.thermal_profiles.get_mut(key) {
                        p.apply_cpu_tuning = !p.apply_cpu_tuning;
                    }
                });
            }
            "tune_cycle_overlay" => {
                let key = self.tuning_mode.key();
                self.ctrl.update_config(|c| {
                    if let Some(p) = c.thermal_profiles.get_mut(key) {
                        p.overlay = match p.overlay.as_str() {
                            "none" => "efficiency",
                            "efficiency" => "balanced",
                            "balanced" => "performance",
                            _ => "none",
                        }
                        .into();
                    }
                });
            }
            "tune_cycle_boost" => {
                let key = self.tuning_mode.key();
                self.ctrl.update_config(|c| {
                    if let Some(p) = c.thermal_profiles.get_mut(key) {
                        p.turbo_boost = match p.turbo_boost {
                            0 => 2,
                            2 => 3,
                            3 => 1,
                            _ => 0,
                        };
                    }
                });
            }
            "tune_cycle_sched" => {
                let key = self.tuning_mode.key();
                self.ctrl.update_config(|c| {
                    if let Some(p) = c.thermal_profiles.get_mut(key) {
                        p.sched_policy = match p.sched_policy {
                            5 => 4,
                            4 => 3,
                            _ => 5,
                        };
                    }
                });
            }
            "tune_apply_p4" => self.worker.send(WorkerCmd::ApplyP4),
            "tune_apply_p0" => self.worker.send(WorkerCmd::ApplyP0),
            "tune_apply_now" => {
                let m = self.tuning_mode;
                self.status.thermal_mode = m.key().into();
                self.worker.send(WorkerCmd::SetThermal {
                    mode: m,
                    on_ac,
                    show_osd: false,
                });
            }

            // Power Automation Tab
            "auto_sel_dc" => self.auto_edit_ac = false,
            "auto_sel_ac" => self.auto_edit_ac = true,
            "auto_toggle_enabled" => {
                self.ctrl.update_config(|c| {
                    let r = if edit_ac { &mut c.ac_auto } else { &mut c.dc_auto };
                    r.enabled = !r.enabled;
                });
            }
            "auto_cycle_thermal" => {
                self.ctrl.update_config(|c| {
                    let r = if edit_ac { &mut c.ac_auto } else { &mut c.dc_auto };
                    if !r.set_thermal {
                        r.set_thermal = true;
                        r.thermal_mode = "quiet".into();
                    } else {
                        match r.thermal_mode.as_str() {
                            "quiet" => r.thermal_mode = "cool".into(),
                            "cool" => r.thermal_mode = "optimized".into(),
                            "optimized" => r.thermal_mode = "ultra".into(),
                            _ => r.set_thermal = false,
                        }
                    }
                });
            }
            "auto_cycle_refresh" => {
                if !self.caps.has_multi_refresh {
                    return;
                }
                let mut rates: Vec<u32> = self
                    .status
                    .display
                    .as_ref()
                    .map(|d| d.supported_rates.iter().copied().filter(|&r| r >= 60).collect())
                    .unwrap_or_else(|| vec![self.caps.refresh_low_hz, self.caps.refresh_high_hz]);
                if rates.is_empty() {
                    rates = vec![self.caps.refresh_low_hz, self.caps.refresh_high_hz];
                }
                self.ctrl.update_config(|c| {
                    let r = if edit_ac { &mut c.ac_auto } else { &mut c.dc_auto };
                    if !r.set_refresh {
                        r.set_refresh = true;
                        r.refresh_hz = rates[0];
                    } else if let Some(pos) = rates.iter().position(|&x| x == r.refresh_hz) {
                        if pos + 1 < rates.len() {
                            r.refresh_hz = rates[pos + 1];
                        } else {
                            r.set_refresh = false;
                        }
                    } else {
                        r.refresh_hz = rates[0];
                    }
                });
            }
            "auto_cycle_gpu" => {
                if !self.caps.has_dgpu {
                    return;
                }
                self.ctrl.update_config(|c| {
                    let r = if edit_ac { &mut c.ac_auto } else { &mut c.dc_auto };
                    if !r.set_gpu_mode {
                        r.set_gpu_mode = true;
                        r.gpu_mode = "d3_sleep".into();
                    } else {
                        match r.gpu_mode.as_str() {
                            "d3_sleep" => r.gpu_mode = "kill_apps".into(),
                            "kill_apps" => r.gpu_mode = "standard".into(),
                            "standard" => r.gpu_mode = "eco".into(),
                            _ => r.set_gpu_mode = false,
                        }
                    }
                });
            }
            "auto_cycle_cpu" => {
                self.ctrl.update_config(|c| {
                    let r = if edit_ac { &mut c.ac_auto } else { &mut c.dc_auto };
                    r.cpu_preset = match r.cpu_preset.as_str() {
                        "none" => "p4",
                        "p4" => "p0",
                        _ => "none",
                    }
                    .into();
                });
            }
            "auto_cycle_kbd" => {
                self.ctrl.update_config(|c| {
                    let r = if edit_ac { &mut c.ac_auto } else { &mut c.dc_auto };
                    if !r.set_kbd_timeout {
                        r.set_kbd_timeout = true;
                        r.kbd_timeout = "10s".into();
                    } else {
                        match r.kbd_timeout.as_str() {
                            "10s" => r.kbd_timeout = "30s".into(),
                            "30s" => r.kbd_timeout = "1m".into(),
                            "1m" => r.kbd_timeout = "5m".into(),
                            "5m" => r.kbd_timeout = "Never".into(),
                            _ => r.set_kbd_timeout = false,
                        }
                    }
                });
            }
            "auto_toggle_brightness" => {
                self.ctrl.update_config(|c| {
                    let r = if edit_ac { &mut c.ac_auto } else { &mut c.dc_auto };
                    r.set_brightness = !r.set_brightness;
                });
            }
            "auto_apply_now" => {
                self.worker.send(WorkerCmd::ApplyAutoPreset(edit_ac));
            }

            // Settings / Extra Tab
            "ext_cycle_theme" => {
                let next = self.ctrl.update_config(|c| {
                    c.ui.theme = match c.ui.theme.as_str() {
                        "system" => "dark",
                        "dark" => "light",
                        _ => "system",
                    }
                    .into();
                    c.ui.theme.clone()
                });
                self.sync_theme();
                self.toast_msg = if en {
                    format!("Theme switched to: {next}")
                } else {
                    format!("外观主题已切换: {next}")
                };
            }
            "ext_cycle_lang" => {
                let next = self.ctrl.update_config(|c| {
                    c.ui.language = match c.ui.language.as_str() {
                        "auto" => "zh",
                        "zh" => "en",
                        _ => "auto",
                    }
                    .into();
                    c.ui.language.clone()
                });
                self.sync_tray_tip();
                self.toast_msg = if self.lang().is_en() {
                    format!("Language set to: {next}")
                } else {
                    format!("界面语言已切换: {next}")
                };
            }
            "ext_toggle_fnt_mem" => {
                self.ctrl.update_config(|c| {
                    c.osd.fnt_restore_previous = !c.osd.fnt_restore_previous;
                });
            }
            "ext_toggle_osd" => {
                self.ctrl.update_config(|c| c.osd.enabled = !c.osd.enabled);
            }
            "ext_toggle_api" => {
                self.ctrl.update_config(|c| c.api.enabled = !c.api.enabled);
                self.toast_msg = if en {
                    "HTTP API toggle saved (restart app to apply)".into()
                } else {
                    "HTTP API 开关已保存（重启软件生效）".into()
                };
            }
            "ext_toggle_blur" => {
                self.ctrl.update_config(|c| c.ui.hide_on_blur = !c.ui.hide_on_blur);
            }
            "ext_bios_lid" | "ext_bios_wakeac" | "ext_bios_cam" | "ext_bios_mic" | "ext_bios_bt"
            | "ext_bios_fnlock" => {
                let attr = match id {
                    "ext_bios_lid" => "PowerOnLidOpen",
                    "ext_bios_wakeac" => "WakeOnAc",
                    "ext_bios_cam" => "Camera",
                    "ext_bios_mic" => "Microphone",
                    "ext_bios_bt" => "BluetoothDevice",
                    _ => "FnLock",
                };
                self.worker.send(WorkerCmd::ToggleSafeBios(attr.to_string()));
            }
            "exp_prev" => self.expert_scroll = self.expert_scroll.saturating_sub(10),
            "exp_next" => {
                if self.expert_scroll + 10 < self.bios_all.len() {
                    self.expert_scroll += 10;
                }
            }

            // Dynamic Prefixed Actions (Services & GPU Dispatch Rows)
            _ => {
                if let Some(svc_name) = id.strip_prefix("svc_toggle_") {
                    if let Some(s) = self.services.iter().find(|x| x.name == svc_name).cloned() {
                        self.worker.send(WorkerCmd::ControlService {
                            name: s.name,
                            start: !s.running,
                        });
                    }
                } else if let Some(idx_s) = id.strip_prefix("gpu_app_kill_") {
                    if let Ok(idx) = idx_s.parse::<usize>() {
                        if let Some(app) = self.gpu_apps.get(idx).cloned() {
                            self.gpu_apps_loading = true;
                            self.worker.send(WorkerCmd::KillGpuAppGroup {
                                pids: app.pids,
                                name: app.name,
                                reload_scope: self.current_gpu_scope(),
                            });
                        }
                    }
                } else if let Some(idx_s) = id.strip_prefix("gpu_app_pref_") {
                    if let Ok(idx) = idx_s.parse::<usize>() {
                        if let Some(app) = self.gpu_apps.get(idx).cloned() {
                            if !app.exe_path.is_empty() {
                                self.worker.send(WorkerCmd::SetAppGpuPreference {
                                    target: app.exe_path,
                                    name: app.name,
                                    pref: app.preference.next_cycle(),
                                    reload_scope: self.current_gpu_scope(),
                                });
                            }
                        }
                    }
                } else if let Some(idx_s) = id.strip_prefix("gpu_rule_pref_") {
                    if let Ok(idx) = idx_s.parse::<usize>() {
                        if let Some(rule) = self.gpu_rules.get(idx).cloned() {
                            self.worker.send(WorkerCmd::SetAppGpuPreference {
                                target: rule.target,
                                name: rule.display_name,
                                pref: rule.preference.next_cycle(),
                                reload_scope: self.current_gpu_scope(),
                            });
                        }
                    }
                } else if let Some(idx_s) = id.strip_prefix("gpu_rule_del_") {
                    if let Ok(idx) = idx_s.parse::<usize>() {
                        if let Some(rule) = self.gpu_rules.get(idx).cloned() {
                            self.worker.send(WorkerCmd::SetAppGpuPreference {
                                target: rule.target,
                                name: rule.display_name,
                                pref: GpuPreference::Auto,
                                reload_scope: self.current_gpu_scope(),
                            });
                        }
                    }
                }
            }
        }
        self.invalidate();
    }

    pub(super) fn handle_tray_action(&mut self, action: TrayAction) {
        match action {
            TrayAction::ShowPanel => self.show_panel(),
            TrayAction::ThermalQuiet => self.handle_click("th_quiet"),
            TrayAction::ThermalCool => self.handle_click("th_cool"),
            TrayAction::ThermalOptimized => self.handle_click("th_optimized"),
            TrayAction::ThermalUltra => self.handle_click("th_ultra"),
            TrayAction::RefreshLow => self.handle_click("hz_low"),
            TrayAction::RefreshHigh => self.handle_click("hz_high"),
            TrayAction::Quit => self.request_quit(),
        }
    }
}
