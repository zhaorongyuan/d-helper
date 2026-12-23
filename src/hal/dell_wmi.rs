use crate::domain::types::{
    BFnResult, BatteryTelemetry, BiosAttrInfo, DellBiosEvent, FanReading, TempReading, ThermalMode,
};
use crate::hal::wmi_client::{
    clear_variant, connect_wmi, get_prop, get_prop_bool, get_prop_bstr_array, get_prop_string,
    get_prop_u32, make_u8_array_variant, put_prop, query_all, query_first_relpath,
    read_u8_array_variant, spawn_method_in_params, variant_to_string, variant_to_u32, ComGuard,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use windows::core::{IUnknown, Interface, BSTR, VARIANT};
use windows::Win32::System::Variant::VT_UNKNOWN;
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemServices, WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY,
};

static BATTERY_STATIC_CAP: OnceLock<(u32, u32)> = OnceLock::new();

// ============================================================================
// 1. Dell BFn.DoBFn (ACPI\PNP0C14\0_0, 32768-byte buffer, Class/Select/Args)
// ============================================================================

fn bfn_call_on(svc: &IWbemServices, cls: u16, sel: u16, i0: u32, i1: u32) -> Result<BFnResult, String> {
    let relpath = query_first_relpath(svc, "BFn")?;
    let in_params = spawn_method_in_params(svc, "BFn", "DoBFn")?;

    unsafe {
        let mut bdat_cls: Option<IWbemClassObject> = None;
        svc.GetObject(&BSTR::from("BDat"), Default::default(), None, Some(&mut bdat_cls), None)
            .map_err(|e| format!("GetObject(BDat): {e}"))?;
        let bdat_inst = bdat_cls
            .ok_or("BDat class null")?
            .SpawnInstance(0)
            .map_err(|e| format!("SpawnInstance(BDat): {e}"))?;

        let mut buf = vec![0u8; 32768];
        buf[0..2].copy_from_slice(&cls.to_le_bytes());
        buf[2..4].copy_from_slice(&sel.to_le_bytes());
        buf[4..8].copy_from_slice(&i0.to_le_bytes());
        buf[8..12].copy_from_slice(&i1.to_le_bytes());

        let mut v_bytes = make_u8_array_variant(&buf)?;
        put_prop(&bdat_inst, "Bytes", &v_bytes)?;
        clear_variant(&mut v_bytes);

        let unk: IUnknown = bdat_inst.cast().map_err(|e| format!("cast IUnknown: {e}"))?;
        let mut v_data = VARIANT::from(unk);
        put_prop(&in_params, "Data", &v_data)?;
        clear_variant(&mut v_data);

        let mut out_params: Option<IWbemClassObject> = None;
        svc.ExecMethod(
            &BSTR::from(relpath),
            &BSTR::from("DoBFn"),
            Default::default(),
            None,
            &in_params,
            Some(&mut out_params),
            None,
        )
        .map_err(|e| format!("ExecMethod(DoBFn): {e}"))?;
        let out_params = out_params.ok_or("DoBFn returned null out_params")?;

        let mut v_out_data = get_prop(&out_params, "Data")?;
        let out_unk: IUnknown = IUnknown::try_from(&v_out_data)
            .map_err(|e| format!("DoBFn Data try_from(IUnknown): {e}"))?;
        let out_bdat: IWbemClassObject = out_unk
            .cast()
            .map_err(|e| format!("cast out BDat: {e}"))?;
        let mut v_out_bytes = get_prop(&out_bdat, "Bytes")?;
        let ob = read_u8_array_variant(&v_out_bytes)?;
        clear_variant(&mut v_out_bytes);
        clear_variant(&mut v_out_data);
        let _ = VT_UNKNOWN;

        if ob.len() < 36 {
            return Err(format!("DoBFn output too short: {} bytes", ob.len()));
        }
        Ok(BFnResult {
            status: u32::from_le_bytes(ob[20..24].try_into().unwrap()),
            out1: u32::from_le_bytes(ob[24..28].try_into().unwrap()),
            out2: u32::from_le_bytes(ob[28..32].try_into().unwrap()),
            out3: u32::from_le_bytes(ob[32..36].try_into().unwrap()),
        })
    }
}

pub fn bfn_call(cls: u16, sel: u16, i0: u32, i1: u32) -> Result<BFnResult, String> {
    let svc = connect_wmi(r"root\wmi")?;
    bfn_call_on(&svc, cls, sel, i0, i1)
}

fn get_thermal_mode_on(svc: &IWbemServices) -> Result<(ThermalMode, u32), String> {
    let r = bfn_call_on(svc, 17, 19, 0, 0)?;
    if r.status != 0 {
        return Err(format!("BFn(17,19,0) returned status=0x{:X}", r.status));
    }
    let mode = ThermalMode::from_mask(r.out2)
        .ok_or_else(|| format!("Unknown thermal mode mask 0x{:X}", r.out2))?;
    Ok((mode, r.out1))
}

pub fn set_thermal_mode(mode: ThermalMode) -> Result<(), String> {
    let r = bfn_call(17, 19, 1, mode.to_mask())?;
    if r.status != 0 {
        return Err(format!(
            "BFn(17,19,1,0x{:X}) failed: status=0x{:X}",
            mode.to_mask(),
            r.status
        ));
    }
    Ok(())
}

fn get_kbd_backlight_bfn_on(svc: &IWbemServices) -> Result<String, String> {
    let r = bfn_call_on(svc, 4, 11, 1, 0)?;
    if r.status != 0 {
        return Err(format!("BFn(4,11,1) failed: 0x{:X}", r.status));
    }
    let s = match r.out1 & 0xFFFF {
        0x0001 => "Disabled",
        0x0040 => "Dim",
        0x0100 => "Bright",
        _ => "Unknown",
    };
    Ok(s.into())
}

// ============================================================================
// 2. Dell DDVWmiMethodFunction — Native Fan RPM & Motherboard Temps
// ============================================================================

fn ddv_read_sensors_on(svc: &IWbemServices) -> Result<(Vec<FanReading>, Vec<TempReading>), String> {
    let relpath = query_first_relpath(svc, "DDVWmiMethodFunction")?;

    let call_ddv = |method: &str| -> Result<(usize, Vec<u8>), String> {
        let in_params = spawn_method_in_params(svc, "DDVWmiMethodFunction", method)?;
        let mut v_arg = VARIANT::from(0i32);
        put_prop(&in_params, "arg2", &v_arg)?;
        clear_variant(&mut v_arg);

        unsafe {
            let mut out_params: Option<IWbemClassObject> = None;
            svc.ExecMethod(
                &BSTR::from(relpath.clone()),
                &BSTR::from(method),
                Default::default(),
                None,
                &in_params,
                Some(&mut out_params),
                None,
            )
            .map_err(|e| format!("ExecMethod({method}): {e}"))?;
            let out_params = out_params.ok_or("out_params null")?;
            let sz = get_prop_u32(&out_params, "RawSize").unwrap_or(0) as usize;
            let mut v_raw = get_prop(&out_params, "RawData")?;
            let raw = read_u8_array_variant(&v_raw)?;
            clear_variant(&mut v_raw);
            Ok((sz.min(raw.len()), raw))
        }
    };

    let (fsz, fraw) = call_ddv("FanSensorInformation")?;
    let mut fans = Vec::new();
    let mut i = 0;
    while i + 2 < fsz {
        if fraw[i] == 0xFF {
            break;
        }
        let rpm = u16::from_le_bytes([fraw[i + 1], fraw[i + 2]]);
        fans.push(FanReading { id: fraw[i], rpm });
        i += 3;
    }

    let (tsz, traw) = call_ddv("ThermalSensorInformation")?;
    let mut temps = Vec::new();
    let mut j = 0;
    while j + 4 < tsz {
        if traw[j] == 0xFF && j > 0 && traw[j + 1] == 0 {
            break;
        }
        temps.push(TempReading {
            sensor_type: traw[j],
            temp_c: traw[j + 1],
        });
        j += 5;
    }

    Ok((fans, temps))
}

pub fn ddv_read_sensors() -> Result<(Vec<FanReading>, Vec<TempReading>), String> {
    let svc = connect_wmi(r"root\wmi")?;
    ddv_read_sensors_on(&svc)
}

// ============================================================================
// 3. Dell root\dcim\sysman\biosattributes (90+ BIOS Attributes)
// ============================================================================

pub fn bios_list_all() -> Result<Vec<BiosAttrInfo>, String> {
    let svc = connect_wmi(r"root\dcim\sysman\biosattributes")?;
    let mut out = Vec::new();

    if let Ok(objs) = query_all(&svc, "SELECT * FROM EnumerationAttribute") {
        for o in objs {
            let name = get_prop_string(&o, "AttributeName").unwrap_or_default();
            if name.is_empty() {
                continue;
            }
            out.push(BiosAttrInfo {
                name,
                kind: "Enum".into(),
                current: get_prop_string(&o, "CurrentValue").unwrap_or_default(),
                default_val: get_prop_string(&o, "DefaultValue").unwrap_or_default(),
                possible: get_prop_bstr_array(&o, "PossibleValue"),
                lower: None,
                upper: None,
                read_only: get_prop_bool(&o, "IsReadOnly").unwrap_or(false),
            });
        }
    }

    if let Ok(objs) = query_all(&svc, "SELECT * FROM IntegerAttribute") {
        for o in objs {
            let name = get_prop_string(&o, "AttributeName").unwrap_or_default();
            if name.is_empty() {
                continue;
            }
            out.push(BiosAttrInfo {
                name,
                kind: "Int".into(),
                current: get_prop_u32(&o, "CurrentValue")
                    .map(|x| x.to_string())
                    .unwrap_or_default(),
                default_val: get_prop_u32(&o, "DefaultValue")
                    .map(|x| x.to_string())
                    .unwrap_or_default(),
                possible: Vec::new(),
                lower: get_prop_u32(&o, "LowerBound"),
                upper: get_prop_u32(&o, "UpperBound"),
                read_only: get_prop_bool(&o, "IsReadOnly").unwrap_or(false),
            });
        }
    }

    if let Ok(objs) = query_all(&svc, "SELECT * FROM StringAttribute") {
        for o in objs {
            let name = get_prop_string(&o, "AttributeName").unwrap_or_default();
            if name.is_empty() {
                continue;
            }
            out.push(BiosAttrInfo {
                name,
                kind: "String".into(),
                current: get_prop_string(&o, "CurrentValue").unwrap_or_default(),
                default_val: String::new(),
                possible: Vec::new(),
                lower: None,
                upper: None,
                read_only: get_prop_bool(&o, "IsReadOnly").unwrap_or(true),
            });
        }
    }

    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

pub fn bios_get_charge_triplet() -> (String, u32, u32) {
    let mut mode = "N/A".to_string();
    let mut start = 50u32;
    let mut stop = 70u32;
    let Ok(svc) = connect_wmi(r"root\dcim\sysman\biosattributes") else {
        return (mode, start, stop);
    };
    if let Ok(objs) = query_all(
        &svc,
        "SELECT CurrentValue FROM EnumerationAttribute WHERE AttributeName='PrimaryBattChargeCfg'",
    ) {
        if let Some(s) = objs.first().and_then(|o| get_prop_string(o, "CurrentValue")) {
            mode = s;
        }
    }
    if let Ok(objs) = query_all(
        &svc,
        "SELECT AttributeName, CurrentValue FROM IntegerAttribute WHERE AttributeName='CustomChargeStart' OR AttributeName='CustomChargeStop'",
    ) {
        for o in objs {
            let name = get_prop_string(&o, "AttributeName").unwrap_or_default();
            if let Some(x) = get_prop_u32(&o, "CurrentValue") {
                if name == "CustomChargeStart" {
                    start = x;
                } else if name == "CustomChargeStop" {
                    stop = x;
                }
            }
        }
    }
    (mode, start, stop)
}

pub fn bios_get_attrs_batch(names: &[&str]) -> std::collections::BTreeMap<String, String> {
    let mut out = std::collections::BTreeMap::new();
    if names.is_empty() {
        return out;
    }
    let Ok(svc) = connect_wmi(r"root\dcim\sysman\biosattributes") else {
        return out;
    };
    let cond = names
        .iter()
        .map(|n| format!("AttributeName='{n}'"))
        .collect::<Vec<_>>()
        .join(" OR ");
    let q = format!("SELECT AttributeName, CurrentValue FROM EnumerationAttribute WHERE {cond}");
    if let Ok(objs) = query_all(&svc, &q) {
        for o in objs {
            if let (Some(k), Some(v)) = (
                get_prop_string(&o, "AttributeName"),
                get_prop_string(&o, "CurrentValue"),
            ) {
                out.insert(k, v);
            }
        }
    }
    out
}

pub fn bios_get_attr(attr_name: &str) -> Result<String, String> {
    let svc = connect_wmi(r"root\dcim\sysman\biosattributes")?;
    for cls in ["EnumerationAttribute", "IntegerAttribute", "StringAttribute"] {
        let q = format!("SELECT CurrentValue FROM {cls} WHERE AttributeName='{attr_name}'");
        if let Ok(objs) = query_all(&svc, &q) {
            if let Some(o) = objs.first() {
                let mut v = get_prop(o, "CurrentValue")?;
                let val = variant_to_string(&v).or_else(|| variant_to_u32(&v).map(|x| x.to_string()));
                clear_variant(&mut v);
                if let Some(s) = val {
                    return Ok(s);
                }
            }
        }
    }
    Err(format!("BIOS attribute '{attr_name}' not found"))
}

pub fn bios_set_attr(attr_name: &str, attr_val: &str) -> Result<u32, String> {
    let svc = connect_wmi(r"root\dcim\sysman\biosattributes")?;
    let relpath = query_first_relpath(&svc, "BIOSAttributeInterface")?;
    let in_params = spawn_method_in_params(&svc, "BIOSAttributeInterface", "SetAttribute")?;

    let mut v_name = VARIANT::from(BSTR::from(attr_name));
    let mut v_val = VARIANT::from(BSTR::from(attr_val));
    let mut v_sec_type = VARIANT::from(0i32);
    let mut v_sec_cnt = VARIANT::from(0i32);
    let mut v_sec_hnd = make_u8_array_variant(&[])?;

    put_prop(&in_params, "AttributeName", &v_name)?;
    put_prop(&in_params, "AttributeValue", &v_val)?;
    put_prop(&in_params, "SecType", &v_sec_type)?;
    put_prop(&in_params, "SecHndCount", &v_sec_cnt)?;
    put_prop(&in_params, "SecHandle", &v_sec_hnd)?;

    clear_variant(&mut v_name);
    clear_variant(&mut v_val);
    clear_variant(&mut v_sec_type);
    clear_variant(&mut v_sec_cnt);
    clear_variant(&mut v_sec_hnd);

    unsafe {
        let mut out_params: Option<IWbemClassObject> = None;
        svc.ExecMethod(
            &BSTR::from(relpath),
            &BSTR::from("SetAttribute"),
            Default::default(),
            None,
            &in_params,
            Some(&mut out_params),
            None,
        )
        .map_err(|e| format!("ExecMethod(SetAttribute): {e}"))?;
        let out_params = out_params.ok_or("SetAttribute out_params null")?;
        Ok(get_prop_u32(&out_params, "Status").unwrap_or(0xFFFF))
    }
}

// ============================================================================
// 4. Screen Brightness (One-Shot + Persistent Fast Drag Session) & Battery WMI
// ============================================================================

fn brightness_get_on(svc: &IWbemServices) -> Result<u8, String> {
    let objs = query_all(svc, "SELECT CurrentBrightness FROM WmiMonitorBrightness")?;
    let o = objs.first().ok_or("No WmiMonitorBrightness instance")?;
    get_prop_u32(o, "CurrentBrightness")
        .map(|v| v as u8)
        .ok_or_else(|| "CurrentBrightness invalid".into())
}

/// Persistent WMI handle for silky-smooth slider dragging (~5-10ms per ExecMethod instead of ~100ms!)
pub struct BrightnessSession {
    svc: IWbemServices,
    relpath: BSTR,
    in_params: IWbemClassObject,
}

impl BrightnessSession {
    pub fn open() -> Result<Self, String> {
        let svc = connect_wmi(r"root\wmi")?;
        let relpath = BSTR::from(query_first_relpath(&svc, "WmiMonitorBrightnessMethods")?);
        let in_params = spawn_method_in_params(&svc, "WmiMonitorBrightnessMethods", "WmiSetBrightness")?;
        let mut v_to = VARIANT::from(0i32);
        put_prop(&in_params, "Timeout", &v_to)?;
        clear_variant(&mut v_to);
        Ok(Self {
            svc,
            relpath,
            in_params,
        })
    }

    pub fn set(&self, pct: u8) -> Result<(), String> {
        let pct = pct.min(100);
        let mut v_br = VARIANT::from(pct);
        put_prop(&self.in_params, "Brightness", &v_br)?;
        clear_variant(&mut v_br);
        unsafe {
            self.svc
                .ExecMethod(
                    &self.relpath,
                    &BSTR::from("WmiSetBrightness"),
                    Default::default(),
                    None,
                    &self.in_params,
                    None,
                    None,
                )
                .map_err(|e| format!("ExecMethod(WmiSetBrightness): {e}"))?;
        }
        Ok(())
    }
}

pub fn brightness_set(pct: u8) -> Result<(), String> {
    let sess = BrightnessSession::open()?;
    sess.set(pct)
}

fn battery_telemetry_on(svc: &IWbemServices) -> Result<BatteryTelemetry, String> {
    let st_objs = query_all(svc, "SELECT * FROM BatteryStatus")?;
    let st = st_objs.first().ok_or("No BatteryStatus")?;

    let &(full_mwh, design_mwh) = BATTERY_STATIC_CAP.get_or_init(|| {
        let full = query_all(svc, "SELECT FullChargedCapacity FROM BatteryFullChargedCapacity")
            .ok()
            .and_then(|v| v.first().and_then(|o| get_prop_u32(o, "FullChargedCapacity")))
            .unwrap_or(67120);
        let design = query_all(svc, "SELECT DesignedCapacity FROM BatteryStaticData")
            .ok()
            .and_then(|v| v.first().and_then(|o| get_prop_u32(o, "DesignedCapacity")))
            .unwrap_or(86000);
        (full, design)
    });

    let rem = get_prop_u32(st, "RemainingCapacity").unwrap_or(0);
    let pct = if full_mwh > 0 {
        ((rem as f64 * 100.0 / full_mwh as f64).round() as u32).min(100) as u8
    } else {
        0
    };
    let health_pct = if design_mwh > 0 {
        ((full_mwh as f64 * 100.0 / design_mwh as f64) * 10.0).round() as f32 / 10.0
    } else {
        100.0
    };

    Ok(BatteryTelemetry {
        power_online: get_prop_bool(st, "PowerOnline").unwrap_or(false),
        charging: get_prop_bool(st, "Charging").unwrap_or(false),
        discharging: get_prop_bool(st, "Discharging").unwrap_or(false),
        remaining_mwh: rem,
        full_charged_mwh: full_mwh,
        designed_mwh: design_mwh,
        charge_rate_mw: get_prop_u32(st, "ChargeRate").unwrap_or(0),
        discharge_rate_mw: get_prop_u32(st, "DischargeRate").unwrap_or(0),
        voltage_mv: get_prop_u32(st, "Voltage").unwrap_or(0),
        pct,
        health_pct,
    })
}

pub fn battery_telemetry() -> Result<BatteryTelemetry, String> {
    let svc = connect_wmi(r"root\wmi")?;
    battery_telemetry_on(&svc)
}

/// Single-connection root\wmi telemetry bundle (reuses 1 WMI handle instead of 5!)
pub struct RootWmiBundle {
    pub thermal: Option<(ThermalMode, u32)>,
    pub fans: Vec<FanReading>,
    pub temps: Vec<TempReading>,
    pub battery: Option<BatteryTelemetry>,
    pub kbd_backlight: String,
    pub brightness: u8,
}

pub fn collect_root_wmi_bundle() -> RootWmiBundle {
    let Ok(svc) = connect_wmi(r"root\wmi") else {
        return RootWmiBundle {
            thermal: None,
            fans: Vec::new(),
            temps: Vec::new(),
            battery: None,
            kbd_backlight: "Unknown".into(),
            brightness: 50,
        };
    };
    let thermal = get_thermal_mode_on(&svc).ok();
    let (fans, temps) = ddv_read_sensors_on(&svc).unwrap_or_default();
    let battery = battery_telemetry_on(&svc).ok();
    let kbd_backlight = get_kbd_backlight_bfn_on(&svc).unwrap_or_else(|_| "Unknown".into());
    let brightness = brightness_get_on(&svc).unwrap_or(50);
    RootWmiBundle {
        thermal,
        fans,
        temps,
        battery,
        kbd_backlight,
        brightness,
    }
}

// ============================================================================
// 5. Dell BIOSEvent Subscription (Fn+T Hardware Event Listener)
// ============================================================================

pub fn run_bios_event_listener<F>(stop_flag: Arc<AtomicBool>, mut on_event: F)
where
    F: FnMut(DellBiosEvent),
{
    let _guard = match ComGuard::init() {
        Ok(g) => g,
        Err(_) => return,
    };
    let svc = match connect_wmi(r"root\wmi") {
        Ok(s) => s,
        Err(_) => return,
    };
    let en = unsafe {
        match svc.ExecNotificationQuery(
            &BSTR::from("WQL"),
            &BSTR::from("SELECT * FROM BIOSEvent"),
            WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
            None,
        ) {
            Ok(e) => e,
            Err(_) => return,
        }
    };

    while !stop_flag.load(Ordering::Relaxed) {
        let mut objs: [Option<IWbemClassObject>; 1] = [None];
        let mut ret = 0u32;
        unsafe {
            let _ = en.Next(1000, &mut objs, &mut ret);
        }
        if ret == 0 {
            continue;
        }
        if let Some(ev) = objs[0].take() {
            if let Ok(mut v_data) = get_prop(&ev, "Data") {
                let raw = if let Ok(u) = IUnknown::try_from(&v_data) {
                    u.cast::<IWbemClassObject>()
                        .ok()
                        .and_then(|o| get_prop(&o, "Bytes").ok())
                        .and_then(|mut vb| {
                            let b = read_u8_array_variant(&vb).ok();
                            clear_variant(&mut vb);
                            b
                        })
                } else {
                    read_u8_array_variant(&v_data).ok()
                };
                clear_variant(&mut v_data);
                if let Some(bytes) = raw {
                    if let Some(parsed) = parse_bios_event_bytes(&bytes) {
                        on_event(parsed);
                    }
                }
            }
        }
    }
}

pub fn parse_bios_event_bytes(bytes: &[u8]) -> Option<DellBiosEvent> {
    if bytes.len() < 8 {
        return None;
    }
    let w1 = u16::from_le_bytes([bytes[2], bytes[3]]);
    let w2 = u16::from_le_bytes([bytes[4], bytes[5]]);
    let w3 = u16::from_le_bytes([bytes[6], bytes[7]]);
    Some(match (w1, w2, w3) {
        (0x0010, 0x0014, _) => DellBiosEvent::FnTKeyPressed,
        (0x0012, 0x000D, 0x0002) => DellBiosEvent::UltraPerformanceOn,
        (0x0012, 0x000D, 0x0001) => DellBiosEvent::UltraPerformanceOff,
        (0x0011, code, _) => DellBiosEvent::KbdBacklightChanged(code),
        _ => DellBiosEvent::Raw { w1, w2, w3 },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bios_event_parser_matches_captured_fnt_packets() {
        let on_pkt = [0x00, 0x00, 0x12, 0x00, 0x0D, 0x00, 0x02, 0x00];
        let off_pkt = [0x00, 0x00, 0x12, 0x00, 0x0D, 0x00, 0x01, 0x00];
        let key_pkt = [0x00, 0x00, 0x10, 0x00, 0x14, 0x00, 0x00, 0x00];
        assert!(matches!(parse_bios_event_bytes(&on_pkt), Some(DellBiosEvent::UltraPerformanceOn)));
        assert!(matches!(parse_bios_event_bytes(&off_pkt), Some(DellBiosEvent::UltraPerformanceOff)));
        assert!(matches!(parse_bios_event_bytes(&key_pkt), Some(DellBiosEvent::FnTKeyPressed)));
        assert!(parse_bios_event_bytes(&[0u8; 4]).is_none());
    }
}
