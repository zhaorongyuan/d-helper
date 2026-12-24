use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::CreateBitmap;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, DestroyMenu, GetCursorPos,
    SetForegroundWindow, TrackPopupMenu, HICON, ICONINFO, MF_SEPARATOR, MF_STRING, TPM_BOTTOMALIGN,
    TPM_LEFTALIGN, TPM_RETURNCMD,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    ShowPanel,
    ThermalQuiet,
    ThermalCool,
    ThermalOptimized,
    ThermalUltra,
    RefreshLow,
    RefreshHigh,
    Quit,
}

/// Generates a clean 16x16 blue rounded square tray icon in memory (zero external asset files)
pub unsafe fn create_tray_icon() -> HICON {
    let mut pixels = vec![0u32; 16 * 16];
    for y in 0..16 {
        for x in 0..16 {
            let border = x == 0 || y == 0 || x == 15 || y == 15;
            let letter_d = (x == 4 && (3..=12).contains(&y))
                || ((y == 3 || y == 12) && (4..=9).contains(&x))
                || ((x == 10 || x == 11) && (5..=10).contains(&y))
                || (x == 9 && (y == 4 || y == 11));
            pixels[y * 16 + x] = if letter_d {
                0xFFF1F5F9
            } else if border {
                0xFF3B526B
            } else {
                0xFF4F6D8A
            };
        }
    }
    let mask_bits = [0u8; 32];
    let hbm_color = CreateBitmap(16, 16, 1, 32, Some(pixels.as_ptr() as *const _));
    let hbm_mask = CreateBitmap(16, 16, 1, 1, Some(mask_bits.as_ptr() as *const _));
    let ii = ICONINFO {
        fIcon: true.into(),
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: hbm_mask,
        hbmColor: hbm_color,
    };
    CreateIconIndirect(&ii).unwrap_or_default()
}

pub unsafe fn add_tray_icon(hwnd: HWND, hicon: HICON, callback_msg: u32, tip: &str) -> bool {
    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: callback_msg,
        hIcon: hicon,
        ..Default::default()
    };
    for (dst, src) in nid.szTip.iter_mut().zip(tip.encode_utf16()) {
        *dst = src;
    }
    Shell_NotifyIconW(NIM_ADD, &nid).as_bool()
}

pub unsafe fn update_tray_tooltip(
    hwnd: HWND,
    hicon: HICON,
    callback_msg: u32,
    tip: &str,
) -> bool {
    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_ICON | NIF_TIP,
        hIcon: hicon,
        ..Default::default()
    };
    for (dst, src) in nid.szTip.iter_mut().zip(tip.encode_utf16()) {
        *dst = src;
    }
    if Shell_NotifyIconW(NIM_MODIFY, &nid).as_bool() {
        true
    } else {
        // Self-heal: if Explorer wasn't ready at logon or restarted, re-add the tray icon!
        add_tray_icon(hwnd, hicon, callback_msg, tip)
    }
}

pub unsafe fn remove_tray_icon(hwnd: HWND) {
    let nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        ..Default::default()
    };
    let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
}

fn wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub unsafe fn show_tray_context_menu(
    hwnd: HWND,
    is_en: bool,
    low_hz: u32,
    high_hz: u32,
    multi_hz: bool,
) -> Option<TrayAction> {
    let Ok(menu) = CreatePopupMenu() else {
        return None;
    };
    let _ = AppendMenuW(
        menu,
        MF_STRING,
        101,
        if is_en {
            w!("Open Control Panel (Ctrl+Alt+G)")
        } else {
            w!("打开控制面板 (Ctrl+Alt+G)")
        },
    );
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    let _ = AppendMenuW(menu, MF_STRING, 201, if is_en { w!("Thermal: Quiet") } else { w!("散热: 静音 (Quiet)") });
    let _ = AppendMenuW(menu, MF_STRING, 202, if is_en { w!("Thermal: Cool") } else { w!("散热: 冷却 (Cool)") });
    let _ = AppendMenuW(menu, MF_STRING, 203, if is_en { w!("Thermal: Optimized") } else { w!("散热: 优化 (Optimized)") });
    let _ = AppendMenuW(menu, MF_STRING, 204, if is_en { w!("Thermal: Ultra") } else { w!("散热: 极速 (Ultra)") });
    if multi_hz {
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let l1 = wide_z(&if is_en { format!("Display: {low_hz} Hz") } else { format!("屏幕: {low_hz} Hz") });
        let l2 = wide_z(&if is_en { format!("Display: {high_hz} Hz") } else { format!("屏幕: {high_hz} Hz") });
        let _ = AppendMenuW(menu, MF_STRING, 301, PCWSTR(l1.as_ptr()));
        let _ = AppendMenuW(menu, MF_STRING, 302, PCWSTR(l2.as_ptr()));
    }
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    let _ = AppendMenuW(menu, MF_STRING, 999, if is_en { w!("Quit D-Helper") } else { w!("退出 D-Helper") });

    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);
    let _ = SetForegroundWindow(hwnd);
    let cmd = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_LEFTALIGN | TPM_BOTTOMALIGN,
        pt.x,
        pt.y,
        0,
        hwnd,
        None,
    )
    .0;
    let _ = DestroyMenu(menu);

    match cmd {
        101 => Some(TrayAction::ShowPanel),
        201 => Some(TrayAction::ThermalQuiet),
        202 => Some(TrayAction::ThermalCool),
        203 => Some(TrayAction::ThermalOptimized),
        204 => Some(TrayAction::ThermalUltra),
        301 => Some(TrayAction::RefreshLow),
        302 => Some(TrayAction::RefreshHigh),
        999 => Some(TrayAction::Quit),
        _ => None,
    }
}
