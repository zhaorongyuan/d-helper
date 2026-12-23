use crate::domain::model_profile::MotionSensorQuirk;
use crate::domain::types::{GpuAppEntry, GpuStatus, SensorStatus, ServiceInfo};
use windows::core::{GUID, PCWSTR};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Disable_DevNode, CM_Enable_DevNode, CM_Get_DevNode_Status, CM_Locate_DevNodeW,
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW,
    SetupDiGetDeviceInstanceIdW, SetupDiGetDevicePropertyW, CM_DEVNODE_STATUS_FLAGS,
    CM_DISABLE_UI_NOT_OK, CM_LOCATE_DEVNODE_PHANTOM, CM_PROB, CONFIGRET, CR_SUCCESS,
    DIGCF_ALLCLASSES, DN_DISABLEABLE, DN_STARTED, SP_DEVINFO_DATA,
};
use windows::Win32::Devices::Properties::{
    DEVPKEY_Device_Class, DEVPKEY_Device_DeviceDesc, DEVPKEY_Device_FriendlyName,
    DEVPKEY_Device_PowerData, DEVPROPTYPE,
};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Module32FirstW, Module32NextW, Process32FirstW, Process32NextW,
    MODULEENTRY32W, PROCESSENTRY32W, TH32CS_SNAPMODULE, TH32CS_SNAPMODULE32, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Services::{
    CloseServiceHandle, ControlService, OpenSCManagerW, OpenServiceW, QueryServiceStatus,
    StartServiceW, SC_MANAGER_CONNECT, SERVICE_CONTROL_STOP, SERVICE_QUERY_STATUS,
    SERVICE_RUNNING, SERVICE_START, SERVICE_STATUS, SERVICE_STOP,
};
use windows::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};

fn read_devprop_string(
    hdev: windows::Win32::Devices::DeviceAndDriverInstallation::HDEVINFO,
    data: &SP_DEVINFO_DATA,
    key: &windows::Win32::Devices::Properties::DEVPROPKEY,
) -> String {
    let mut buf = [0u8; 512];
    let mut prop_type = DEVPROPTYPE::default();
    let mut req_sz = 0u32;
    if unsafe {
        SetupDiGetDevicePropertyW(
            hdev,
            data,
            key,
            &mut prop_type,
            Some(&mut buf),
            Some(&mut req_sz),
            0,
        )
    }
    .is_ok()
    {
        let u16s: Vec<u16> = buf[..(req_sz as usize).min(buf.len())]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|&v| v != 0)
            .collect();
        String::from_utf16_lossy(&u16s)
    } else {
        String::new()
    }
}

fn find_device_by_match(
    pred: impl Fn(&str, &str, &str) -> bool,
) -> Option<(String, String, bool, i32)> {
    unsafe {
        let hdev = SetupDiGetClassDevsW(None, PCWSTR::null(), None, DIGCF_ALLCLASSES).ok()?;
        let mut idx = 0u32;
        let mut result = None;
        loop {
            let mut data = SP_DEVINFO_DATA {
                cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
                ..Default::default()
            };
            if SetupDiEnumDeviceInfo(hdev, idx, &mut data).is_err() {
                break;
            }
            idx += 1;

            let mut id_buf = [0u16; 512];
            if SetupDiGetDeviceInstanceIdW(hdev, &data, Some(&mut id_buf), None).is_err() {
                continue;
            }
            let id_len = id_buf.iter().position(|&c| c == 0).unwrap_or(id_buf.len());
            let inst_id = String::from_utf16_lossy(&id_buf[..id_len]);

            let friendly = {
                let f = read_devprop_string(hdev, &data, &DEVPKEY_Device_FriendlyName);
                if f.is_empty() {
                    read_devprop_string(hdev, &data, &DEVPKEY_Device_DeviceDesc)
                } else {
                    f
                }
            };
            let dev_class = read_devprop_string(hdev, &data, &DEVPKEY_Device_Class);

            if pred(&inst_id, &friendly, &dev_class) {
                let mut status = CM_DEVNODE_STATUS_FLAGS(0);
                let mut problem = CM_PROB(0);
                let enabled = CM_Get_DevNode_Status(&mut status, &mut problem, data.DevInst, 0)
                    == CR_SUCCESS
                    && (status.0 & DN_STARTED.0) != 0;

                let mut pwr_buf = [0u8; 128];
                let mut prop_type = DEVPROPTYPE::default();
                let mut req_sz = 0u32;
                let mut pwr_code = -1i32;
                if SetupDiGetDevicePropertyW(
                    hdev,
                    &data,
                    &DEVPKEY_Device_PowerData,
                    &mut prop_type,
                    Some(&mut pwr_buf),
                    Some(&mut req_sz),
                    0,
                )
                .is_ok()
                    && req_sz >= 8
                {
                    pwr_code = i32::from_le_bytes([pwr_buf[4], pwr_buf[5], pwr_buf[6], pwr_buf[7]]);
                }
                let _ = DN_DISABLEABLE;
                result = Some((inst_id, friendly, enabled, pwr_code));
                break;
            }
        }
        let _ = SetupDiDestroyDeviceInfoList(hdev);
        result
    }
}

/// Detects any discrete GPU (NVIDIA RTX/GTX/Quadro via VEN_10DE Display class, or discrete AMD RX/Radeon Pro)
pub fn get_discrete_gpu_status() -> GpuStatus {
    let found = find_device_by_match(|id, name, class| {
        if !class.eq_ignore_ascii_case("Display") {
            return false;
        }
        let id_u = id.to_ascii_uppercase();
        let name_u = name.to_ascii_uppercase();
        if id_u.contains("PCI\\VEN_10DE") {
            return true;
        }
        // Discrete AMD Radeon RX / Pro GPUs (skip integrated "Radeon(TM) Graphics" / "Radeon 780M")
        if id_u.contains("PCI\\VEN_1002")
            && (name_u.contains("RX ") || name_u.contains("RADEON PRO"))
        {
            return true;
        }
        false
    });

    match found {
        Some((inst_id, name, enabled, pwr_code)) => {
            let (power_state, is_awake) = if !enabled {
                ("Disabled(Eco)".into(), false)
            } else {
                match pwr_code {
                    4 => ("D3(0W)".into(), false),
                    1 => ("D0(AWAKE)".into(), true),
                    2 => ("D1".into(), true),
                    3 => ("D2".into(), true),
                    _ => (format!("Code{pwr_code}"), false),
                }
            };
            GpuStatus {
                present: true,
                name: if name.is_empty() {
                    "Discrete GPU".into()
                } else {
                    name
                },
                instance_id: inst_id,
                enabled,
                power_state,
                is_awake,
            }
        }
        None => GpuStatus {
            present: false,
            name: "N/A".into(),
            instance_id: String::new(),
            enabled: false,
            power_state: "NotFound".into(),
            is_awake: false,
        },
    }
}

pub fn get_motion_sensor_status_for(quirk: &MotionSensorQuirk) -> SensorStatus {
    if quirk.hardware_ids.is_empty() && quirk.friendly_names.is_empty() {
        return SensorStatus {
            present: false,
            name: String::new(),
            instance_id: String::new(),
            enabled: false,
        };
    }
    match find_device_by_match(|id, name, _class| {
        let id_u = id.to_ascii_uppercase();
        let match_id = quirk
            .hardware_ids
            .iter()
            .any(|h| !h.is_empty() && id_u.contains(&h.to_ascii_uppercase()));
        let match_name = quirk
            .friendly_names
            .iter()
            .any(|n| !n.is_empty() && name.eq_ignore_ascii_case(n));
        match_id || match_name
    }) {
        Some((inst_id, name, enabled, _)) => SensorStatus {
            present: true,
            name: if name.is_empty() {
                quirk
                    .friendly_names
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "Motion Sensor".into())
            } else {
                name
            },
            instance_id: inst_id,
            enabled,
        },
        None => SensorStatus {
            present: false,
            name: quirk
                .friendly_names
                .first()
                .cloned()
                .unwrap_or_else(|| "Motion Sensor".into()),
            instance_id: String::new(),
            enabled: false,
        },
    }
}

fn set_devnode_enabled(instance_id: &str, enable: bool) -> Result<(), String> {
    if instance_id.is_empty() {
        return Err("Empty device instance ID".into());
    }
    let mut wide: Vec<u16> = instance_id
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let mut devinst = 0u32;
        let rc: CONFIGRET = CM_Locate_DevNodeW(
            &mut devinst,
            PCWSTR(wide.as_mut_ptr()),
            CM_LOCATE_DEVNODE_PHANTOM,
        );
        if rc != CR_SUCCESS {
            return Err(format!(
                "CM_Locate_DevNodeW({instance_id}) failed: CR=0x{:X}",
                rc.0
            ));
        }
        let rc2 = if enable {
            CM_Enable_DevNode(devinst, 0)
        } else {
            CM_Disable_DevNode(devinst, CM_DISABLE_UI_NOT_OK)
        };
        if rc2 != CR_SUCCESS {
            return Err(format!(
                "CM_{}_DevNode failed: CR=0x{:X}",
                if enable { "Enable" } else { "Disable" },
                rc2.0
            ));
        }
    }
    Ok(())
}

pub fn set_gpu_eco_mode(eco: bool) -> Result<GpuStatus, String> {
    let st = get_discrete_gpu_status();
    if !st.present {
        return Err("No discrete GPU found on this laptop".into());
    }
    set_devnode_enabled(&st.instance_id, !eco)?;
    std::thread::sleep(std::time::Duration::from_millis(600));
    Ok(get_discrete_gpu_status())
}

pub fn set_motion_sensor_enabled_for(
    quirk: &MotionSensorQuirk,
    enable: bool,
) -> Result<SensorStatus, String> {
    let st = get_motion_sensor_status_for(quirk);
    if !st.present {
        return Err("Motion sensor not found on this laptop".into());
    }
    set_devnode_enabled(&st.instance_id, enable)?;
    std::thread::sleep(std::time::Duration::from_millis(300));
    Ok(get_motion_sensor_status_for(quirk))
}

/// Only scans for GPU-using user apps when discrete GPU is actually AWAKE (D0) so we never wake a sleeping GPU!
pub fn list_gpu_apps() -> Vec<GpuAppEntry> {
    let st = get_discrete_gpu_status();
    if !st.is_awake {
        return Vec::new();
    }
    let mut out = Vec::new();
    let skip = [
        "system",
        "registry",
        "dwm.exe",
        "csrss.exe",
        "explorer.exe",
        "svchost.exe",
        "d-helper.exe",
    ];
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return out;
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
                if pe.th32ProcessID > 4 && !skip.contains(&nl.as_str()) {
                    if let Ok(msnap) = CreateToolhelp32Snapshot(
                        TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32,
                        pe.th32ProcessID,
                    ) {
                        let mut me = MODULEENTRY32W {
                            dwSize: std::mem::size_of::<MODULEENTRY32W>() as u32,
                            ..Default::default()
                        };
                        let mut uses_nv = false;
                        if Module32FirstW(msnap, &mut me).is_ok() {
                            loop {
                                let ml = me
                                    .szModule
                                    .iter()
                                    .position(|&c| c == 0)
                                    .unwrap_or(me.szModule.len());
                                let mname =
                                    String::from_utf16_lossy(&me.szModule[..ml]).to_ascii_lowercase();
                                if mname.starts_with("nvoglv")
                                    || mname.starts_with("nvwgf2um")
                                    || mname.starts_with("nvcuda")
                                    || mname.starts_with("nvldumdx")
                                    || mname.starts_with("nvapi")
                                {
                                    uses_nv = true;
                                    break;
                                }
                                if Module32NextW(msnap, &mut me).is_err() {
                                    break;
                                }
                            }
                        }
                        let _ = CloseHandle(msnap);
                        if uses_nv {
                            out.push(GpuAppEntry {
                                pid: pe.th32ProcessID,
                                name,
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
    out
}

pub fn kill_gpu_apps() -> Vec<GpuAppEntry> {
    let apps = list_gpu_apps();
    let mut killed = Vec::new();
    for a in apps {
        unsafe {
            if let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, a.pid) {
                if TerminateProcess(h, 1).is_ok() {
                    killed.push(a);
                }
                let _ = CloseHandle(h);
            }
        }
    }
    killed
}

// ============================================================================
// Background Service Inspector (Dell / Hasleo / Telemetry Services)
// ============================================================================

const WATCHED_SERVICES: &[(&str, &str)] = &[
    ("DellTechHub", "Dell TechHub (Optimizer 核心)"),
    ("DellClientManagementService", "Dell Client Management"),
    ("HasleoBackupSuiteService", "Hasleo 备份服务"),
    ("DiagTrack", "Windows 遥测服务"),
    ("ipfsvc", "Intel IPF 温控框架服务"),
    ("dptftcs", "Intel DTT 动态调优服务"),
];

pub fn list_watched_services() -> Vec<ServiceInfo> {
    let mut out = Vec::new();
    let scm = unsafe { OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT) };
    let Ok(scm) = scm else {
        return out;
    };
    for &(svc_name, disp) in WATCHED_SERVICES {
        let w: Vec<u16> = svc_name.encode_utf16().chain(std::iter::once(0)).collect();
        let mut installed = false;
        let mut running = false;
        unsafe {
            if let Ok(h) = OpenServiceW(scm, PCWSTR(w.as_ptr()), SERVICE_QUERY_STATUS) {
                installed = true;
                let mut st = SERVICE_STATUS::default();
                if QueryServiceStatus(h, &mut st).is_ok() {
                    running = st.dwCurrentState == SERVICE_RUNNING;
                }
                let _ = CloseServiceHandle(h);
            }
        }
        out.push(ServiceInfo {
            name: svc_name.into(),
            display: disp.into(),
            installed,
            running,
        });
    }
    unsafe {
        let _ = CloseServiceHandle(scm);
    }
    let _ = GUID::zeroed();
    out
}

pub fn control_service(svc_name: &str, start: bool) -> Result<(), String> {
    unsafe {
        let scm = OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT)
            .map_err(|e| format!("OpenSCManagerW failed: {e}"))?;
        let w: Vec<u16> = svc_name.encode_utf16().chain(std::iter::once(0)).collect();
        let access = if start {
            SERVICE_START | SERVICE_QUERY_STATUS
        } else {
            SERVICE_STOP | SERVICE_QUERY_STATUS
        };
        let h = OpenServiceW(scm, PCWSTR(w.as_ptr()), access)
            .map_err(|e| format!("OpenServiceW({svc_name}) failed: {e}"))?;
        let res = if start {
            StartServiceW(h, None).map_err(|e| format!("StartServiceW({svc_name}): {e}"))
        } else {
            let mut st = SERVICE_STATUS::default();
            ControlService(h, SERVICE_CONTROL_STOP, &mut st)
                .map_err(|e| format!("StopService({svc_name}): {e}"))
        };
        let _ = CloseServiceHandle(h);
        let _ = CloseServiceHandle(scm);
        res
    }
}
