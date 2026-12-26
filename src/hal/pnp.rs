use crate::domain::model_profile::MotionSensorQuirk;
use crate::domain::types::{GpuStatus, SensorStatus};
use windows::core::PCWSTR;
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
    // Idempotent guard: skip CM_Enable/Disable_DevNode when already in desired state
    if st.enabled == !eco {
        return Ok(st);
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
    if st.enabled == enable {
        return Ok(st);
    }
    set_devnode_enabled(&st.instance_id, enable)?;
    std::thread::sleep(std::time::Duration::from_millis(300));
    Ok(get_motion_sensor_status_for(quirk))
}
