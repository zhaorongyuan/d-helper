use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// Pre-modification hardware & OS baseline captured automatically on first run.
/// Allows 1-click full restore before uninstalling D-Helper.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareBaseline {
    pub captured_unix_secs: u64,
    pub thermal_mode: String,
    pub power_overlay: String,
    pub charge_mode: String,
    pub charge_start: u32,
    pub charge_stop: u32,
    pub refresh_hz: u32,
    pub brightness: u8,
    pub kbd_backlight: String,
    pub gpu_enabled: bool,
    pub motion_sensor_enabled: bool,
    pub safe_bios_attrs: BTreeMap<String, String>,
    /// Original snapshot of `HKCU\Software\Microsoft\DirectX\UserGpuPreferences` captured before edits.
    #[serde(default)]
    pub gpu_prefs_backup: Option<BTreeMap<String, String>>,
}

impl HardwareBaseline {
    pub fn baseline_path() -> PathBuf {
        let local = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("baseline.json")))
            .unwrap_or_else(|| PathBuf::from("baseline.json"));
        if local.exists() {
            return local;
        }
        if let Some(dir) = crate::domain::config::AppConfig::fallback_data_dir() {
            let fb = dir.join("baseline.json");
            if fb.exists() {
                return fb;
            }
        }
        local
    }

    pub fn exists() -> bool {
        Self::baseline_path().exists()
    }

    pub fn load() -> Option<Self> {
        let txt = fs::read_to_string(Self::baseline_path()).ok()?;
        serde_json::from_str(&txt).ok()
    }

    pub fn save(&self) -> Result<(), String> {
        let txt = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        if fs::write(Self::baseline_path(), &txt).is_ok() {
            return Ok(());
        }
        if let Some(dir) = crate::domain::config::AppConfig::fallback_data_dir() {
            let _ = fs::create_dir_all(&dir);
            let fb = dir.join("baseline.json");
            fs::write(&fb, &txt).map_err(|e| e.to_string())?;
            return Ok(());
        }
        Err("Failed to write baseline.json".into())
    }

    pub fn now_unix_secs() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }

    pub fn summary_line(&self, is_en: bool) -> String {
        if is_en {
            format!(
                "Thermal={} | Charge={} ({}~{}%) | {}Hz | Br={}% | GPU={} | Sensor={}",
                self.thermal_mode,
                self.charge_mode,
                self.charge_start,
                self.charge_stop,
                self.refresh_hz,
                self.brightness,
                if self.gpu_enabled { "On" } else { "Eco" },
                if self.motion_sensor_enabled { "On" } else { "Off" }
            )
        } else {
            format!(
                "散热={} | 充电={}({}~{}%) | {}Hz | 亮度={}% | 独显={} | 重力={}",
                self.thermal_mode,
                self.charge_mode,
                self.charge_start,
                self.charge_stop,
                self.refresh_hz,
                self.brightness,
                if self.gpu_enabled { "启用" } else { "核显" },
                if self.motion_sensor_enabled { "启用" } else { "禁用" }
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn baseline_roundtrip_and_summary() {
        let mut attrs = BTreeMap::new();
        attrs.insert("FnLock".into(), "Enabled".into());
        let b = HardwareBaseline {
            captured_unix_secs: 1_700_000_000,
            thermal_mode: "optimized".into(),
            power_overlay: "balanced".into(),
            charge_mode: "Custom".into(),
            charge_start: 50,
            charge_stop: 70,
            refresh_hz: 165,
            brightness: 70,
            kbd_backlight: "Disabled".into(),
            gpu_enabled: true,
            motion_sensor_enabled: true,
            safe_bios_attrs: attrs,
            gpu_prefs_backup: None,
        };
        let json = serde_json::to_string(&b).unwrap();
        let parsed: HardwareBaseline = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.refresh_hz, 165);
        assert_eq!(parsed.safe_bios_attrs.get("FnLock").map(String::as_str), Some("Enabled"));
        assert!(parsed.summary_line(false).contains("165Hz"));
        assert!(parsed.summary_line(true).contains("GPU=On"));
    }
}
