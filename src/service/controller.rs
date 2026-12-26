use crate::domain::baseline::HardwareBaseline;
use crate::domain::capabilities::{
    pick_refresh_bounds, short_gpu_name, DeviceCapabilities, ProbeReport, SystemIdentity,
};
use crate::domain::config::AppConfig;
use crate::domain::i18n::{thermal_name, Lang};
use crate::domain::model_profile::ModelProfile;
use crate::domain::types::{
    is_dangerous_bios_attr, BiosAttrWithRisk, FanReading, FullStatusSnapshot, GpuAppEntry,
    GpuStatus, SensorStatus, ServiceInfo, TempReading, ThermalMode, UefiNvramInfo,
};
use crate::hal::{dell_wmi, device, display, nvram, power, probe, wmi_client::ComGuard};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

const BASELINE_SAFE_BIOS_ATTRS: &[&str] = &[
    "PowerOnLidOpen",
    "WakeOnAc",
    "FnLock",
    "Camera",
    "Microphone",
    "BluetoothDevice",
];

/// Single source of truth for all hardware operations, caching, config persistence, baseline restore,
/// smart Fn+T memory toggle, and safety guards.
#[derive(Clone)]
pub struct HardwareController {
    cfg: Arc<Mutex<AppConfig>>,
    /// Lock-free-IO charge cache: NEVER hold this mutex across slow (~4.5s) SMM WMI calls!
    charge_cache: Arc<Mutex<(String, u32, u32)>>,
    /// Cached Task Scheduler autostart flag so GUI/API polling never spawns schtasks.exe
    autostart_cache: Arc<AtomicBool>,
    /// Last observed non-Ultra thermal mode (used by Smart Fn+T to restore previous mode on 2nd press)
    last_non_ultra: Arc<Mutex<ThermalMode>>,
    /// Exact mode captured right when Fn+T entered Ultra Performance
    fnt_saved_mode: Arc<Mutex<Option<ThermalMode>>>,
    /// Lazily probed SystemIdentity + matched ModelProfile (populated once per process)
    identity_profile: Arc<OnceLock<(SystemIdentity, ModelProfile, &'static str)>>,
}

impl HardwareController {
    pub fn new(cfg: AppConfig) -> Self {
        let initial_charge = (
            if cfg.battery.temp_full_active {
                "Standard".to_string()
            } else {
                "Custom".to_string()
            },
            cfg.battery.custom_start,
            cfg.battery.custom_stop,
        );
        Self {
            cfg: Arc::new(Mutex::new(cfg)),
            charge_cache: Arc::new(Mutex::new(initial_charge)),
            autostart_cache: Arc::new(AtomicBool::new(false)),
            last_non_ultra: Arc::new(Mutex::new(ThermalMode::Optimized)),
            fnt_saved_mode: Arc::new(Mutex::new(None)),
            identity_profile: Arc::new(OnceLock::new()),
        }
    }

    pub fn load_default() -> Self {
        Self::new(AppConfig::load())
    }

    pub fn identity_and_profile(&self) -> &(SystemIdentity, ModelProfile, &'static str) {
        self.identity_profile.get_or_init(|| {
            let id = probe::read_system_identity();
            let (prof, how) = ModelProfile::resolve(&id.baseboard_sku, &id.model);
            (id, prof, how)
        })
    }

    pub fn system_identity(&self) -> SystemIdentity {
        self.identity_and_profile().0.clone()
    }

    pub fn model_profile(&self) -> ModelProfile {
        self.identity_and_profile().1.clone()
    }

    pub fn derive_capabilities(&self, st: &FullStatusSnapshot) -> DeviceCapabilities {
        let (id, prof, _) = self.identity_and_profile();
        DeviceCapabilities::derive(
            id,
            prof,
            &st.gpu,
            st.display.as_ref(),
            &st.motion_sensor,
            st.supported_mask,
        )
    }

    /// Generates a sanitized hardware diagnostic report (`d-helper probe` / `GET /api/probe`) for GitHub PRs
    pub fn build_probe_report(&self) -> ProbeReport {
        let (id, prof, how) = self.identity_and_profile();
        let st = self.status_cached();
        let (low_hz, high_hz, multi_hz) = pick_refresh_bounds(st.display.as_ref());
        let bios_attr_count = dell_wmi::bios_list_all().map(|v| v.len()).unwrap_or(0);
        ProbeReport {
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            identity: id.clone(),
            matched_profile_id: prof.id.clone(),
            matched_profile_name: prof.display_name.clone(),
            match_method: (*how).to_string(),
            profile_verified: prof.verified,
            thermal_supported_mask: st.supported_mask,
            dgpu_present: st.gpu.present,
            dgpu_name: st.gpu.name.clone(),
            dgpu_short_name: short_gpu_name(&st.gpu.name),
            display: st.display.clone(),
            refresh_low_hz: low_hz,
            refresh_high_hz: high_hz,
            multi_refresh_supported: multi_hz,
            motion_sensor_present: st.motion_sensor.present,
            motion_sensor_name: st.motion_sensor.name.clone(),
            nvram_offsets_configured: prof.nvram_offsets.is_some(),
            fan_count: st.fans.len(),
            temp_sensor_count: st.temps.len(),
            bios_attr_count,
        }
    }

    pub fn config_snapshot(&self) -> AppConfig {
        self.cfg.lock().unwrap().clone()
    }

    pub fn current_lang(&self) -> Lang {
        Lang::resolve(&self.cfg.lock().unwrap().ui.language)
    }

    pub fn update_config<F, R>(&self, f: F) -> R
    where
        F: FnOnce(&mut AppConfig) -> R,
    {
        let mut guard = self.cfg.lock().unwrap();
        let r = f(&mut guard);
        let _ = guard.save();
        r
    }

    /// Mutate in-memory config without disk write (e.g., while dragging a slider).
    pub fn mutate_config_in_memory<F>(&self, f: F)
    where
        F: FnOnce(&mut AppConfig),
    {
        let mut guard = self.cfg.lock().unwrap();
        f(&mut guard);
    }

    pub fn save_config(&self) -> Result<(), String> {
        self.cfg.lock().unwrap().save()
    }

    /// Reset ONLY software configuration (config.json) back to factory defaults without touching hardware baseline.
    pub fn reset_config_to_defaults(&self) -> Result<AppConfig, String> {
        let def = AppConfig::default();
        def.save()?;
        *self.cfg.lock().unwrap() = def.clone();
        Ok(def)
    }

    // ------------------------------------------------------------------------
    // Pre-Modification Baseline Capture & Full Pre-Uninstall Restore
    // ------------------------------------------------------------------------

    pub fn load_baseline(&self) -> Option<HardwareBaseline> {
        HardwareBaseline::load()
    }

    pub fn capture_baseline(&self) -> Result<HardwareBaseline, String> {
        let st = self.status_full();
        let safe_attrs = dell_wmi::bios_get_attrs_batch(BASELINE_SAFE_BIOS_ATTRS);
        let b = HardwareBaseline {
            captured_unix_secs: HardwareBaseline::now_unix_secs(),
            thermal_mode: if st.thermal_mode == "unknown" {
                "optimized".into()
            } else {
                st.thermal_mode
            },
            power_overlay: if st.power_overlay == "unknown" {
                "balanced".into()
            } else {
                st.power_overlay
            },
            charge_mode: st.charge_mode,
            charge_start: st.charge_start,
            charge_stop: st.charge_stop,
            refresh_hz: st.display.as_ref().map(|d| d.refresh_hz).unwrap_or(165),
            brightness: st.brightness,
            kbd_backlight: st.kbd_backlight,
            gpu_enabled: st.gpu.enabled,
            motion_sensor_enabled: st.motion_sensor.enabled,
            safe_bios_attrs: safe_attrs,
        };
        b.save()?;
        Ok(b)
    }

    /// Captures baseline.json automatically on first launch in background (never overwrites existing baseline!)
    pub fn ensure_baseline_captured_async(&self) {
        if HardwareBaseline::exists() {
            return;
        }
        let me = self.clone();
        std::thread::spawn(move || {
            let _com = ComGuard::init();
            let _ = me.capture_baseline();
        });
    }

    /// Restores ALL hardware & OS settings back to the pre-modification baseline (safe pre-uninstall reset!)
    pub fn restore_baseline(&self) -> Result<String, String> {
        let b = HardwareBaseline::load().ok_or_else(|| -> String {
            if self.current_lang().is_en() {
                "No baseline.json found yet; please wait for initial capture or run `d-helper baseline capture`".to_string()
            } else {
                "尚未找到 baseline.json 基线快照，请等待后台抓拍完成或运行 d-helper baseline capture".to_string()
            }
        })?;

        let mut notes = Vec::new();

        if let Some(m) = ThermalMode::from_str(&b.thermal_mode) {
            if self.set_thermal(m, false, None).is_ok() {
                notes.push(format!("thermal={}", m.key()));
            }
        }
        if !b.power_overlay.is_empty() && b.power_overlay != "unknown" {
            let _ = power::set_power_overlay(&b.power_overlay);
        }
        let _ = power::apply_p0_dc_default();
        notes.push("cpu=P0".into());

        if b.charge_mode != "N/A" {
            let _ = self.set_charge_mode(
                &b.charge_mode,
                Some(b.charge_start),
                Some(b.charge_stop),
            );
            notes.push(format!("charge={}({}~{}%)", b.charge_mode, b.charge_start, b.charge_stop));
        }
        if b.refresh_hz >= 48 {
            let _ = display::set_refresh_rate(b.refresh_hz);
        }
        let _ = dell_wmi::brightness_set(b.brightness);
        if b.kbd_backlight != "Unknown" {
            let _ = self.set_kbd_backlight(&b.kbd_backlight);
        }
        if self.get_gpu_status().present {
            let _ = device::set_gpu_eco_mode(!b.gpu_enabled);
        }
        let sensor_quirk = self.model_profile().motion_sensor;
        if device::get_motion_sensor_status_for(&sensor_quirk).present {
            let _ = device::set_motion_sensor_enabled_for(&sensor_quirk, b.motion_sensor_enabled);
        }
        for (attr, val) in &b.safe_bios_attrs {
            let _ = self.set_bios_attr_guarded(attr, val, false);
        }
        // Always remove D-Helper autostart task so uninstall leaves zero scheduled tasks behind
        let _ = self.autostart_remove();
        let _ = self.reset_config_to_defaults();

        Ok(notes.join(", "))
    }

    // ------------------------------------------------------------------------
    // Smart Fn+T Memory Engine (Press once -> Ultra; Press again -> Restore exact previous mode!)
    // ------------------------------------------------------------------------

    pub fn remember_non_ultra(&self, mode: ThermalMode) {
        if mode != ThermalMode::Ultra {
            *self.last_non_ultra.lock().unwrap() = mode;
        }
    }

    pub fn decide_fnt_restore_target(&self, restore_enabled: bool) -> Option<ThermalMode> {
        let saved = self.fnt_saved_mode.lock().unwrap().take();
        if !restore_enabled {
            return None;
        }
        saved.filter(|&m| m != ThermalMode::Ultra)
    }

    pub fn handle_fnt_event(&self, ultra_on: bool) -> (String, (f32, f32, f32)) {
        let lang = self.current_lang();
        let cfg = self.config_snapshot();
        if ultra_on {
            let prev = *self.last_non_ultra.lock().unwrap();
            *self.fnt_saved_mode.lock().unwrap() = Some(prev);
            // Sync Ultra profile overlay/CPU if configured
            if let Some(p) = cfg.thermal_profiles.get("ultra") {
                if !p.overlay.is_empty() && p.overlay != "none" {
                    let _ = power::set_power_overlay(&p.overlay);
                }
                if p.apply_cpu_tuning {
                    let ac = self.is_power_online(true);
                    let _ = power::apply_cpu_profile(p, ac);
                }
            }
            let prev_lbl = thermal_name(lang, prev);
            let txt = if lang.is_en() {
                if cfg.osd.fnt_restore_previous {
                    format!("🚀 Ultra ON · Press Fn+T to restore {prev_lbl}")
                } else {
                    "🚀 Ultra Performance Mode ON".into()
                }
            } else if cfg.osd.fnt_restore_previous {
                format!("🚀 超高性能已开启 · 再按 Fn+T 恢复「{prev_lbl}」")
            } else {
                "🚀 超高性能模式已开启 (极速)".into()
            };
            (txt, (1.0, 0.165, 0.165))
        } else {
            let target = self
                .decide_fnt_restore_target(cfg.osd.fnt_restore_previous)
                .unwrap_or(ThermalMode::Optimized);
            // If previous mode was Quiet or Cool, override Dell BIOS's hardcoded Optimized!
            if target != ThermalMode::Optimized {
                let _ = self.set_thermal(target, true, None);
            } else {
                // Apply Optimized profile overlay if configured
                if let Some(p) = cfg.thermal_profiles.get("optimized") {
                    if !p.overlay.is_empty() && p.overlay != "none" {
                        let _ = power::set_power_overlay(&p.overlay);
                    }
                }
            }
            let lbl = thermal_name(lang, target);
            let txt = if lang.is_en() {
                format!("↩️ Ultra OFF · Restored {lbl}")
            } else {
                format!("↩️ 超高性能已关闭 · 已恢复「{lbl}」")
            };
            let accent = match target {
                ThermalMode::Quiet => (0.024, 0.706, 0.541),
                _ => (0.227, 0.682, 0.937),
            };
            (txt, accent)
        }
    }

    // ------------------------------------------------------------------------
    // Lock-free-IO Charge Cache & Status Snapshots
    // ------------------------------------------------------------------------

    pub fn cached_charge(&self) -> (String, u32, u32) {
        self.charge_cache.lock().unwrap().clone()
    }

    pub fn update_charge_cache(&self, mode: String, start: u32, stop: u32) {
        *self.charge_cache.lock().unwrap() = (mode, start, stop);
    }

    /// Synchronously queries SMM BIOS charge triplet WITHOUT holding the mutex during WMI I/O.
    pub fn refresh_charge_cache(&self) -> (String, u32, u32) {
        let fresh = dell_wmi::bios_get_charge_triplet();
        *self.charge_cache.lock().unwrap() = fresh.clone();
        fresh
    }

    /// Non-blocking background sync of SMM charge triplet and autostart state.
    pub fn refresh_charge_cache_async(&self) {
        let me = self.clone();
        std::thread::spawn(move || {
            let _com = ComGuard::init();
            let auto = power::autostart_status();
            me.autostart_cache.store(auto, Ordering::Relaxed);
            let _ = me.refresh_charge_cache();
        });
    }

    /// Fast telemetry snapshot using cached BIOS charge & autostart state.
    pub fn status_cached(&self) -> FullStatusSnapshot {
        let (mode, start, stop) = self.cached_charge();
        let autostart = self.autostart_cache.load(Ordering::Relaxed);
        self.collect_status_with_charge(mode, start, stop, autostart)
    }

    /// Full snapshot including live SMM BIOS charge & Task Scheduler query (~4.5s).
    pub fn status_full(&self) -> FullStatusSnapshot {
        let (mode, start, stop) = self.refresh_charge_cache();
        let autostart = self.autostart_status();
        self.collect_status_with_charge(mode, start, stop, autostart)
    }

    fn collect_status_with_charge(
        &self,
        charge_mode: String,
        charge_start: u32,
        charge_stop: u32,
        autostart: bool,
    ) -> FullStatusSnapshot {
        let bundle = dell_wmi::collect_root_wmi_bundle();
        let (thermal_mode, thermal_zh, thermal_mask, supported_mask) = match bundle.thermal {
            Some((m, sup)) => {
                self.remember_non_ultra(m);
                (m.key().to_string(), m.zh_name().to_string(), m.to_mask(), sup)
            }
            None => ("unknown".into(), "未知".into(), 0, 0),
        };
        let display = display::get_display_info().ok();
        let gpu = device::get_discrete_gpu_status();
        let sensor_quirk = self.model_profile().motion_sensor;
        let motion_sensor = device::get_motion_sensor_status_for(&sensor_quirk);
        let power_overlay = power::get_power_overlay();

        FullStatusSnapshot {
            thermal_mode,
            thermal_zh,
            thermal_mask,
            supported_mask,
            power_overlay,
            fans: bundle.fans,
            temps: bundle.temps,
            battery: bundle.battery,
            charge_mode,
            charge_start,
            charge_stop,
            kbd_backlight: bundle.kbd_backlight,
            brightness: bundle.brightness,
            display,
            gpu,
            motion_sensor,
            autostart,
        }
    }

    pub fn is_power_online(&self, fallback: bool) -> bool {
        dell_wmi::battery_telemetry()
            .map(|b| b.power_online)
            .unwrap_or(fallback)
    }

    // ------------------------------------------------------------------------
    // AC / DC Power Automation Preset Executor (Shared by AutomationEngine & UI Test Button)
    // ------------------------------------------------------------------------

    pub fn apply_power_auto_preset(&self, on_ac: bool, force_even_if_disabled: bool) -> bool {
        let cfg = self.config_snapshot();
        let auto = if on_ac { &cfg.ac_auto } else { &cfg.dc_auto };
        if !auto.enabled && !force_even_if_disabled {
            return false;
        }
        if auto.set_thermal {
            if let Some(m) = ThermalMode::from_str(&auto.thermal_mode) {
                let _ = self.set_thermal(m, true, Some(on_ac));
            }
        }
        match auto.cpu_preset.as_str() {
            "p4" => {
                let _ = self.apply_p4_dc_sweetspot();
            }
            "p0" => {
                let _ = power::apply_p0_dc_default();
            }
            _ => {}
        }
        if auto.set_refresh {
            let _ = display::set_refresh_rate(auto.refresh_hz);
        }
        if auto.set_brightness {
            let _ = dell_wmi::brightness_set(auto.brightness);
        }
        if auto.set_gpu_mode {
            match auto.gpu_mode.as_str() {
                "d3_sleep" => {
                    let _ = self.enter_gpu_d3_sleep(false);
                }
                "eco" => {
                    let _ = device::set_gpu_eco_mode(true);
                }
                "standard" => {
                    let _ = device::set_gpu_eco_mode(false);
                }
                "kill_apps" => {
                    let _ = device::kill_gpu_apps();
                }
                _ => {}
            }
        }
        if auto.set_kbd_timeout && !auto.kbd_timeout.is_empty() {
            let src = if on_ac { "ac" } else { "batt" };
            let _ = self.set_kbd_timeout(src, &auto.kbd_timeout);
        }
        if !on_ac && cfg.battery.temp_full_active && cfg.battery.auto_restore_after_full {
            let _ = self.set_charge_mode(
                "custom",
                Some(cfg.battery.custom_start),
                Some(cfg.battery.custom_stop),
            );
        }
        true
    }

    // ------------------------------------------------------------------------
    // Thermal & Power Controls
    // ------------------------------------------------------------------------

    pub fn set_thermal(
        &self,
        mode: ThermalMode,
        with_profile: bool,
        on_ac: Option<bool>,
    ) -> Result<(), String> {
        self.remember_non_ultra(mode);
        dell_wmi::set_thermal_mode(mode)?;
        if with_profile {
            let cfg = self.config_snapshot();
            let ac = on_ac.unwrap_or_else(|| self.is_power_online(true));
            if let Some(p) = cfg.thermal_profiles.get(mode.key()) {
                if !p.overlay.is_empty() && p.overlay != "none" {
                    let _ = power::set_power_overlay(&p.overlay);
                }
                if p.apply_cpu_tuning {
                    let _ = power::apply_cpu_profile(p, ac);
                }
                if !p.on_enter_cmd.trim().is_empty() {
                    let _ = std::process::Command::new("cmd.exe")
                        .args(["/C", &p.on_enter_cmd])
                        .spawn();
                }
            }
        }
        Ok(())
    }

    pub fn apply_p4_dc_sweetspot(&self) -> Result<(), String> {
        let prof = self.model_profile();
        power::apply_sweetspot_dc(prof.cpu_sweetspot_dc.as_ref())
    }

    pub fn apply_p0_dc_default(&self) -> Result<(), String> {
        power::apply_p0_dc_default()
    }

    pub fn get_power_overlay(&self) -> String {
        power::get_power_overlay()
    }

    pub fn set_power_overlay(&self, mode: &str) -> Result<(), String> {
        power::set_power_overlay(mode)
    }

    // ------------------------------------------------------------------------
    // Battery Charge Care
    // ------------------------------------------------------------------------

    pub fn set_charge_mode(
        &self,
        mode: &str,
        start: Option<u32>,
        stop: Option<u32>,
    ) -> Result<(), String> {
        let canonical = match mode.to_ascii_lowercase().as_str() {
            "custom" | "自定义" => "Custom",
            "standard" | "标准" | "full" | "满充" => "Standard",
            "express" | "快充" => "Express",
            "primac" | "primacuse" | "主要插电" => "PrimAcUse",
            "adaptive" | "自适应" => "Adaptive",
            _ => return Err(format!("Invalid charge mode: {mode}")),
        };
        self.set_bios_attr_guarded("PrimaryBattChargeCfg", canonical, false)?;
        let (_, cur_st, cur_sp) = self.cached_charge();
        let mut new_st = cur_st;
        let mut new_sp = cur_sp;

        if canonical == "Custom" {
            if let Some(st) = start {
                let s = st.clamp(50, 95);
                self.set_bios_attr_guarded("CustomChargeStart", &s.to_string(), false)?;
                new_st = s;
            }
            if let Some(sp) = stop {
                let s = sp.clamp(55, 100);
                self.set_bios_attr_guarded("CustomChargeStop", &s.to_string(), false)?;
                new_sp = s;
            }
            self.update_config(|c| {
                c.battery.custom_start = new_st;
                c.battery.custom_stop = new_sp;
                c.battery.temp_full_active = false;
            });
        }

        self.update_charge_cache(canonical.to_string(), new_st, new_sp);
        Ok(())
    }

    pub fn enable_temp_full_charge(&self) -> Result<(), String> {
        self.set_charge_mode("standard", None, None)?;
        self.update_config(|c| {
            c.battery.temp_full_active = true;
        });
        Ok(())
    }

    // ------------------------------------------------------------------------
    // Display & Keyboard Controls
    // ------------------------------------------------------------------------

    pub fn set_refresh_rate(&self, hz: u32) -> Result<u32, String> {
        display::set_refresh_rate(hz)
    }

    pub fn turn_off_display(&self) {
        display::turn_off_display();
    }

    pub fn set_brightness(&self, pct: u8) -> Result<(), String> {
        dell_wmi::brightness_set(pct)
    }

    pub fn set_kbd_backlight(&self, level: &str) -> Result<(), String> {
        let val = match level.to_ascii_lowercase().as_str() {
            "off" | "disabled" | "关" | "0" => "Disabled",
            "dim" | "low" | "暗" | "1" => "Dim",
            "bright" | "high" | "亮" | "2" => "Bright",
            _ => return Err(format!("Invalid keyboard backlight level: {level}")),
        };
        self.set_bios_attr_guarded("KeyboardIllumination", val, false)
    }

    pub fn set_kbd_timeout(&self, source: &str, timeout: &str) -> Result<&'static str, String> {
        let attr = match source.to_ascii_lowercase().as_str() {
            "ac" => "KbdBacklightTimeoutAc",
            "batt" | "dc" => "KbdBacklightTimeoutBatt",
            _ => return Err("source must be ac or batt".into()),
        };
        self.set_bios_attr_guarded(attr, timeout, false)?;
        Ok(attr)
    }

    // ------------------------------------------------------------------------
    // GPU, Motion Sensor & Watched Services
    // ------------------------------------------------------------------------

    pub fn get_gpu_status(&self) -> GpuStatus {
        device::get_discrete_gpu_status()
    }

    pub fn set_gpu_eco(&self, eco: bool, persist_pref: bool) -> Result<GpuStatus, String> {
        let st = device::set_gpu_eco_mode(eco)?;
        if persist_pref {
            self.update_config(|c| {
                c.ui.gpu_mode_pref = if eco { "eco" } else { "standard" }.into();
            });
        }
        Ok(st)
    }

    /// True Dell Optimus 0W power-saving mode:
    /// Keeps the dGPU driver loaded (re-enables if disabled!) so NVIDIA/AMD Optimus puts the chip into D3cold (0W),
    /// and stops user apps holding the dGPU awake. (Disabling the PCIe device on Dell Optimus laptops unloads
    /// nvlddmkm.sys and causes +15~20W unmanaged idle drain!)
    pub fn enter_gpu_d3_sleep(&self, persist_pref: bool) -> Result<(GpuStatus, usize), String> {
        let cur = device::get_discrete_gpu_status();
        if cur.present && !cur.enabled {
            let _ = device::set_gpu_eco_mode(false)?;
        }
        let killed = device::kill_gpu_apps();
        if persist_pref {
            self.update_config(|c| {
                c.ui.gpu_mode_pref = "d3_sleep".into();
            });
        }
        Ok((device::get_discrete_gpu_status(), killed.len()))
    }

    pub fn enable_gpu_auto_optimized(&self) {
        self.update_config(|c| {
            c.ui.gpu_mode_pref = "optimized".into();
            c.dc_auto.set_gpu_mode = true;
            c.dc_auto.gpu_mode = "d3_sleep".into();
            c.ac_auto.set_gpu_mode = true;
            c.ac_auto.gpu_mode = "standard".into();
        });
    }

    pub fn list_gpu_apps(&self) -> Vec<GpuAppEntry> {
        device::list_gpu_apps()
    }

    pub fn kill_gpu_apps(&self) -> Vec<GpuAppEntry> {
        device::kill_gpu_apps()
    }

    pub fn get_motion_sensor_status(&self) -> SensorStatus {
        let q = self.model_profile().motion_sensor;
        device::get_motion_sensor_status_for(&q)
    }

    pub fn set_motion_sensor_enabled(&self, enable: bool) -> Result<SensorStatus, String> {
        let q = self.model_profile().motion_sensor;
        device::set_motion_sensor_enabled_for(&q, enable)
    }

    pub fn list_services(&self) -> Vec<ServiceInfo> {
        device::list_watched_services()
    }

    pub fn control_service(&self, name: &str, start: bool) -> Result<(), String> {
        device::control_service(name, start)
    }

    // ------------------------------------------------------------------------
    // BIOS Attributes (with Danger Guard) & UEFI NVRAM
    // ------------------------------------------------------------------------

    pub fn list_bios_attrs_with_risk(&self) -> Result<Vec<BiosAttrWithRisk>, String> {
        let all = dell_wmi::bios_list_all()?;
        Ok(all
            .into_iter()
            .map(|attr| {
                let danger = is_dangerous_bios_attr(&attr.name);
                BiosAttrWithRisk { attr, danger }
            })
            .collect())
    }

    pub fn get_bios_attr(&self, name: &str) -> Result<(String, bool), String> {
        let val = dell_wmi::bios_get_attr(name)?;
        Ok((val, is_dangerous_bios_attr(name)))
    }

    pub fn set_bios_attr_guarded(
        &self,
        name: &str,
        val: &str,
        allow_danger: bool,
    ) -> Result<(), String> {
        if is_dangerous_bios_attr(name) && !allow_danger {
            return Err(format!(
                "BLOCKED_DANGER: BIOS 属性 '{name}' 属于高危管理项，必须通过高危警告确认或 --allow-danger 才允许修改"
            ));
        }
        let st = dell_wmi::bios_set_attr(name, val)?;
        if st != 0 {
            return Err(format!("BIOS SetAttribute({name}={val}) returned status={st}"));
        }
        Ok(())
    }

    pub fn toggle_safe_bios_attr(&self, name: &str) -> Result<String, String> {
        let (cur, _) = self.get_bios_attr(name)?;
        let next = if cur == "Enabled" { "Disabled" } else { "Enabled" };
        self.set_bios_attr_guarded(name, next, false)?;
        Ok(next.to_string())
    }

    pub fn read_nvram(&self) -> UefiNvramInfo {
        let prof = self.model_profile();
        nvram::read_uefi_nvram_info(prof.nvram_offsets.as_ref())
    }

    // ------------------------------------------------------------------------
    // Autostart & Fan Sensor Stress Verification
    // ------------------------------------------------------------------------

    pub fn autostart_status(&self) -> bool {
        let v = power::autostart_status();
        self.autostart_cache.store(v, Ordering::Relaxed);
        v
    }

    pub fn autostart_install(&self) -> Result<(), String> {
        power::autostart_install()?;
        self.autostart_cache.store(true, Ordering::Relaxed);
        Ok(())
    }

    pub fn autostart_remove(&self) -> Result<(), String> {
        power::autostart_remove()?;
        self.autostart_cache.store(false, Ordering::Relaxed);
        Ok(())
    }

    pub fn run_fan_test<F>(&self, seconds: u64, mut on_sample: F) -> Result<(), String>
    where
        F: FnMut(&str, &[FanReading], &[TempReading]),
    {
        let stop = Arc::new(AtomicBool::new(false));
        let (f0, t0) = dell_wmi::ddv_read_sensors()?;
        on_sample("Baseline", &f0, &t0);

        let mut handles = Vec::new();
        for _ in 0..20 {
            let s = stop.clone();
            handles.push(std::thread::spawn(move || {
                let mut x: u64 = 0x1234_5678_9abc_def0;
                while !s.load(Ordering::Relaxed) {
                    for _ in 0..500_000 {
                        x = x
                            .wrapping_mul(6364136223846793005)
                            .wrapping_add(1442695040888963407);
                        x ^= x >> 27;
                    }
                    std::hint::black_box(x);
                }
            }));
        }

        let start = std::time::Instant::now();
        while start.elapsed().as_secs() < seconds {
            std::thread::sleep(std::time::Duration::from_secs(3));
            if let Ok((fs, ts)) = dell_wmi::ddv_read_sensors() {
                let label = format!("t={:2}s", start.elapsed().as_secs());
                on_sample(&label, &fs, &ts);
            }
        }

        stop.store(true, Ordering::SeqCst);
        for h in handles {
            let _ = h.join();
        }
        std::thread::sleep(std::time::Duration::from_secs(3));
        if let Ok((fs, ts)) = dell_wmi::ddv_read_sensors() {
            on_sample("Cooldown (+3s)", &fs, &ts);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn danger_bios_attr_blocked_without_flag() {
        let ctrl = HardwareController::new(AppConfig::default());
        for attr in [
            "RemoteWipeInternalDrives",
            "SecureBoot",
            "WirelessLan",
            "EmbSataRaid",
            "AdminPassword",
        ] {
            let err = ctrl
                .set_bios_attr_guarded(attr, "Disabled", false)
                .expect_err("dangerous attribute must be blocked");
            assert!(err.starts_with("BLOCKED_DANGER"), "unexpected err: {err}");
        }
    }

    #[test]
    fn charge_cache_initializes_from_config_without_blocking() {
        let mut cfg = AppConfig::default();
        cfg.battery.custom_start = 55;
        cfg.battery.custom_stop = 80;
        let ctrl = HardwareController::new(cfg);
        assert_eq!(ctrl.cached_charge(), ("Custom".to_string(), 55, 80));
        ctrl.update_charge_cache("Standard".into(), 55, 80);
        assert_eq!(ctrl.cached_charge(), ("Standard".to_string(), 55, 80));
    }

    #[test]
    fn smart_fnt_remembers_and_restores_previous_mode() {
        let ctrl = HardwareController::new(AppConfig::default());
        ctrl.remember_non_ultra(ThermalMode::Quiet);
        // Simulate Fn+T entering Ultra
        *ctrl.fnt_saved_mode.lock().unwrap() = Some(*ctrl.last_non_ultra.lock().unwrap());
        ctrl.remember_non_ultra(ThermalMode::Ultra); // should NOT overwrite Quiet!
        assert_eq!(ctrl.decide_fnt_restore_target(true), Some(ThermalMode::Quiet));
        // Second call has consumed saved state
        assert_eq!(ctrl.decide_fnt_restore_target(true), None);
    }
}
