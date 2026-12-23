use crate::domain::capabilities::SystemIdentity;
use crate::hal::wmi_client::{connect_wmi, get_prop_string, query_all};

/// Reads real laptop Manufacturer, Model, Dell System SKU (e.g. "0B71" from SystemSKUNumber,
/// falling back to BaseBoard.Product), and BIOS version.
pub fn read_system_identity() -> SystemIdentity {
    let mut id = SystemIdentity::default();
    let Ok(svc) = connect_wmi(r"root\cimv2") else {
        return id;
    };
    if let Ok(objs) = query_all(&svc, "SELECT Manufacturer, Model, SystemSKUNumber FROM Win32_ComputerSystem") {
        if let Some(o) = objs.first() {
            if let Some(m) = get_prop_string(o, "Manufacturer") {
                if !m.trim().is_empty() {
                    id.manufacturer = m.trim().to_string();
                }
            }
            if let Some(m) = get_prop_string(o, "Model") {
                if !m.trim().is_empty() {
                    id.model = m.trim().to_string();
                }
            }
            if let Some(sku) = get_prop_string(o, "SystemSKUNumber") {
                if !sku.trim().is_empty() {
                    id.baseboard_sku = sku.trim().to_string();
                }
            }
        }
    }
    if id.baseboard_sku.is_empty() {
        if let Ok(objs) = query_all(&svc, "SELECT Product FROM Win32_BaseBoard") {
            if let Some(o) = objs.first() {
                if let Some(p) = get_prop_string(o, "Product") {
                    id.baseboard_sku = p.trim().to_string();
                }
            }
        }
    }
    if let Ok(objs) = query_all(&svc, "SELECT SMBIOSBIOSVersion FROM Win32_BIOS") {
        if let Some(o) = objs.first() {
            if let Some(v) = get_prop_string(o, "SMBIOSBIOSVersion") {
                id.bios_version = v.trim().to_string();
            }
        }
    }
    id
}
