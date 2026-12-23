use crate::domain::model_profile::ModelProfile;
use crate::domain::types::{DisplayInfo, GpuStatus, SensorStatus};
use serde::{Deserialize, Serialize};

/// Hardware identity read once at startup from WMI (Win32_ComputerSystem / BaseBoard / BIOS)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemIdentity {
    pub manufacturer: String,
    pub model: String,
    pub baseboard_sku: String,
    pub bios_version: String,
}

impl Default for SystemIdentity {
    fn default() -> Self {
        Self {
            manufacturer: "Dell Inc.".into(),
            model: "Dell Laptop".into(),
            baseboard_sku: String::new(),
            bios_version: String::new(),
        }
    }
}

/// Sanitized hardware diagnostic report (`d-helper probe` / `GET /api/probe`) for GitHub PRs & Issues
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProbeReport {
    pub app_version: String,
    pub identity: SystemIdentity,
    pub matched_profile_id: String,
    pub matched_profile_name: String,
    pub match_method: String,
    pub profile_verified: bool,
    pub thermal_supported_mask: u32,
    pub dgpu_present: bool,
    pub dgpu_name: String,
    pub dgpu_short_name: String,
    pub display: Option<DisplayInfo>,
    pub refresh_low_hz: u32,
    pub refresh_high_hz: u32,
    pub multi_refresh_supported: bool,
    pub motion_sensor_present: bool,
    pub motion_sensor_name: String,
    pub nvram_offsets_configured: bool,
    pub fan_count: usize,
    pub temp_sensor_count: usize,
    pub bios_attr_count: usize,
}

/// Dynamic UI/runtime capabilities derived from real hardware + matched ModelProfile
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceCapabilities {
    pub header_model: String,
    pub has_dgpu: bool,
    pub dgpu_short_name: String,
    pub has_multi_refresh: bool,
    pub refresh_low_hz: u32,
    pub refresh_high_hz: u32,
    pub has_motion_sensor: bool,
    pub has_nvram_profile: bool,
    pub has_sweetspot_preset: bool,
    pub thermal_supported_mask: u32,
}

impl DeviceCapabilities {
    pub fn derive(
        identity: &SystemIdentity,
        profile: &ModelProfile,
        gpu: &GpuStatus,
        display: Option<&DisplayInfo>,
        sensor: &SensorStatus,
        thermal_supported_mask: u32,
    ) -> Self {
        let header_model = short_model_name(&identity.model, &profile.display_name);
        let (low_hz, high_hz, multi_hz) = pick_refresh_bounds(display);
        Self {
            header_model,
            has_dgpu: gpu.present,
            dgpu_short_name: short_gpu_name(&gpu.name),
            has_multi_refresh: multi_hz,
            refresh_low_hz: low_hz,
            refresh_high_hz: high_hz,
            has_motion_sensor: sensor.present,
            has_nvram_profile: profile.nvram_offsets.is_some(),
            has_sweetspot_preset: profile
                .cpu_sweetspot_dc
                .as_ref()
                .map(|p| p.enabled)
                .unwrap_or(false),
            thermal_supported_mask: if thermal_supported_mask == 0 {
                0x0F
            } else {
                thermal_supported_mask
            },
        }
    }
}

/// Extracts concise model name for the compact header (e.g. "Inspiron 16 Plus 7620", "XPS 15 9520")
pub fn short_model_name(raw_model: &str, profile_display: &str) -> String {
    let trimmed = raw_model.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("Dell Laptop") {
        return profile_display.to_string();
    }
    let clean = trimmed
        .strip_prefix("Dell Inc. ")
        .or_else(|| trimmed.strip_prefix("Dell "))
        .unwrap_or(trimmed);
    if clean.len() > 26 {
        clean.chars().take(26).collect()
    } else {
        clean.to_string()
    }
}

/// Extracts concise dGPU display label:
/// "NVIDIA GeForce RTX 3060 Laptop GPU" -> "RTX 3060"
/// "NVIDIA GeForce RTX 3050 Ti Laptop GPU" -> "RTX 3050 Ti"
/// "AMD Radeon RX 6600M" -> "RX 6600M"
pub fn short_gpu_name(raw: &str) -> String {
    let s = raw.trim();
    if s.is_empty() || s == "N/A" {
        return "iGPU".into();
    }
    let mut cleaned = s
        .replace("NVIDIA GeForce ", "")
        .replace("NVIDIA ", "")
        .replace("AMD Radeon(TM) ", "")
        .replace("AMD Radeon ", "")
        .replace(" Laptop GPU", "")
        .replace(" Mobile", "")
        .trim()
        .to_string();
    if cleaned.len() > 18 {
        cleaned = cleaned.chars().take(18).collect();
    }
    cleaned
}

/// Picks the lowest practical (>=48Hz) and highest supported refresh rate from OS display enumeration.
pub fn pick_refresh_bounds(display: Option<&DisplayInfo>) -> (u32, u32, bool) {
    let Some(d) = display else {
        return (60, 165, true);
    };
    let mut practical: Vec<u32> = d
        .supported_rates
        .iter()
        .copied()
        .filter(|&r| r >= 48)
        .collect();
    practical.sort_unstable();
    practical.dedup();
    if practical.is_empty() {
        return (d.refresh_hz.max(60), d.refresh_hz.max(60), false);
    }
    let low = if practical.contains(&60) {
        60
    } else {
        practical[0]
    };
    let high = *practical.last().unwrap_or(&low);
    (low, high, high > low)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpu_and_model_short_names_handle_3050_3060_4060_amd_and_igpu() {
        assert_eq!(short_gpu_name("NVIDIA GeForce RTX 3060 Laptop GPU"), "RTX 3060");
        assert_eq!(short_gpu_name("NVIDIA GeForce RTX 3050 Ti Laptop GPU"), "RTX 3050 Ti");
        assert_eq!(short_gpu_name("NVIDIA GeForce RTX 4060 Laptop GPU"), "RTX 4060");
        assert_eq!(short_gpu_name("AMD Radeon RX 6600M"), "RX 6600M");
        assert_eq!(short_gpu_name("N/A"), "iGPU");
        assert_eq!(short_model_name("Inspiron 16 Plus 7620", "fallback"), "Inspiron 16 Plus 7620");
        assert_eq!(short_model_name("Dell XPS 15 9520", "fallback"), "XPS 15 9520");
    }

    #[test]
    fn refresh_bounds_adapt_for_60hz_only_120hz_and_165hz_panels() {
        let single_60 = DisplayInfo {
            width: 1920,
            height: 1200,
            refresh_hz: 60,
            supported_rates: vec![48, 60],
        };
        assert_eq!(pick_refresh_bounds(Some(&single_60)), (60, 60, false));

        let xps_120 = DisplayInfo {
            width: 3456,
            height: 2160,
            refresh_hz: 120,
            supported_rates: vec![60, 120],
        };
        assert_eq!(pick_refresh_bounds(Some(&xps_120)), (60, 120, true));

        let dell_7620 = DisplayInfo {
            width: 2560,
            height: 1600,
            refresh_hz: 165,
            supported_rates: vec![24, 30, 48, 60, 75, 100, 120, 165],
        };
        assert_eq!(pick_refresh_bounds(Some(&dell_7620)), (60, 165, true));
    }

    #[test]
    fn igpu_only_laptop_capabilities_hide_dgpu_and_single_refresh() {
        let profiles = ModelProfile::load_all();
        let (prof, _) = ModelProfile::resolve_from(&profiles, "0B71", "Inspiron 16 Plus 7620");
        let id = SystemIdentity {
            manufacturer: "Dell Inc.".into(),
            model: "Inspiron 16 Plus 7620".into(),
            baseboard_sku: "0B71".into(),
            bios_version: "1.39.0".into(),
        };
        let no_gpu = GpuStatus {
            present: false,
            name: "N/A".into(),
            instance_id: String::new(),
            enabled: false,
            power_state: "NotFound".into(),
            is_awake: false,
        };
        let disp_60 = DisplayInfo {
            width: 2560,
            height: 1600,
            refresh_hz: 60,
            supported_rates: vec![60],
        };
        let no_sensor = SensorStatus {
            present: false,
            name: String::new(),
            instance_id: String::new(),
            enabled: false,
        };
        let cap = DeviceCapabilities::derive(&id, &prof, &no_gpu, Some(&disp_60), &no_sensor, 0x0F);
        assert!(!cap.has_dgpu);
        assert!(!cap.has_multi_refresh);
        assert!(!cap.has_motion_sensor);
        assert_eq!(cap.dgpu_short_name, "iGPU");
    }
}
