use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThermalMode {
    Optimized,
    Cool,
    Quiet,
    Ultra,
}

impl ThermalMode {
    pub fn from_mask(mask: u32) -> Option<Self> {
        match mask {
            0x01 => Some(Self::Optimized),
            0x02 => Some(Self::Cool),
            0x04 => Some(Self::Quiet),
            0x08 => Some(Self::Ultra),
            _ => None,
        }
    }

    pub fn to_mask(self) -> u32 {
        match self {
            Self::Optimized => 0x01,
            Self::Cool => 0x02,
            Self::Quiet => 0x04,
            Self::Ultra => 0x08,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Optimized => "optimized",
            Self::Cool => "cool",
            Self::Quiet => "quiet",
            Self::Ultra => "ultra",
        }
    }

    pub fn zh_name(self) -> &'static str {
        match self {
            Self::Optimized => "优化 (平衡)",
            Self::Cool => "冷却",
            Self::Quiet => "静音",
            Self::Ultra => "极速 (超高性能)",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "optimized" | "opt" | "balanced" | "balance" | "优化" | "平衡" => Some(Self::Optimized),
            "cool" | "冷却" => Some(Self::Cool),
            "quiet" | "silent" | "静音" | "安静" => Some(Self::Quiet),
            "ultra" | "ultraperformance" | "perf" | "performance" | "极速" | "性能" | "超高性能" => {
                Some(Self::Ultra)
            }
            _ => None,
        }
    }

    pub fn next_cycle(self) -> Self {
        match self {
            Self::Quiet => Self::Cool,
            Self::Cool => Self::Optimized,
            Self::Optimized => Self::Ultra,
            Self::Ultra => Self::Quiet,
        }
    }
}

/// High-risk BIOS attributes hidden behind red warning confirmation in Expert BIOS Admin panel
pub fn is_dangerous_bios_attr(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    const EXACT: &[&str] = &[
        "remotewipeinternaldrives",
        "secureboot",
        "securebootmode",
        "custommode",
        "wirelesslan",
        "embsataraid",
        "m2pciessd0",
        "m2pciessd1",
        "usbportsexternal",
        "usbboot",
        "cpucore",
        "multipleatomcores",
        "logicproc",
        "virtualization",
        "vtfordirectio",
        "turbomode",
        "cstatesctrl",
        "speedshift",
        "tpmsecurity",
        "tpmactivation",
        "tpmppipo",
        "tpmppidpo",
        "adminsetuplockout",
        "blocksleep",
        "deepsleepctrl",
        "uefinwstack",
        "smmsecuritymitigation",
        "inteltxt",
        "sgxenable",
        "biosdowngrade",
        "biosautorecovery",
        "absolute",
        "absolutestatus",
    ];
    if EXACT.iter().any(|&x| x == n) {
        return true;
    }
    n.contains("password")
        || n.contains("wipe")
        || n.contains("secureboot")
        || n.contains("raid")
        || n.contains("tpm")
        || n.contains("lockout")
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct BFnResult {
    pub status: u32,
    pub out1: u32,
    pub out2: u32,
    pub out3: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FanReading {
    pub id: u8,
    pub rpm: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TempReading {
    pub sensor_type: u8,
    pub temp_c: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BiosAttrInfo {
    pub name: String,
    pub kind: String,
    pub current: String,
    pub default_val: String,
    pub possible: Vec<String>,
    pub lower: Option<u32>,
    pub upper: Option<u32>,
    pub read_only: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BiosAttrWithRisk {
    pub attr: BiosAttrInfo,
    pub danger: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatteryTelemetry {
    pub power_online: bool,
    pub charging: bool,
    pub discharging: bool,
    pub remaining_mwh: u32,
    pub full_charged_mwh: u32,
    pub designed_mwh: u32,
    pub charge_rate_mw: u32,
    pub discharge_rate_mw: u32,
    pub voltage_mv: u32,
    pub pct: u8,
    pub health_pct: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisplayInfo {
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
    pub supported_rates: Vec<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuStatus {
    pub present: bool,
    pub name: String,
    pub instance_id: String,
    pub enabled: bool,
    pub power_state: String,
    pub is_awake: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SensorStatus {
    pub present: bool,
    pub name: String,
    pub instance_id: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuAppEntry {
    pub pid: u32,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceInfo {
    pub name: String,
    pub display: String,
    pub installed: bool,
    pub running: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UefiNvramInfo {
    pub readable: bool,
    pub tcc_offset_c: u8,
    pub tj_max_effective_c: u8,
    pub cfg_lock: bool,
    pub oc_lock: bool,
    pub undervolt_protection: bool,
    pub acoustic_noise_mitigation: bool,
    pub low_power_s0_idle: bool,
    pub native_aspm: bool,
    pub intel_dtt: bool,
    pub resizable_bar: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FullStatusSnapshot {
    pub thermal_mode: String,
    pub thermal_zh: String,
    pub thermal_mask: u32,
    pub supported_mask: u32,
    pub power_overlay: String,
    pub fans: Vec<FanReading>,
    pub temps: Vec<TempReading>,
    pub battery: Option<BatteryTelemetry>,
    pub charge_mode: String,
    pub charge_start: u32,
    pub charge_stop: u32,
    pub kbd_backlight: String,
    pub brightness: u8,
    pub display: Option<DisplayInfo>,
    pub gpu: GpuStatus,
    pub motion_sensor: SensorStatus,
    pub autostart: bool,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum DellBiosEvent {
    FnTKeyPressed,
    UltraPerformanceOn,
    UltraPerformanceOff,
    KbdBacklightChanged(u16),
    Raw { w1: u16, w2: u16, w3: u16 },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thermal_mode_roundtrip_and_cycle() {
        for m in [ThermalMode::Quiet, ThermalMode::Cool, ThermalMode::Optimized, ThermalMode::Ultra] {
            assert_eq!(ThermalMode::from_mask(m.to_mask()), Some(m));
            assert_eq!(ThermalMode::from_str(m.key()), Some(m));
        }
        assert_eq!(ThermalMode::Quiet.next_cycle(), ThermalMode::Cool);
        assert_eq!(ThermalMode::Ultra.next_cycle(), ThermalMode::Quiet);
    }

    #[test]
    fn dangerous_bios_attr_classification() {
        assert!(is_dangerous_bios_attr("RemoteWipeInternalDrives"));
        assert!(is_dangerous_bios_attr("SecureBoot"));
        assert!(is_dangerous_bios_attr("WirelessLan"));
        assert!(is_dangerous_bios_attr("EmbSataRaid"));
        assert!(is_dangerous_bios_attr("AdminPassword"));
        assert!(is_dangerous_bios_attr("DeepSleepCtrl"));
        assert!(!is_dangerous_bios_attr("ThermalManagement"));
        assert!(!is_dangerous_bios_attr("PrimaryBattChargeCfg"));
        assert!(!is_dangerous_bios_attr("CustomChargeStop"));
        assert!(!is_dangerous_bios_attr("KeyboardIllumination"));
    }
}
