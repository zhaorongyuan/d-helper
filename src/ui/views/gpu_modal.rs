use crate::domain::gpu::GpuPreference;
use crate::ui::render::{rect, RenderSurface};
use crate::ui::views::{GpuModalTab, ViewSnapshot};

fn truncate_chars(s: &str, max_chars: usize) -> String {
    if s.chars().count() > max_chars {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    } else {
        s.to_string()
    }
}

/// Interactive 3-tab GPU Process & Dispatch Center modal:
/// - dGPU Running (0W-safe: skips scan while D3 sleeping)
/// - iGPU Running (read-only ToolHelp DLL scan, never wakes dGPU!)
/// - Configured Rules (reads HKCU UserGpuPreferences for Win32 + UWP apps, with 1-click exact registry restore)
pub unsafe fn paint_gpu_dispatch_modal(
    sf: &mut RenderSurface,
    v: &ViewSnapshot<'_>,
    lw: f32,
    lh: f32,
) {
    let t = sf.theme;
    let en = v.lang.is_en();

    sf.fill_round_rect(rect(0.0, 0.0, lw, lh), 0.0, t.backdrop);

    let mx = 14.0;
    let mw = lw - 28.0;
    let mh = 434.0;
    let my = (lh - mh) * 0.5;
    let card = rect(mx, my, mx + mw, my + mh);

    let status_accent = if v.status.gpu.is_awake {
        t.accent_turbo
    } else {
        t.accent_eco
    };
    sf.fill_round_rect(card, 10.0, t.card_bg);
    sf.draw_round_border(card, 10.0, status_accent, 1.5);

    // Header
    sf.draw_text(
        &sf.f_title,
        if en { "GPU Dispatch Center" } else { "显卡进程与调度中心" },
        rect(mx + 14.0, my + 11.0, mx + mw - 122.0, my + 34.0),
        t.text_main,
    );
    sf.draw_text(
        &sf.f_small_r,
        &format!("{}: {}", v.caps.dgpu_short_name, v.status.gpu.power_state),
        rect(mx + mw - 146.0, my + 14.0, mx + mw - 14.0, my + 33.0),
        status_accent,
    );

    // 3 Sub-Tabs: dGPU Running | iGPU Running | Configured Rules
    let tab_y = my + 39.0;
    let tw = (mw - 28.0 - 12.0) / 3.0;
    let rules_lbl = if en {
        format!("Rules ({})", v.gpu_rules.len())
    } else {
        format!("已配置 ({})", v.gpu_rules.len())
    };
    sf.draw_rbutton(
        "gpu_tab_dgpu",
        if en { "dGPU Active" } else { "独显运行" },
        rect(mx + 14.0, tab_y, mx + 14.0 + tw, tab_y + 26.0),
        v.gpu_modal_tab == GpuModalTab::Discrete,
        t.accent_turbo,
        v.hover_id,
        v.pressed_id,
    );
    sf.draw_rbutton(
        "gpu_tab_igpu",
        if en { "iGPU Active" } else { "核显运行" },
        rect(mx + 20.0 + tw, tab_y, mx + 20.0 + tw * 2.0, tab_y + 26.0),
        v.gpu_modal_tab == GpuModalTab::Integrated,
        t.accent_eco,
        v.hover_id,
        v.pressed_id,
    );
    sf.draw_rbutton(
        "gpu_tab_rules",
        &rules_lbl,
        rect(mx + 26.0 + tw * 2.0, tab_y, mx + mw - 14.0, tab_y + 26.0),
        v.gpu_modal_tab == GpuModalTab::Rules,
        t.accent_std,
        v.hover_id,
        v.pressed_id,
    );

    // Hint bar
    let hint = match v.gpu_modal_tab {
        GpuModalTab::Rules => {
            if en {
                "Click preference to cycle Auto/iGPU/dGPU; original registry is backed up & restorable."
            } else {
                "管理 Windows 显示卡偏好，改前自动备份原注册表，随时可一键无损还原。"
            }
        }
        _ => {
            if en {
                "Click Auto/iGPU/dGPU to switch preference (applies on app restart; registry backed up)."
            } else {
                "点击偏好按钮在 自动↔核显↔独显 间切换（重启软件生效，改前自动备份原注册表）。"
            }
        }
    };
    sf.draw_text(
        &sf.f_small,
        hint,
        rect(mx + 14.0, my + 70.0, mx + mw - 14.0, my + 98.0),
        t.text_muted,
    );

    let list_top = my + 102.0;
    let max_visible = 6usize;

    let total_items = match v.gpu_modal_tab {
        GpuModalTab::Rules => v.gpu_rules.len(),
        _ => v.gpu_apps.len(),
    };

    if v.gpu_apps_loading {
        sf.draw_text(
            &sf.f_body,
            if en { "Scanning GPU processes & preferences..." } else { "正在扫描显卡进程与偏好规则..." },
            rect(mx + 14.0, list_top + 80.0, mx + mw - 14.0, list_top + 114.0),
            t.accent_std,
        );
    } else if v.gpu_modal_tab == GpuModalTab::Rules {
        if v.gpu_rules.is_empty() {
            sf.draw_text(
                &sf.f_body_l,
                if en {
                    "No per-app Windows GPU preferences configured yet.\nSwitch to dGPU/iGPU tab to assign apps."
                } else {
                    "当前未配置任何软件的 Windows 显示卡偏好。\n可切到「独显运行」或「核显运行」一键设置。"
                },
                rect(mx + 18.0, list_top + 72.0, mx + mw - 18.0, list_top + 150.0),
                t.text_muted,
            );
        } else {
            for (row, rule) in v
                .gpu_rules
                .iter()
                .skip(v.gpu_apps_scroll)
                .take(max_visible)
                .enumerate()
            {
                let idx = v.gpu_apps_scroll + row;
                let ry = list_top + row as f32 * 36.0;
                let row_rc = rect(mx + 12.0, ry, mx + mw - 12.0, ry + 32.0);
                sf.fill_round_rect(row_rc, 6.0, t.btn_bg);
                sf.draw_round_border(row_rc, 6.0, t.card_border, 1.0);

                let tag = if rule.is_uwp { " [UWP]" } else { "" };
                let label = format!("{}{}", truncate_chars(&rule.display_name, 22), tag);
                sf.draw_text(
                    &sf.f_small,
                    &label,
                    rect(mx + 20.0, ry + 7.0, mx + mw - 146.0, ry + 26.0),
                    t.text_main,
                );

                let (pref_col, pref_active) = match rule.preference {
                    GpuPreference::PowerSaving => (t.accent_eco, true),
                    GpuPreference::HighPerformance => (t.accent_turbo, true),
                    GpuPreference::Auto => (t.accent_std, false),
                };
                let pref_txt = if en {
                    format!("Set: {}", rule.preference.label(true))
                } else {
                    format!("偏好:{}", rule.preference.label(false))
                };
                sf.draw_rbutton(
                    &format!("gpu_rule_pref_{idx}"),
                    &pref_txt,
                    rect(mx + mw - 140.0, ry + 4.0, mx + mw - 66.0, ry + 28.0),
                    pref_active,
                    pref_col,
                    v.hover_id,
                    v.pressed_id,
                );
                sf.draw_rbutton(
                    &format!("gpu_rule_del_{idx}"),
                    if en { "Reset" } else { "清除" },
                    rect(mx + mw - 60.0, ry + 4.0, mx + mw - 16.0, ry + 28.0),
                    false,
                    t.accent_custom,
                    v.hover_id,
                    v.pressed_id,
                );
            }
        }
    } else if v.gpu_apps.is_empty() {
        let empty_msg = match v.gpu_modal_tab {
            GpuModalTab::Discrete if !v.status.gpu.enabled => {
                if en { "Discrete GPU device is currently disabled." } else { "独立显卡设备当前处于禁用状态。" }
            }
            GpuModalTab::Discrete if !v.status.gpu.is_awake => {
                if en {
                    "No active dGPU apps — RTX GPU is sleeping in D3 (0W).\nSwitch to 'iGPU Active' tab to inspect iGPU apps without waking dGPU."
                } else {
                    "当前无程序占用独显，独立显卡已深度休眠于 D3 (0W)。\n可点上方「核显运行」查看核显程序（全程不会唤醒独显）。"
                }
            }
            GpuModalTab::Discrete => {
                if en {
                    "No user-level dGPU apps detected.\nBrief driver/system wake-up returns to D3 (0W) in ~5-10s."
                } else {
                    "未检测到用户级独显进程。\n可能为驱动短暂唤醒，约 5~10 秒后自动回到 D3 (0W)。"
                }
            }
            _ => {
                if en {
                    "No user-level iGPU apps detected (Windows system shell processes are filtered)."
                } else {
                    "当前未检测到运行中的用户级核显应用（已自动过滤系统桌面外壳进程）。"
                }
            }
        };
        sf.draw_text(
            &sf.f_body_l,
            empty_msg,
            rect(mx + 18.0, list_top + 68.0, mx + mw - 18.0, list_top + 158.0),
            if v.gpu_modal_tab == GpuModalTab::Discrete && !v.status.gpu.is_awake {
                t.accent_eco
            } else {
                t.text_muted
            },
        );
    } else {
        for (row, app) in v
            .gpu_apps
            .iter()
            .skip(v.gpu_apps_scroll)
            .take(max_visible)
            .enumerate()
        {
            let idx = v.gpu_apps_scroll + row;
            let ry = list_top + row as f32 * 36.0;
            let row_rc = rect(mx + 12.0, ry, mx + mw - 12.0, ry + 32.0);
            sf.fill_round_rect(row_rc, 6.0, t.btn_bg);
            sf.draw_round_border(row_rc, 6.0, t.card_border, 1.0);

            let count_suffix = if app.pids.len() > 1 {
                format!(" (×{})", app.pids.len())
            } else {
                format!(" ({})", app.pids.first().copied().unwrap_or(0))
            };
            let label = format!("{}{}", truncate_chars(&app.name, 19), count_suffix);
            sf.draw_text(
                &sf.f_small,
                &label,
                rect(mx + 20.0, ry + 7.0, mx + mw - 146.0, ry + 26.0),
                t.text_main,
            );

            let (pref_col, pref_active, pref_txt) = if app.exe_path.is_empty() {
                (t.text_muted, false, if en { "N/A".into() } else { "无路径".into() })
            } else {
                let col = match app.preference {
                    GpuPreference::PowerSaving => t.accent_eco,
                    GpuPreference::HighPerformance => t.accent_turbo,
                    GpuPreference::Auto => t.accent_std,
                };
                let active = app.preference != GpuPreference::Auto;
                let txt = if en {
                    format!("→ {}", app.preference.label(true))
                } else {
                    format!("偏好:{}", app.preference.label(false))
                };
                (col, active, txt)
            };
            sf.draw_rbutton(
                &format!("gpu_app_pref_{idx}"),
                &pref_txt,
                rect(mx + mw - 140.0, ry + 4.0, mx + mw - 66.0, ry + 28.0),
                pref_active,
                pref_col,
                v.hover_id,
                v.pressed_id,
            );

            sf.draw_danger_btn(
                &format!("gpu_app_kill_{idx}"),
                if en { "Stop" } else { "结束" },
                rect(mx + mw - 60.0, ry + 4.0, mx + mw - 16.0, ry + 28.0),
                v.hover_id,
                v.pressed_id,
            );
        }
    }

    // Pagination strip (when > 6 rows)
    if !v.gpu_apps_loading && total_items > max_visible {
        let py = list_top + max_visible as f32 * 36.0 + 4.0;
        let from = v.gpu_apps_scroll + 1;
        let to = (v.gpu_apps_scroll + max_visible).min(total_items);
        sf.draw_text(
            &sf.f_small,
            &format!("{from}-{to} / {total_items}"),
            rect(mx + 14.0, py + 2.0, mx + 124.0, py + 22.0),
            t.text_muted,
        );
        sf.draw_rbutton(
            "gpu_apps_prev",
            if en { "▲ Prev" } else { "▲ 上页" },
            rect(mx + mw - 146.0, py, mx + mw - 82.0, py + 22.0),
            false,
            t.accent_std,
            v.hover_id,
            v.pressed_id,
        );
        sf.draw_rbutton(
            "gpu_apps_next",
            if en { "▼ Next" } else { "▼ 下页" },
            rect(mx + mw - 76.0, py, mx + mw - 12.0, py + 22.0),
            false,
            t.accent_std,
            v.hover_id,
            v.pressed_id,
        );
    }

    // Bottom Action Bar: Close | Refresh | Context Primary Action
    let by = my + mh - 44.0;
    sf.draw_rbutton(
        "modal_cancel",
        if en { "Close" } else { "关闭" },
        rect(mx + 14.0, by, mx + 92.0, by + 31.0),
        false,
        t.accent_std,
        v.hover_id,
        v.pressed_id,
    );
    sf.draw_rbutton(
        "gpu_modal_refresh",
        if en { "Refresh" } else { "刷新" },
        rect(mx + 98.0, by, mx + 174.0, by + 31.0),
        false,
        t.accent_std,
        v.hover_id,
        v.pressed_id,
    );

    if v.gpu_modal_tab == GpuModalTab::Discrete {
        let kill_all_lbl = if en {
            format!("Stop All dGPU ({})", v.gpu_apps.len())
        } else {
            format!("全部结束独显 ({})", v.gpu_apps.len())
        };
        if v.gpu_apps.is_empty() {
            sf.draw_rbutton(
                "gpu_modal_kill_all",
                &kill_all_lbl,
                rect(mx + 182.0, by, mx + mw - 14.0, by + 31.0),
                false,
                t.text_muted,
                v.hover_id,
                v.pressed_id,
            );
        } else {
            sf.draw_danger_btn(
                "gpu_modal_kill_all",
                &kill_all_lbl,
                rect(mx + 182.0, by, mx + mw - 14.0, by + 31.0),
                v.hover_id,
                v.pressed_id,
            );
        }
    } else {
        let has_bak = v.gpu_backup_count.is_some();
        let rest_lbl = match (en, v.gpu_backup_count) {
            (true, Some(n)) => format!("Restore Registry ({n})"),
            (true, None) => "Restore Registry (None)".into(),
            (false, Some(n)) => format!("还原原始注册表 ({n}项)"),
            (false, None) => "还原注册表 (未改过)".into(),
        };
        sf.draw_rbutton(
            "gpu_modal_restore_reg",
            &rest_lbl,
            rect(mx + 182.0, by, mx + mw - 14.0, by + 31.0),
            has_bak,
            if has_bak { t.accent_custom } else { t.text_muted },
            v.hover_id,
            v.pressed_id,
        );
    }
}
