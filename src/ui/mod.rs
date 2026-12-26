pub mod osd;
pub mod render;
pub mod tray;
pub mod views;

use crate::domain::baseline::HardwareBaseline;
use crate::domain::capabilities::{DeviceCapabilities, SystemIdentity};
use crate::domain::i18n::{thermal_name, Lang};
use crate::domain::model_profile::ModelProfile;
use crate::domain::types::{
    BiosAttrWithRisk, DellBiosEvent, FullStatusSnapshot, GpuStatus, SensorStatus, ServiceInfo,
    ThermalMode, UefiNvramInfo,
};
use crate::hal::{dell_wmi, wmi_client::ComGuard};
use crate::interfaces::http_api;
use crate::service::controller::HardwareController;
use crate::service::worker::{UiWorker, WorkerCmd, WorkerEvent};
use crate::ui::render::{apply_win11_dwm_style, resolve_dark_mode, RenderSurface};
use crate::ui::tray::TrayAction;
use crate::ui::views::{paint_panel, ModalKind, Tab, ViewSnapshot};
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
struct UiApp {
    hwnd: HWND,
    hicon: HICON,
    visible: bool,
    tab: Tab,
    tuning_mode: ThermalMode,
    auto_edit_ac: bool,
    expert_unlocked: bool,
    expert_loading: bool,
    modal: ModalKind,
    expert_scroll: usize,
    ctrl: HardwareController,
    worker: UiWorker,
    stop_flag: Arc<AtomicBool>,
    identity: SystemIdentity,
    profile: ModelProfile,
    caps: DeviceCapabilities,
    status: FullStatusSnapshot,
    baseline: Option<HardwareBaseline>,
    nvram: UefiNvramInfo,
    services: Vec<ServiceInfo>,
    bios_all: Vec<BiosAttrWithRisk>,
    toast_msg: String,
    dragging_slider: Option<String>,
    hover_id: Option<String>,
    pressed_id: Option<String>,
    last_show_at: Instant,
    last_blur_hide_at: Instant,
    surface: RenderSurface,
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
        // Keep handle alive until process exit
        let _keep_alive = h_mutex;
        let res = run_tray_gui_inner(ctrl, start_visible);
        unsafe {
            let _ = CloseHandle(_keep_alive);
        }
        if res.is_ok() {
            // Instant, crash-free exit after all GUI, COM, tray, and hotkey handles are cleanly released
            // (prevents detached WMI/HTTP background threads from racing with CRT/ntdll teardown).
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
        // Allow non-elevated second-instance launches and Explorer TaskbarCreated broadcasts through UIPI
        let _ = ChangeWindowMessageFilterEx(hwnd, WM_SHOW_EXISTING, MSGFLT_ALLOW, None);
        let tb_msg = RegisterWindowMessageW(w!("TaskbarCreated"));
        WM_TASKBAR_CREATED.store(tb_msg, Ordering::SeqCst);
        if tb_msg != 0 {
            let _ = ChangeWindowMessageFilterEx(hwnd, tb_msg, MSGFLT_ALLOW, None);
        }

        let surface = RenderSurface::new_software(hwnd, PANEL_DIP_W as u32, PANEL_DIP_H as u32, is_dark)?;
        let hicon = tray::create_tray_icon();
        if !tray::add_tray_icon(hwnd, hicon, WM_TRAY, "D-Helper · Dell Control Center") {
            // Explorer tray may still be initializing during logon autostart; retry every 2s until added
            let _ = SetTimer(hwnd, TIMER_TRAY_RETRY, 2000, None);
        }

        if cfg_snap.hotkeys.enabled {
            let mods = HOT_KEY_MODIFIERS(MOD_CONTROL.0 | MOD_ALT.0 | MOD_NOREPEAT.0);
            let _ = RegisterHotKey(hwnd, HK_TOGGLE_PANEL, mods, b'G' as u32);
            let _ = RegisterHotKey(hwnd, HK_CYCLE_THERMAL, mods, b'M' as u32);
            let _ = RegisterHotKey(hwnd, HK_TOGGLE_REFRESH, mods, b'R' as u32);
            let _ = RegisterHotKey(hwnd, HK_TOGGLE_FULL, mods, b'B' as u32);
        }

        // Zero-block startup! Capture first-run baseline & telemetry off the UI thread.
        let status = initial_placeholder_status(&ctrl);
        let identity = ctrl.system_identity();
        let profile = ctrl.model_profile();
        let caps = ctrl.derive_capabilities(&status);
        let baseline = ctrl.load_baseline();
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

        // Background Dell BIOSEvent listener (physical Fn+T Smart Memory OSD!)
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

        // Optional local HTTP JSON API server sharing the exact same HardwareController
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
        // Release all Direct2D/DirectWrite COM objects stored in TLS BEFORE DestroyWindow & CoUninitialize()!
        APP.with(|c| {
            *c.borrow_mut() = None;
        });
        let _ = DestroyWindow(hwnd);
        let _ = DestroyIcon(hicon);
    }
    Ok(())
}

impl UiApp {
    fn dpi_scale(&self) -> f32 {
        unsafe { GetDpiForWindow(self.hwnd).max(96) as f32 / 96.0 }
    }

    fn lang(&self) -> Lang {
        self.ctrl.current_lang()
    }

    fn sync_theme(&mut self) {
        let pref = self.ctrl.config_snapshot().ui.theme;
        let is_dark = resolve_dark_mode(&pref);
        self.surface.set_dark(is_dark);
        unsafe {
            apply_win11_dwm_style(self.hwnd, is_dark);
        }
    }

    fn invalidate(&self) {
        unsafe {
            let _ = InvalidateRect(self.hwnd, None, false);
        }
    }

    /// Instantaneous (<2ms) panel show — zero synchronous WMI on UI thread!
    fn show_panel(&mut self) {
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

    fn hide_panel(&mut self, from_blur: bool) {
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

    fn request_quit(&mut self) {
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

    fn toggle_panel(&mut self) {
        if self.visible {
            self.hide_panel(false);
        } else if self.last_blur_hide_at.elapsed() >= Duration::from_millis(300) {
            self.show_panel();
        }
    }

    fn drain_worker_events(&mut self) {
        let evs = self.worker.drain_events();
        if evs.is_empty() {
            return;
        }
        let mut need_repaint = false;
        for ev in evs {
            match ev {
                WorkerEvent::StatusUpdated(mut st) => {
                    if let Some(ref sid) = self.dragging_slider {
                        match sid.as_str() {
                            "sl_brightness" => st.brightness = self.status.brightness,
                            "sl_charge_start" | "sl_charge_stop" => {
                                st.charge_start = self.status.charge_start;
                                st.charge_stop = self.status.charge_stop;
                            }
                            _ => {}
                        }
                    }
                    self.status = st;
                    self.caps = self.ctrl.derive_capabilities(&self.status);
                    self.sync_theme();
                    self.sync_tray_tip();
                    need_repaint = true;
                }
                WorkerEvent::GpuUpdated(gpu, msg) => {
                    self.status.gpu = gpu;
                    self.toast_msg = msg;
                    self.sync_tray_tip();
                    need_repaint = true;
                }
                WorkerEvent::SensorUpdated(sens, msg) => {
                    self.status.motion_sensor = sens;
                    self.toast_msg = msg;
                    need_repaint = true;
                }
                WorkerEvent::ServicesLoaded(svcs) => {
                    self.services = svcs;
                    need_repaint = true;
                }
                WorkerEvent::BiosAttrsLoaded(res) => {
                    self.expert_loading = false;
                    let en = self.lang().is_en();
                    match res {
                        Ok(list) => {
                            self.toast_msg = if en {
                                format!("Loaded {} BIOS attributes", list.len())
                            } else {
                                format!("已读取 {} 项主板 BIOS 属性", list.len())
                            };
                            self.bios_all = list;
                        }
                        Err(e) => self.toast_msg = e,
                    }
                    need_repaint = true;
                }
                WorkerEvent::BaselineLoaded(b) => {
                    self.baseline = b;
                    need_repaint = true;
                }
                WorkerEvent::Toast(msg) => {
                    self.toast_msg = msg;
                    need_repaint = true;
                }
                WorkerEvent::Osd { text, accent } => {
                    self.pop_osd(&text, accent);
                }
            }
        }
        if need_repaint && self.visible {
            self.invalidate();
        }
    }

    fn sync_tray_tip(&self) {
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

    fn pop_osd(&self, text: &str, accent: (f32, f32, f32)) {
        let cfg = self.ctrl.config_snapshot();
        if cfg.osd.enabled {
            let is_dark = resolve_dark_mode(&cfg.ui.theme);
            osd::show_osd(text, accent, cfg.osd.duration_ms, cfg.osd.opacity, is_dark);
        }
    }

    fn apply_slider_at(&mut self, id: &str, lx: f32) {
        let Some(sl) = self.surface.sliders.iter().find(|s| s.id == id).cloned() else {
            return;
        };
        let t = ((lx - sl.rect.left) / (sl.rect.right - sl.rect.left).max(1.0)).clamp(0.0, 1.0);
        let val = sl.min + t * (sl.max - sl.min);
        let mode_key = self.tuning_mode.key();
        let edit_ac = self.auto_edit_ac;
        match id {
            "sl_brightness" => {
                let pct = (val.round() as u8).clamp(5, 100);
                if self.status.brightness != pct {
                    self.status.brightness = pct;
                    self.worker.set_brightness_coalesced(pct);
                    self.invalidate();
                }
                return;
            }
            "sl_auto_brightness" => {
                let pct = ((val / 5.0).round() as u8 * 5).clamp(10, 100);
                self.ctrl.mutate_config_in_memory(|c| {
                    let rule = if edit_ac { &mut c.ac_auto } else { &mut c.dc_auto };
                    rule.set_brightness = true;
                    rule.brightness = pct;
                });
            }
            "sl_charge_start" => {
                let st = ((val / 5.0).round() as u32 * 5).clamp(50, 95);
                let stop = self.status.charge_stop.max(st + 5).min(100);
                self.status.charge_start = st;
                self.status.charge_stop = stop;
            }
            "sl_charge_stop" => {
                let sp = ((val / 5.0).round() as u32 * 5).clamp(55, 100);
                let start = self.status.charge_start.min(sp.saturating_sub(5)).max(50);
                self.status.charge_start = start;
                self.status.charge_stop = sp;
            }
            "sl_epp" => {
                let epp = ((val / 5.0).round() as u32 * 5).clamp(0, 100);
                self.ctrl.mutate_config_in_memory(|c| {
                    if let Some(p) = c.thermal_profiles.get_mut(mode_key) {
                        p.epp = epp;
                    }
                });
            }
            "sl_emax" => {
                let mhz = ((val / 200.0).round() as u32 * 200).min(3600);
                self.ctrl.mutate_config_in_memory(|c| {
                    if let Some(p) = c.thermal_profiles.get_mut(mode_key) {
                        p.e_max_mhz = mhz;
                    }
                });
            }
            "sl_pmax" => {
                let mhz = ((val / 200.0).round() as u32 * 200).min(4800);
                self.ctrl.mutate_config_in_memory(|c| {
                    if let Some(p) = c.thermal_profiles.get_mut(mode_key) {
                        p.p_max_mhz = mhz;
                    }
                });
            }
            _ => {}
        }
        self.invalidate();
    }

    fn commit_slider(&mut self, id: &str) {
        let en = self.lang().is_en();
        match id {
            "sl_charge_start" | "sl_charge_stop" => {
                let st = self.status.charge_start;
                let sp = self.status.charge_stop;
                self.status.charge_mode = "Custom".into();
                self.toast_msg = if en {
                    format!("Applying charge limit {st}% ~ {sp}%...")
                } else {
                    format!("正在写入充电阈值 {st}% ~ {sp}%...")
                };
                self.worker.send(WorkerCmd::SetChargeCustom(st, sp));
            }
            "sl_epp" | "sl_emax" | "sl_pmax" | "sl_auto_brightness" => {
                let _ = self.ctrl.save_config();
                self.toast_msg = if en {
                    "Saved to config.json".into()
                } else {
                    "已自动保存至 config.json".into()
                };
            }
            _ => {}
        }
        self.invalidate();
    }

    fn handle_click(&mut self, id: &str) {
        let en = self.lang().is_en();
        let on_ac = self.status.battery.as_ref().map(|b| b.power_online).unwrap_or(true);
        let edit_ac = self.auto_edit_ac;
        match id {
            "tab_main" => self.tab = Tab::Main,
            "tab_tuning" => self.tab = Tab::Tuning,
            "tab_auto" => self.tab = Tab::Auto,
            "tab_extra" => {
                self.tab = Tab::Extra;
                self.worker.send(WorkerCmd::LoadServices);
                self.worker.send(WorkerCmd::RefreshBaselineInfo);
            }
            // Modal Open / Cancel / Confirm
            "btn_expert_bios" => self.modal = ModalKind::ExpertBios,
            "btn_reset_cfg" => self.modal = ModalKind::ResetConfig,
            "btn_restore_base" => {
                self.baseline = self.ctrl.load_baseline();
                self.modal = ModalKind::RestoreBaseline;
            }
            "modal_cancel" => self.modal = ModalKind::None,
            "modal_expert_confirm" => {
                self.modal = ModalKind::None;
                self.expert_unlocked = true;
                self.tab = Tab::ExpertBios;
                if self.bios_all.is_empty() && !self.expert_loading {
                    self.expert_loading = true;
                    self.toast_msg = if en {
                        "Loading 100+ BIOS attributes in background...".into()
                    } else {
                        "正在后台枚举主板全部 BIOS 属性...".into()
                    };
                    self.worker.send(WorkerCmd::LoadAllBiosAttrs);
                }
            }
            "modal_reset_cfg_confirm" => {
                self.modal = ModalKind::None;
                self.toast_msg = if en {
                    "Resetting config.json...".into()
                } else {
                    "正在恢复软件默认配置...".into()
                };
                self.worker.send(WorkerCmd::ResetConfig);
            }
            "modal_restore_base_confirm" => {
                self.modal = ModalKind::None;
                self.toast_msg = if en {
                    "Restoring all pre-modification hardware states...".into()
                } else {
                    "正在一键还原未修改前的所有硬件与系统状态...".into()
                };
                self.worker.send(WorkerCmd::RestoreBaseline);
            }

            // Main Tab
            "th_quiet" | "th_cool" | "th_optimized" | "th_ultra" => {
                let m = match id {
                    "th_quiet" => ThermalMode::Quiet,
                    "th_cool" => ThermalMode::Cool,
                    "th_optimized" => ThermalMode::Optimized,
                    _ => ThermalMode::Ultra,
                };
                self.status.thermal_mode = m.key().into();
                self.status.thermal_zh = m.zh_name().into();
                let show_osd = self.ctrl.config_snapshot().osd.show_on_mode_change;
                self.worker.send(WorkerCmd::SetThermal {
                    mode: m,
                    on_ac,
                    show_osd,
                });
            }
            "gpu_d3" => self.worker.send(WorkerCmd::SetGpuD3Sleep),
            "gpu_eco" => self.worker.send(WorkerCmd::SetGpuEco(true)),
            "gpu_std" => self.worker.send(WorkerCmd::SetGpuEco(false)),
            "gpu_opt" => {
                self.ctrl.enable_gpu_auto_optimized();
                self.toast_msg = if en {
                    "GPU Auto-Optimize: D3 Sleep (0W) on Battery / Standard on AC".into()
                } else {
                    "已开启显卡自动优化 (拔电 D3 休眠 0W / 插电混合)".into()
                };
            }
            "gpu_kill" => self.worker.send(WorkerCmd::KillGpuApps),
            "hz_low" => {
                let target = self.caps.refresh_low_hz;
                if let Some(d) = self.status.display.as_mut() {
                    d.refresh_hz = target;
                }
                self.worker.send(WorkerCmd::SetRefresh(target));
            }
            "hz_high" => {
                let target = self.caps.refresh_high_hz;
                if let Some(d) = self.status.display.as_mut() {
                    d.refresh_hz = target;
                }
                self.worker.send(WorkerCmd::SetRefresh(target));
            }
            "hz_auto" => {
                let low = self.caps.refresh_low_hz;
                let high = self.caps.refresh_high_hz;
                let enabled = self.ctrl.update_config(|c| {
                    c.ui.refresh_auto = !c.ui.refresh_auto;
                    c.ac_auto.set_refresh = c.ui.refresh_auto;
                    c.ac_auto.refresh_hz = high;
                    c.dc_auto.set_refresh = c.ui.refresh_auto;
                    c.dc_auto.refresh_hz = low;
                    c.ui.refresh_auto
                });
                self.toast_msg = if enabled {
                    if en {
                        format!("Auto Refresh ON (AC {high}Hz / DC {low}Hz)")
                    } else {
                        format!("已开启自动刷新率 (插电 {high}Hz / 拔电 {low}Hz)")
                    }
                } else if en {
                    "Auto Refresh OFF".into()
                } else {
                    "已关闭自动刷新率".into()
                };
            }
            "btn_screen_off" => {
                self.hide_panel(false);
                self.ctrl.turn_off_display();
                return;
            }
            "chg_custom" => {
                let b = self.ctrl.config_snapshot().battery;
                self.status.charge_mode = "Custom".into();
                self.worker.send(WorkerCmd::SetChargeCustom(b.custom_start, b.custom_stop));
            }
            "chg_full" => {
                self.status.charge_mode = "Standard".into();
                self.worker.send(WorkerCmd::SetChargeTempFull);
            }
            "chg_express" => {
                self.status.charge_mode = "Express".into();
                self.worker.send(WorkerCmd::SetChargeExpress);
            }
            "kbd_off" | "kbd_dim" | "kbd_bright" => {
                let lv = &id[4..];
                self.status.kbd_backlight = match lv {
                    "off" => "Disabled",
                    "dim" => "Dim",
                    _ => "Bright",
                }
                .into();
                self.worker.send(WorkerCmd::SetKbd(lv.to_string()));
            }
            "btn_sensor_toggle" => {
                let target = !self.status.motion_sensor.enabled;
                self.status.motion_sensor.enabled = target;
                self.worker.send(WorkerCmd::SetMotionSensor(target));
            }
            "btn_autostart" => {
                let install = !self.status.autostart;
                self.status.autostart = install;
                self.worker.send(WorkerCmd::SetAutostart(install));
            }
            "btn_quit" => {
                self.request_quit();
                return;
            }

            // Tuning Tab
            "tune_quiet" => self.tuning_mode = ThermalMode::Quiet,
            "tune_cool" => self.tuning_mode = ThermalMode::Cool,
            "tune_optimized" => self.tuning_mode = ThermalMode::Optimized,
            "tune_ultra" => self.tuning_mode = ThermalMode::Ultra,
            "tune_toggle_cpu" => {
                let key = self.tuning_mode.key();
                self.ctrl.update_config(|c| {
                    if let Some(p) = c.thermal_profiles.get_mut(key) {
                        p.apply_cpu_tuning = !p.apply_cpu_tuning;
                    }
                });
            }
            "tune_cycle_overlay" => {
                let key = self.tuning_mode.key();
                self.ctrl.update_config(|c| {
                    if let Some(p) = c.thermal_profiles.get_mut(key) {
                        p.overlay = match p.overlay.as_str() {
                            "none" => "efficiency",
                            "efficiency" => "balanced",
                            "balanced" => "performance",
                            _ => "none",
                        }
                        .into();
                    }
                });
            }
            "tune_cycle_boost" => {
                let key = self.tuning_mode.key();
                self.ctrl.update_config(|c| {
                    if let Some(p) = c.thermal_profiles.get_mut(key) {
                        p.turbo_boost = match p.turbo_boost {
                            0 => 2,
                            2 => 3,
                            3 => 1,
                            _ => 0,
                        };
                    }
                });
            }
            "tune_cycle_sched" => {
                let key = self.tuning_mode.key();
                self.ctrl.update_config(|c| {
                    if let Some(p) = c.thermal_profiles.get_mut(key) {
                        p.sched_policy = match p.sched_policy {
                            5 => 4,
                            4 => 3,
                            _ => 5,
                        };
                    }
                });
            }
            "tune_apply_p4" => self.worker.send(WorkerCmd::ApplyP4),
            "tune_apply_p0" => self.worker.send(WorkerCmd::ApplyP0),
            "tune_apply_now" => {
                let m = self.tuning_mode;
                self.status.thermal_mode = m.key().into();
                self.worker.send(WorkerCmd::SetThermal {
                    mode: m,
                    on_ac,
                    show_osd: false,
                });
            }

            // Power Automation Editor Tab (AC / DC rules with explicit Unchanged option!)
            "auto_sel_dc" => self.auto_edit_ac = false,
            "auto_sel_ac" => self.auto_edit_ac = true,
            "auto_toggle_enabled" => {
                self.ctrl.update_config(|c| {
                    let r = if edit_ac { &mut c.ac_auto } else { &mut c.dc_auto };
                    r.enabled = !r.enabled;
                });
            }
            "auto_cycle_thermal" => {
                self.ctrl.update_config(|c| {
                    let r = if edit_ac { &mut c.ac_auto } else { &mut c.dc_auto };
                    if !r.set_thermal {
                        r.set_thermal = true;
                        r.thermal_mode = "quiet".into();
                    } else {
                        match r.thermal_mode.as_str() {
                            "quiet" => r.thermal_mode = "cool".into(),
                            "cool" => r.thermal_mode = "optimized".into(),
                            "optimized" => r.thermal_mode = "ultra".into(),
                            _ => r.set_thermal = false,
                        }
                    }
                });
            }
            "auto_cycle_refresh" => {
                if !self.caps.has_multi_refresh {
                    return;
                }
                let mut rates: Vec<u32> = self
                    .status
                    .display
                    .as_ref()
                    .map(|d| d.supported_rates.iter().copied().filter(|&r| r >= 60).collect())
                    .unwrap_or_else(|| vec![self.caps.refresh_low_hz, self.caps.refresh_high_hz]);
                if rates.is_empty() {
                    rates = vec![self.caps.refresh_low_hz, self.caps.refresh_high_hz];
                }
                self.ctrl.update_config(|c| {
                    let r = if edit_ac { &mut c.ac_auto } else { &mut c.dc_auto };
                    if !r.set_refresh {
                        r.set_refresh = true;
                        r.refresh_hz = rates[0];
                    } else if let Some(pos) = rates.iter().position(|&x| x == r.refresh_hz) {
                        if pos + 1 < rates.len() {
                            r.refresh_hz = rates[pos + 1];
                        } else {
                            r.set_refresh = false;
                        }
                    } else {
                        r.refresh_hz = rates[0];
                    }
                });
            }
            "auto_cycle_gpu" => {
                if !self.caps.has_dgpu {
                    return;
                }
                self.ctrl.update_config(|c| {
                    let r = if edit_ac { &mut c.ac_auto } else { &mut c.dc_auto };
                    if !r.set_gpu_mode {
                        r.set_gpu_mode = true;
                        r.gpu_mode = "d3_sleep".into();
                    } else {
                        match r.gpu_mode.as_str() {
                            "d3_sleep" => r.gpu_mode = "kill_apps".into(),
                            "kill_apps" => r.gpu_mode = "standard".into(),
                            "standard" => r.gpu_mode = "eco".into(),
                            _ => r.set_gpu_mode = false,
                        }
                    }
                });
            }
            "auto_cycle_cpu" => {
                self.ctrl.update_config(|c| {
                    let r = if edit_ac { &mut c.ac_auto } else { &mut c.dc_auto };
                    r.cpu_preset = match r.cpu_preset.as_str() {
                        "none" => "p4",
                        "p4" => "p0",
                        _ => "none",
                    }
                    .into();
                });
            }
            "auto_cycle_kbd" => {
                self.ctrl.update_config(|c| {
                    let r = if edit_ac { &mut c.ac_auto } else { &mut c.dc_auto };
                    if !r.set_kbd_timeout {
                        r.set_kbd_timeout = true;
                        r.kbd_timeout = "10s".into();
                    } else {
                        match r.kbd_timeout.as_str() {
                            "10s" => r.kbd_timeout = "30s".into(),
                            "30s" => r.kbd_timeout = "1m".into(),
                            "1m" => r.kbd_timeout = "5m".into(),
                            "5m" => r.kbd_timeout = "Never".into(),
                            _ => r.set_kbd_timeout = false,
                        }
                    }
                });
            }
            "auto_toggle_brightness" => {
                self.ctrl.update_config(|c| {
                    let r = if edit_ac { &mut c.ac_auto } else { &mut c.dc_auto };
                    r.set_brightness = !r.set_brightness;
                });
            }
            "auto_apply_now" => {
                self.worker.send(WorkerCmd::ApplyAutoPreset(edit_ac));
            }

            // Settings / Extra Tab
            "ext_cycle_theme" => {
                let next = self.ctrl.update_config(|c| {
                    c.ui.theme = match c.ui.theme.as_str() {
                        "system" => "dark",
                        "dark" => "light",
                        _ => "system",
                    }
                    .into();
                    c.ui.theme.clone()
                });
                self.sync_theme();
                self.toast_msg = if en {
                    format!("Theme switched to: {next}")
                } else {
                    format!("外观主题已切换: {next}")
                };
            }
            "ext_cycle_lang" => {
                let next = self.ctrl.update_config(|c| {
                    c.ui.language = match c.ui.language.as_str() {
                        "auto" => "zh",
                        "zh" => "en",
                        _ => "auto",
                    }
                    .into();
                    c.ui.language.clone()
                });
                self.sync_tray_tip();
                self.toast_msg = if self.lang().is_en() {
                    format!("Language set to: {next}")
                } else {
                    format!("界面语言已切换: {next}")
                };
            }
            "ext_toggle_fnt_mem" => {
                self.ctrl.update_config(|c| {
                    c.osd.fnt_restore_previous = !c.osd.fnt_restore_previous;
                });
            }
            "ext_toggle_osd" => {
                self.ctrl.update_config(|c| c.osd.enabled = !c.osd.enabled);
            }
            "ext_toggle_api" => {
                self.ctrl.update_config(|c| c.api.enabled = !c.api.enabled);
                self.toast_msg = if en {
                    "HTTP API toggle saved (restart app to apply)".into()
                } else {
                    "HTTP API 开关已保存（重启软件生效）".into()
                };
            }
            "ext_toggle_blur" => {
                self.ctrl.update_config(|c| c.ui.hide_on_blur = !c.ui.hide_on_blur);
            }
            "ext_bios_lid" | "ext_bios_wakeac" | "ext_bios_cam" | "ext_bios_mic" | "ext_bios_bt"
            | "ext_bios_fnlock" => {
                let attr = match id {
                    "ext_bios_lid" => "PowerOnLidOpen",
                    "ext_bios_wakeac" => "WakeOnAc",
                    "ext_bios_cam" => "Camera",
                    "ext_bios_mic" => "Microphone",
                    "ext_bios_bt" => "BluetoothDevice",
                    _ => "FnLock",
                };
                self.worker.send(WorkerCmd::ToggleSafeBios(attr.to_string()));
            }
            "exp_prev" => self.expert_scroll = self.expert_scroll.saturating_sub(10),
            "exp_next" => {
                if self.expert_scroll + 10 < self.bios_all.len() {
                    self.expert_scroll += 10;
                }
            }
            _ => {
                if let Some(svc_name) = id.strip_prefix("svc_toggle_") {
                    if let Some(s) = self.services.iter().find(|x| x.name == svc_name).cloned() {
                        self.worker.send(WorkerCmd::ControlService {
                            name: s.name,
                            start: !s.running,
                        });
                    }
                }
            }
        }
        self.invalidate();
    }

    fn handle_tray_action(&mut self, action: TrayAction) {
        match action {
            TrayAction::ShowPanel => self.show_panel(),
            TrayAction::ThermalQuiet => self.handle_click("th_quiet"),
            TrayAction::ThermalCool => self.handle_click("th_cool"),
            TrayAction::ThermalOptimized => self.handle_click("th_optimized"),
            TrayAction::ThermalUltra => self.handle_click("th_ultra"),
            TrayAction::RefreshLow => self.handle_click("hz_low"),
            TrayAction::RefreshHigh => self.handle_click("hz_high"),
            TrayAction::Quit => self.request_quit(),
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
            // Smart Fn+T: Enter Ultra on 1st press, restore exact previous Quiet/Cool/Optimized mode on 2nd press!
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
                if a.tab == Tab::ExpertBios && a.modal == ModalKind::None {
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
