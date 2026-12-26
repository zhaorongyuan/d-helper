mod auto_tab;
mod extra_tab;
mod gpu_modal;
mod main_tab;
mod modals;
mod tuning_tab;

use crate::domain::baseline::HardwareBaseline;
use crate::domain::capabilities::{DeviceCapabilities, SystemIdentity};
use crate::domain::config::AppConfig;
use crate::domain::gpu::{GpuAppGroup, GpuPrefRule};
use crate::domain::i18n::{tr, Lang};
use crate::domain::model_profile::ModelProfile;
use crate::domain::types::{
    BiosAttrWithRisk, FullStatusSnapshot, ServiceInfo, ThermalMode, UefiNvramInfo,
};
use crate::ui::render::{rect, HitRect, RenderSurface};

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
    GpuDispatch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuModalTab {
    Discrete,
    Integrated,
    Rules,
}

pub struct ViewSnapshot<'a> {
    pub lang: Lang,
    pub tab: Tab,
    pub tuning_mode: ThermalMode,
    pub auto_edit_ac: bool,
    pub expert_scroll: usize,
    pub expert_loading: bool,
    pub gpu_modal_tab: GpuModalTab,
    pub gpu_apps_scroll: usize,
    pub gpu_apps_loading: bool,
    pub gpu_backup_count: Option<usize>,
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
    pub gpu_apps: &'a [GpuAppGroup],
    pub gpu_rules: &'a [GpuPrefRule],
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
        sf.hits.push(HitRect {
            id: "gpu_kill".into(),
            rect: rect(252.0, 31.0, lw - 16.0, 51.0),
        });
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
        Tab::Main => main_tab::paint_main_tab(sf, v, lw),
        Tab::Tuning => tuning_tab::paint_tuning_tab(sf, v, lw),
        Tab::Auto => auto_tab::paint_auto_tab(sf, v, lw),
        Tab::Extra => extra_tab::paint_extra_tab(sf, v, lw),
        Tab::ExpertBios => extra_tab::paint_expert_tab(sf, v, lw),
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
        match v.modal {
            ModalKind::GpuDispatch => gpu_modal::paint_gpu_dispatch_modal(sf, v, lw, lh),
            _ => modals::paint_confirm_modal(sf, v, lw, lh),
        }
    }
}
