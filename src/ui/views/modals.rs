use crate::domain::i18n::tr;
use crate::ui::render::{rect, RenderSurface};
use crate::ui::views::{ModalKind, ViewSnapshot};

pub unsafe fn paint_confirm_modal(sf: &mut RenderSurface, v: &ViewSnapshot<'_>, lw: f32, lh: f32) {
    let t = sf.theme;
    let l = v.lang;
    let en = l.is_en();

    sf.fill_round_rect(rect(0.0, 0.0, lw, lh), 0.0, t.backdrop);

    let mx = 24.0;
    let mw = lw - 48.0;
    let mh = 282.0;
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
Your current BIOS / hardware settings, GPU registry & baseline are NOT altered.".to_string()
            } else {
                "此操作仅将本软件的 config.json 恢复为出厂默认值：\n\
• 主题（跟随系统）与语言（自动）\n\
• 4 档散热子参数与 CPU 调校滑块\n\
• 插电 / 拔电自动联动规则、OSD / API 开关\n\n\
不会改动当前的 BIOS、显卡注册表或原始基线快照。".to_string()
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
                        "Restores hardware, OS & GPU registry back to the snapshot captured before edits:\n\
{base_desc}\n\n\
Also resets DC CPU to factory P0, restores UserGpuPreferences registry, restores safe BIOS switches, resets config.json, and removes autostart."
                    )
                } else {
                    format!(
                        "卸载前推荐执行：将硬件、系统与显卡注册表还原到修改前状态：\n\
{base_desc}\n\n\
同时将拔电 CPU 恢复为 P0、还原 UserGpuPreferences 显卡注册表、还原安全 BIOS 开关、重置配置并移除开机自启。"
                    )
                },
                "modal_restore_base_confirm",
                if en { "Restore Original State" } else { "确认一键全部还原" },
                true,
            )
        }
        ModalKind::None | ModalKind::GpuDispatch => return,
    };

    sf.fill_round_rect(card, 10.0, t.card_bg);
    sf.draw_round_border(card, 10.0, border_col, 2.0);
    sf.draw_text(&sf.f_title, title, rect(mx + 16.0, my + 14.0, mx + mw - 16.0, my + 40.0), border_col);
    sf.draw_text(&sf.f_body_l, &body, rect(mx + 16.0, my + 46.0, mx + mw - 16.0, my + 220.0), t.text_main);

    let bw = (mw - 42.0) * 0.5;
    sf.draw_rbutton(
        "modal_cancel",
        tr(l, "modal_cancel"),
        rect(mx + 16.0, my + 230.0, mx + 16.0 + bw, my + 264.0),
        true,
        t.accent_std,
        v.hover_id,
        v.pressed_id,
    );
    if is_danger {
        sf.draw_danger_btn(
            confirm_id,
            confirm_lbl,
            rect(mx + 26.0 + bw, my + 230.0, mx + mw - 16.0, my + 264.0),
            v.hover_id,
            v.pressed_id,
        );
    } else {
        sf.draw_rbutton(
            confirm_id,
            confirm_lbl,
            rect(mx + 26.0 + bw, my + 230.0, mx + mw - 16.0, my + 264.0),
            true,
            border_col,
            v.hover_id,
            v.pressed_id,
        );
    }
}
