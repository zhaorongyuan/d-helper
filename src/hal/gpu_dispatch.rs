use crate::domain::gpu::{
    aggregate_gpu_processes, build_pref_rules, classify_gpu_module, is_internal_gpu_pref_key,
    is_system_shell_process, update_gpu_preference_raw, GpuAppGroup, GpuEngine, GpuPrefRule,
    GpuPreference, GpuProcessScope, RawGpuProcess,
};
use crate::hal::pnp;
use std::collections::BTreeMap;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Module32FirstW, Module32NextW, Process32FirstW, Process32NextW,
    MODULEENTRY32W, PROCESSENTRY32W, TH32CS_SNAPMODULE, TH32CS_SNAPMODULE32, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegEnumValueW, RegOpenKeyExW, RegQueryValueExW,
    RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE,
    REG_OPTION_NON_VOLATILE, REG_SZ,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, TerminateProcess, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
};

const USER_GPU_PREF_SUBKEY: &str = "Software\\Microsoft\\DirectX\\UserGpuPreferences";

fn to_wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn query_process_exe_path(pid: u32) -> String {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return String::new();
        };
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            h,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(h);
        if ok && len > 0 {
            String::from_utf16_lossy(&buf[..len as usize])
        } else {
            String::new()
        }
    }
}

/// Reads the entire `HKCU\Software\Microsoft\DirectX\UserGpuPreferences` key as a raw map
/// (used both for listing configured rules and for lossless pre-modification backup/restore).
pub fn read_all_user_gpu_prefs_raw() -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let subkey = to_wide_z(USER_GPU_PREF_SUBKEY);
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_QUERY_VALUE,
            &mut hkey,
        )
        .is_err()
        {
            return map;
        }
        let mut idx = 0u32;
        let mut name_buf = vec![0u16; 1024];
        let mut data_buf = vec![0u8; 2048];
        loop {
            let mut name_len = name_buf.len() as u32;
            let mut data_len = data_buf.len() as u32;
            let mut val_type = 0u32;
            let err = RegEnumValueW(
                hkey,
                idx,
                PWSTR(name_buf.as_mut_ptr()),
                &mut name_len,
                None,
                Some(&mut val_type),
                Some(data_buf.as_mut_ptr()),
                Some(&mut data_len),
            );
            if err == ERROR_NO_MORE_ITEMS {
                break;
            }
            idx += 1;
            if err != ERROR_SUCCESS || val_type != REG_SZ.0 {
                continue;
            }
            let name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
            let u16s: Vec<u16> = data_buf[..(data_len as usize).min(data_buf.len())]
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .take_while(|&v| v != 0)
                .collect();
            let val = String::from_utf16_lossy(&u16s);
            map.insert(name, val);
        }
        let _ = RegCloseKey(hkey);
    }
    map
}

fn read_single_pref_raw(hkey: HKEY, target: &str) -> Option<String> {
    let val_name = to_wide_z(target);
    let mut buf = [0u8; 1024];
    let mut sz = buf.len() as u32;
    let ok = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(val_name.as_ptr()),
            None,
            None,
            Some(buf.as_mut_ptr()),
            Some(&mut sz),
        )
    }
    .is_ok();
    if !ok || sz < 2 {
        return None;
    }
    let u16s: Vec<u16> = buf[..(sz as usize).min(buf.len())]
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&v| v != 0)
        .collect();
    Some(String::from_utf16_lossy(&u16s))
}

/// Losslessly writes or removes `GpuPreference` for a specific target (exe path or UWP AUMID),
/// preserving all unrelated DirectX flags (AutoHDR, SwapEffect, etc.).
pub fn set_user_gpu_preference(target: &str, pref: GpuPreference) -> Result<(), String> {
    let trimmed = target.trim();
    if is_internal_gpu_pref_key(trimmed) {
        return Err("Refusing to modify empty or Windows global DirectX key".into());
    }
    let subkey = to_wide_z(USER_GPU_PREF_SUBKEY);
    let val_name = to_wide_z(trimmed);
    unsafe {
        let mut hkey = HKEY::default();
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE | KEY_QUERY_VALUE,
            None,
            &mut hkey,
            None,
        )
        .ok()
        .map_err(|e| format!("RegCreateKeyExW(UserGpuPreferences) failed: {e}"))?;

        let existing = read_single_pref_raw(hkey, trimmed);
        let next_raw = update_gpu_preference_raw(existing.as_deref(), pref);

        let res = match next_raw {
            Some(val_str) => {
                let data_w = to_wide_z(&val_str);
                let bytes: Vec<u8> = data_w.iter().flat_map(|u| u.to_le_bytes()).collect();
                RegSetValueExW(hkey, PCWSTR(val_name.as_ptr()), 0, REG_SZ, Some(&bytes))
                    .ok()
                    .map_err(|e| format!("RegSetValueExW failed: {e}"))
            }
            None => {
                let _ = RegDeleteValueW(hkey, PCWSTR(val_name.as_ptr()));
                Ok(())
            }
        };
        let _ = RegCloseKey(hkey);
        res
    }
}

/// Restores `HKCU\Software\Microsoft\DirectX\UserGpuPreferences` back to an exact saved snapshot:
/// - Re-writes every original entry with its exact saved string value
/// - Deletes only entries added after the snapshot (never touches Windows global settings unless in diff)
pub fn restore_user_gpu_prefs_exact(
    snapshot: &BTreeMap<String, String>,
) -> Result<(usize, usize), String> {
    let current = read_all_user_gpu_prefs_raw();
    let subkey = to_wide_z(USER_GPU_PREF_SUBKEY);
    unsafe {
        let mut hkey = HKEY::default();
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE | KEY_QUERY_VALUE,
            None,
            &mut hkey,
            None,
        )
        .ok()
        .map_err(|e| format!("RegCreateKeyExW(UserGpuPreferences) failed: {e}"))?;

        let mut restored = 0usize;
        let mut removed = 0usize;

        // 1. Delete entries that were not present in the original snapshot (never delete global key)
        for cur_k in current.keys() {
            if is_internal_gpu_pref_key(cur_k) {
                continue;
            }
            if !snapshot.contains_key(cur_k) {
                let wn = to_wide_z(cur_k);
                if RegDeleteValueW(hkey, PCWSTR(wn.as_ptr())) == ERROR_SUCCESS {
                    removed += 1;
                }
            }
        }

        // 2. Restore original entries that were modified or removed
        for (k, orig_v) in snapshot {
            if is_internal_gpu_pref_key(k) {
                continue;
            }
            if current.get(k).map(String::as_str) != Some(orig_v.as_str()) {
                let wn = to_wide_z(k);
                let data_w = to_wide_z(orig_v);
                let bytes: Vec<u8> = data_w.iter().flat_map(|u| u.to_le_bytes()).collect();
                if RegSetValueExW(hkey, PCWSTR(wn.as_ptr()), 0, REG_SZ, Some(&bytes))
                    == ERROR_SUCCESS
                {
                    restored += 1;
                }
            }
        }

        let _ = RegCloseKey(hkey);
        Ok((restored, removed))
    }
}

pub fn list_configured_gpu_prefs() -> Vec<GpuPrefRule> {
    let raw = read_all_user_gpu_prefs_raw();
    build_pref_rules(&raw)
}

pub fn kill_pids(pids: &[u32]) -> Vec<u32> {
    let mut killed = Vec::new();
    for &pid in pids {
        if pid <= 4 {
            continue;
        }
        unsafe {
            if let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                if TerminateProcess(h, 1).is_ok() {
                    killed.push(pid);
                }
                let _ = CloseHandle(h);
            }
        }
    }
    killed
}

pub fn kill_single_pid(pid: u32) -> Result<(), String> {
    if pid <= 4 {
        return Err("Refusing to terminate system PID".into());
    }
    unsafe {
        let h = OpenProcess(PROCESS_TERMINATE, false, pid)
            .map_err(|e| format!("OpenProcess(PID {pid}) failed: {e}"))?;
        let res = TerminateProcess(h, 1)
            .map_err(|e| format!("TerminateProcess(PID {pid}) failed: {e}"));
        let _ = CloseHandle(h);
        res
    }
}

/// Scans running user applications by inspecting loaded GPU driver DLLs via read-only ToolHelp
/// snapshots — NEVER invokes DXGI/NVAPI/CUDA, so scanning iGPU processes NEVER wakes a sleeping D3 dGPU!
/// When `scope == Discrete` and the discrete GPU is already in D3 (0W), returns empty immediately.
pub fn scan_gpu_app_groups(scope: GpuProcessScope) -> Vec<GpuAppGroup> {
    let st = pnp::get_discrete_gpu_status();
    if scope == GpuProcessScope::Discrete && !st.is_awake {
        return Vec::new();
    }
    let dgpu_is_amd = st.instance_id.to_ascii_uppercase().contains("VEN_1002");
    let allow_dgpu = st.is_awake && matches!(scope, GpuProcessScope::Discrete | GpuProcessScope::All);
    let allow_igpu = matches!(scope, GpuProcessScope::Integrated | GpuProcessScope::All);

    let mut samples = Vec::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return Vec::new();
        };
        let mut pe = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &mut pe).is_ok() {
            loop {
                let name_len = pe
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(pe.szExeFile.len());
                let name = String::from_utf16_lossy(&pe.szExeFile[..name_len]);
                let nl = name.to_ascii_lowercase();
                if pe.th32ProcessID > 4 && !is_system_shell_process(&nl) {
                    if let Ok(msnap) = CreateToolhelp32Snapshot(
                        TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32,
                        pe.th32ProcessID,
                    ) {
                        let mut me = MODULEENTRY32W {
                            dwSize: std::mem::size_of::<MODULEENTRY32W>() as u32,
                            ..Default::default()
                        };
                        let mut seen_dgpu = false;
                        let mut seen_igpu = false;
                        if Module32FirstW(msnap, &mut me).is_ok() {
                            loop {
                                let ml = me
                                    .szModule
                                    .iter()
                                    .position(|&c| c == 0)
                                    .unwrap_or(me.szModule.len());
                                let mname = String::from_utf16_lossy(&me.szModule[..ml])
                                    .to_ascii_lowercase();
                                match classify_gpu_module(&mname, dgpu_is_amd) {
                                    Some(GpuEngine::Discrete) => {
                                        seen_dgpu = true;
                                        break;
                                    }
                                    Some(GpuEngine::Integrated) => {
                                        seen_igpu = true;
                                    }
                                    None => {}
                                }
                                if Module32NextW(msnap, &mut me).is_err() {
                                    break;
                                }
                            }
                        }
                        let _ = CloseHandle(msnap);

                        let engine_opt = if seen_dgpu && allow_dgpu {
                            Some(GpuEngine::Discrete)
                        } else if !seen_dgpu && seen_igpu && allow_igpu {
                            Some(GpuEngine::Integrated)
                        } else {
                            None
                        };
                        if let Some(engine) = engine_opt {
                            let exe_path = query_process_exe_path(pe.th32ProcessID);
                            samples.push(RawGpuProcess {
                                pid: pe.th32ProcessID,
                                name,
                                exe_path,
                                engine,
                            });
                        }
                    }
                }
                if Process32NextW(snap, &mut pe).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }

    let prefs_map = read_all_user_gpu_prefs_raw();
    let groups = aggregate_gpu_processes(samples, &prefs_map);
    match scope {
        GpuProcessScope::Discrete => groups
            .into_iter()
            .filter(|g| g.engine == GpuEngine::Discrete)
            .collect(),
        GpuProcessScope::Integrated => groups
            .into_iter()
            .filter(|g| g.engine == GpuEngine::Integrated)
            .collect(),
        GpuProcessScope::All => groups,
    }
}

pub fn kill_all_dgpu_apps() -> Vec<GpuAppGroup> {
    let groups = scan_gpu_app_groups(GpuProcessScope::Discrete);
    let mut killed_groups = Vec::new();
    for g in groups {
        let done = kill_pids(&g.pids);
        if !done.is_empty() {
            killed_groups.push(g);
        }
    }
    killed_groups
}
