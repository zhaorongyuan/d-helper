use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// Official Windows Display -> Graphics preference stored in
/// `HKCU\Software\Microsoft\DirectX\UserGpuPreferences`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GpuPreference {
    /// Let Windows decide (no `GpuPreference=` or `GpuPreference=0;`)
    Auto,
    /// Power saving / Integrated GPU (`GpuPreference=1;`)
    PowerSaving,
    /// High performance / Discrete GPU (`GpuPreference=2;`)
    HighPerformance,
}

impl GpuPreference {
    pub fn from_str_arg(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" | "default" | "system" | "0" | "自动" | "默认" => Some(Self::Auto),
            "igpu" | "power_saving" | "powersaving" | "eco" | "1" | "核显" | "节能" => {
                Some(Self::PowerSaving)
            }
            "dgpu" | "high_performance" | "highperformance" | "perf" | "2" | "独显" | "高性能" => {
                Some(Self::HighPerformance)
            }
            _ => None,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::PowerSaving => "igpu",
            Self::HighPerformance => "dgpu",
        }
    }

    /// Cycles: Auto -> PowerSaving (iGPU) -> HighPerformance (dGPU) -> Auto
    pub fn next_cycle(self) -> Self {
        match self {
            Self::Auto => Self::PowerSaving,
            Self::PowerSaving => Self::HighPerformance,
            Self::HighPerformance => Self::Auto,
        }
    }

    pub fn label(self, is_en: bool) -> &'static str {
        match (is_en, self) {
            (true, Self::Auto) => "Auto",
            (true, Self::PowerSaving) => "iGPU",
            (true, Self::HighPerformance) => "dGPU",
            (false, Self::Auto) => "自动",
            (false, Self::PowerSaving) => "核显",
            (false, Self::HighPerformance) => "独显",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GpuEngine {
    Discrete,
    Integrated,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GpuProcessScope {
    Discrete,
    Integrated,
    All,
}

impl GpuProcessScope {
    pub fn from_str_arg(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "dgpu" | "discrete" | "独显" => Some(Self::Discrete),
            "igpu" | "integrated" | "核显" => Some(Self::Integrated),
            "all" | "both" | "全部" => Some(Self::All),
            _ => None,
        }
    }
}

/// Raw process sample before exe-path aggregation.
#[derive(Debug, Clone)]
pub struct RawGpuProcess {
    pub pid: u32,
    pub name: String,
    pub exe_path: String,
    pub engine: GpuEngine,
}

/// Aggregated application group (merges multi-process apps like Chrome/Edge/VS Code into 1 clean row).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuAppGroup {
    pub name: String,
    pub exe_path: String,
    pub pids: Vec<u32>,
    pub engine: GpuEngine,
    pub preference: GpuPreference,
}

/// Configured entry read from `HKCU\Software\Microsoft\DirectX\UserGpuPreferences`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuPrefRule {
    /// Registry value name: either full `.exe` path or UWP AUMID (`Microsoft.WindowsCamera_...`)
    pub target: String,
    /// Human-friendly display name derived from path or AUMID
    pub display_name: String,
    pub preference: GpuPreference,
    pub raw_value: String,
    pub is_uwp: bool,
}

/// Pre-modification snapshot of `HKCU\Software\Microsoft\DirectX\UserGpuPreferences` so users can
/// restore their exact original registry state with 1 click anytime (zero residual changes).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuPrefsBackup {
    pub captured_unix_secs: u64,
    pub entries: BTreeMap<String, String>,
}

impl GpuPrefsBackup {
    pub fn backup_path() -> PathBuf {
        let local = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("gpu_prefs_backup.json")))
            .unwrap_or_else(|| PathBuf::from("gpu_prefs_backup.json"));
        if local.exists() {
            return local;
        }
        if let Some(dir) = crate::domain::config::AppConfig::fallback_data_dir() {
            let fb = dir.join("gpu_prefs_backup.json");
            if fb.exists() {
                return fb;
            }
        }
        local
    }

    pub fn exists() -> bool {
        Self::backup_path().exists()
    }

    pub fn load() -> Option<Self> {
        let txt = fs::read_to_string(Self::backup_path()).ok()?;
        serde_json::from_str(&txt).ok()
    }

    pub fn save(&self) -> Result<(), String> {
        let txt = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        if fs::write(Self::backup_path(), &txt).is_ok() {
            return Ok(());
        }
        if let Some(dir) = crate::domain::config::AppConfig::fallback_data_dir() {
            let _ = fs::create_dir_all(&dir);
            let fb = dir.join("gpu_prefs_backup.json");
            fs::write(&fb, &txt).map_err(|e| e.to_string())?;
            return Ok(());
        }
        Err("Failed to write gpu_prefs_backup.json".into())
    }

    pub fn new_now(entries: BTreeMap<String, String>) -> Self {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        Self {
            captured_unix_secs: ts,
            entries,
        }
    }
}

/// Internal Windows global key under `UserGpuPreferences` — never treat as a user app entry!
pub fn is_internal_gpu_pref_key(name: &str) -> bool {
    name.eq_ignore_ascii_case("DirectXUserGlobalSettings") || name.trim().is_empty()
}

/// Parses `GpuPreference=N` from a semicolon-delimited DirectX preference string.
pub fn parse_gpu_preference(raw: &str) -> GpuPreference {
    for part in raw.split(';') {
        let kv = part.trim();
        if let Some((k, v)) = kv.split_once('=') {
            if k.trim().eq_ignore_ascii_case("GpuPreference") {
                return match v.trim() {
                    "1" => GpuPreference::PowerSaving,
                    "2" => GpuPreference::HighPerformance,
                    _ => GpuPreference::Auto,
                };
            }
        }
    }
    GpuPreference::Auto
}

/// Losslessly updates ONLY the `GpuPreference=` token inside an existing DirectX preference string,
/// preserving unrelated Windows flags such as `SwapEffectUpgradeEnable=1` or `AutoHDREnable=1`.
/// Returns `None` when the resulting string would be empty (meaning the registry value can be cleanly deleted).
pub fn update_gpu_preference_raw(existing: Option<&str>, target: GpuPreference) -> Option<String> {
    let mut kept: Vec<String> = existing
        .unwrap_or("")
        .split(';')
        .map(str::trim)
        .filter(|tok| !tok.is_empty())
        .filter(|tok| {
            !tok.split_once('=')
                .map(|(k, _)| k.trim().eq_ignore_ascii_case("GpuPreference"))
                .unwrap_or(false)
        })
        .map(String::from)
        .collect();

    match target {
        GpuPreference::Auto => {
            if kept.is_empty() {
                None
            } else {
                Some(format!("{};", kept.join(";")))
            }
        }
        GpuPreference::PowerSaving => {
            kept.push("GpuPreference=1".into());
            Some(format!("{};", kept.join(";")))
        }
        GpuPreference::HighPerformance => {
            kept.push("GpuPreference=2".into());
            Some(format!("{};", kept.join(";")))
        }
    }
}

/// Classifies a loaded DLL name into Discrete GPU or Integrated GPU usage.
/// Note: NVIDIA DLLs always indicate discrete GPU on hybrid laptops; Intel DLLs always indicate iGPU.
pub fn classify_gpu_module(module_lower: &str, dgpu_is_amd: bool) -> Option<GpuEngine> {
    if module_lower.starts_with("nvoglv")
        || module_lower.starts_with("nvwgf2um")
        || module_lower.starts_with("nvcuda")
        || module_lower.starts_with("nvldumdx")
        || module_lower.starts_with("nvapi")
    {
        return Some(GpuEngine::Discrete);
    }
    if module_lower.starts_with("igd10")
        || module_lower.starts_with("igd12")
        || module_lower.starts_with("igxelp")
        || module_lower.starts_with("igdumd")
        || module_lower.starts_with("ig9icd")
        || module_lower.starts_with("ig11icd")
        || module_lower.starts_with("igc64")
        || module_lower.starts_with("igc32")
    {
        return Some(GpuEngine::Integrated);
    }
    if module_lower.starts_with("amdxc")
        || module_lower.starts_with("aticfx")
        || module_lower.starts_with("atio6axx")
    {
        return Some(if dgpu_is_amd {
            GpuEngine::Discrete
        } else {
            GpuEngine::Integrated
        });
    }
    None
}

/// Filters out Windows shell, system, and NVIDIA driver host processes so users only see real apps.
pub fn is_system_shell_process(exe_name_lower: &str) -> bool {
    matches!(
        exe_name_lower,
        "system"
            | "registry"
            | "dwm.exe"
            | "csrss.exe"
            | "explorer.exe"
            | "svchost.exe"
            | "d-helper.exe"
            | "nvdisplay.container.exe"
            | "nvcontainer.exe"
            | "searchhost.exe"
            | "startmenuexperiencehost.exe"
            | "shellexperiencehost.exe"
            | "textinputhost.exe"
            | "lockapp.exe"
            | "runtimebroker.exe"
            | "applicationframehost.exe"
            | "widgets.exe"
            | "widgetservice.exe"
            | "sihost.exe"
            | "ctfmon.exe"
            | "fontdrvhost.exe"
            | "winlogon.exe"
            | "audiodg.exe"
            | "systemsettings.exe"
            | "systemsettingsbroker.exe"
            | "taskmgr.exe"
            | "shellhost.exe"
            | "crossdeviceresume.exe"
            | "phoneexperiencehost.exe"
    )
}

/// Derives a concise display name from either a full Windows path or a UWP AUMID.
pub fn display_name_from_target(target: &str) -> (String, bool) {
    let t = target.trim();
    if let Some(file) = t.rsplit(['\\', '/']).next() {
        if t.contains('\\') || t.contains('/') {
            return (file.to_string(), false);
        }
    }
    // UWP PackageFamilyName!AppId, e.g. Microsoft.WindowsCamera_8wekyb3d8bbwe!App
    let is_uwp = t.contains('!');
    let cleaned = t
        .split('!')
        .next()
        .unwrap_or(t)
        .split('_')
        .next()
        .unwrap_or(t);
    let short = cleaned.strip_prefix("Microsoft.").unwrap_or(cleaned);
    (short.to_string(), is_uwp)
}

/// Groups raw per-PID GPU samples by normalized executable path (case-insensitive) so multi-process
/// apps (Chrome, Edge, VS Code, Electron) appear as a single clean entry.
/// If any process in a group uses the Discrete GPU, the group is classified as Discrete.
pub fn aggregate_gpu_processes(
    samples: Vec<RawGpuProcess>,
    prefs_map: &BTreeMap<String, String>,
) -> Vec<GpuAppGroup> {
    // Build case-insensitive lookup table for UserGpuPreferences
    let mut pref_ci: BTreeMap<String, GpuPreference> = BTreeMap::new();
    for (k, v) in prefs_map {
        if !is_internal_gpu_pref_key(k) {
            pref_ci.insert(k.to_ascii_lowercase(), parse_gpu_preference(v));
        }
    }

    let mut grouped: BTreeMap<String, GpuAppGroup> = BTreeMap::new();
    for s in samples {
        let key = if !s.exe_path.is_empty() {
            s.exe_path.to_ascii_lowercase()
        } else {
            format!("name:{}", s.name.to_ascii_lowercase())
        };
        let pref = if !s.exe_path.is_empty() {
            pref_ci
                .get(&s.exe_path.to_ascii_lowercase())
                .copied()
                .unwrap_or(GpuPreference::Auto)
        } else {
            GpuPreference::Auto
        };

        grouped
            .entry(key)
            .and_modify(|g| {
                if !g.pids.contains(&s.pid) {
                    g.pids.push(s.pid);
                }
                if s.engine == GpuEngine::Discrete {
                    g.engine = GpuEngine::Discrete;
                }
            })
            .or_insert_with(|| GpuAppGroup {
                name: s.name,
                exe_path: s.exe_path,
                pids: vec![s.pid],
                engine: s.engine,
                preference: pref,
            });
    }

    let mut out: Vec<GpuAppGroup> = grouped.into_values().collect();
    for g in &mut out {
        g.pids.sort_unstable();
    }
    out.sort_by(|a, b| {
        let eng_ord = |e: GpuEngine| match e {
            GpuEngine::Discrete => 0u8,
            GpuEngine::Integrated => 1u8,
        };
        eng_ord(a.engine)
            .cmp(&eng_ord(b.engine))
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });
    out
}

/// Converts raw `UserGpuPreferences` key-value map into sorted user-facing preference rules.
pub fn build_pref_rules(prefs_map: &BTreeMap<String, String>) -> Vec<GpuPrefRule> {
    let mut rules = Vec::new();
    for (target, raw_value) in prefs_map {
        if is_internal_gpu_pref_key(target) {
            continue;
        }
        let pref = parse_gpu_preference(raw_value);
        let (display_name, is_uwp) = display_name_from_target(target);
        rules.push(GpuPrefRule {
            target: target.clone(),
            display_name,
            preference: pref,
            raw_value: raw_value.clone(),
            is_uwp,
        });
    }
    rules.sort_by(|a, b| {
        a.display_name
            .to_ascii_lowercase()
            .cmp(&b.display_name.to_ascii_lowercase())
    });
    rules
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpu_pref_lossless_update_preserves_other_flags() {
        // Preserves AutoHDR & SwapEffect flags when changing preference
        let orig = Some("SwapEffectUpgradeEnable=1;GpuPreference=1;AutoHDREnable=1;");
        assert_eq!(
            update_gpu_preference_raw(orig, GpuPreference::HighPerformance),
            Some("SwapEffectUpgradeEnable=1;AutoHDREnable=1;GpuPreference=2;".into())
        );
        // Removing preference keeps other flags intact
        assert_eq!(
            update_gpu_preference_raw(orig, GpuPreference::Auto),
            Some("SwapEffectUpgradeEnable=1;AutoHDREnable=1;".into())
        );
        // Deleting a pure GpuPreference entry returns None so registry key can be removed cleanly
        assert_eq!(
            update_gpu_preference_raw(Some("GpuPreference=1;"), GpuPreference::Auto),
            None
        );
        assert_eq!(
            update_gpu_preference_raw(None, GpuPreference::PowerSaving),
            Some("GpuPreference=1;".into())
        );
    }

    #[test]
    fn gpu_process_aggregation_merges_multi_process_apps_and_prioritizes_dgpu() {
        let mut prefs = BTreeMap::new();
        prefs.insert(
            "C:\\Program Files\\Microsoft\\Edge\\msedge.exe".into(),
            "GpuPreference=1;".into(),
        );
        prefs.insert("DirectXUserGlobalSettings".into(), "VRROptimizeEnable=0;".into());

        let samples = vec![
            RawGpuProcess {
                pid: 200,
                name: "msedge.exe".into(),
                exe_path: "C:\\Program Files\\Microsoft\\Edge\\msedge.exe".into(),
                engine: GpuEngine::Integrated,
            },
            RawGpuProcess {
                pid: 100,
                name: "msedge.exe".into(),
                exe_path: "C:\\Program Files\\Microsoft\\Edge\\msedge.exe".into(),
                engine: GpuEngine::Integrated,
            },
            RawGpuProcess {
                pid: 300,
                name: "blender.exe".into(),
                exe_path: "C:\\Blender\\blender.exe".into(),
                engine: GpuEngine::Integrated,
            },
            RawGpuProcess {
                pid: 301,
                name: "blender.exe".into(),
                exe_path: "C:\\Blender\\blender.exe".into(),
                engine: GpuEngine::Discrete,
            },
        ];

        let groups = aggregate_gpu_processes(samples, &prefs);
        assert_eq!(groups.len(), 2);
        // Discrete comes first
        assert_eq!(groups[0].name, "blender.exe");
        assert_eq!(groups[0].engine, GpuEngine::Discrete);
        assert_eq!(groups[0].pids, vec![300, 301]);
        assert_eq!(groups[0].preference, GpuPreference::Auto);

        assert_eq!(groups[1].name, "msedge.exe");
        assert_eq!(groups[1].engine, GpuEngine::Integrated);
        assert_eq!(groups[1].pids, vec![100, 200]);
        assert_eq!(groups[1].preference, GpuPreference::PowerSaving);
    }

    #[test]
    fn display_name_handles_win32_paths_and_uwp_aumids() {
        assert_eq!(
            display_name_from_target("C:\\Program Files\\Microsoft Office\\root\\Office16\\WINWORD.EXE"),
            ("WINWORD.EXE".into(), false)
        );
        assert_eq!(
            display_name_from_target("Microsoft.WindowsCamera_8wekyb3d8bbwe!App"),
            ("WindowsCamera".into(), true)
        );
    }

    #[test]
    fn module_classifier_separates_nvidia_intel_and_amd() {
        assert_eq!(classify_gpu_module("nvwgf2umx.dll", false), Some(GpuEngine::Discrete));
        assert_eq!(classify_gpu_module("igd10um64xe.dll", false), Some(GpuEngine::Integrated));
        assert_eq!(classify_gpu_module("igxelpicd64.dll", false), Some(GpuEngine::Integrated));
        assert_eq!(classify_gpu_module("amdxc64.dll", true), Some(GpuEngine::Discrete));
        assert_eq!(classify_gpu_module("amdxc64.dll", false), Some(GpuEngine::Integrated));
        assert_eq!(classify_gpu_module("kernel32.dll", false), None);
    }
}
