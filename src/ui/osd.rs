use crate::ui::render::{apply_win11_dwm_style, ThemePalette};
use std::cell::RefCell;
use std::sync::Mutex;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
    D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, ID2D1HwndRenderTarget, D2D1_DRAW_TEXT_OPTIONS_NONE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_HWND_RENDER_TARGET_PROPERTIES,
    D2D1_PRESENT_OPTIONS_IMMEDIATELY, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_UNKNOWN;
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetClientRect, GetSystemMetrics, KillTimer, RegisterClassW,
    SetLayeredWindowAttributes, SetTimer, SetWindowPos, ShowWindow, HWND_TOPMOST, LWA_ALPHA,
    SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, WM_ERASEBKGND, WM_PAINT,
    WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

#[allow(dead_code)]
struct OsdState {
    hwnd: HWND,
    text: String,
    accent: (f32, f32, f32),
    is_dark: bool,
    d2d: Option<ID2D1Factory>,
    dwrite: Option<IDWriteFactory>,
    rt: Option<ID2D1HwndRenderTarget>,
    fmt: Option<IDWriteTextFormat>,
}

thread_local! {
    static OSD_STATE: RefCell<Option<OsdState>> = const { RefCell::new(None) };
}

static OSD_TEXT_LOCK: Mutex<Option<(String, (f32, f32, f32), u32, u8)>> = Mutex::new(None);
const TIMER_HIDE_OSD: usize = 7001;

pub fn show_osd(
    text: &str,
    accent_rgb: (f32, f32, f32),
    duration_ms: u32,
    opacity: u8,
    is_dark: bool,
) {
    *OSD_TEXT_LOCK.lock().unwrap() = Some((text.to_string(), accent_rgb, duration_ms, opacity));
    OSD_STATE.with(|cell| {
        if cell.borrow().is_none() {
            if let Ok(st) = create_osd_window(is_dark) {
                *cell.borrow_mut() = Some(st);
            }
        }
        if let Ok(mut guard) = cell.try_borrow_mut() {
            if let Some(st) = guard.as_mut() {
                st.text = text.to_string();
                st.accent = accent_rgb;
                if st.is_dark != is_dark {
                    st.is_dark = is_dark;
                    unsafe {
                        apply_win11_dwm_style(st.hwnd, is_dark);
                    }
                }
                unsafe {
                    let dpi = GetDpiForWindow(st.hwnd).max(96) as f32;
                    let scale = dpi / 96.0;
                    let w = (380.0 * scale) as i32;
                    let h = (60.0 * scale) as i32;
                    let sw = GetSystemMetrics(SM_CXSCREEN);
                    let sh = GetSystemMetrics(SM_CYSCREEN);
                    let x = (sw - w) / 2;
                    let y = sh - h - (96.0 * scale) as i32;

                    let _ = SetLayeredWindowAttributes(
                        st.hwnd,
                        COLORREF(0),
                        opacity.clamp(120, 255),
                        LWA_ALPHA,
                    );
                    let _ = SetWindowPos(
                        st.hwnd,
                        HWND_TOPMOST,
                        x,
                        y,
                        w,
                        h,
                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                    if let Some(rt) = st.rt.as_ref() {
                        let _ = rt.Resize(&D2D_SIZE_U {
                            width: w as u32,
                            height: h as u32,
                        });
                    }
                    let _ = InvalidateRect(st.hwnd, None, false);
                    let _ = KillTimer(st.hwnd, TIMER_HIDE_OSD);
                    SetTimer(st.hwnd, TIMER_HIDE_OSD, duration_ms.clamp(600, 8000), None);
                }
            }
        }
    });
}

fn create_osd_window(is_dark: bool) -> Result<OsdState, String> {
    unsafe {
        let hinst = GetModuleHandleW(None).map_err(|e| e.to_string())?;
        let cls_name = w!("DHelperOsdWindowClass");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(osd_wndproc),
            hInstance: hinst.into(),
            lpszClassName: cls_name,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            cls_name,
            w!("D-Helper OSD"),
            WS_POPUP,
            0,
            0,
            380,
            60,
            None,
            None,
            hinst,
            None,
        )
        .map_err(|e| format!("CreateWindowExW(OSD) failed: {e}"))?;

        apply_win11_dwm_style(hwnd, is_dark);

        let d2d: ID2D1Factory =
            D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).map_err(|e| e.to_string())?;
        let dwrite: IDWriteFactory =
            DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).map_err(|e| e.to_string())?;

        // Pure SOFTWARE Direct2D -> NEVER wakes RTX 3060!
        let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_UNKNOWN,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        };
        let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
            hwnd,
            pixelSize: D2D_SIZE_U {
                width: 380,
                height: 60,
            },
            presentOptions: D2D1_PRESENT_OPTIONS_IMMEDIATELY,
        };
        let rt = d2d
            .CreateHwndRenderTarget(&rt_props, &hwnd_props)
            .map_err(|e| e.to_string())?;

        let fmt = dwrite
            .CreateTextFormat(
                w!("Segoe UI Variable Text"),
                None,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                14.5,
                w!("zh-CN"),
            )
            .unwrap_or_else(|_| {
                dwrite
                    .CreateTextFormat(
                        w!("Microsoft YaHei UI"),
                        None,
                        DWRITE_FONT_WEIGHT_SEMI_BOLD,
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        14.5,
                        w!("zh-CN"),
                    )
                    .unwrap()
            });
        let _ = fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
        let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);

        Ok(OsdState {
            hwnd,
            text: String::new(),
            accent: (0.227, 0.682, 0.937),
            is_dark,
            d2d: Some(d2d),
            dwrite: Some(dwrite),
            rt: Some(rt),
            fmt: Some(fmt),
        })
    }
}

unsafe extern "system" fn osd_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_TIMER => {
            if wparam.0 == TIMER_HIDE_OSD {
                let _ = KillTimer(hwnd, TIMER_HIDE_OSD);
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            OSD_STATE.with(|cell| {
                if let Ok(guard) = cell.try_borrow() {
                    if let Some(st) = guard.as_ref() {
                        if let (Some(rt), Some(fmt)) = (st.rt.as_ref(), st.fmt.as_ref()) {
                            let pal = ThemePalette::from_dark(st.is_dark);
                            let mut rc = RECT::default();
                            let _ = GetClientRect(hwnd, &mut rc);
                            let dpi = GetDpiForWindow(hwnd).max(96) as f32;
                            let scale = dpi / 96.0;
                            let lw = (rc.right - rc.left) as f32 / scale;
                            let lh = (rc.bottom - rc.top) as f32 / scale;

                            rt.SetDpi(dpi, dpi);
                            rt.BeginDraw();
                            rt.Clear(Some(&pal.form_back));
                            if let Ok(bg_brush) = rt.CreateSolidColorBrush(&pal.card_bg, None) {
                                let rr = D2D1_ROUNDED_RECT {
                                    rect: D2D_RECT_F {
                                        left: 1.5,
                                        top: 1.5,
                                        right: lw - 1.5,
                                        bottom: lh - 1.5,
                                    },
                                    radiusX: 10.0,
                                    radiusY: 10.0,
                                };
                                rt.FillRoundedRectangle(&rr, &bg_brush);
                            }
                            if let Ok(border_brush) = rt.CreateSolidColorBrush(
                                &D2D1_COLOR_F {
                                    r: st.accent.0,
                                    g: st.accent.1,
                                    b: st.accent.2,
                                    a: 0.95,
                                },
                                None,
                            ) {
                                let rr = D2D1_ROUNDED_RECT {
                                    rect: D2D_RECT_F {
                                        left: 1.5,
                                        top: 1.5,
                                        right: lw - 1.5,
                                        bottom: lh - 1.5,
                                    },
                                    radiusX: 10.0,
                                    radiusY: 10.0,
                                };
                                rt.DrawRoundedRectangle(&rr, &border_brush, 1.6, None);
                                let bar = D2D1_ROUNDED_RECT {
                                    rect: D2D_RECT_F {
                                        left: 10.0,
                                        top: 13.0,
                                        right: 14.0,
                                        bottom: lh - 13.0,
                                    },
                                    radiusX: 2.0,
                                    radiusY: 2.0,
                                };
                                rt.FillRoundedRectangle(&bar, &border_brush);
                            }
                            if let Ok(txt_brush) = rt.CreateSolidColorBrush(&pal.text_main, None) {
                                let wide: Vec<u16> = st.text.encode_utf16().collect();
                                rt.DrawText(
                                    &wide,
                                    fmt,
                                    &D2D_RECT_F {
                                        left: 22.0,
                                        top: 0.0,
                                        right: lw - 12.0,
                                        bottom: lh,
                                    },
                                    &txt_brush,
                                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                                    DWRITE_MEASURING_MODE_NATURAL,
                                );
                            }
                            let _ = rt.EndDraw(None, None);
                            let _ = (D2D_POINT_2F::default(), PCWSTR::null());
                        }
                    }
                }
            });
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
