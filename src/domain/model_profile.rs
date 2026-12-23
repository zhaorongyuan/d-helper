use crate::domain::config::ThermalProfileConfig;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

// Generated at compile time by build.rs scanning models/*.json
include!(concat!(env!("OUT_DIR"), "/embedded_models.rs"));

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThermalQuirk {
    #[serde(default = "default_protocol")]
    pub protocol: String,
    #[serde(default = "default_true")]
    pub fnt_hotkey_supported: bool,
    #[serde(default)]
    pub g_mode_supported: bool,
}

fn default_protocol() -> String {
    "bfn_17_19".into()
}
fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MotionSensorQuirk {
    #[serde(default)]
    pub hardware_ids: Vec<String>,
    #[serde(default)]
    pub friendly_names: Vec<String>,
    #[serde(default)]
    pub lap_throttle_quirk: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CpuSweetspotPreset {
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub label_zh: String,
    pub label_en: String,
    pub turbo_boost: u32,
    pub e_max_mhz: u32,
    pub p_max_mhz: u32,
    pub epp: u32,
    pub sched_policy: u32,
    pub p_core_max_pct: u32,
}

impl CpuSweetspotPreset {
    pub fn to_thermal_profile(&self) -> ThermalProfileConfig {
        ThermalProfileConfig {
            overlay: "none".into(),
            apply_cpu_tuning: true,
            turbo_boost: self.turbo_boost,
            e_max_mhz: self.e_max_mhz,
            p_max_mhz: self.p_max_mhz,
            epp: self.epp,
            sched_policy: self.sched_policy,
            p_core_max_pct: self.p_core_max_pct,
            on_enter_cmd: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NvramOffsets {
    pub bios_family: String,
    pub cpu_setup_guid: String,
    pub cpu_setup_min_len: usize,
    pub tcc_offset: usize,
    pub cfg_lock: usize,
    pub oc_lock: usize,
    pub uv_protection: usize,
    pub acoustic_noise: usize,
    pub setup_guid: String,
    pub setup_min_len: usize,
    pub native_aspm: usize,
    pub s0ix: usize,
    pub intel_dtt: usize,
    pub sa_setup_guid: String,
    pub sa_setup_min_len: usize,
    pub rebar: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelProfile {
    pub id: String,
    pub display_name: String,
    #[serde(default)]
    pub match_skus: Vec<String>,
    #[serde(default)]
    pub match_models: Vec<String>,
    #[serde(default)]
    pub verified: bool,
    pub thermal: ThermalQuirk,
    #[serde(default)]
    pub motion_sensor: MotionSensorQuirk,
    pub cpu_sweetspot_dc: Option<CpuSweetspotPreset>,
    pub nvram_offsets: Option<NvramOffsets>,
    #[serde(default)]
    pub notes: String,
}

impl ModelProfile {
    /// Load all compile-time embedded models/*.json PLUS any runtime hot-override ./models/*.json
    pub fn load_all() -> Vec<ModelProfile> {
        let mut profiles: Vec<ModelProfile> = Vec::new();
        for (_fname, json_str) in EMBEDDED_MODEL_JSONS {
            if let Ok(p) = serde_json::from_str::<ModelProfile>(json_str) {
                profiles.push(p);
            }
        }
        // External runtime hot-override: drop custom JSON into <exe_dir>/models/ to test new laptops without recompiling!
        if let Some(ext_dir) = Self::external_models_dir() {
            if let Ok(rd) = fs::read_dir(ext_dir) {
                for entry in rd.flatten() {
                    let path = entry.path();
                    if path.extension().and_then(|s| s.to_str()) == Some("json") {
                        if let Ok(txt) = fs::read_to_string(&path) {
                            if let Ok(p) = serde_json::from_str::<ModelProfile>(&txt) {
                                if let Some(slot) = profiles.iter_mut().find(|x| x.id == p.id) {
                                    *slot = p;
                                } else {
                                    profiles.push(p);
                                }
                            }
                        }
                    }
                }
            }
        }
        profiles
    }

    pub fn external_models_dir() -> Option<PathBuf> {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("models")))
    }

    pub fn generic_fallback(profiles: &[ModelProfile]) -> ModelProfile {
        profiles
            .iter()
            .find(|p| p.id == "generic_dell")
            .cloned()
            .unwrap_or_else(|| ModelProfile {
                id: "generic_dell".into(),
                display_name: "Dell Laptop (Generic)".into(),
                match_skus: Vec::new(),
                match_models: Vec::new(),
                verified: true,
                thermal: ThermalQuirk {
                    protocol: "bfn_17_19".into(),
                    fnt_hotkey_supported: true,
                    g_mode_supported: false,
                },
                motion_sensor: MotionSensorQuirk {
                    hardware_ids: vec!["HID\\VID_8087&PID_0AC2".into()],
                    friendly_names: vec!["HID Sensor Collection V2".into()],
                    lap_throttle_quirk: false,
                },
                cpu_sweetspot_dc: None,
                nvram_offsets: None,
                notes: "Built-in generic fallback".into(),
            })
    }

    /// Match priority: 1) Exact motherboard SKU (e.g. "0B71") -> 2) Model substring -> 3) generic_dell
    pub fn resolve(sku: &str, model: &str) -> (ModelProfile, &'static str) {
        let profiles = Self::load_all();
        Self::resolve_from(&profiles, sku, model)
    }

    pub fn resolve_from(
        profiles: &[ModelProfile],
        sku: &str,
        model: &str,
    ) -> (ModelProfile, &'static str) {
        let sku_u = sku.trim().to_ascii_uppercase();
        let model_l = model.trim().to_ascii_lowercase();

        if !sku_u.is_empty() {
            if let Some(p) = profiles.iter().find(|p| {
                p.id != "generic_dell"
                    && p.match_skus
                        .iter()
                        .any(|s| s.trim().eq_ignore_ascii_case(&sku_u))
            }) {
                return (p.clone(), "sku");
            }
        }
        if !model_l.is_empty() {
            if let Some(p) = profiles.iter().find(|p| {
                p.id != "generic_dell"
                    && p.match_models
                        .iter()
                        .any(|m| model_l.contains(&m.trim().to_ascii_lowercase()))
            }) {
                return (p.clone(), "model");
            }
        }
        (Self::generic_fallback(profiles), "generic")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_embedded_model_jsons_parse_cleanly() {
        assert!(
            EMBEDDED_MODEL_JSONS.len() >= 5,
            "expected at least 5 embedded model json profiles"
        );
        for (fname, raw) in EMBEDDED_MODEL_JSONS {
            let parsed: ModelProfile =
                serde_json::from_str(raw).unwrap_or_else(|e| panic!("invalid {fname}: {e}"));
            assert!(!parsed.id.is_empty(), "{fname} missing id");
            assert!(!parsed.display_name.is_empty(), "{fname} missing display_name");
        }
    }

    #[test]
    fn profile_resolver_matches_sku_model_and_generic_fallback() {
        let profiles = ModelProfile::load_all();

        let (p7620, how1) = ModelProfile::resolve_from(&profiles, "0B71", "Inspiron 16 Plus 7620");
        assert_eq!(p7620.id, "inspiron_16_plus_7620");
        assert_eq!(how1, "sku");
        assert!(p7620.verified);
        assert!(p7620.nvram_offsets.is_some());

        let (pxps, how2) = ModelProfile::resolve_from(&profiles, "0B19", "XPS 15 9520");
        assert_eq!(pxps.id, "xps_15_9520");
        assert_eq!(how2, "sku");
        assert!(pxps.nvram_offsets.is_none());

        let (pg15, how3) = ModelProfile::resolve_from(&profiles, "", "Dell G15 5520");
        assert_eq!(pg15.id, "dell_g15_5520");
        assert_eq!(how3, "model");
        assert!(pg15.thermal.g_mode_supported);

        let (pgen, how4) = ModelProfile::resolve_from(&profiles, "0FFF", "Latitude 7450");
        assert_eq!(pgen.id, "generic_dell");
        assert_eq!(how4, "generic");
        assert!(pgen.nvram_offsets.is_none());
    }
}
