use crate::domain::model_profile::NvramOffsets;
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

/// Read-only UEFI NVRAM snapshot strictly driven by verified ModelProfile.nvram_offsets.
/// Safely returns `readable = false` on models without verified offsets so wrong bytes are never shown.
pub fn read_uefi_nvram_info(offsets: Option<&NvramOffsets>) -> UefiNvramInfo {
    let mut info = UefiNvramInfo::default();
    let Some(off) = offsets else {
        return info;
    };
    if !enable_sys_env_priv() {
        return info;
    }
    if let Some(c) = read_uefi_var("CpuSetup", &off.cpu_setup_guid, 4096) {
        if c.len() >= off.cpu_setup_min_len {
            info.readable = true;
            info.tcc_offset_c = c[off.tcc_offset];
            info.tj_max_effective_c = 100u8.saturating_sub(info.tcc_offset_c);
            info.cfg_lock = c[off.cfg_lock] != 0;
            info.oc_lock = c[off.oc_lock] != 0;
            info.undervolt_protection = c[off.uv_protection] != 0;
            info.acoustic_noise_mitigation = c[off.acoustic_noise] != 0;
        }
    }
    if let Some(s) = read_uefi_var("Setup", &off.setup_guid, 4096) {
        if s.len() >= off.setup_min_len {
            info.native_aspm = s[off.native_aspm] != 0;
            info.low_power_s0_idle = s[off.s0ix] != 0;
            info.intel_dtt = s[off.intel_dtt] != 0;
        }
    }
    if let Some(sa) = read_uefi_var("SaSetup", &off.sa_setup_guid, 4096) {
        if sa.len() >= off.sa_setup_min_len {
            info.resizable_bar = sa[off.rebar] != 0;
        }
    }
    info
}
