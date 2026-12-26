use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThermalProfileConfig {
    /// Windows power overlay: "none" | "efficiency" | "balanced" | "performance"
    pub overlay: String,
    pub apply_cpu_tuning: bool,
    /// PERFBOOSTMODE: 0=Disabled, 1=Enabled, 2=Aggressive, 3=EfficientEnabled
    pub turbo_boost: u32,
    pub e_max_mhz: u32,
    pub p_max_mhz: u32,
    pub epp: u32,
    /// Hetero scheduling policy: 3=EfficientOnly, 4=PreferEfficient, 5=Auto
    pub sched_policy: u32,
    pub p_core_max_pct: u32,
    pub on_enter_cmd: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PowerStateAutoConfig {
    pub enabled: bool,
    pub set_thermal: bool,
    pub thermal_mode: String,
    pub apply_cpu_tuning: bool,
    #[serde(default = "default_cpu_preset")]
    pub cpu_preset: String, // "none" | "p4" | "p0"
    pub set_refresh: bool,
    pub refresh_hz: u32,
    pub set_brightness: bool,
    pub brightness: u8,
    pub set_gpu_mode: bool,
    pub gpu_mode: String, // "eco" | "standard" | "kill_apps"
    pub set_kbd_timeout: bool,
    pub kbd_timeout: String, // "10s" | "30s" | "1m" | "5m" | "Never"
}

fn default_cpu_preset() -> String {
    "none".into()
}

fn default_true() -> bool {
    true
}

fn default_lang() -> String {
    "auto".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OsdConfig {
    pub enabled: bool,
    pub show_on_fn_t: bool,
    pub show_on_mode_change: bool,
    #[serde(default = "default_true")]
    pub fnt_restore_previous: bool,
    pub duration_ms: u32,
    pub opacity: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiConfig {
    pub enabled: bool,
    pub bind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HotkeyConfig {
    pub enabled: bool,
    pub toggle_panel: String,
    pub cycle_thermal: String,
    pub toggle_refresh: String,
    pub toggle_temp_full: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatteryConfig {
    pub custom_start: u32,
    pub custom_stop: u32,
    pub temp_full_active: bool,
    pub auto_restore_after_full: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppRule {
    pub name: String,
    pub process_name: String,
    pub enabled: bool,
    pub thermal_mode: String,
    pub refresh_hz: u32,
    pub disable_motion_sensor: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiConfig {
    /// "system" | "dark" | "light"
    pub theme: String,
    /// "auto" | "zh" | "en"
    #[serde(default = "default_lang")]
    pub language: String,
    pub poll_ms: u32,
    pub hide_on_blur: bool,
    pub gpu_mode_pref: String,
    pub refresh_auto: bool,
    pub ac_brightness: u8,
    pub dc_brightness: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub thermal_profiles: HashMap<String, ThermalProfileConfig>,
    pub ac_auto: PowerStateAutoConfig,
    pub dc_auto: PowerStateAutoConfig,
    pub battery: BatteryConfig,
    pub osd: OsdConfig,
    pub api: ApiConfig,
    pub hotkeys: HotkeyConfig,
    pub app_rules: Vec<AppRule>,
    pub ui: UiConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        let mut profiles = HashMap::new();
        profiles.insert(
            "quiet".into(),
            ThermalProfileConfig {
                overlay: "efficiency".into(),
                apply_cpu_tuning: true,
                turbo_boost: 2,
                e_max_mhz: 3200,
                p_max_mhz: 3000,
                epp: 50,
                sched_policy: 4,
                p_core_max_pct: 100,
                on_enter_cmd: String::new(),
            },
        );
        profiles.insert(
            "cool".into(),
            ThermalProfileConfig {
                overlay: "balanced".into(),
                apply_cpu_tuning: false,
                turbo_boost: 2,
                e_max_mhz: 0,
                p_max_mhz: 0,
                epp: 60,
                sched_policy: 5,
                p_core_max_pct: 100,
                on_enter_cmd: String::new(),
            },
        );
        profiles.insert(
            "optimized".into(),
            ThermalProfileConfig {
                overlay: "balanced".into(),
                apply_cpu_tuning: false,
                turbo_boost: 2,
                e_max_mhz: 0,
                p_max_mhz: 0,
                epp: 50,
                sched_policy: 5,
                p_core_max_pct: 100,
                on_enter_cmd: String::new(),
            },
        );
        profiles.insert(
            "ultra".into(),
            ThermalProfileConfig {
                overlay: "performance".into(),
                apply_cpu_tuning: false,
                turbo_boost: 2,
                e_max_mhz: 0,
                p_max_mhz: 0,
                epp: 0,
                sched_policy: 5,
                p_core_max_pct: 100,
                on_enter_cmd: String::new(),
            },
        );

        Self {
            thermal_profiles: profiles,
            ac_auto: PowerStateAutoConfig {
                enabled: true,
                set_thermal: false,
                thermal_mode: "optimized".into(),
                apply_cpu_tuning: false,
                cpu_preset: "none".into(),
                set_refresh: true,
                refresh_hz: 165,
                set_brightness: false,
                brightness: 70,
                set_gpu_mode: true,
                gpu_mode: "standard".into(),
                set_kbd_timeout: false,
                kbd_timeout: "Never".into(),
            },
            dc_auto: PowerStateAutoConfig {
                enabled: true,
                set_thermal: true,
                thermal_mode: "quiet".into(),
                apply_cpu_tuning: true,
                cpu_preset: "p4".into(),
                set_refresh: true,
                refresh_hz: 60,
                set_brightness: false,
                brightness: 35,
                set_gpu_mode: false,
                gpu_mode: "d3_sleep".into(),
                set_kbd_timeout: false,
                kbd_timeout: "1m".into(),
            },
            battery: BatteryConfig {
                custom_start: 50,
                custom_stop: 70,
                temp_full_active: false,
                auto_restore_after_full: true,
            },
            osd: OsdConfig {
                enabled: true,
                show_on_fn_t: true,
                show_on_mode_change: true,
                fnt_restore_previous: true,
                duration_ms: 2000,
                opacity: 230,
            },
            api: ApiConfig {
                enabled: true,
                bind: "127.0.0.1:17620".into(),
            },
            hotkeys: HotkeyConfig {
                enabled: true,
                toggle_panel: "Ctrl+Alt+G".into(),
                cycle_thermal: "Ctrl+Alt+M".into(),
                toggle_refresh: "Ctrl+Alt+R".into(),
                toggle_temp_full: "Ctrl+Alt+B".into(),
            },
            app_rules: vec![AppRule {
                name: "示例游戏规则".into(),
                process_name: "Cyberpunk2077.exe".into(),
                enabled: false,
                thermal_mode: "ultra".into(),
                refresh_hz: 165,
                disable_motion_sensor: true,
            }],
            ui: UiConfig {
                theme: "system".into(),
                language: "auto".into(),
                poll_ms: 1500,
                hide_on_blur: true,
                gpu_mode_pref: "standard".into(),
                refresh_auto: false,
                ac_brightness: 70,
                dc_brightness: 35,
            },
        }
    }
}

impl AppConfig {
    pub fn fallback_data_dir() -> Option<PathBuf> {
        std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("d-helper"))
    }

    pub fn config_path() -> PathBuf {
        let local = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("config.json")))
            .unwrap_or_else(|| PathBuf::from("config.json"));
        if local.exists() {
            return local;
        }
        if let Some(dir) = Self::fallback_data_dir() {
            let fb = dir.join("config.json");
            if fb.exists() {
                return fb;
            }
        }
        local
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(txt) = fs::read_to_string(&path) {
            if let Ok(cfg) = serde_json::from_str::<AppConfig>(&txt) {
                return cfg;
            }
        }
        let def = Self::default();
        let _ = def.save();
        def
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::config_path();
        let txt = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        if fs::write(&path, &txt).is_ok() {
            return Ok(());
        }
        if let Some(dir) = Self::fallback_data_dir() {
            let _ = fs::create_dir_all(&dir);
            let fb = dir.join("config.json");
            fs::write(&fb, &txt).map_err(|e| e.to_string())?;
            return Ok(());
        }
        Err(format!("Failed to write {}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_roundtrip() {
        let cfg = AppConfig::default();
        let json = serde_json::to_string(&cfg).expect("serialize");
        let parsed: AppConfig = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(parsed.battery.custom_start, 50);
        assert_eq!(parsed.battery.custom_stop, 70);
        assert_eq!(parsed.api.bind, "127.0.0.1:17620");
        assert!(parsed.thermal_profiles.contains_key("quiet"));
        assert!(parsed.thermal_profiles.contains_key("ultra"));
    }
}
