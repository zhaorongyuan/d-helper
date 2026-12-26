use crate::domain::i18n::{thermal_full, tr};
use crate::domain::types::ThermalMode;
use crate::ui::render::{rect, RenderSurface};
use crate::ui::views::ViewSnapshot;

/// Dedicated Visual AC / DC Power Automation Configuration Tab
pub unsafe fn paint_auto_tab(sf: &mut RenderSurface, v: &ViewSnapshot<'_>, lw: f32) {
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
