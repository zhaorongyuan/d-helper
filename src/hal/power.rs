use crate::domain::config::ThermalProfileConfig;
use crate::domain::model_profile::CpuSweetspotPreset;
use std::process::Command;
use windows::core::{w, GUID, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, LocalFree, HANDLE, HLOCAL};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Power::{
    PowerGetActiveScheme, PowerSetActiveScheme, PowerWriteACValueIndex, PowerWriteDCValueIndex,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

// Standard Windows Power Overlay GUIDs
const OVERLAY_EFFICIENCY: GUID = GUID::from_u128(0x961cc777_2547_4f9d_8174_7d86181b8a7a);
const OVERLAY_BALANCED: GUID = GUID::from_u128(0x00000000_0000_0000_0000_000000000000);
const OVERLAY_PERFORMANCE: GUID = GUID::from_u128(0xded574b5_45a0_4f42_8737_46345c09c238);

// Verified SUB_PROCESSOR & CPU setting GUIDs on Dell 7620 (powercfg /qh)
const SUB_PROCESSOR: GUID = GUID::from_u128(0x54533251_82be_4824_96c1_47b60b740d00);
const GUID_PERFBOOSTMODE: GUID = GUID::from_u128(0xbe337238_0d82_4146_a960_4f3749d470c7);
const GUID_PROCFREQMAX: GUID = GUID::from_u128(0x75b0ae3f_bce0_45a7_8c89_c9611c25e100);
const GUID_PROCFREQMAX1: GUID = GUID::from_u128(0x75b0ae3f_bce0_45a7_8c89_c9611c25e101);
const GUID_PERFEPP: GUID = GUID::from_u128(0x36687f9e_e3a5_4dbf_b1dc_15eb381c6863);
const GUID_PERFEPP1: GUID = GUID::from_u128(0x36687f9e_e3a5_4dbf_b1dc_15eb381c6864);
const GUID_HETEROPOLICY: GUID = GUID::from_u128(0x7f2f5cfa_f10c_4823_b5e1_e93ae85f46b5);
const GUID_SCHEDPOLICY: GUID = GUID::from_u128(0x93b8b6dc_0698_4d1c_9ee4_0644e900c85d);
const GUID_SHORTSCHEDPOLICY: GUID = GUID::from_u128(0xbae08b81_2d5e_4688_ad6a_13243356654b);
const GUID_CPMAXCORES1: GUID = GUID::from_u128(0xea062031_0e34_4ff1_9b6d_eb1059334029);

type FnGetOverlay = unsafe extern "system" fn(*mut GUID) -> u32;
type FnSetOverlay = unsafe extern "system" fn(*const GUID) -> u32;

fn load_powrprof_fn<T>(name: &[u8]) -> Option<T> {
    unsafe {
        let dll: Vec<u16> = "powrprof.dll\0".encode_utf16().collect();
        let h = LoadLibraryW(PCWSTR(dll.as_ptr())).ok()?;
        let p = GetProcAddress(h, windows::core::PCSTR(name.as_ptr()))?;
        Some(std::mem::transmute_copy(&p))
    }
}

pub fn is_elevated() -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elev = TOKEN_ELEVATION::default();
        let mut ret_len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some((&mut elev as *mut TOKEN_ELEVATION).cast()),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elev.TokenIsElevated != 0
    }
}

pub fn relaunch_elevated(start_visible: bool) -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let exe_w: Vec<u16> = exe.to_string_lossy().encode_utf16().chain(Some(0)).collect();
    let args = if start_visible {
        "gui --show --no-elevate"
    } else {
        "gui --no-elevate"
    };
    let args_w: Vec<u16> = args.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let res = ShellExecuteW(
            None,
            w!("runas"),
            PCWSTR(exe_w.as_ptr()),
            PCWSTR(args_w.as_ptr()),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
        (res.0 as isize) > 32
    }
}

pub fn get_power_overlay() -> String {
    let mut g = GUID::zeroed();
    if let Some(f) = load_powrprof_fn::<FnGetOverlay>(b"PowerGetActualOverlayScheme\0") {
        unsafe {
            if f(&mut g) == 0 {
                return match g {
                    x if x == OVERLAY_EFFICIENCY => "efficiency".into(),
                    x if x == OVERLAY_BALANCED => "balanced".into(),
                    x if x == OVERLAY_PERFORMANCE => "performance".into(),
                    _ => format!("{g:?}"),
                };
            }
        }
    }
    "unknown".into()
}

pub fn set_power_overlay(mode: &str) -> Result<(), String> {
    let g = match mode.to_ascii_lowercase().as_str() {
        "efficiency" | "saver" | "节能" | "最佳能效" => OVERLAY_EFFICIENCY,
        "balanced" | "balance" | "平衡" => OVERLAY_BALANCED,
        "performance" | "perf" | "最佳性能" => OVERLAY_PERFORMANCE,
        "none" | "" => return Ok(()),
        _ => return Err(format!("Unknown power overlay: {mode}")),
    };
    let f = load_powrprof_fn::<FnSetOverlay>(b"PowerSetActiveOverlayScheme\0")
        .ok_or("PowerSetActiveOverlayScheme not available in powrprof.dll")?;
    let rc = unsafe { f(&g) };
    if rc != 0 {
        return Err(format!("PowerSetActiveOverlayScheme failed: {rc}"));
    }
    Ok(())
}

fn get_active_scheme_guid() -> Result<GUID, String> {
    unsafe {
        let mut ptr: *mut GUID = std::ptr::null_mut();
        let rc = PowerGetActiveScheme(None, &mut ptr);
        if rc.0 != 0 || ptr.is_null() {
            return Err(format!("PowerGetActiveScheme failed: {}", rc.0));
        }
        let g = *ptr;
        let _ = LocalFree(HLOCAL(ptr as _));
        Ok(g)
    }
}

pub fn apply_cpu_profile(cfg: &ThermalProfileConfig, on_ac: bool) -> Result<(), String> {
    let scheme = get_active_scheme_guid()?;
    let write = |setting: &GUID, val: u32| -> Result<(), String> {
        unsafe {
            let rc = if on_ac {
                PowerWriteACValueIndex(None, &scheme, Some(&SUB_PROCESSOR), Some(setting), val).0
            } else {
                PowerWriteDCValueIndex(None, &scheme, Some(&SUB_PROCESSOR), Some(setting), val)
            };
            if rc != 0 {
                return Err(format!("PowerWriteValueIndex failed: {rc}"));
            }
        }
        Ok(())
    };

    write(&GUID_HETEROPOLICY, 0)?;
    write(&GUID_PERFBOOSTMODE, cfg.turbo_boost)?;
    write(&GUID_PROCFREQMAX, cfg.e_max_mhz)?;
    write(&GUID_PROCFREQMAX1, cfg.p_max_mhz)?;
    write(&GUID_PERFEPP, cfg.epp)?;
    write(&GUID_PERFEPP1, cfg.epp)?;
    write(&GUID_SCHEDPOLICY, cfg.sched_policy)?;
    write(&GUID_SHORTSCHEDPOLICY, cfg.sched_policy)?;
    write(&GUID_CPMAXCORES1, cfg.p_core_max_pct)?;

    unsafe {
        let rc = PowerSetActiveScheme(None, Some(&scheme));
        if rc.0 != 0 {
            return Err(format!("PowerSetActiveScheme failed: {}", rc.0));
        }
    }
    Ok(())
}

pub fn apply_sweetspot_dc(preset: Option<&CpuSweetspotPreset>) -> Result<(), String> {
    let profile = match preset {
        Some(p) => p.to_thermal_profile(),
        None => ThermalProfileConfig {
            overlay: "none".into(),
            apply_cpu_tuning: true,
            turbo_boost: 2,
            e_max_mhz: 3200,
            p_max_mhz: 3000,
            epp: 50,
            sched_policy: 4,
            p_core_max_pct: 100,
            on_enter_cmd: String::new(),
        },
    };
    apply_cpu_profile(&profile, false)
}

pub fn apply_p0_dc_default() -> Result<(), String> {
    let scheme = get_active_scheme_guid()?;
    unsafe {
        let _ = PowerWriteDCValueIndex(None, &scheme, Some(&SUB_PROCESSOR), Some(&GUID_HETEROPOLICY), 0);
        let _ = PowerWriteDCValueIndex(None, &scheme, Some(&SUB_PROCESSOR), Some(&GUID_PERFBOOSTMODE), 2);
        let _ = PowerWriteDCValueIndex(None, &scheme, Some(&SUB_PROCESSOR), Some(&GUID_PROCFREQMAX), 0);
        let _ = PowerWriteDCValueIndex(None, &scheme, Some(&SUB_PROCESSOR), Some(&GUID_PROCFREQMAX1), 0);
        let _ = PowerWriteDCValueIndex(None, &scheme, Some(&SUB_PROCESSOR), Some(&GUID_PERFEPP), 90);
        let _ = PowerWriteDCValueIndex(None, &scheme, Some(&SUB_PROCESSOR), Some(&GUID_PERFEPP1), 80);
        let _ = PowerWriteDCValueIndex(None, &scheme, Some(&SUB_PROCESSOR), Some(&GUID_SCHEDPOLICY), 5);
        let _ = PowerWriteDCValueIndex(None, &scheme, Some(&SUB_PROCESSOR), Some(&GUID_SHORTSCHEDPOLICY), 5);
        let _ = PowerWriteDCValueIndex(None, &scheme, Some(&SUB_PROCESSOR), Some(&GUID_CPMAXCORES1), 100);
        let rc = PowerSetActiveScheme(None, Some(&scheme));
        if rc.0 != 0 {
            return Err(format!("PowerSetActiveScheme failed: {}", rc.0));
        }
    }
    Ok(())
}

// ============================================================================
// Task Scheduler Autostart (Highest Privilege, Zero UAC Prompt on Logon)
// ============================================================================

const TASK_NAME: &str = "D-Helper_AutoStart";

pub fn autostart_status() -> bool {
    Command::new("schtasks.exe")
        .args(["/Query", "/TN", TASK_NAME])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

pub fn autostart_install() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe_str = exe
        .to_string_lossy()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;");
    // Use Task XML so D-Helper starts on battery too and is never killed after 72h idle limit
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>D-Helper Hardware Control Center (UAC-free logon autostart)</Description></RegistrationInfo>
  <Triggers><LogonTrigger><Enabled>true</Enabled><Delay>PT3S</Delay></LogonTrigger></Triggers>
  <Principals><Principal id="Author"><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>false</AllowHardTerminate>
    <StartWhenAvailable>true</StartWhenAvailable>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>7</Priority>
  </Settings>
  <Actions Context="Author"><Exec><Command>{exe_str}</Command><Arguments>gui</Arguments></Exec></Actions>
</Task>"#
    );
    let tmp_xml = std::env::temp_dir().join("d_helper_autostart_task.xml");
    // Write UTF-16LE with BOM for schtasks /XML
    let mut bytes = vec![0xFFu8, 0xFEu8];
    for u in xml.encode_utf16() {
        bytes.extend_from_slice(&u.to_le_bytes());
    }
    std::fs::write(&tmp_xml, bytes).map_err(|e| format!("write task xml failed: {e}"))?;
    let xml_path_str = tmp_xml.to_string_lossy().to_string();
    let out = Command::new("schtasks.exe")
        .args(["/Create", "/TN", TASK_NAME, "/XML", &xml_path_str, "/F"])
        .output()
        .map_err(|e| format!("schtasks failed: {e}"))?;
    let _ = std::fs::remove_file(&tmp_xml);
    if !out.status.success() {
        return Err(format!(
            "schtasks /Create failed: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(())
}

pub fn autostart_remove() -> Result<(), String> {
    let out = Command::new("schtasks.exe")
        .args(["/Delete", "/TN", TASK_NAME, "/F"])
        .output()
        .map_err(|e| format!("schtasks failed: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "schtasks /Delete failed: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(())
}
