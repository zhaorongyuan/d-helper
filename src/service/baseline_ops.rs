use crate::domain::baseline::HardwareBaseline;
use crate::domain::types::ThermalMode;
use crate::hal::{dell_wmi, display, gpu_dispatch, pnp, power, wmi_client::ComGuard};
use crate::service::controller::HardwareController;

const BASELINE_SAFE_BIOS_ATTRS: &[&str] = &[
    "PowerOnLidOpen",
    "WakeOnAc",
    "FnLock",
    "Camera",
    "Microphone",
    "BluetoothDevice",
];

/// Cohesive pre-modification baseline capture & full pre-uninstall restore service
/// (covers BIOS thermal/charge/privacy + Windows display/power + UserGpuPreferences registry).
impl HardwareController {
    pub fn load_baseline(&self) -> Option<HardwareBaseline> {
        HardwareBaseline::load()
    }

    pub fn capture_baseline(&self) -> Result<HardwareBaseline, String> {
        let st = self.status_full();
        let safe_attrs = dell_wmi::bios_get_attrs_batch(BASELINE_SAFE_BIOS_ATTRS);
        let gpu_prefs = gpu_dispatch::read_all_user_gpu_prefs_raw();
        let _ = self.ensure_gpu_prefs_backed_up();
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
            gpu_prefs_backup: Some(gpu_prefs),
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

    /// Restores ALL hardware, OS power, and `UserGpuPreferences` registry settings back to the
    /// pre-modification snapshot (safe pre-uninstall reset!).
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
            notes.push(format!(
                "charge={}({}~{}%)",
                b.charge_mode, b.charge_start, b.charge_stop
            ));
        }
        if b.refresh_hz >= 48 {
            let _ = display::set_refresh_rate(b.refresh_hz);
        }
        let _ = dell_wmi::brightness_set(b.brightness);
        if b.kbd_backlight != "Unknown" {
            let _ = self.set_kbd_backlight(&b.kbd_backlight);
        }
        if self.get_gpu_status().present {
            let _ = pnp::set_gpu_eco_mode(!b.gpu_enabled);
        }
        let sensor_quirk = self.model_profile().motion_sensor;
        if pnp::get_motion_sensor_status_for(&sensor_quirk).present {
            let _ = pnp::set_motion_sensor_enabled_for(&sensor_quirk, b.motion_sensor_enabled);
        }
        for (attr, val) in &b.safe_bios_attrs {
            let _ = self.set_bios_attr_guarded(attr, val, false);
        }
        // Restore UserGpuPreferences registry back to pre-modification snapshot if backed up!
        if let Ok((restored, removed)) = self.restore_gpu_prefs_registry() {
            notes.push(format!("gpu_reg=-{removed}/~{restored}"));
        }
        // Always remove D-Helper autostart task so uninstall leaves zero scheduled tasks behind
        let _ = self.autostart_remove();
        let _ = self.reset_config_to_defaults();

        Ok(notes.join(", "))
    }
}
