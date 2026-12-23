use crate::domain::types::UefiNvramInfo;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE, LUID};
use windows::Win32::Security::{
    AdjustTokenPrivileges, LookupPrivilegeValueW, LUID_AND_ATTRIBUTES, SE_PRIVILEGE_ENABLED,
    TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::System::WindowsProgramming::GetFirmwareEnvironmentVariableW;

fn enable_sys_env_priv() -> bool {
    unsafe {
        let mut tok = HANDLE::default();
        if OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut tok,
        )
        .is_err()
        {
            return false;
        }
        let mut luid = LUID::default();
        let priv_name: Vec<u16> = "SeSystemEnvironmentPrivilege"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let ok = if LookupPrivilegeValueW(PCWSTR::null(), PCWSTR(priv_name.as_ptr()), &mut luid)
            .is_ok()
        {
            let tp = TOKEN_PRIVILEGES {
                PrivilegeCount: 1,
                Privileges: [LUID_AND_ATTRIBUTES {
                    Luid: luid,
                    Attributes: SE_PRIVILEGE_ENABLED,
                }],
            };
            AdjustTokenPrivileges(tok, false, Some(&tp), 0, None, None).is_ok()
        } else {
            false
        };
        let _ = CloseHandle(tok);
        ok
    }
}

fn read_uefi_var(name: &str, guid: &str, max_len: usize) -> Option<Vec<u8>> {
    let wn: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    let wg: Vec<u16> = format!("{{{guid}}}")
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut buf = vec![0u8; max_len];
    let n = unsafe {
        GetFirmwareEnvironmentVariableW(
            PCWSTR(wn.as_ptr()),
            PCWSTR(wg.as_ptr()),
            Some(buf.as_mut_ptr() as *mut _),
            buf.len() as u32,
        )
    };
    if n == 0 {
        None
    } else {
        buf.truncate(n as usize);
        Some(buf)
    }
}

/// Read-only UEFI NVRAM snapshot verified against Dell 0B71 BIOS 1.39.0 / 1.41.0 IFR layouts
pub fn read_uefi_nvram_info() -> UefiNvramInfo {
    let mut info = UefiNvramInfo::default();
    if !enable_sys_env_priv() {
        return info;
    }
    if let Some(c) = read_uefi_var("CpuSetup", "b08f97ff-e6e8-4193-a997-5e9e9b0adb32", 2048) {
        if c.len() > 0x0381 {
            info.readable = true;
            info.tcc_offset_c = c[0x007F];
            info.tj_max_effective_c = 100u8.saturating_sub(info.tcc_offset_c);
            info.cfg_lock = c[0x0043] != 0;
            info.oc_lock = c[0x010E] != 0;
            info.undervolt_protection = c[0x0381] != 0;
            info.acoustic_noise_mitigation = c[0x01FC] != 0;
        }
    }
    if let Some(s) = read_uefi_var("Setup", "ec87d643-eba4-4bb5-a1e5-3f3e36b20da9", 4096) {
        if s.len() > 0x06B1 {
            info.native_aspm = s[0x0012] != 0;
            info.low_power_s0_idle = s[0x001C] != 0;
            info.intel_dtt = s[0x06B1] != 0;
        }
    }
    if let Some(sa) = read_uefi_var("SaSetup", "72c5e28c-7783-43a1-8767-fad73fccafa4", 2048) {
        if sa.len() > 0x042B {
            info.resizable_bar = sa[0x042B] != 0;
        }
    }
    info
}
