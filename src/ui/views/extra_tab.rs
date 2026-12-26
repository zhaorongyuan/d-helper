use crate::domain::i18n::tr;
use crate::ui::render::{rect, RenderSurface};
use crate::ui::views::ViewSnapshot;

pub unsafe fn paint_extra_tab(sf: &mut RenderSurface, v: &ViewSnapshot<'_>, lw: f32) {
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

pub unsafe fn paint_expert_tab(sf: &mut RenderSurface, v: &ViewSnapshot<'_>, lw: f32) {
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
