use crate::domain::types::ServiceInfo;
use windows::core::PCWSTR;
use windows::Win32::System::Services::{
    CloseServiceHandle, ControlService, OpenSCManagerW, OpenServiceW, QueryServiceStatus,
    StartServiceW, SC_MANAGER_CONNECT, SERVICE_CONTROL_STOP, SERVICE_QUERY_STATUS,
    SERVICE_RUNNING, SERVICE_START, SERVICE_STATUS, SERVICE_STOP,
};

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
