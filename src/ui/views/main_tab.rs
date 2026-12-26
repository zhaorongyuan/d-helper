use crate::domain::i18n::{thermal_name, tr};
use crate::domain::types::ThermalMode;
use crate::ui::render::{rect, RenderSurface};
use crate::ui::views::ViewSnapshot;

pub unsafe fn paint_main_tab(sf: &mut RenderSurface, v: &ViewSnapshot<'_>, lw: f32) {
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

    // 2. Discrete GPU Card — AUTOMATICALLY HIDDEN on iGPU-only laptops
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
            if v.status.gpu.is_awake { t.accent_turbo } else { t.accent_std },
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

    // 5. Keyboard Backlight & Dynamic Motion Sensor Toggle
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
