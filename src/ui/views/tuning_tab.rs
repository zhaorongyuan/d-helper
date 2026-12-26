use crate::domain::config::AppConfig;
use crate::domain::i18n::{thermal_full, thermal_name, tr};
use crate::domain::types::ThermalMode;
use crate::ui::render::{rect, RenderSurface};
use crate::ui::views::ViewSnapshot;

pub unsafe fn paint_tuning_tab(sf: &mut RenderSurface, v: &ViewSnapshot<'_>, lw: f32) {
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
