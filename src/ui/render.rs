use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
    D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, ID2D1HwndRenderTarget, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_ELLIPSE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_HWND_RENDER_TARGET_PROPERTIES,
    D2D1_PRESENT_OPTIONS_IMMEDIATELY, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_UNKNOWN;
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};

// ============================================================================
// seerge/g-helper Dual Theme System (Dark + Light + System Auto)
// ============================================================================

#[derive(Clone, Copy)]
pub struct ThemePalette {
    pub is_dark: bool,
    pub form_back: D2D1_COLOR_F,
    pub card_bg: D2D1_COLOR_F,
    pub card_border: D2D1_COLOR_F,
    pub btn_bg: D2D1_COLOR_F,
    pub btn_hover: D2D1_COLOR_F,
    pub btn_pressed: D2D1_COLOR_F,
    pub btn_border: D2D1_COLOR_F,
    pub text_main: D2D1_COLOR_F,
    pub text_btn: D2D1_COLOR_F,
    pub text_muted: D2D1_COLOR_F,
    pub slider_empty: D2D1_COLOR_F,
    pub slider_thumb_outer: D2D1_COLOR_F,
    pub slider_thumb_ring: D2D1_COLOR_F,
    pub danger_bg: D2D1_COLOR_F,
    pub danger_hover: D2D1_COLOR_F,
    pub danger_pressed: D2D1_COLOR_F,
    pub danger_text: D2D1_COLOR_F,
    pub backdrop: D2D1_COLOR_F,
    pub accent_eco: D2D1_COLOR_F,
    pub accent_std: D2D1_COLOR_F,
    pub accent_turbo: D2D1_COLOR_F,
    pub accent_custom: D2D1_COLOR_F,
}

impl ThemePalette {
    pub fn dark() -> Self {
        Self {
            is_dark: true,
            form_back: c_rgb(28, 28, 28),          // #1C1C1C
            card_bg: c_rgb(36, 36, 36),            // #242424
            card_border: c_rgb(48, 48, 48),        // #303030
            btn_bg: c_rgb(46, 46, 46),             // #2E2E2E
            btn_hover: c_rgb(56, 56, 56),          // #383838
            btn_pressed: c_rgb(66, 66, 66),        // #424242
            btn_border: c_rgb(64, 64, 64),         // #404040
            text_main: c_rgb(240, 240, 240),       // #F0F0F0
            text_btn: c_rgb(228, 228, 228),        // #E4E4E4
            text_muted: c_rgb(168, 168, 168),      // #A8A8A8
            slider_empty: c_rgb(70, 70, 70),       // #464646
            slider_thumb_outer: c_rgb(245, 245, 245),
            slider_thumb_ring: c_rgb(40, 40, 40),
            danger_bg: c_rgb(56, 24, 24),
            danger_hover: c_rgb(76, 26, 26),
            danger_pressed: c_rgb(95, 28, 28),
            danger_text: c_rgb(255, 215, 215),
            backdrop: with_alpha(c_rgb(0, 0, 0), 0.72),
            accent_eco: c_rgb(6, 180, 138),        // #06B48A
            accent_std: c_rgb(58, 174, 239),       // #3AAEEF
            accent_turbo: c_rgb(255, 42, 42),      // #FF2A2A
            accent_custom: c_rgb(255, 128, 0),     // #FF8000
        }
    }

    pub fn light() -> Self {
        Self {
            is_dark: false,
            form_back: c_rgb(243, 243, 243),       // #F3F3F3 Win11 Mica Light
            card_bg: c_rgb(255, 255, 255),         // #FFFFFF
            card_border: c_rgb(226, 226, 226),     // #E2E2E2
            btn_bg: c_rgb(248, 248, 248),          // #F8F8F8
            btn_hover: c_rgb(238, 238, 238),       // #EEEEEE
            btn_pressed: c_rgb(226, 226, 226),     // #E2E2E2
            btn_border: c_rgb(212, 212, 212),      // #D4D4D4
            text_main: c_rgb(24, 24, 24),          // #181818
            text_btn: c_rgb(38, 38, 38),           // #262626
            text_muted: c_rgb(96, 96, 96),         // #606060
            slider_empty: c_rgb(210, 210, 210),    // #D2D2D2
            slider_thumb_outer: c_rgb(255, 255, 255),
            slider_thumb_ring: c_rgb(185, 185, 185),
            danger_bg: c_rgb(254, 242, 242),       // Soft rose #FEF2F2
            danger_hover: c_rgb(254, 226, 226),    // #FEE2E2
            danger_pressed: c_rgb(252, 204, 204),
            danger_text: c_rgb(185, 28, 28),       // Deep red #B91C1C
            backdrop: with_alpha(c_rgb(15, 15, 15), 0.45),
            accent_eco: c_rgb(5, 150, 105),        // #059669
            accent_std: c_rgb(2, 132, 199),        // #0284C7
            accent_turbo: c_rgb(220, 38, 38),      // #DC2626
            accent_custom: c_rgb(234, 88, 12),     // #EA580C
        }
    }

    pub fn from_dark(is_dark: bool) -> Self {
        if is_dark {
            Self::dark()
        } else {
            Self::light()
        }
    }
}

pub fn is_system_dark_mode() -> bool {
    let mut val: u32 = 0;
    let mut sz: u32 = std::mem::size_of::<u32>() as u32;
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut val as *mut u32 as *mut _),
            Some(&mut sz),
        )
    };
    if rc.0 == 0 {
        val == 0
    } else {
        true
    }
}

pub fn resolve_dark_mode(pref: &str) -> bool {
    match pref.trim().to_ascii_lowercase().as_str() {
        "dark" => true,
        "light" => false,
        _ => is_system_dark_mode(),
    }
}

pub const fn c_rgb(r: u8, g: u8, b: u8) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: 1.0,
    }
}

pub const fn with_alpha(col: D2D1_COLOR_F, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: col.r,
        g: col.g,
        b: col.b,
        a,
    }
}

pub fn rect(l: f32, t: f32, r: f32, b: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: l,
        top: t,
        right: r,
        bottom: b,
    }
}

/// Applies native Windows 11 rounded corners, immersive dark/light mode, and matching DWM border
pub unsafe fn apply_win11_dwm_style(hwnd: HWND, is_dark: bool) {
    let dark: i32 = if is_dark { 1 } else { 0 };
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_USE_IMMERSIVE_DARK_MODE,
        &dark as *const _ as *const _,
        std::mem::size_of::<i32>() as u32,
    );
    let pref = DWMWCP_ROUND;
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_WINDOW_CORNER_PREFERENCE,
        &pref as *const _ as *const _,
        std::mem::size_of_val(&pref) as u32,
    );
    let border_colorref: u32 = if is_dark { 0x003A_3A3A } else { 0x00CC_CCCC };
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_BORDER_COLOR,
        &border_colorref as *const _ as *const _,
        std::mem::size_of::<u32>() as u32,
    );
    let _ = PCWSTR::null();
}

#[derive(Clone)]
pub struct HitRect {
    pub id: String,
    pub rect: D2D_RECT_F,
}

#[derive(Clone)]
pub struct SliderRect {
    pub id: String,
    pub rect: D2D_RECT_F,
    pub min: f32,
    pub max: f32,
}

#[allow(dead_code)]
pub struct RenderSurface {
    d2d: ID2D1Factory,
    dwrite: IDWriteFactory,
    pub rt: ID2D1HwndRenderTarget,
    pub theme: ThemePalette,
    pub f_title: IDWriteTextFormat,
    pub f_sec: IDWriteTextFormat,
    pub f_body: IDWriteTextFormat,
    pub f_body_l: IDWriteTextFormat,
    pub f_small: IDWriteTextFormat,
    pub f_small_r: IDWriteTextFormat,
    pub hits: Vec<HitRect>,
    pub sliders: Vec<SliderRect>,
}

impl RenderSurface {
    pub unsafe fn new_software(
        hwnd: HWND,
        width: u32,
        height: u32,
        is_dark: bool,
    ) -> Result<Self, String> {
        let d2d: ID2D1Factory =
            D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).map_err(|e| e.to_string())?;
        let dwrite: IDWriteFactory =
            DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).map_err(|e| e.to_string())?;

        // Force pure SOFTWARE Direct2D + IMMEDIATE present -> 0% RTX 3060 wake-up & 165 FPS drag!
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
            pixelSize: D2D_SIZE_U { width, height },
            presentOptions: D2D1_PRESENT_OPTIONS_IMMEDIATELY,
        };
        let rt = d2d
            .CreateHwndRenderTarget(&rt_props, &hwnd_props)
            .map_err(|e| e.to_string())?;

        let mk_fmt = |sz: f32, weight: DWRITE_FONT_WEIGHT, align: DWRITE_TEXT_ALIGNMENT| {
            let f = dwrite
                .CreateTextFormat(
                    w!("Segoe UI Variable Text"),
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    sz,
                    w!("zh-CN"),
                )
                .unwrap_or_else(|_| {
                    dwrite
                        .CreateTextFormat(
                            w!("Microsoft YaHei UI"),
                            None,
                            weight,
                            DWRITE_FONT_STYLE_NORMAL,
                            DWRITE_FONT_STRETCH_NORMAL,
                            sz,
                            w!("zh-CN"),
                        )
                        .unwrap()
                });
            let _ = f.SetTextAlignment(align);
            let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            f
        };

        Ok(Self {
            theme: ThemePalette::from_dark(is_dark),
            f_title: mk_fmt(14.5, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING),
            f_sec: mk_fmt(11.5, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING),
            f_body: mk_fmt(11.5, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
            f_body_l: mk_fmt(11.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING),
            f_small: mk_fmt(10.5, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING),
            f_small_r: mk_fmt(10.5, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_TRAILING),
            d2d,
            dwrite,
            rt,
            hits: Vec::new(),
            sliders: Vec::new(),
        })
    }

    pub fn set_dark(&mut self, is_dark: bool) {
        self.theme = ThemePalette::from_dark(is_dark);
    }

    pub unsafe fn resize(&self, width: u32, height: u32) {
        let _ = self.rt.Resize(&D2D_SIZE_U { width, height });
    }

    pub unsafe fn begin_frame(&mut self, dpi: f32) {
        self.hits.clear();
        self.sliders.clear();
        self.rt.SetDpi(dpi, dpi);
        self.rt.BeginDraw();
        self.rt.Clear(Some(&self.theme.form_back));
    }

    pub unsafe fn end_frame(&self) {
        let _ = self.rt.EndDraw(None, None);
    }

    pub unsafe fn fill_round_rect(&self, r: D2D_RECT_F, rad: f32, col: D2D1_COLOR_F) {
        if let Ok(br) = self.rt.CreateSolidColorBrush(&col, None) {
            self.rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: r,
                    radiusX: rad,
                    radiusY: rad,
                },
                &br,
            );
        }
    }

    pub unsafe fn draw_round_border(
        &self,
        r: D2D_RECT_F,
        rad: f32,
        col: D2D1_COLOR_F,
        width: f32,
    ) {
        if let Ok(br) = self.rt.CreateSolidColorBrush(&col, None) {
            self.rt.DrawRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: r,
                    radiusX: rad,
                    radiusY: rad,
                },
                &br,
                width,
                None,
            );
        }
    }

    pub unsafe fn draw_card(&self, r: D2D_RECT_F) {
        self.fill_round_rect(r, 7.0, self.theme.card_bg);
        self.draw_round_border(r, 7.0, self.theme.card_border, 1.0);
    }

    pub unsafe fn draw_text(
        &self,
        fmt: &IDWriteTextFormat,
        text: &str,
        r: D2D_RECT_F,
        col: D2D1_COLOR_F,
    ) {
        if let Ok(br) = self.rt.CreateSolidColorBrush(&col, None) {
            let w: Vec<u16> = text.encode_utf16().collect();
            self.rt.DrawText(
                &w,
                fmt,
                &r,
                &br,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    /// Authentic seerge/g-helper RButton style adapting seamlessly to Dark & Light themes!
    pub unsafe fn draw_rbutton(
        &mut self,
        id: &str,
        text: &str,
        r: D2D_RECT_F,
        active: bool,
        accent: D2D1_COLOR_F,
        hover_id: Option<&str>,
        pressed_id: Option<&str>,
    ) {
        let hovered = hover_id == Some(id);
        let pressed = pressed_id == Some(id);

        let bg = if pressed {
            self.theme.btn_pressed
        } else if hovered {
            self.theme.btn_hover
        } else {
            self.theme.btn_bg
        };
        self.fill_round_rect(r, 6.0, bg);

        if active {
            let tint_a = if self.theme.is_dark { 0.14 } else { 0.12 };
            self.fill_round_rect(r, 6.0, with_alpha(accent, tint_a));
            self.draw_round_border(
                rect(r.left + 0.5, r.top + 0.5, r.right - 0.5, r.bottom - 0.5),
                6.0,
                accent,
                1.8,
            );
        } else {
            let border = if hovered {
                with_alpha(accent, 0.55)
            } else {
                self.theme.btn_border
            };
            self.draw_round_border(r, 6.0, border, 1.0);
        }

        let txt_col = if active {
            self.theme.text_main
        } else {
            self.theme.text_btn
        };
        self.draw_text(&self.f_body, text, r, txt_col);
        self.hits.push(HitRect {
            id: id.to_string(),
            rect: r,
        });
    }

    pub unsafe fn draw_danger_btn(
        &mut self,
        id: &str,
        text: &str,
        r: D2D_RECT_F,
        hover_id: Option<&str>,
        pressed_id: Option<&str>,
    ) {
        let hovered = hover_id == Some(id);
        let pressed = pressed_id == Some(id);
        let bg = if pressed {
            self.theme.danger_pressed
        } else if hovered {
            self.theme.danger_hover
        } else {
            self.theme.danger_bg
        };
        self.fill_round_rect(r, 6.0, bg);
        self.draw_round_border(
            r,
            6.0,
            with_alpha(self.theme.accent_turbo, if hovered { 0.95 } else { 0.65 }),
            if hovered { 1.5 } else { 1.0 },
        );
        self.draw_text(&self.f_body, text, r, self.theme.danger_text);
        self.hits.push(HitRect {
            id: id.to_string(),
            rect: r,
        });
    }

    /// Authentic seerge/g-helper Slider.cs dual-circle thumb (visible crisp ring in both Light & Dark!)
    pub unsafe fn draw_slider(
        &mut self,
        id: &str,
        r: D2D_RECT_F,
        min: f32,
        max: f32,
        val: f32,
        accent: D2D1_COLOR_F,
        hover_id: Option<&str>,
        dragging_id: Option<&str>,
    ) {
        let pad = 8.0;
        let track_l = r.left + pad;
        let track_r = (r.right - pad).max(track_l + 1.0);
        let mid_y = (r.top + r.bottom) * 0.5;
        let t = ((val - min) / (max - min).max(0.001)).clamp(0.0, 1.0);
        let thumb_x = track_l + t * (track_r - track_l);

        self.fill_round_rect(
            rect(track_l, mid_y - 2.2, track_r, mid_y + 2.2),
            2.2,
            self.theme.slider_empty,
        );
        self.fill_round_rect(rect(track_l, mid_y - 2.2, thumb_x, mid_y + 2.2), 2.2, accent);

        let is_drag = dragging_id == Some(id);
        let is_hover = hover_id == Some(id);
        let outer_r = if is_drag { 8.5 } else { 8.0 };
        let inner_r = if is_drag {
            3.8
        } else if is_hover {
            5.8
        } else {
            4.4
        };

        let center = D2D_POINT_2F { x: thumb_x, y: mid_y };
        let ell_outer = D2D1_ELLIPSE {
            point: center,
            radiusX: outer_r,
            radiusY: outer_r,
        };
        if let Ok(br_outer) = self.rt.CreateSolidColorBrush(&self.theme.slider_thumb_outer, None) {
            self.rt.FillEllipse(&ell_outer, &br_outer);
        }
        if let Ok(br_ring) = self.rt.CreateSolidColorBrush(&self.theme.slider_thumb_ring, None) {
            self.rt.DrawEllipse(&ell_outer, &br_ring, 1.0, None);
        }
        if let Ok(br_inner) = self.rt.CreateSolidColorBrush(&accent, None) {
            self.rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: center,
                    radiusX: inner_r,
                    radiusY: inner_r,
                },
                &br_inner,
            );
        }

        self.sliders.push(SliderRect {
            id: id.to_string(),
            rect: rect(track_l, r.top, track_r, r.bottom),
            min,
            max,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_resolution_handles_dark_and_light() {
        assert!(resolve_dark_mode("dark"));
        assert!(!resolve_dark_mode("light"));
        let d = ThemePalette::dark();
        let l = ThemePalette::light();
        assert!(d.is_dark && !l.is_dark);
        assert!(d.form_back.r < 0.2 && l.form_back.r > 0.9);
    }
}
