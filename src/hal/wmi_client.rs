use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::core::{BSTR, PCWSTR, PWSTR, VARIANT};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoInitializeSecurity, CoSetProxyBlanket, CoUninitialize,
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL,
    RPC_C_AUTHN_LEVEL_DEFAULT, RPC_C_IMP_LEVEL_IMPERSONATE, SAFEARRAY,
};
use windows::Win32::System::Ole::{
    SafeArrayAccessData, SafeArrayCreateVector, SafeArrayGetLBound, SafeArrayGetUBound,
    SafeArrayUnaccessData,
};
use windows::Win32::System::Variant::{VariantClear, VT_ARRAY, VT_BSTR, VT_I4, VT_UI1, VT_UI4};
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemLocator, IWbemServices, WbemLocator, WBEM_FLAG_FORWARD_ONLY,
    WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_INFINITE,
};

#[repr(C)]
struct RawVariant {
    vt: u16,
    res1: u16,
    res2: u16,
    res3: u16,
    val: u64,
    pad: u64,
}

static COM_SEC_INIT: AtomicBool = AtomicBool::new(false);

pub struct ComGuard;

impl ComGuard {
    pub fn init() -> Result<Self, String> {
        unsafe {
            let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
            // S_OK (0), S_FALSE (1), or RPC_E_CHANGED_MODE (0x80010106) are safe to proceed
            if hr.is_err() && hr.0 as u32 != 0x80010106 {
                return Err(format!("CoInitializeEx failed: 0x{:08X}", hr.0 as u32));
            }
            if !COM_SEC_INIT.swap(true, Ordering::SeqCst) {
                let _ = CoInitializeSecurity(
                    None,
                    -1,
                    None,
                    None,
                    RPC_C_AUTHN_LEVEL_DEFAULT,
                    RPC_C_IMP_LEVEL_IMPERSONATE,
                    None,
                    EOAC_NONE,
                    None,
                );
            }
        }
        Ok(Self)
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}

pub fn wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn connect_wmi(namespace: &str) -> Result<IWbemServices, String> {
    unsafe {
        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| format!("CoCreateInstance(WbemLocator) failed: {e}"))?;
        let ns = BSTR::from(namespace);
        let svc = locator
            .ConnectServer(&ns, &BSTR::new(), &BSTR::new(), &BSTR::new(), 0, &BSTR::new(), None)
            .map_err(|e| format!("ConnectServer({namespace}) failed: {e}"))?;
        CoSetProxyBlanket(
            &svc,
            10, // RPC_C_AUTHN_WINNT
            0,  // RPC_C_AUTHZ_NONE
            None,
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )
        .map_err(|e| format!("CoSetProxyBlanket({namespace}) failed: {e}"))?;
        Ok(svc)
    }
}

pub fn make_u8_array_variant(bytes: &[u8]) -> Result<VARIANT, String> {
    unsafe {
        let psa = SafeArrayCreateVector(VT_UI1, 0, bytes.len() as u32);
        if psa.is_null() {
            return Err("SafeArrayCreateVector(VT_UI1) failed".into());
        }
        if !bytes.is_empty() {
            let mut ptr: *mut c_void = std::ptr::null_mut();
            SafeArrayAccessData(psa, &mut ptr)
                .map_err(|e| format!("SafeArrayAccessData failed: {e}"))?;
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr as *mut u8, bytes.len());
            let _ = SafeArrayUnaccessData(psa);
        }
        let mut v = VARIANT::default();
        let raw = &mut *(&mut v as *mut VARIANT as *mut RawVariant);
        raw.vt = VT_ARRAY.0 | VT_UI1.0;
        raw.val = psa as usize as u64;
        Ok(v)
    }
}

pub fn read_u8_array_variant(v: &VARIANT) -> Result<Vec<u8>, String> {
    unsafe {
        let inner = &*(v as *const VARIANT as *const RawVariant);
        if inner.vt != (VT_ARRAY.0 | VT_UI1.0) {
            return Err(format!("Expected VT_ARRAY|VT_UI1, got vt=0x{:X}", inner.vt));
        }
        let psa = inner.val as usize as *mut SAFEARRAY;
        if psa.is_null() {
            return Ok(Vec::new());
        }
        let lb = SafeArrayGetLBound(psa, 1).map_err(|e| format!("LBound: {e}"))?;
        let ub = SafeArrayGetUBound(psa, 1).map_err(|e| format!("UBound: {e}"))?;
        if ub < lb {
            return Ok(Vec::new());
        }
        let len = (ub - lb + 1) as usize;
        let mut ptr: *mut c_void = std::ptr::null_mut();
        SafeArrayAccessData(psa, &mut ptr).map_err(|e| format!("AccessData: {e}"))?;
        let mut out = vec![0u8; len];
        std::ptr::copy_nonoverlapping(ptr as *const u8, out.as_mut_ptr(), len);
        let _ = SafeArrayUnaccessData(psa);
        Ok(out)
    }
}

pub fn read_bstr_array_variant(v: &VARIANT) -> Vec<String> {
    unsafe {
        let inner = &*(v as *const VARIANT as *const RawVariant);
        if inner.vt != (VT_ARRAY.0 | VT_BSTR.0) {
            return Vec::new();
        }
        let psa = inner.val as usize as *mut SAFEARRAY;
        if psa.is_null() {
            return Vec::new();
        }
        let Ok(lb) = SafeArrayGetLBound(psa, 1) else {
            return Vec::new();
        };
        let Ok(ub) = SafeArrayGetUBound(psa, 1) else {
            return Vec::new();
        };
        if ub < lb {
            return Vec::new();
        }
        let len = (ub - lb + 1) as usize;
        let mut ptr: *mut c_void = std::ptr::null_mut();
        if SafeArrayAccessData(psa, &mut ptr).is_err() {
            return Vec::new();
        }
        let slice = std::slice::from_raw_parts(ptr as *const PWSTR, len);
        let mut out = Vec::with_capacity(len);
        for &p in slice {
            if !p.is_null() {
                out.push(p.to_string().unwrap_or_default());
            }
        }
        let _ = SafeArrayUnaccessData(psa);
        out
    }
}

pub fn variant_to_string(v: &VARIANT) -> Option<String> {
    if let Ok(b) = BSTR::try_from(v) {
        return Some(b.to_string());
    }
    if let Ok(x) = i32::try_from(v) {
        return Some(x.to_string());
    }
    if let Ok(x) = u32::try_from(v) {
        return Some(x.to_string());
    }
    let raw = unsafe { &*(v as *const VARIANT as *const RawVariant) };
    if raw.vt == VT_UI1.0 {
        return Some(((raw.val & 0xFF) as u8).to_string());
    }
    let _ = (VT_BSTR, VT_I4, VT_UI4);
    None
}

pub fn variant_to_u32(v: &VARIANT) -> Option<u32> {
    if let Ok(x) = u32::try_from(v) {
        return Some(x);
    }
    if let Ok(x) = i32::try_from(v) {
        return Some(x as u32);
    }
    if let Ok(x) = u16::try_from(v) {
        return Some(x as u32);
    }
    if let Ok(x) = i16::try_from(v) {
        return Some(x as u32);
    }
    if let Ok(b) = bool::try_from(v) {
        return Some(if b { 1 } else { 0 });
    }
    let raw = unsafe { &*(v as *const VARIANT as *const RawVariant) };
    if raw.vt == VT_UI1.0 {
        return Some((raw.val & 0xFF) as u32);
    }
    if let Ok(b) = BSTR::try_from(v) {
        return b.to_string().parse::<u32>().ok();
    }
    None
}

pub fn variant_to_bool(v: &VARIANT) -> Option<bool> {
    if let Ok(b) = bool::try_from(v) {
        return Some(b);
    }
    variant_to_u32(v).map(|x| x != 0)
}

pub fn get_prop(obj: &IWbemClassObject, name: &str) -> Result<VARIANT, String> {
    let w = wide_null(name);
    let mut v = VARIANT::default();
    unsafe {
        obj.Get(PCWSTR(w.as_ptr()), 0, &mut v, None, None)
            .map_err(|e| format!("IWbemClassObject::Get({name}) failed: {e}"))?;
    }
    Ok(v)
}

pub fn get_prop_string(obj: &IWbemClassObject, name: &str) -> Option<String> {
    let mut v = get_prop(obj, name).ok()?;
    let res = variant_to_string(&v);
    unsafe {
        let _ = VariantClear(&mut v);
    }
    res
}

pub fn get_prop_u32(obj: &IWbemClassObject, name: &str) -> Option<u32> {
    let mut v = get_prop(obj, name).ok()?;
    let res = variant_to_u32(&v);
    unsafe {
        let _ = VariantClear(&mut v);
    }
    res
}

pub fn get_prop_bool(obj: &IWbemClassObject, name: &str) -> Option<bool> {
    let mut v = get_prop(obj, name).ok()?;
    let res = variant_to_bool(&v);
    unsafe {
        let _ = VariantClear(&mut v);
    }
    res
}

pub fn get_prop_bstr_array(obj: &IWbemClassObject, name: &str) -> Vec<String> {
    let Ok(mut v) = get_prop(obj, name) else {
        return Vec::new();
    };
    let res = read_bstr_array_variant(&v);
    unsafe {
        let _ = VariantClear(&mut v);
    }
    res
}

pub fn put_prop(obj: &IWbemClassObject, name: &str, val: &VARIANT) -> Result<(), String> {
    let w = wide_null(name);
    unsafe {
        obj.Put(PCWSTR(w.as_ptr()), 0, val, 0)
            .map_err(|e| format!("IWbemClassObject::Put({name}) failed: {e}"))
    }
}

pub fn clear_variant(v: &mut VARIANT) {
    unsafe {
        let _ = VariantClear(v);
    }
}

pub fn query_all(svc: &IWbemServices, wql: &str) -> Result<Vec<IWbemClassObject>, String> {
    unsafe {
        let en = svc
            .ExecQuery(
                &BSTR::from("WQL"),
                &BSTR::from(wql),
                WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                None,
            )
            .map_err(|e| format!("ExecQuery({wql}) failed: {e}"))?;
        let mut results = Vec::new();
        loop {
            let mut objs: [Option<IWbemClassObject>; 1] = [None];
            let mut ret = 0u32;
            let hr = en.Next(WBEM_INFINITE, &mut objs, &mut ret);
            if ret == 0 {
                break;
            }
            if let Some(o) = objs[0].take() {
                results.push(o);
            }
            if hr.0 != 0 {
                break;
            }
        }
        Ok(results)
    }
}

pub fn query_first_relpath(svc: &IWbemServices, class_name: &str) -> Result<String, String> {
    let objs = query_all(svc, &format!("SELECT * FROM {class_name}"))?;
    let first = objs
        .first()
        .ok_or_else(|| format!("No WMI instance found for {class_name}"))?;
    get_prop_string(first, "__RELPATH")
        .ok_or_else(|| format!("Missing __RELPATH on {class_name}"))
}

pub fn spawn_method_in_params(
    svc: &IWbemServices,
    class_name: &str,
    method_name: &str,
) -> Result<IWbemClassObject, String> {
    unsafe {
        let mut cls: Option<IWbemClassObject> = None;
        svc.GetObject(
            &BSTR::from(class_name),
            Default::default(),
            None,
            Some(&mut cls),
            None,
        )
        .map_err(|e| format!("GetObject({class_name}): {e}"))?;
        let cls = cls.ok_or_else(|| format!("{class_name} class null"))?;

        let mut in_sig: Option<IWbemClassObject> = None;
        let mw = wide_null(method_name);
        cls.GetMethod(PCWSTR(mw.as_ptr()), 0, &mut in_sig, std::ptr::null_mut())
            .map_err(|e| format!("GetMethod({method_name}): {e}"))?;
        in_sig
            .ok_or_else(|| format!("{method_name} in_sig null"))?
            .SpawnInstance(0)
            .map_err(|e| format!("SpawnInstance({method_name}): {e}"))
    }
}
