use crate::domain::baseline::HardwareBaseline;
use crate::domain::capabilities::{DeviceCapabilities, SystemIdentity};
use crate::domain::config::AppConfig;
use crate::domain::i18n::{thermal_full, thermal_name, tr, Lang};
use crate::domain::model_profile::ModelProfile;
use crate::domain::types::{
    BiosAttrWithRisk, FullStatusSnapshot, ServiceInfo, ThermalMode, UefiNvramInfo,
};
use crate::ui::render::{rect, RenderSurface};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Main,
    Tuning,
    Auto,
    Extra,
    ExpertBios,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModalKind {
    None,
    ExpertBios,
    ResetConfig,
    RestoreBaseline,
}

pub struct ViewSnapshot<'a> {
    pub lang: Lang,
    pub tab: Tab,
    pub tuning_mode: ThermalMode,
    pub auto_edit_ac: bool,
    pub expert_scroll: usize,
    pub expert_loading: bool,
    pub modal: ModalKind,
    pub identity: &'a SystemIdentity,
    pub profile: &'a ModelProfile,
    pub caps: &'a DeviceCapabilities,
    pub cfg: &'a AppConfig,
    pub status: &'a FullStatusSnapshot,
    pub baseline: Option<&'a HardwareBaseline>,
    pub nvram: &'a UefiNvramInfo,
    pub services: &'a [ServiceInfo],
    pub bios_all: &'a [BiosAttrWithRisk],
    pub toast_msg: &'a str,
    pub hover_id: Option<&'a str>,
    pub pressed_id: Option<&'a str>,
    pub dragging_slider: Option<&'a str>,
}

pub unsafe fn paint_panel(sf: &mut RenderSurface, v: &ViewSnapshot<'_>, lw: f32, lh: f32) {
    let t = sf.theme;
    let l = v.lang;
    let en = l.is_en();

    // Header: Dynamic Laptop Model + Dynamic Fan Count & Max Temp
    sf.draw_text(&sf.f_title, "D-Helper", rect(16.0, 10.0, 102.0, 32.0), t.text_main);
    sf.draw_text(
        &sf.f_small,
        &v.caps.header_model,
        rect(96.0, 12.0, 232.0, 32.0),
        t.text_muted,
    );

    let max_t = v.status.temps.iter().map(|x| x.temp_c).max().unwrap_or(0);
    let fan_str = if v.status.fans.is_empty() {
        "0 RPM".to_string()
    } else {
        let rpms: Vec<String> = v.status.fans.iter().map(|f| f.rpm.to_string()).collect();
        format!("{} RPM", rpms.join(" / "))
    };
    let temp_col = if max_t >= 75 {
        t.accent_turbo
    } else if max_t >= 58 {
        t.accent_custom
    } else {
        t.text_muted
    };
    sf.draw_text(
        &sf.f_small_r,
        &format!("🌡 {max_t}°C · 🌀 {fan_str}"),
        rect(224.0, 10.0, lw - 16.0, 32.0),
        temp_col,
    );

    // Sub-header Telemetry Pill Row (Battery + Dynamic dGPU or iGPU Only)
    let batt_str = match &v.status.battery {
        Some(b) => {
            let w = if b.discharging {
                format!("-{:.1}W", b.discharge_rate_mw as f64 / 1000.0)
            } else if b.charging {
                format!("+{:.1}W", b.charge_rate_mw as f64 / 1000.0)
            } else {
                tr(l, "ac_steady").into()
            };
            format!("🔋 {}% ({}) · {} {:.0}%", b.pct, w, tr(l, "health"), b.health_pct)
        }
        None => tr(l, "batt_na").into(),
    };
    sf.draw_text(&sf.f_small, &batt_str, rect(16.0, 33.0, 248.0, 50.0), t.text_muted);

    if v.caps.has_dgpu {
        let gpu_col = if v.status.gpu.is_awake {
            t.accent_turbo
        } else {
            t.accent_eco
        };
        sf.draw_text(
            &sf.f_small_r,
            &format!("{}: {}", v.caps.dgpu_short_name, v.status.gpu.power_state),
            rect(220.0, 33.0, lw - 16.0, 50.0),
            gpu_col,
        );
    } else {
        sf.draw_text(
            &sf.f_small_r,
            if en { "iGPU Only" } else { "纯核显配置" },
            rect(220.0, 33.0, lw - 16.0, 50.0),
            t.accent_eco,
        );
    }

    // Top 4-Tab Navigation Bar: Home | Tuning | Auto | Settings
    let ty = 56.0;
    let tw = (lw - 32.0 - 18.0) / 4.0;
    for (i, (id, key, active, accent)) in [
        ("tab_main", "tab_main", v.tab == Tab::Main, t.accent_std),
        ("tab_tuning", "tab_tuning", v.tab == Tab::Tuning, t.accent_custom),
        ("tab_auto", "tab_auto", v.tab == Tab::Auto, t.accent_eco),
        (
            "tab_extra",
            "tab_extra",
            v.tab == Tab::Extra || v.tab == Tab::ExpertBios,
            if v.tab == Tab::ExpertBios { t.accent_turbo } else { t.accent_std },
        ),
    ]
    .iter()
    .enumerate()
    {
        let x = 16.0 + i as f32 * (tw + 6.0);
        sf.draw_rbutton(
            id,
            tr(l, key),
            rect(x, ty, x + tw, ty + 28.0),
            *active,
            *accent,
            v.hover_id,
            v.pressed_id,
        );
    }

    match v.tab {
        Tab::Main => paint_main_tab(sf, v, lw),
        Tab::Tuning => paint_tuning_tab(sf, v, lw),
        Tab::Auto => paint_auto_tab(sf, v, lw),
        Tab::Extra => paint_extra_tab(sf, v, lw),
        Tab::ExpertBios => paint_expert_tab(sf, v, lw),
    }

    // Bottom Toast + Footer Bar
    let fy = lh - 38.0;
    if !v.toast_msg.is_empty() {
        sf.draw_text(&sf.f_small, v.toast_msg, rect(16.0, fy - 18.0, lw - 16.0, fy - 2.0), t.accent_std);
    }
    sf.draw_rbutton(
        "btn_autostart",
        if v.status.autostart {
            tr(l, "autostart_on")
        } else {
            tr(l, "autostart_off")
        },
        rect(16.0, fy, 178.0, fy + 27.0),
        v.status.autostart,
        t.accent_eco,
        v.hover_id,
        v.pressed_id,
    );
    sf.draw_rbutton(
        "btn_screen_off",
        tr(l, "screen_off"),
        rect(186.0, fy, 276.0, fy + 27.0),
        false,
        t.accent_std,
        v.hover_id,
        v.pressed_id,
    );
    sf.draw_danger_btn(
        "btn_quit",
        tr(l, "quit"),
        rect(lw - 76.0, fy, lw - 16.0, fy + 27.0),
        v.hover_id,
        v.pressed_id,
    );

    if v.modal != ModalKind::None {
        sf.hits.clear();
        sf.sliders.clear();
        paint_modal_overlay(sf, v, lw, lh);
    }
}

unsafe fn paint_main_tab(sf: &mut RenderSurface, v: &ViewSnapshot<'_>, lw: f32) {
    let t = sf.theme;
    let l = v.lang;
    let cur_th = v.status.thermal_mode.as_str();
    let gw = (lw - 52.0 - 12.0) / 3.0;

    // 1. Dynamic Thermal Modes (only renders modes supported by motherboard mask!)
    let mut y = 94.0;
    sf.draw_card(rect(16.0, y, lw - 16.0, y + 72.0));
    sf.draw_text(&sf.f_sec, tr(l, "sec_thermal"), rect(26.0, y + 6.0, 210.0, y + 25.0), t.text_main);
    sf.draw_text(
        &sf.f_small_r,
        &format!("{}: {}", tr(l, "win_overlay"), v.status.power_overlay),
        rect(200.0, y + 6.0, lw - 26.0, y + 25.0),
        t.text_muted,
    );
    let all_modes = [
        ("th_quiet", ThermalMode::Quiet, t.accent_eco),
        ("th_cool", ThermalMode::Cool, t.accent_std),
        ("th_optimized", ThermalMode::Optimized, t.accent_std),
        ("th_ultra", ThermalMode::Ultra, t.accent_turbo),
    ];
    let supported: Vec<_> = all_modes
        .iter()
        .copied()
        .filter(|(_, m, _)| (v.caps.thermal_supported_mask & m.to_mask()) != 0)
        .collect();
    let modes_to_draw = if supported.is_empty() {
        all_modes.to_vec()
    } else {
        supported
    };
    let n = modes_to_draw.len() as f32;
    let bw = (lw - 52.0 - 6.0 * (n - 1.0)) / n;
    for (i, (id, m, accent)) in modes_to_draw.iter().enumerate() {
        let x = 26.0 + i as f32 * (bw + 6.0);
        sf.draw_rbutton(
            id,
            thermal_name(l, *m),
            rect(x, y + 31.0, x + bw, y + 62.0),
            cur_th == m.key(),
            *accent,
            v.hover_id,
            v.pressed_id,
        );
    }
    y += 80.0;

    // 2. Discrete GPU Card — AUTOMATICALLY HIDDEN on iGPU-only laptops (e.g. 7620 iGPU / XPS 13 / Latitude)!
    if v.caps.has_dgpu {
        sf.draw_card(rect(16.0, y, lw - 16.0, y + 72.0));
        sf.draw_text(
            &sf.f_sec,
            &format!("{} ({})", tr(l, "sec_gpu"), v.caps.dgpu_short_name),
            rect(26.0, y + 6.0, 240.0, y + 25.0),
            t.text_main,
        );
        sf.draw_rbutton(
            "gpu_kill",
            tr(l, "gpu_kill"),
            rect(lw - 122.0, y + 5.0, lw - 26.0, y + 26.0),
            v.status.gpu.is_awake,
            t.accent_turbo,
            v.hover_id,
            v.pressed_id,
        );
        let gpref = v.cfg.ui.gpu_mode_pref.as_str();
        sf.draw_rbutton("gpu_d3", tr(l, "gpu_d3"), rect(26.0, y + 31.0, 26.0 + gw, y + 62.0), v.status.gpu.enabled && gpref == "d3_sleep", t.accent_eco, v.hover_id, v.pressed_id);
        sf.draw_rbutton("gpu_std", tr(l, "gpu_std"), rect(26.0 + gw + 6.0, y + 31.0, 26.0 + gw * 2.0 + 6.0, y + 62.0), v.status.gpu.enabled && gpref != "d3_sleep" && gpref != "optimized", t.accent_std, v.hover_id, v.pressed_id);
        sf.draw_rbutton("gpu_opt", tr(l, "gpu_opt"), rect(26.0 + (gw + 6.0) * 2.0, y + 31.0, lw - 26.0, y + 62.0), gpref == "optimized", t.accent_custom, v.hover_id, v.pressed_id);
        y += 80.0;
    }

    // 3. Laptop Screen — Dynamic low/high refresh buttons (auto-collapsed on 60Hz-only panels!)
    let screen_h = if v.caps.has_multi_refresh { 92.0 } else { 58.0 };
    sf.draw_card(rect(16.0, y, lw - 16.0, y + screen_h));
    let cur_hz = v.status.display.as_ref().map(|d| d.refresh_hz).unwrap_or(60);
    let res_txt = v
        .status
        .display
        .as_ref()
        .map(|d| format!("{}×{} @ {}Hz", d.width, d.height, d.refresh_hz))
        .unwrap_or_default();
    sf.draw_text(&sf.f_sec, tr(l, "sec_screen"), rect(26.0, y + 6.0, 150.0, y + 25.0), t.text_main);
    sf.draw_text(&sf.f_small_r, &res_txt, rect(160.0, y + 6.0, lw - 26.0, y + 25.0), t.text_muted);

    let br_y = if v.caps.has_multi_refresh {
        let low_lbl = format!("{} Hz", v.caps.refresh_low_hz);
        let high_lbl = format!("{} Hz", v.caps.refresh_high_hz);
        sf.draw_rbutton("hz_low", &low_lbl, rect(26.0, y + 30.0, 26.0 + gw, y + 56.0), cur_hz <= v.caps.refresh_low_hz, t.accent_eco, v.hover_id, v.pressed_id);
        sf.draw_rbutton("hz_high", &high_lbl, rect(26.0 + gw + 6.0, y + 30.0, 26.0 + gw * 2.0 + 6.0, y + 56.0), cur_hz >= v.caps.refresh_high_hz, t.accent_std, v.hover_id, v.pressed_id);
        sf.draw_rbutton("hz_auto", tr(l, "auto_switch"), rect(26.0 + (gw + 6.0) * 2.0, y + 30.0, lw - 26.0, y + 56.0), v.cfg.ui.refresh_auto, t.accent_custom, v.hover_id, v.pressed_id);
        y + 63.0
    } else {
        y + 30.0
    };
    sf.draw_text(
        &sf.f_small,
        &format!("{}  {}%", tr(l, "brightness"), v.status.brightness),
        rect(26.0, br_y, 106.0, br_y + 21.0),
        t.text_main,
    );
    sf.draw_slider("sl_brightness", rect(108.0, br_y, lw - 26.0, br_y + 21.0), 5.0, 100.0, v.status.brightness as f32, t.accent_std, v.hover_id, v.dragging_slider);
    y += screen_h + 8.0;

    // 4. Battery Charge Limit
    sf.draw_card(rect(16.0, y, lw - 16.0, y + 114.0));
    sf.draw_text(&sf.f_sec, tr(l, "sec_battery"), rect(26.0, y + 6.0, 175.0, y + 25.0), t.text_main);
    sf.draw_text(
        &sf.f_small_r,
        &format!("{}: {}", tr(l, "cur_policy"), v.status.charge_mode),
        rect(180.0, y + 6.0, lw - 26.0, y + 25.0),
        t.text_muted,
    );
    sf.draw_rbutton("chg_custom", tr(l, "chg_custom"), rect(26.0, y + 30.0, 26.0 + gw, y + 56.0), v.status.charge_mode == "Custom", t.accent_eco, v.hover_id, v.pressed_id);
    sf.draw_rbutton("chg_full", tr(l, "chg_full"), rect(26.0 + gw + 6.0, y + 30.0, 26.0 + gw * 2.0 + 6.0, y + 56.0), v.status.charge_mode == "Standard", t.accent_custom, v.hover_id, v.pressed_id);
    sf.draw_rbutton("chg_express", tr(l, "chg_express"), rect(26.0 + (gw + 6.0) * 2.0, y + 30.0, lw - 26.0, y + 56.0), v.status.charge_mode == "Express", t.accent_std, v.hover_id, v.pressed_id);
    sf.draw_text(&sf.f_small, &format!("{}  {}%", tr(l, "start_pct"), v.status.charge_start), rect(26.0, y + 63.0, 106.0, y + 83.0), t.text_muted);
    sf.draw_slider("sl_charge_start", rect(108.0, y + 63.0, lw - 26.0, y + 83.0), 50.0, 95.0, v.status.charge_start as f32, t.accent_eco, v.hover_id, v.dragging_slider);
    sf.draw_text(&sf.f_small, &format!("{}  {}%", tr(l, "stop_pct"), v.status.charge_stop), rect(26.0, y + 87.0, 106.0, y + 107.0), t.text_muted);
    sf.draw_slider("sl_charge_stop", rect(108.0, y + 87.0, lw - 26.0, y + 107.0), 55.0, 100.0, v.status.charge_stop as f32, t.accent_custom, v.hover_id, v.dragging_slider);
    y += 122.0;

    // 5. Keyboard Backlight & Dynamic Motion Sensor Toggle (hides sensor toggle cleanly if laptop has no accelerometer!)
    sf.draw_card(rect(16.0, y, lw - 16.0, y + 76.0));
    let k = v.status.kbd_backlight.as_str();
    if v.caps.has_motion_sensor {
        sf.draw_text(&sf.f_sec, tr(l, "sec_kbd_sensor"), rect(26.0, y + 6.0, lw - 26.0, y + 25.0), t.text_main);
        sf.draw_rbutton("kbd_off", tr(l, "kbd_off"), rect(26.0, y + 31.0, 74.0, y + 62.0), k == "Disabled", t.accent_std, v.hover_id, v.pressed_id);
        sf.draw_rbutton("kbd_dim", tr(l, "kbd_dim"), rect(80.0, y + 31.0, 128.0, y + 62.0), k == "Dim", t.accent_std, v.hover_id, v.pressed_id);
        sf.draw_rbutton("kbd_bright", tr(l, "kbd_bright"), rect(134.0, y + 31.0, 182.0, y + 62.0), k == "Bright", t.accent_std, v.hover_id, v.pressed_id);
        let sens_off = !v.status.motion_sensor.enabled;
        sf.draw_rbutton(
            "btn_sensor_toggle",
            if sens_off { tr(l, "sensor_safe") } else { tr(l, "sensor_warn") },
            rect(192.0, y + 31.0, lw - 26.0, y + 62.0),
            sens_off,
            if sens_off { t.accent_eco } else { t.accent_custom },
            v.hover_id,
            v.pressed_id,
        );
    } else {
        sf.draw_text(&sf.f_sec, tr(l, "sec_kbd_only"), rect(26.0, y + 6.0, lw - 26.0, y + 25.0), t.text_main);
        sf.draw_rbutton("kbd_off", tr(l, "kbd_off"), rect(26.0, y + 31.0, 26.0 + gw, y + 62.0), k == "Disabled", t.accent_std, v.hover_id, v.pressed_id);
        sf.draw_rbutton("kbd_dim", tr(l, "kbd_dim"), rect(26.0 + gw + 6.0, y + 31.0, 26.0 + gw * 2.0 + 6.0, y + 62.0), k == "Dim", t.accent_std, v.hover_id, v.pressed_id);
        sf.draw_rbutton("kbd_bright", tr(l, "kbd_bright"), rect(26.0 + (gw + 6.0) * 2.0, y + 31.0, lw - 26.0, y + 62.0), k == "Bright", t.accent_std, v.hover_id, v.pressed_id);
    }
}

unsafe fn paint_tuning_tab(sf: &mut RenderSurface, v: &ViewSnapshot<'_>, lw: f32) {
    let t = sf.theme;
    let l = v.lang;
    let en = l.is_en();
    let mut y = 94.0;
    sf.draw_card(rect(16.0, y, lw - 16.0, y + 64.0));
    sf.draw_text(&sf.f_sec, tr(l, "tune_pick"), rect(26.0, y + 6.0, lw - 26.0, y + 24.0), t.text_main);
    let bw = (lw - 52.0 - 18.0) / 4.0;
    for (i, (id, m, accent)) in [
        ("tune_quiet", ThermalMode::Quiet, t.accent_eco),
        ("tune_cool", ThermalMode::Cool, t.accent_std),
        ("tune_optimized", ThermalMode::Optimized, t.accent_std),
        ("tune_ultra", ThermalMode::Ultra, t.accent_turbo),
    ]
    .iter()
    .enumerate()
    {
        let x = 26.0 + i as f32 * (bw + 6.0);
        sf.draw_rbutton(id, thermal_name(l, *m), rect(x, y + 28.0, x + bw, y + 54.0), v.tuning_mode == *m, *accent, v.hover_id, v.pressed_id);
    }

    let p = v
        .cfg
        .thermal_profiles
        .get(v.tuning_mode.key())
        .cloned()
        .unwrap_or_else(|| AppConfig::default().thermal_profiles["quiet"].clone());

    y += 72.0;
    sf.draw_card(rect(16.0, y, lw - 16.0, y + 260.0));
    sf.draw_text(
        &sf.f_sec,
        &format!("{} — {}", thermal_full(l, v.tuning_mode), tr(l, "tune_sub")),
        rect(26.0, y + 8.0, lw - 26.0, y + 27.0),
        t.text_main,
    );
    let hw = (lw - 52.0 - 8.0) / 2.0;
    sf.draw_rbutton(
        "tune_cycle_overlay",
        &format!("{}: {}", if en { "Overlay" } else { "电源滑块" }, p.overlay),
        rect(26.0, y + 34.0, 26.0 + hw, y + 62.0),
        p.overlay != "none",
        t.accent_std,
        v.hover_id,
        v.pressed_id,
    );
    sf.draw_rbutton(
        "tune_toggle_cpu",
        if p.apply_cpu_tuning { tr(l, "tune_cpu_on") } else { tr(l, "tune_cpu_off") },
        rect(34.0 + hw, y + 34.0, lw - 26.0, y + 62.0),
        p.apply_cpu_tuning,
        t.accent_eco,
        v.hover_id,
        v.pressed_id,
    );

    let boost_s = match (en, p.turbo_boost) {
        (true, 0) => "Disabled",
        (true, 1) => "Enabled",
        (true, 2) => "Aggressive",
        (true, 3) => "Efficient",
        (false, 0) => "关闭",
        (false, 1) => "启用",
        (false, 2) => "积极",
        (false, 3) => "高效启用",
        _ => "Other",
    };
    let sched_s = match (en, p.sched_policy) {
        (true, 3) => "E-Core Only",
        (true, 4) => "Prefer E-Core",
        (true, _) => "Win Auto",
        (false, 3) => "仅E核",
        (false, 4) => "首选E核",
        (false, _) => "Win自动",
    };
    sf.draw_rbutton("tune_cycle_boost", &format!("{}: {boost_s}", if en { "Boost" } else { "睿频" }), rect(26.0, y + 70.0, 26.0 + hw, y + 98.0), p.turbo_boost != 0, t.accent_custom, v.hover_id, v.pressed_id);
    sf.draw_rbutton("tune_cycle_sched", &format!("{}: {sched_s}", if en { "Sched" } else { "调度" }), rect(34.0 + hw, y + 70.0, lw - 26.0, y + 98.0), true, t.accent_std, v.hover_id, v.pressed_id);

    sf.draw_text(&sf.f_small, &format!("EPP  {}", p.epp), rect(26.0, y + 110.0, 110.0, y + 130.0), t.text_muted);
    sf.draw_slider("sl_epp", rect(114.0, y + 110.0, lw - 26.0, y + 130.0), 0.0, 100.0, p.epp as f32, t.accent_std, v.hover_id, v.dragging_slider);

    let unlim = if en { "Max" } else { "不限" };
    let em = if p.e_max_mhz == 0 { unlim.into() } else { format!("{}M", p.e_max_mhz) };
    sf.draw_text(&sf.f_small, &format!("{}  {em}", if en { "E-Cap" } else { "E核" }), rect(26.0, y + 138.0, 110.0, y + 158.0), t.text_muted);
    sf.draw_slider("sl_emax", rect(114.0, y + 138.0, lw - 26.0, y + 158.0), 0.0, 3600.0, p.e_max_mhz as f32, t.accent_eco, v.hover_id, v.dragging_slider);

    let pm = if p.p_max_mhz == 0 { unlim.into() } else { format!("{}M", p.p_max_mhz) };
    sf.draw_text(&sf.f_small, &format!("{}  {pm}", if en { "P-Cap" } else { "P核" }), rect(26.0, y + 166.0, 110.0, y + 186.0), t.text_muted);
    sf.draw_slider("sl_pmax", rect(114.0, y + 166.0, lw - 26.0, y + 186.0), 0.0, 4800.0, p.p_max_mhz as f32, t.accent_custom, v.hover_id, v.dragging_slider);

    sf.draw_rbutton("tune_apply_now", tr(l, "tune_apply_now"), rect(26.0, y + 202.0, lw - 26.0, y + 236.0), true, t.accent_std, v.hover_id, v.pressed_id);

    y += 268.0;
    sf.draw_card(rect(16.0, y, lw - 16.0, y + 72.0));
    sf.draw_text(&sf.f_sec, tr(l, "tune_presets"), rect(26.0, y + 6.0, lw - 26.0, y + 25.0), t.text_main);
    let sweet_lbl = v
        .profile
        .cpu_sweetspot_dc
        .as_ref()
        .map(|s| if en { s.label_en.as_str() } else { s.label_zh.as_str() })
        .unwrap_or_else(|| tr(l, "tune_p4"));
    sf.draw_rbutton("tune_apply_p4", sweet_lbl, rect(26.0, y + 32.0, 26.0 + hw, y + 60.0), false, t.accent_eco, v.hover_id, v.pressed_id);
    sf.draw_rbutton("tune_apply_p0", tr(l, "tune_p0"), rect(34.0 + hw, y + 32.0, lw - 26.0, y + 60.0), false, t.accent_std, v.hover_id, v.pressed_id);
}

/// Dedicated Visual AC / DC Power Automation Configuration Tab
unsafe fn paint_auto_tab(sf: &mut RenderSurface, v: &ViewSnapshot<'_>, lw: f32) {
    let t = sf.theme;
    let l = v.lang;
    let en = l.is_en();
    let keep = tr(l, "auto_keep");
    let hw = (lw - 32.0 - 8.0) / 2.0;

    let mut y = 94.0;
    sf.draw_rbutton("auto_sel_dc", tr(l, "auto_dc_tab"), rect(16.0, y, 16.0 + hw, y + 30.0), !v.auto_edit_ac, t.accent_custom, v.hover_id, v.pressed_id);
    sf.draw_rbutton("auto_sel_ac", tr(l, "auto_ac_tab"), rect(24.0 + hw, y, lw - 16.0, y + 30.0), v.auto_edit_ac, t.accent_eco, v.hover_id, v.pressed_id);

    let rule = if v.auto_edit_ac { &v.cfg.ac_auto } else { &v.cfg.dc_auto };
    let accent_ctx = if v.auto_edit_ac { t.accent_eco } else { t.accent_custom };

    y += 38.0;
    sf.draw_card(rect(16.0, y, lw - 16.0, y + 408.0));

    sf.draw_text(
        &sf.f_small,
        if v.auto_edit_ac { tr(l, "auto_desc_ac") } else { tr(l, "auto_desc_dc") },
        rect(26.0, y + 8.0, lw - 26.0, y + 28.0),
        t.text_muted,
    );
    let en_lbl = match (v.auto_edit_ac, rule.enabled) {
        (false, true) => tr(l, "auto_en_dc"),
        (false, false) => tr(l, "auto_dis_dc"),
        (true, true) => tr(l, "auto_en_ac"),
        (true, false) => tr(l, "auto_dis_ac"),
    };
    sf.draw_rbutton("auto_toggle_enabled", en_lbl, rect(26.0, y + 32.0, lw - 26.0, y + 60.0), rule.enabled, accent_ctx, v.hover_id, v.pressed_id);

    let row_btn_l = 166.0;
    let row_btn_r = lw - 26.0;

    // Row 1: Thermal Mode
    let mut ry = y + 72.0;
    sf.draw_text(&sf.f_sec, if en { "Thermal Mode" } else { "散热性能模式" }, rect(26.0, ry, 160.0, ry + 30.0), t.text_main);
    let th_lbl = if !rule.set_thermal {
        keep.to_string()
    } else {
        ThermalMode::from_str(&rule.thermal_mode)
            .map(|m| thermal_full(l, m).to_string())
            .unwrap_or_else(|| rule.thermal_mode.clone())
    };
    sf.draw_rbutton("auto_cycle_thermal", &th_lbl, rect(row_btn_l, ry, row_btn_r, ry + 30.0), rule.set_thermal, t.accent_std, v.hover_id, v.pressed_id);

    // Row 2: Display Refresh Rate
    ry += 38.0;
    sf.draw_text(&sf.f_sec, if en { "Refresh Rate" } else { "屏幕刷新率" }, rect(26.0, ry, 160.0, ry + 30.0), t.text_main);
    let hz_lbl = if !v.caps.has_multi_refresh {
        if en { "Single Rate" } else { "仅单刷新率" }.to_string()
    } else if !rule.set_refresh {
        keep.to_string()
    } else {
        format!("{} Hz", rule.refresh_hz)
    };
    sf.draw_rbutton("auto_cycle_refresh", &hz_lbl, rect(row_btn_l, ry, row_btn_r, ry + 30.0), v.caps.has_multi_refresh && rule.set_refresh, t.accent_std, v.hover_id, v.pressed_id);

    // Row 3: GPU Mode
    ry += 38.0;
    sf.draw_text(&sf.f_sec, if en { "GPU Strategy" } else { "独立显卡策略" }, rect(26.0, ry, 160.0, ry + 30.0), t.text_main);
    let gpu_lbl = if !v.caps.has_dgpu {
        if en { "iGPU Only" } else { "无独显 (自动跳过)" }
    } else if !rule.set_gpu_mode {
        keep
    } else {
        match rule.gpu_mode.as_str() {
            "d3_sleep" => if en { "D3 Sleep (0W · Rec)" } else { "D3 休眠省电 (推荐 0W)" },
            "kill_apps" => if en { "Stop GPU Apps Only" } else { "仅释放独显进程" },
            "standard" => if en { "Standard (Hybrid)" } else { "Standard 混合模式" },
            "eco" => if en { "Disable dGPU (Debug)" } else { "禁独显 (排错·可能耗电)" },
            _ => keep,
        }
    };
    sf.draw_rbutton("auto_cycle_gpu", gpu_lbl, rect(row_btn_l, ry, row_btn_r, ry + 30.0), v.caps.has_dgpu && rule.set_gpu_mode, t.accent_eco, v.hover_id, v.pressed_id);

    // Row 4: CPU Preset
    ry += 38.0;
    sf.draw_text(&sf.f_sec, if en { "CPU Preset" } else { "CPU 功耗策略" }, rect(26.0, ry, 160.0, ry + 30.0), t.text_main);
    let cpu_lbl = match rule.cpu_preset.as_str() {
        "p4" => if en { "DC Sweetspot" } else { "拔电省电甜点档" },
        "p0" => if en { "P0 Win11 Factory" } else { "P0 出厂默认档" },
        _ => keep,
    };
    sf.draw_rbutton("auto_cycle_cpu", cpu_lbl, rect(row_btn_l, ry, row_btn_r, ry + 30.0), rule.cpu_preset != "none", t.accent_custom, v.hover_id, v.pressed_id);

    // Row 5: Keyboard Backlight Timeout
    ry += 38.0;
    sf.draw_text(&sf.f_sec, if en { "Kbd Timeout" } else { "键盘背光超时" }, rect(26.0, ry, 160.0, ry + 30.0), t.text_main);
    let kbd_lbl = if !rule.set_kbd_timeout {
        keep.to_string()
    } else {
        rule.kbd_timeout.clone()
    };
    sf.draw_rbutton("auto_cycle_kbd", &kbd_lbl, rect(row_btn_l, ry, row_btn_r, ry + 30.0), rule.set_kbd_timeout, t.accent_std, v.hover_id, v.pressed_id);

    // Row 6: Brightness Toggle + Slider
    ry += 38.0;
    sf.draw_text(&sf.f_sec, if en { "Brightness" } else { "自动亮度调节" }, rect(26.0, ry, 160.0, ry + 30.0), t.text_main);
    let br_lbl = if !rule.set_brightness {
        keep.to_string()
    } else if en {
        format!("Set to {}%", rule.brightness)
    } else {
        format!("自动调至 {}%", rule.brightness)
    };
    sf.draw_rbutton("auto_toggle_brightness", &br_lbl, rect(row_btn_l, ry, row_btn_r, ry + 30.0), rule.set_brightness, t.accent_std, v.hover_id, v.pressed_id);

    ry += 36.0;
    sf.draw_text(
        &sf.f_small,
        &format!("{}  {}%", if en { "Target" } else { "目标亮度" }, rule.brightness),
        rect(26.0, ry, 114.0, ry + 22.0),
        if rule.set_brightness { t.text_main } else { t.text_muted },
    );
    sf.draw_slider(
        "sl_auto_brightness",
        rect(116.0, ry, row_btn_r, ry + 22.0),
        10.0,
        100.0,
        rule.brightness as f32,
        if rule.set_brightness { t.accent_std } else { t.text_muted },
        v.hover_id,
        v.dragging_slider,
    );

    sf.draw_rbutton("auto_apply_now", tr(l, "auto_apply_test"), rect(26.0, y + 362.0, lw - 26.0, y + 396.0), true, accent_ctx, v.hover_id, v.pressed_id);
}

unsafe fn paint_extra_tab(sf: &mut RenderSurface, v: &ViewSnapshot<'_>, lw: f32) {
    let t = sf.theme;
    let l = v.lang;
    let en = l.is_en();
    let hw = (lw - 52.0 - 8.0) / 2.0;
    let mut y = 94.0;

    // Card 1: Theme / Language / Smart Fn+T / OSD / API / Blur
    sf.draw_card(rect(16.0, y, lw - 16.0, y + 124.0));
    sf.draw_text(&sf.f_sec, tr(l, "sec_appearance"), rect(26.0, y + 6.0, lw - 26.0, y + 24.0), t.text_main);

    let th_txt = match (en, v.cfg.ui.theme.as_str()) {
        (true, "dark") => "🌙 Theme: Dark",
        (true, "light") => "☀️ Theme: Light",
        (true, _) => "🌗 Theme: System",
        (false, "dark") => "🌙 主题: 深色",
        (false, "light") => "☀️ 主题: 浅色",
        (false, _) => "🌗 主题: 跟随系统",
    };
    let lang_txt = match v.cfg.ui.language.as_str() {
        "zh" => "🌐 语言: 简体中文",
        "en" => "🌐 Lang: English",
        _ => if en { "🌐 Lang: Auto" } else { "🌐 语言: 自动" },
    };
    sf.draw_rbutton("ext_cycle_theme", th_txt, rect(26.0, y + 28.0, 26.0 + hw, y + 54.0), true, t.accent_std, v.hover_id, v.pressed_id);
    sf.draw_rbutton("ext_cycle_lang", lang_txt, rect(34.0 + hw, y + 28.0, lw - 26.0, y + 54.0), true, t.accent_std, v.hover_id, v.pressed_id);

    let fnt_txt = if v.cfg.osd.fnt_restore_previous {
        if en { "☑ Fn+T Restore Prev" } else { "☑ Fn+T 记忆原模式" }
    } else if en {
        "☐ Fn+T Restore Prev"
    } else {
        "☐ Fn+T 记忆原模式"
    };
    let osd_txt = if v.cfg.osd.enabled {
        if en { "☑ OSD Notifications" } else { "☑ Fn+T 浮层 OSD" }
    } else if en {
        "☐ OSD Notifications"
    } else {
        "☐ Fn+T 浮层 OSD"
    };
    sf.draw_rbutton("ext_toggle_fnt_mem", fnt_txt, rect(26.0, y + 60.0, 26.0 + hw, y + 86.0), v.cfg.osd.fnt_restore_previous, t.accent_eco, v.hover_id, v.pressed_id);
    sf.draw_rbutton("ext_toggle_osd", osd_txt, rect(34.0 + hw, y + 60.0, lw - 26.0, y + 86.0), v.cfg.osd.enabled, t.accent_std, v.hover_id, v.pressed_id);

    let api_txt = if v.cfg.api.enabled { "☑ HTTP API :17620" } else { "☐ HTTP API :17620" };
    let blur_txt = if v.cfg.ui.hide_on_blur {
        if en { "☑ Hide on Blur" } else { "☑ 失焦自动收起" }
    } else if en {
        "☐ Hide on Blur"
    } else {
        "☐ 失焦自动收起"
    };
    sf.draw_rbutton("ext_toggle_api", api_txt, rect(26.0, y + 92.0, 26.0 + hw, y + 118.0), v.cfg.api.enabled, t.accent_std, v.hover_id, v.pressed_id);
    sf.draw_rbutton("ext_toggle_blur", blur_txt, rect(34.0 + hw, y + 92.0, lw - 26.0, y + 118.0), v.cfg.ui.hide_on_blur, t.accent_std, v.hover_id, v.pressed_id);

    // Card 2: Safe BIOS Hardware & Privacy Toggles
    y += 130.0;
    sf.draw_card(rect(16.0, y, lw - 16.0, y + 94.0));
    sf.draw_text(&sf.f_sec, tr(l, "sec_bios_safe"), rect(26.0, y + 5.0, lw - 26.0, y + 23.0), t.text_main);
    let tw = (lw - 52.0 - 12.0) / 3.0;
    sf.draw_rbutton("ext_bios_lid", if en { "Lid Power-On" } else { "开盖开机" }, rect(26.0, y + 27.0, 26.0 + tw, y + 54.0), false, t.accent_std, v.hover_id, v.pressed_id);
    sf.draw_rbutton("ext_bios_wakeac", if en { "Wake on AC" } else { "通电开机" }, rect(26.0 + tw + 6.0, y + 27.0, 26.0 + tw * 2.0 + 6.0, y + 54.0), false, t.accent_std, v.hover_id, v.pressed_id);
    sf.draw_rbutton("ext_bios_fnlock", if en { "Fn Lock" } else { "Fn 键锁定" }, rect(26.0 + (tw + 6.0) * 2.0, y + 27.0, lw - 26.0, y + 54.0), false, t.accent_std, v.hover_id, v.pressed_id);
    sf.draw_rbutton("ext_bios_cam", if en { "Camera" } else { "摄像头开关" }, rect(26.0, y + 60.0, 26.0 + tw, y + 87.0), false, t.accent_std, v.hover_id, v.pressed_id);
    sf.draw_rbutton("ext_bios_mic", if en { "Microphone" } else { "麦克风开关" }, rect(26.0 + tw + 6.0, y + 60.0, 26.0 + tw * 2.0 + 6.0, y + 87.0), false, t.accent_std, v.hover_id, v.pressed_id);
    sf.draw_rbutton("ext_bios_bt", if en { "Bluetooth" } else { "蓝牙开关" }, rect(26.0 + (tw + 6.0) * 2.0, y + 60.0, lw - 26.0, y + 87.0), false, t.accent_std, v.hover_id, v.pressed_id);

    // Card 3: Watched Background Services (compact top 3)
    y += 100.0;
    sf.draw_card(rect(16.0, y, lw - 16.0, y + 96.0));
    sf.draw_text(&sf.f_sec, tr(l, "sec_services"), rect(26.0, y + 5.0, lw - 26.0, y + 23.0), t.text_main);
    for (idx, s) in v.services.iter().take(3).enumerate() {
        let ry = y + 26.0 + idx as f32 * 22.0;
        let st = if !s.installed {
            if en { "N/A" } else { "未安装" }
        } else if s.running {
            if en { "Running" } else { "运行中" }
        } else if en {
            "Stopped"
        } else {
            "已停止"
        };
        sf.draw_text(&sf.f_small, &format!("{} [{}]", s.display, st), rect(26.0, ry, lw - 96.0, ry + 20.0), t.text_muted);
        if s.installed {
            let bid = format!("svc_toggle_{}", s.name);
            let btn_lbl = if s.running {
                if en { "Stop" } else { "停止" }
            } else if en {
                "Start"
            } else {
                "启动"
            };
            sf.draw_rbutton(&bid, btn_lbl, rect(lw - 88.0, ry, lw - 26.0, ry + 19.0), s.running, if s.running { t.accent_eco } else { t.accent_std }, v.hover_id, v.pressed_id);
        }
    }

    // Card 4: Reset Software Config vs Full Pre-Uninstall Baseline Restore
    y += 102.0;
    sf.draw_card(rect(16.0, y, lw - 16.0, y + 64.0));
    sf.draw_text(&sf.f_sec, tr(l, "sec_safety"), rect(26.0, y + 5.0, lw - 26.0, y + 23.0), t.text_main);
    sf.draw_rbutton("btn_reset_cfg", tr(l, "btn_reset_cfg"), rect(26.0, y + 28.0, 26.0 + hw, y + 56.0), false, t.accent_std, v.hover_id, v.pressed_id);
    sf.draw_rbutton("btn_restore_base", tr(l, "btn_restore_base"), rect(34.0 + hw, y + 28.0, lw - 26.0, y + 56.0), true, t.accent_custom, v.hover_id, v.pressed_id);

    // Bottom Profile / Verified NVRAM summary + Hidden Danger BIOS Admin
    y += 70.0;
    let nv_txt = if v.nvram.readable {
        format!(
            "Profile: {} | TCC={}°C | ReBAR={} | S0ix={} | CFG={}",
            v.identity.baseboard_sku,
            v.nvram.tj_max_effective_c,
            if v.nvram.resizable_bar { "ON" } else { "OFF" },
            if v.nvram.low_power_s0_idle { "ON" } else { "OFF" },
            if v.nvram.cfg_lock { "Lock" } else { "Open" }
        )
    } else {
        format!(
            "Profile: {} ({}) | SKU={} | BIOS {}",
            v.profile.id,
            if v.profile.verified { "Verified" } else { "Generic/Community" },
            if v.identity.baseboard_sku.is_empty() { "N/A" } else { &v.identity.baseboard_sku },
            v.identity.bios_version
        )
    };
    sf.draw_text(&sf.f_small, &nv_txt, rect(18.0, y, lw - 18.0, y + 17.0), t.text_muted);

    sf.draw_danger_btn(
        "btn_expert_bios",
        tr(l, "btn_expert_bios"),
        rect(16.0, y + 20.0, lw - 16.0, y + 48.0),
        v.hover_id,
        v.pressed_id,
    );
}

unsafe fn paint_expert_tab(sf: &mut RenderSurface, v: &ViewSnapshot<'_>, lw: f32) {
    let t = sf.theme;
    let l = v.lang;
    let en = l.is_en();
    let y = 94.0;
    sf.draw_card(rect(16.0, y, lw - 16.0, y + 448.0));
    sf.draw_text(
        &sf.f_sec,
        &if en {
            format!("⚠️ All BIOS Attributes ({} total · Red = Danger)", v.bios_all.len())
        } else {
            format!("⚠️ 全量 BIOS 属性管理 (共 {} 项 · 红字为高危项)", v.bios_all.len())
        },
        rect(26.0, y + 6.0, lw - 26.0, y + 26.0),
        t.accent_turbo,
    );
    sf.draw_text(
        &sf.f_small,
        if en {
            "Scroll/Buttons to browse · High-risk writes require CLI (--allow-danger) or API"
        } else {
            "滚轮/按钮翻页 · 高危项需用 CLI (--allow-danger) 或 API 显式确认写入"
        },
        rect(26.0, y + 26.0, lw - 26.0, y + 42.0),
        t.text_muted,
    );

    if v.expert_loading {
        sf.draw_text(
            &sf.f_body,
            if en {
                "⏳ Loading 100+ BIOS attributes in background..."
            } else {
                "⏳ 正在后台读取主板 100+ 项 BIOS 属性（界面保持流畅）..."
            },
            rect(26.0, y + 160.0, lw - 26.0, y + 210.0),
            t.accent_std,
        );
    } else if v.bios_all.is_empty() {
        sf.draw_text(
            &sf.f_body,
            if en { "No BIOS attributes returned" } else { "未读取到 BIOS 属性（请确认管理员权限）" },
            rect(26.0, y + 160.0, lw - 26.0, y + 210.0),
            t.text_muted,
        );
    } else {
        for (row, item) in v.bios_all.iter().skip(v.expert_scroll).take(16).enumerate() {
            let ry = y + 48.0 + row as f32 * 22.0;
            let col = if item.danger { t.accent_turbo } else { t.text_main };
            let prefix = if item.danger {
                if en { "[DANGER] " } else { "[高危] " }
            } else {
                ""
            };
            sf.draw_text(&sf.f_small, &format!("{prefix}{}", item.attr.name), rect(26.0, ry, 252.0, ry + 20.0), col);
            sf.draw_text(&sf.f_small_r, &item.attr.current, rect(248.0, ry, lw - 26.0, ry + 20.0), t.accent_std);
        }
    }

    sf.draw_rbutton("exp_prev", tr(l, "prev_page"), rect(26.0, y + 408.0, 138.0, y + 436.0), false, t.accent_std, v.hover_id, v.pressed_id);
    sf.draw_rbutton("exp_next", tr(l, "next_page"), rect(146.0, y + 408.0, 258.0, y + 436.0), false, t.accent_std, v.hover_id, v.pressed_id);
    sf.draw_rbutton("tab_extra", tr(l, "back"), rect(lw - 96.0, y + 408.0, lw - 26.0, y + 436.0), false, t.accent_std, v.hover_id, v.pressed_id);
}

unsafe fn paint_modal_overlay(sf: &mut RenderSurface, v: &ViewSnapshot<'_>, lw: f32, lh: f32) {
    let t = sf.theme;
    let l = v.lang;
    let en = l.is_en();

    sf.fill_round_rect(rect(0.0, 0.0, lw, lh), 0.0, t.backdrop);

    let mx = 24.0;
    let mw = lw - 48.0;
    let mh = 276.0;
    let my = (lh - mh) * 0.5;
    let card = rect(mx, my, mx + mw, my + mh);

    let (border_col, title, body, confirm_id, confirm_lbl, is_danger) = match v.modal {
        ModalKind::ExpertBios => (
            t.accent_turbo,
            if en { "⚠️ Expert BIOS Admin Warning" } else { "⚠️ 高危 BIOS 管理模式警告" },
            if en {
                "You are unlocking 100+ low-level BIOS attributes, including:\n\
• RemoteWipeInternalDrives (wipes internal SSDs)\n\
• SecureBoot / EmbSataRaid / M2PcieSsd0 (boot failure risk)\n\
• WirelessLan / UsbPortsExternal (network/USB disable)\n\
• Password* / CpuCore (security & core locks)\n\n\
Items are read-only in UI; writes still require explicit confirmation.".to_string()
            } else {
                "即将解锁主板全部 100+ 项底层 BIOS 属性，其中包含高危项：\n\
• RemoteWipeInternalDrives（远程擦除内置硬盘）\n\
• SecureBoot / EmbSataRaid / M2PcieSsd0（误改可能无法进系统）\n\
• WirelessLan / UsbPortsExternal（误改可能导致断网/外设失效）\n\
• Password* / CpuCore（安全锁与核心硬锁）\n\n\
界面中仅标红只读查看，修改高危项仍需显式安全确认。".to_string()
            },
            "modal_expert_confirm",
            if en { "I Understand, Enter" } else { "我已知晓风险，进入" },
            true,
        ),
        ModalKind::ResetConfig => (
            t.accent_std,
            if en { "🔄 Reset Software Config to Defaults" } else { "🔄 恢复软件所有默认配置" },
            if en {
                "This resets ONLY D-Helper's own config.json to factory defaults:\n\
• Theme (System) & Language (Auto)\n\
• All 4 thermal sub-profiles & CPU tuning sliders\n\
• AC / DC power automation rules & OSD / API switches\n\n\
Your current BIOS / hardware settings and baseline.json are NOT altered.".to_string()
            } else {
                "此操作仅将本软件的 config.json 恢复为出厂默认值：\n\
• 主题（跟随系统）与语言（自动）\n\
• 4 档散热子参数与 CPU 调校滑块\n\
• 插电 / 拔电自动联动规则、OSD / API 开关\n\n\
不会改动你当前的 BIOS 硬件状态，也不会删除原始基线快照。".to_string()
            },
            "modal_reset_cfg_confirm",
            if en { "Reset config.json" } else { "确认恢复默认配置" },
            false,
        ),
        ModalKind::RestoreBaseline => {
            let base_desc = match v.baseline {
                Some(b) => b.summary_line(en),
                None => if en {
                    "Baseline not yet captured — please wait a few seconds.".into()
                } else {
                    "正在后台抓拍原始基线，请稍候片刻重试。".into()
                },
            };
            (
                t.accent_custom,
                if en { "🛡️ Restore Pre-Modification Baseline" } else { "🛡️ 一键还原未修改前所有状态（卸载前用）" },
                if en {
                    format!(
                        "Restores hardware & OS settings back to the snapshot captured on first run:\n\
{base_desc}\n\n\
Also resets DC CPU policy to Windows factory P0, restores safe BIOS switches, resets config.json, and removes the Task Scheduler autostart entry."
                    )
                } else {
                    format!(
                        "卸载前推荐执行：将硬件与系统全部还原到首次运行本软件前的原始记录：\n\
{base_desc}\n\n\
同时将拔电 CPU 恢复为 Win11 出厂 P0、还原安全 BIOS 开关、重置软件配置并移除免 UAC 开机自启任务。"
                    )
                },
                "modal_restore_base_confirm",
                if en { "Restore Original State" } else { "确认一键全部还原" },
                true,
            )
        }
        ModalKind::None => return,
    };

    sf.fill_round_rect(card, 10.0, t.card_bg);
    sf.draw_round_border(card, 10.0, border_col, 2.0);
    sf.draw_text(&sf.f_title, title, rect(mx + 16.0, my + 14.0, mx + mw - 16.0, my + 40.0), border_col);
    sf.draw_text(&sf.f_body_l, &body, rect(mx + 16.0, my + 46.0, mx + mw - 16.0, my + 214.0), t.text_main);

    let bw = (mw - 42.0) * 0.5;
    sf.draw_rbutton(
        "modal_cancel",
        tr(l, "modal_cancel"),
        rect(mx + 16.0, my + 224.0, mx + 16.0 + bw, my + 258.0),
        true,
        t.accent_std,
        v.hover_id,
        v.pressed_id,
    );
    if is_danger {
        sf.draw_danger_btn(
            confirm_id,
            confirm_lbl,
            rect(mx + 26.0 + bw, my + 224.0, mx + mw - 16.0, my + 258.0),
            v.hover_id,
            v.pressed_id,
        );
    } else {
        sf.draw_rbutton(
            confirm_id,
            confirm_lbl,
            rect(mx + 26.0 + bw, my + 224.0, mx + mw - 16.0, my + 258.0),
            true,
            border_col,
            v.hover_id,
            v.pressed_id,
        );
    }
}
