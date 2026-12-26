mod actions;
pub mod osd;
pub mod render;
pub mod tray;
pub mod views;

use crate::domain::baseline::HardwareBaseline;
use crate::domain::capabilities::{DeviceCapabilities, SystemIdentity};
use crate::domain::gpu::{GpuAppGroup, GpuPrefRule};
use crate::domain::i18n::{thermal_name, Lang};
use crate::domain::model_profile::ModelProfile;
use crate::domain::types::{
    BiosAttrWithRisk, DellBiosEvent, FullStatusSnapshot, GpuStatus, SensorStatus, ServiceInfo,
    ThermalMode, UefiNvramInfo,
};
use crate::hal::{dell_wmi, wmi_client::ComGuard};
use crate::interfaces::http_api;
use crate::service::controller::HardwareController;
use crate::service::worker::{UiWorker, WorkerCmd};
use crate::ui::render::{apply_win11_dwm_style, resolve_dark_mode, RenderSurface};
use crate::ui::views::{paint_panel, GpuModalTab, ModalKind, Tab, ViewSnapshot};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, InvalidateRect, MonitorFromPoint, MONITORINFO,
    MONITOR_DEFAULTTOPRIMARY, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, ReleaseCapture, SetCapture, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT,
    MOD_CONTROL, MOD_NOREPEAT, VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    ChangeWindowMessageFilterEx, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow,
    DispatchMessageW, FindWindowW, GetClientRect, GetCursorPos, GetMessageW, KillTimer,
    LoadCursorW, PostMessageW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SetCursor,
    SetForegroundWindow, SetTimer, SetWindowPos, ShowWindow, TranslateMessage, HICON, HWND_TOPMOST,
    IDC_ARROW, IDC_HAND, MSG, MSGFLT_ALLOW, PBT_APMPOWERSTATUSCHANGE, SWP_SHOWWINDOW, SW_HIDE,
    WM_ACTIVATE, WM_APP, WM_CAPTURECHANGED, WM_CLOSE, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND,
    WM_HOTKEY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT,
    WM_POWERBROADCAST, WM_RBUTTONUP, WM_SETCURSOR, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSW,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

const WM_TRAY: u32 = WM_APP + 1;
const WM_BIOS_EVT: u32 = WM_APP + 2;
const WM_API_NOTIFY: u32 = WM_APP + 3;
const WM_WORKER_EVENT: u32 = WM_APP + 4;
const WM_SHOW_EXISTING: u32 = WM_APP + 5;
const TIMER_TRAY_RETRY: usize = 101;
static WM_TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

const HK_TOGGLE_PANEL: i32 = 1;
const HK_CYCLE_THERMAL: i32 = 2;
const HK_TOGGLE_REFRESH: i32 = 3;
const HK_TOGGLE_FULL: i32 = 4;

const PANEL_DIP_W: f32 = 416.0;
const PANEL_DIP_H: f32 = 626.0;

#[allow(dead_code)]
pub(super) struct UiApp {
    pub(super) hwnd: HWND,
    pub(super) hicon: HICON,
    pub(super) visible: bool,
    pub(super) tab: Tab,
    pub(super) tuning_mode: ThermalMode,
    pub(super) auto_edit_ac: bool,
    pub(super) expert_unlocked: bool,
    pub(super) expert_loading: bool,
    pub(super) gpu_modal_tab: GpuModalTab,
    pub(super) gpu_apps_scroll: usize,
    pub(super) gpu_apps_loading: bool,
    pub(super) gpu_backup_count: Option<usize>,
    pub(super) modal: ModalKind,
    pub(super) expert_scroll: usize,
    pub(super) ctrl: HardwareController,
    pub(super) worker: UiWorker,
    pub(super) stop_flag: Arc<AtomicBool>,
    pub(super) identity: SystemIdentity,
    pub(super) profile: ModelProfile,
    pub(super) caps: DeviceCapabilities,
    pub(super) status: FullStatusSnapshot,
    pub(super) baseline: Option<HardwareBaseline>,
    pub(super) nvram: UefiNvramInfo,
    pub(super) services: Vec<ServiceInfo>,
    pub(super) bios_all: Vec<BiosAttrWithRisk>,
    pub(super) gpu_apps: Vec<GpuAppGroup>,
    pub(super) gpu_rules: Vec<GpuPrefRule>,
    pub(super) toast_msg: String,
    pub(super) dragging_slider: Option<String>,
    pub(super) hover_id: Option<String>,
    pub(super) pressed_id: Option<String>,
    pub(super) last_show_at: Instant,
    pub(super) last_blur_hide_at: Instant,
    pub(super) surface: RenderSurface,
}

thread_local! {
    static APP: RefCell<Option<UiApp>> = const { RefCell::new(None) };
}

static PENDING_OSD: Mutex<Option<String>> = Mutex::new(None);

/// Safe non-panicking access helper: uses try_borrow_mut so re-entrant Win32 messages can NEVER panic!
fn with_app<F: FnOnce(&mut UiApp)>(f: F) {
    APP.with(|cell| {
        if let Ok(mut guard) = cell.try_borrow_mut() {
            if let Some(app) = guard.as_mut() {
                f(app);
            }
        }
    });
}

fn initial_placeholder_status(ctrl: &HardwareController) -> FullStatusSnapshot {
    let (charge_mode, charge_start, charge_stop) = ctrl.cached_charge();
    FullStatusSnapshot {
        thermal_mode: "optimized".into(),
        thermal_zh: "优化 (平衡)".into(),
        thermal_mask: 0x01,
        supported_mask: 0x0F,
        power_overlay: "balanced".into(),
        fans: Vec::new(),
        temps: Vec::new(),
        battery: None,
        charge_mode,
        charge_start,
        charge_stop,
        kbd_backlight: "Disabled".into(),
        brightness: 50,
        display: None,
        gpu: GpuStatus {
            present: true,
            name: "Discrete GPU".into(),
            instance_id: String::new(),
            enabled: true,
            power_state: "...".into(),
            is_awake: false,
        },
        motion_sensor: SensorStatus {
            present: false,
            name: String::new(),
            instance_id: String::new(),
            enabled: false,
        },
        autostart: false,
    }
}

/// Wakes an already-running D-Helper instance without prompting UAC (allowed via ChangeWindowMessageFilterEx).
pub fn try_wake_existing_instance() -> bool {
    unsafe {
        if let Ok(existing) = FindWindowW(w!("DHelperMainPanelClass"), PCWSTR::null()) {
            if !existing.0.is_null() {
                let _ = PostMessageW(existing, WM_SHOW_EXISTING, WPARAM(0), LPARAM(0));
                return true;
            }
        }
    }
    false
}

pub fn run_tray_gui(ctrl: HardwareController, start_visible: bool) -> Result<(), String> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    // Single-instance guard: if already running, wake existing panel and exit cleanly!
    let single_mutex = unsafe { CreateMutexW(None, true, w!("Local\\DHelper_SingleInstance_v1")) };
    if let Ok(h_mutex) = single_mutex {
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            let _ = try_wake_existing_instance();
            unsafe {
                let _ = CloseHandle(h_mutex);
            }
            return Ok(());
        }
        let _keep_alive = h_mutex;
        let res = run_tray_gui_inner(ctrl, start_visible);
        unsafe {
            let _ = CloseHandle(_keep_alive);
        }
        if res.is_ok() {
            std::process::exit(0);
        }
        return res;
    }

    let res = run_tray_gui_inner(ctrl, start_visible);
    if res.is_ok() {
        std::process::exit(0);
    }
    res
}

fn run_tray_gui_inner(ctrl: HardwareController, start_visible: bool) -> Result<(), String> {
    let _com = ComGuard::init()?;
    let stop_flag = Arc::new(AtomicBool::new(false));
    let cfg_snap = ctrl.config_snapshot();
    let is_dark = resolve_dark_mode(&cfg_snap.ui.theme);

    unsafe {
        let hinst = GetModuleHandleW(None).map_err(|e| e.to_string())?;
        let cls = w!("DHelperMainPanelClass");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(main_wndproc),
            hInstance: hinst.into(),
            lpszClassName: cls,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            cls,
            w!("D-Helper · Dell Control Center"),
            WS_POPUP,
            0,
            0,
            PANEL_DIP_W as i32,
            PANEL_DIP_H as i32,
            None,
            None,
            hinst,
            None,
        )
        .map_err(|e| format!("CreateWindowExW failed: {e}"))?;

        apply_win11_dwm_style(hwnd, is_dark);
        let _ = ChangeWindowMessageFilterEx(hwnd, WM_SHOW_EXISTING, MSGFLT_ALLOW, None);
        let tb_msg = RegisterWindowMessageW(w!("TaskbarCreated"));
        WM_TASKBAR_CREATED.store(tb_msg, Ordering::SeqCst);
        if tb_msg != 0 {
            let _ = ChangeWindowMessageFilterEx(hwnd, tb_msg, MSGFLT_ALLOW, None);
        }

        let surface = RenderSurface::new_software(hwnd, PANEL_DIP_W as u32, PANEL_DIP_H as u32, is_dark)?;
        let hicon = tray::create_tray_icon();
        if !tray::add_tray_icon(hwnd, hicon, WM_TRAY, "D-Helper · Dell Control Center") {
            let _ = SetTimer(hwnd, TIMER_TRAY_RETRY, 2000, None);
        }

        if cfg_snap.hotkeys.enabled {
            let mods = HOT_KEY_MODIFIERS(MOD_CONTROL.0 | MOD_ALT.0 | MOD_NOREPEAT.0);
            let _ = RegisterHotKey(hwnd, HK_TOGGLE_PANEL, mods, b'G' as u32);
            let _ = RegisterHotKey(hwnd, HK_CYCLE_THERMAL, mods, b'M' as u32);
            let _ = RegisterHotKey(hwnd, HK_TOGGLE_REFRESH, mods, b'R' as u32);
            let _ = RegisterHotKey(hwnd, HK_TOGGLE_FULL, mods, b'B' as u32);
        }

        let status = initial_placeholder_status(&ctrl);
        let identity = ctrl.system_identity();
        let profile = ctrl.model_profile();
        let caps = ctrl.derive_capabilities(&status);
        let baseline = ctrl.load_baseline();
        let gpu_backup_count = ctrl.gpu_prefs_backup_count();
        let nvram = ctrl.read_nvram();
        let hwnd_raw = hwnd.0 as isize;

        let worker = UiWorker::spawn(
            ctrl.clone(),
            true,
            stop_flag.clone(),
            Arc::new(move || {
                let _ = PostMessageW(HWND(hwnd_raw as _), WM_WORKER_EVENT, WPARAM(0), LPARAM(0));
            }),
        );
        ctrl.refresh_charge_cache_async();
        ctrl.ensure_baseline_captured_async();
        worker.send(WorkerCmd::RefreshStatus);
        worker.send(WorkerCmd::LoadServices);

        let stop_bios = stop_flag.clone();
        std::thread::spawn(move || {
            dell_wmi::run_bios_event_listener(stop_bios, move |ev| {
                let code = match ev {
                    DellBiosEvent::UltraPerformanceOn => 2usize,
                    DellBiosEvent::UltraPerformanceOff => 1usize,
                    DellBiosEvent::FnTKeyPressed => 3usize,
                    _ => 0usize,
                };
                if code != 0 {
                    let _ = PostMessageW(HWND(hwnd_raw as _), WM_BIOS_EVT, WPARAM(code), LPARAM(0));
                }
            });
        });

        if cfg_snap.api.enabled {
            http_api::start_http_api(
                cfg_snap.api.bind,
                ctrl.clone(),
                stop_flag.clone(),
                Arc::new(move |msg| {
                    *PENDING_OSD.lock().unwrap() = Some(msg);
                    let _ = PostMessageW(HWND(hwnd_raw as _), WM_API_NOTIFY, WPARAM(0), LPARAM(0));
                }),
            );
        }

        let app = UiApp {
            hwnd,
            hicon,
            visible: false,
            tab: Tab::Main,
            tuning_mode: ThermalMode::Optimized,
            auto_edit_ac: false,
            expert_unlocked: false,
            expert_loading: false,
            gpu_modal_tab: GpuModalTab::Discrete,
            gpu_apps_scroll: 0,
            gpu_apps_loading: false,
            gpu_backup_count,
            modal: ModalKind::None,
            expert_scroll: 0,
            ctrl,
            worker,
            stop_flag: stop_flag.clone(),
            identity,
            profile,
            caps,
            status,
            baseline,
            nvram,
            services: Vec::new(),
            bios_all: Vec::new(),
            gpu_apps: Vec::new(),
            gpu_rules: Vec::new(),
            toast_msg: String::new(),
            dragging_slider: None,
            hover_id: None,
            pressed_id: None,
            last_show_at: Instant::now() - Duration::from_secs(10),
            last_blur_hide_at: Instant::now() - Duration::from_secs(10),
            surface,
        };

        APP.with(|c| *c.borrow_mut() = Some(app));

        if start_visible {
            with_app(|a| a.show_panel());
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        stop_flag.store(true, Ordering::SeqCst);
        let _ = ShowWindow(hwnd, SW_HIDE);
        let _ = UnregisterHotKey(hwnd, HK_TOGGLE_PANEL);
        let _ = UnregisterHotKey(hwnd, HK_CYCLE_THERMAL);
        let _ = UnregisterHotKey(hwnd, HK_TOGGLE_REFRESH);
        let _ = UnregisterHotKey(hwnd, HK_TOGGLE_FULL);
        tray::remove_tray_icon(hwnd);
        APP.with(|c| {
            *c.borrow_mut() = None;
        });
        let _ = DestroyWindow(hwnd);
        let _ = DestroyIcon(hicon);
    }
    Ok(())
}

impl UiApp {
    pub(super) fn dpi_scale(&self) -> f32 {
        unsafe { GetDpiForWindow(self.hwnd).max(96) as f32 / 96.0 }
    }

    pub(super) fn lang(&self) -> Lang {
        self.ctrl.current_lang()
    }

    pub(super) fn sync_theme(&mut self) {
        let pref = self.ctrl.config_snapshot().ui.theme;
        let is_dark = resolve_dark_mode(&pref);
        self.surface.set_dark(is_dark);
        unsafe {
            apply_win11_dwm_style(self.hwnd, is_dark);
        }
    }

    pub(super) fn invalidate(&self) {
        unsafe {
            let _ = InvalidateRect(self.hwnd, None, false);
        }
    }

    pub(super) fn show_panel(&mut self) {
        self.sync_theme();
        self.last_show_at = Instant::now();
        unsafe {
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTOPRIMARY);
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let _ = GetMonitorInfoW(hmon, &mut mi);
            let wa = mi.rcWork;

            let scale = self.dpi_scale();
            let max_h = ((wa.bottom - wa.top) as f32 * 0.92).max(400.0);
            let pw = (PANEL_DIP_W * scale).min((wa.right - wa.left) as f32 * 0.95) as i32;
            let ph = (PANEL_DIP_H * scale).min(max_h) as i32;
            let margin = (12.0 * scale) as i32;
            let x = (wa.right - pw - margin).max(wa.left + margin);
            let y = (wa.bottom - ph - margin).max(wa.top + margin);

            let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, x, y, pw, ph, SWP_SHOWWINDOW);
            self.surface.resize(pw as u32, ph as u32);
            let _ = SetForegroundWindow(self.hwnd);
        }
        self.visible = true;
        self.worker.set_visible(true);
        self.worker.send(WorkerCmd::RefreshStatus);
        self.invalidate();
    }

    pub(super) fn hide_panel(&mut self, from_blur: bool) {
        self.visible = false;
        if from_blur {
            self.last_blur_hide_at = Instant::now();
        }
        self.modal = ModalKind::None;
        self.dragging_slider = None;
        self.pressed_id = None;
        self.worker.set_visible(false);
        self.worker.set_dragging(false);
        unsafe {
            let _ = ReleaseCapture();
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    pub(super) fn request_quit(&mut self) {
        self.visible = false;
        self.stop_flag.store(true, Ordering::SeqCst);
        self.worker.set_visible(false);
        self.worker.set_dragging(false);
        unsafe {
            let _ = ReleaseCapture();
            let _ = ShowWindow(self.hwnd, SW_HIDE);
            tray::remove_tray_icon(self.hwnd);
            PostQuitMessage(0);
        }
    }

    pub(super) fn toggle_panel(&mut self) {
        if self.visible {
            self.hide_panel(false);
        } else if self.last_blur_hide_at.elapsed() >= Duration::from_millis(300) {
            self.show_panel();
        }
    }

    pub(super) fn sync_tray_tip(&self) {
        let fan_txt = self
            .status
            .fans
            .iter()
            .map(|f| format!("F{}:{}", f.id, f.rpm))
            .collect::<Vec<_>>()
            .join(" ");
        let mode_lbl = ThermalMode::from_str(&self.status.thermal_mode)
            .map(|m| thermal_name(self.lang(), m))
            .unwrap_or(&self.status.thermal_mode);
        let gpu_part = if self.caps.has_dgpu {
            format!(" | {}: {}", self.caps.dgpu_short_name, self.status.gpu.power_state)
        } else {
            String::new()
        };
        let tip = format!("D-Helper · {} | {}{}", mode_lbl, fan_txt, gpu_part);
        unsafe {
            if tray::update_tray_tooltip(self.hwnd, self.hicon, WM_TRAY, &tip) {
                let _ = KillTimer(self.hwnd, TIMER_TRAY_RETRY);
            }
        }
    }

    pub(super) fn pop_osd(&self, text: &str, accent: (f32, f32, f32)) {
        let cfg = self.ctrl.config_snapshot();
        if cfg.osd.enabled {
            let is_dark = resolve_dark_mode(&cfg.ui.theme);
            osd::show_osd(text, accent, cfg.osd.duration_ms, cfg.osd.opacity, is_dark);
        }
    }

    fn paint(&mut self) {
        let scale = self.dpi_scale();
        let dpi = scale * 96.0;
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut rc);
        }
        let lw = (rc.right - rc.left) as f32 / scale;
        let lh = (rc.bottom - rc.top) as f32 / scale;
        let cfg = self.ctrl.config_snapshot();
        let view = ViewSnapshot {
            lang: self.lang(),
            tab: self.tab,
            tuning_mode: self.tuning_mode,
            auto_edit_ac: self.auto_edit_ac,
            expert_scroll: self.expert_scroll,
            expert_loading: self.expert_loading,
            gpu_modal_tab: self.gpu_modal_tab,
            gpu_apps_scroll: self.gpu_apps_scroll,
            gpu_apps_loading: self.gpu_apps_loading,
            gpu_backup_count: self.gpu_backup_count,
            modal: self.modal,
            identity: &self.identity,
            profile: &self.profile,
            caps: &self.caps,
            cfg: &cfg,
            status: &self.status,
            baseline: self.baseline.as_ref(),
            nvram: &self.nvram,
            services: &self.services,
            bios_all: &self.bios_all,
            gpu_apps: &self.gpu_apps,
            gpu_rules: &self.gpu_rules,
            toast_msg: &self.toast_msg,
            hover_id: self.hover_id.as_deref(),
            pressed_id: self.pressed_id.as_deref(),
            dragging_slider: self.dragging_slider.as_deref(),
        };
        unsafe {
            self.surface.begin_frame(dpi);
            paint_panel(&mut self.surface, &view, lw, lh);
            self.surface.end_frame();
        }
    }
}

unsafe extern "system" fn main_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let tb_msg = WM_TASKBAR_CREATED.load(Ordering::Relaxed);
    if tb_msg != 0 && msg == tb_msg {
        with_app(|a| {
            let _ = tray::add_tray_icon(a.hwnd, a.hicon, WM_TRAY, "D-Helper · Dell Control Center");
            a.sync_tray_tip();
        });
        return LRESULT(0);
    }
    match msg {
        WM_TIMER => {
            if wparam.0 == TIMER_TRAY_RETRY {
                with_app(|a| {
                    if tray::add_tray_icon(a.hwnd, a.hicon, WM_TRAY, "D-Helper · Dell Control Center") {
                        let _ = KillTimer(hwnd, TIMER_TRAY_RETRY);
                        a.sync_tray_tip();
                    }
                });
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_CLOSE => {
            with_app(|a| a.hide_panel(false));
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        WM_SHOW_EXISTING => {
            with_app(|a| a.show_panel());
            LRESULT(0)
        }
        WM_SETTINGCHANGE => {
            with_app(|a| {
                a.sync_theme();
                if a.visible {
                    a.invalidate();
                }
            });
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 as u16 == VK_ESCAPE.0 {
                with_app(|a| {
                    if a.modal != ModalKind::None {
                        a.modal = ModalKind::None;
                        a.invalidate();
                    } else if a.tab == Tab::ExpertBios {
                        a.tab = Tab::Extra;
                        a.invalidate();
                    } else if a.visible {
                        a.hide_panel(false);
                    }
                });
            }
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) == 0 {
                with_app(|a| {
                    if a.visible
                        && a.last_show_at.elapsed() >= Duration::from_millis(350)
                        && a.ctrl.config_snapshot().ui.hide_on_blur
                        && a.tab != Tab::ExpertBios
                        && a.modal == ModalKind::None
                    {
                        a.hide_panel(true);
                    }
                });
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let suggested = *(lparam.0 as *const RECT);
            let w = (suggested.right - suggested.left).max(320);
            let h = (suggested.bottom - suggested.top).max(400);
            let _ = SetWindowPos(hwnd, HWND_TOPMOST, suggested.left, suggested.top, w, h, SWP_SHOWWINDOW);
            with_app(|a| {
                a.surface.resize(w as u32, h as u32);
                a.invalidate();
            });
            LRESULT(0)
        }
        WM_WORKER_EVENT => {
            with_app(|a| a.drain_worker_events());
            LRESULT(0)
        }
        WM_POWERBROADCAST => {
            if wparam.0 as u32 == PBT_APMPOWERSTATUSCHANGE {
                with_app(|a| a.worker.send(WorkerCmd::PowerStatusChanged));
            }
            LRESULT(1)
        }
        WM_BIOS_EVT => {
            with_app(|a| match wparam.0 {
                2 => a.worker.send(WorkerCmd::HandleFnT { ultra_on: true }),
                1 => a.worker.send(WorkerCmd::HandleFnT { ultra_on: false }),
                _ => a.worker.send(WorkerCmd::RefreshStatus),
            });
            LRESULT(0)
        }
        WM_API_NOTIFY => {
            if let Some(msg_txt) = PENDING_OSD.lock().unwrap().take() {
                with_app(|a| {
                    a.pop_osd(&msg_txt, (0.024, 0.706, 0.541));
                    a.worker.send(WorkerCmd::RefreshStatus);
                });
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            with_app(|a| match wparam.0 as i32 {
                HK_TOGGLE_PANEL => a.toggle_panel(),
                HK_CYCLE_THERMAL => {
                    let cur = ThermalMode::from_str(&a.status.thermal_mode)
                        .unwrap_or(ThermalMode::Optimized);
                    a.handle_click(&format!("th_{}", cur.next_cycle().key()));
                }
                HK_TOGGLE_REFRESH => {
                    if a.caps.has_multi_refresh {
                        let hz = a.status.display.as_ref().map(|d| d.refresh_hz).unwrap_or(a.caps.refresh_low_hz);
                        a.handle_click(if hz > a.caps.refresh_low_hz { "hz_low" } else { "hz_high" });
                    }
                }
                HK_TOGGLE_FULL => {
                    a.handle_click(if a.status.charge_mode == "Custom" {
                        "chg_full"
                    } else {
                        "chg_custom"
                    });
                }
                _ => {}
            });
            LRESULT(0)
        }
        WM_TRAY => {
            let ev = (lparam.0 & 0xFFFF) as u32;
            if ev == WM_LBUTTONUP {
                with_app(|a| a.toggle_panel());
            } else if ev == WM_RBUTTONUP {
                let mut menu_args = (false, 60u32, 165u32, true);
                with_app(|a| {
                    menu_args = (
                        a.lang().is_en(),
                        a.caps.refresh_low_hz,
                        a.caps.refresh_high_hz,
                        a.caps.has_multi_refresh,
                    );
                });
                if let Some(action) = tray::show_tray_context_menu(
                    hwnd,
                    menu_args.0,
                    menu_args.1,
                    menu_args.2,
                    menu_args.3,
                ) {
                    with_app(|a| a.handle_tray_action(action));
                }
            }
            LRESULT(0)
        }
        WM_SETCURSOR => {
            let mut is_interactive = false;
            with_app(|a| {
                is_interactive = a.hover_id.is_some() || a.dragging_slider.is_some();
            });
            if let Ok(cur) = LoadCursorW(None, if is_interactive { IDC_HAND } else { IDC_ARROW }) {
                SetCursor(cur);
                return LRESULT(1);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as f32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            with_app(|a| {
                let s = a.dpi_scale();
                let (lx, ly) = (x / s, y / s);
                if let Some(sid) = a.dragging_slider.clone() {
                    a.apply_slider_at(&sid, lx);
                } else {
                    let hit_sl = a
                        .surface
                        .sliders
                        .iter()
                        .find(|sl| {
                            lx >= sl.rect.left - 10.0
                                && lx <= sl.rect.right + 10.0
                                && ly >= sl.rect.top - 4.0
                                && ly <= sl.rect.bottom + 4.0
                        })
                        .map(|sl| sl.id.clone());
                    let new_hover = hit_sl.or_else(|| {
                        a.surface
                            .hits
                            .iter()
                            .find(|h| {
                                lx >= h.rect.left
                                    && lx <= h.rect.right
                                    && ly >= h.rect.top
                                    && ly <= h.rect.bottom
                            })
                            .map(|h| h.id.clone())
                    });
                    if new_hover != a.hover_id {
                        a.hover_id = new_hover;
                        a.invalidate();
                    }
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as f32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            with_app(|a| {
                let s = a.dpi_scale();
                let (lx, ly) = (x / s, y / s);
                if let Some(sl) = a
                    .surface
                    .sliders
                    .iter()
                    .find(|sl| {
                        lx >= sl.rect.left - 10.0
                            && lx <= sl.rect.right + 10.0
                            && ly >= sl.rect.top - 4.0
                            && ly <= sl.rect.bottom + 4.0
                    })
                    .cloned()
                {
                    SetCapture(hwnd);
                    a.worker.set_dragging(true);
                    a.dragging_slider = Some(sl.id.clone());
                    a.apply_slider_at(&sl.id, lx);
                    a.invalidate();
                } else if let Some(h) = a
                    .surface
                    .hits
                    .iter()
                    .find(|h| {
                        lx >= h.rect.left
                            && lx <= h.rect.right
                            && ly >= h.rect.top
                            && ly <= h.rect.bottom
                    })
                    .cloned()
                {
                    a.pressed_id = Some(h.id);
                    a.invalidate();
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let x = (lparam.0 & 0xFFFF) as i16 as f32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            with_app(|a| {
                if let Some(sid) = a.dragging_slider.take() {
                    let _ = ReleaseCapture();
                    a.worker.set_dragging(false);
                    a.commit_slider(&sid);
                } else if let Some(pid) = a.pressed_id.take() {
                    let s = a.dpi_scale();
                    let (lx, ly) = (x / s, y / s);
                    let still_inside = a.surface.hits.iter().any(|h| {
                        h.id == pid
                            && lx >= h.rect.left
                            && lx <= h.rect.right
                            && ly >= h.rect.top
                            && ly <= h.rect.bottom
                    });
                    if still_inside {
                        a.handle_click(&pid);
                    } else {
                        a.invalidate();
                    }
                }
            });
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            with_app(|a| {
                if let Some(sid) = a.dragging_slider.take() {
                    a.worker.set_dragging(false);
                    a.commit_slider(&sid);
                }
                a.pressed_id = None;
            });
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16;
            with_app(|a| {
                if a.modal == ModalKind::GpuDispatch {
                    let total = a.gpu_modal_item_count();
                    if delta < 0 && a.gpu_apps_scroll + 6 < total {
                        a.gpu_apps_scroll += 1;
                    } else if delta > 0 {
                        a.gpu_apps_scroll = a.gpu_apps_scroll.saturating_sub(1);
                    }
                    a.invalidate();
                } else if a.tab == Tab::ExpertBios && a.modal == ModalKind::None {
                    if delta < 0 && a.expert_scroll + 4 < a.bios_all.len() {
                        a.expert_scroll += 4;
                    } else if delta > 0 {
                        a.expert_scroll = a.expert_scroll.saturating_sub(4);
                    }
                    a.invalidate();
                }
            });
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            with_app(|a| a.paint());
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
