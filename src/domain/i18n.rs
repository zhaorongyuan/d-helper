use crate::domain::types::ThermalMode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Zh,
    En,
}

impl Lang {
    pub fn resolve(pref: &str) -> Self {
        match pref.trim().to_ascii_lowercase().as_str() {
            "en" | "english" => Self::En,
            "zh" | "zh-cn" | "chinese" => Self::Zh,
            _ => detect_system_lang(),
        }
    }

    pub fn is_en(self) -> bool {
        self == Self::En
    }
}

#[cfg(windows)]
fn detect_system_lang() -> Lang {
    extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    // Primary language ID 0x04 = LANG_CHINESE
    let lang_id = unsafe { GetUserDefaultUILanguage() };
    if (lang_id & 0x03FF) == 0x04 {
        Lang::Zh
    } else {
        Lang::En
    }
}

#[cfg(not(windows))]
fn detect_system_lang() -> Lang {
    Lang::En
}

pub fn thermal_name(lang: Lang, m: ThermalMode) -> &'static str {
    match (lang, m) {
        (Lang::Zh, ThermalMode::Quiet) => "静音",
        (Lang::Zh, ThermalMode::Cool) => "冷却",
        (Lang::Zh, ThermalMode::Optimized) => "优化",
        (Lang::Zh, ThermalMode::Ultra) => "极速",
        (Lang::En, ThermalMode::Quiet) => "Quiet",
        (Lang::En, ThermalMode::Cool) => "Cool",
        (Lang::En, ThermalMode::Optimized) => "Optimized",
        (Lang::En, ThermalMode::Ultra) => "Ultra",
    }
}

pub fn thermal_full(lang: Lang, m: ThermalMode) -> &'static str {
    match (lang, m) {
        (Lang::Zh, ThermalMode::Quiet) => "静音 (Quiet)",
        (Lang::Zh, ThermalMode::Cool) => "冷却 (Cool)",
        (Lang::Zh, ThermalMode::Optimized) => "优化 (平衡)",
        (Lang::Zh, ThermalMode::Ultra) => "极速 (超高性能)",
        (Lang::En, ThermalMode::Quiet) => "Quiet",
        (Lang::En, ThermalMode::Cool) => "Cool",
        (Lang::En, ThermalMode::Optimized) => "Optimized",
        (Lang::En, ThermalMode::Ultra) => "Ultra Performance",
    }
}

/// Concise bilingual UI dictionary
pub fn tr(lang: Lang, key: &'static str) -> &'static str {
    match (lang, key) {
        // Tabs
        (Lang::Zh, "tab_main") => "主控",
        (Lang::En, "tab_main") => "Home",
        (Lang::Zh, "tab_tuning") => "调校",
        (Lang::En, "tab_tuning") => "Tuning",
        (Lang::Zh, "tab_auto") => "电源自动",
        (Lang::En, "tab_auto") => "Auto",
        (Lang::Zh, "tab_extra") => "设置",
        (Lang::En, "tab_extra") => "Settings",

        // Header & Footer
        (Lang::Zh, "ac_steady") => "AC 稳态",
        (Lang::En, "ac_steady") => "AC",
        (Lang::Zh, "health") => "健康",
        (Lang::En, "health") => "Health",
        (Lang::Zh, "batt_na") => "电池 N/A",
        (Lang::En, "batt_na") => "Battery N/A",
        (Lang::Zh, "autostart_on") => "☑ 开机自启(免UAC)",
        (Lang::En, "autostart_on") => "☑ Run on Startup",
        (Lang::Zh, "autostart_off") => "☐ 开机自启(免UAC)",
        (Lang::En, "autostart_off") => "☐ Run on Startup",
        (Lang::Zh, "screen_off") => "一键熄屏",
        (Lang::En, "screen_off") => "Screen Off",
        (Lang::Zh, "quit") => "退出",
        (Lang::En, "quit") => "Quit",

        // Main tab
        (Lang::Zh, "sec_thermal") => "散热与性能模式",
        (Lang::En, "sec_thermal") => "Thermal & Performance",
        (Lang::Zh, "win_overlay") => "Win 电源",
        (Lang::En, "win_overlay") => "Win Power",
        (Lang::Zh, "sec_gpu") => "独立显卡模式",
        (Lang::En, "sec_gpu") => "Discrete GPU Mode",
        (Lang::Zh, "gpu_kill") => "释放独显进程",
        (Lang::En, "gpu_kill") => "Stop GPU Apps",
        (Lang::Zh, "gpu_d3") => "D3 休眠 (0W)",
        (Lang::En, "gpu_d3") => "D3 Sleep (0W)",
        (Lang::Zh, "gpu_eco") => "Eco 纯核显",
        (Lang::En, "gpu_eco") => "Eco (iGPU)",
        (Lang::Zh, "gpu_std") => "Standard 混合",
        (Lang::En, "gpu_std") => "Standard",
        (Lang::Zh, "gpu_opt") => "自动优化",
        (Lang::En, "gpu_opt") => "Optimized",
        (Lang::Zh, "sec_screen") => "笔记本屏幕",
        (Lang::En, "sec_screen") => "Laptop Screen",
        (Lang::Zh, "auto_switch") => "自动切换",
        (Lang::En, "auto_switch") => "Auto",
        (Lang::Zh, "brightness") => "亮度",
        (Lang::En, "brightness") => "Bright",
        (Lang::Zh, "sec_battery") => "电池充电限制",
        (Lang::En, "sec_battery") => "Battery Charge Limit",
        (Lang::Zh, "cur_policy") => "策略",
        (Lang::En, "cur_policy") => "Mode",
        (Lang::Zh, "chg_custom") => "自定义护电",
        (Lang::En, "chg_custom") => "Custom",
        (Lang::Zh, "chg_full") => "临时满充100%",
        (Lang::En, "chg_full") => "100% Once",
        (Lang::Zh, "chg_express") => "Express快充",
        (Lang::En, "chg_express") => "Express",
        (Lang::Zh, "start_pct") => "开始",
        (Lang::En, "start_pct") => "Start",
        (Lang::Zh, "stop_pct") => "停止",
        (Lang::En, "stop_pct") => "Stop",
        (Lang::Zh, "sec_kbd_sensor") => "键盘背光 & 防晃动降频",
        (Lang::En, "sec_kbd_sensor") => "Keyboard Backlight & Anti-Lap",
        (Lang::Zh, "sec_kbd_only") => "键盘背光",
        (Lang::En, "sec_kbd_only") => "Keyboard Backlight",
        (Lang::Zh, "kbd_off") => "关",
        (Lang::En, "kbd_off") => "Off",
        (Lang::Zh, "kbd_dim") => "暗",
        (Lang::En, "kbd_dim") => "Dim",
        (Lang::Zh, "kbd_bright") => "亮",
        (Lang::En, "kbd_bright") => "High",
        (Lang::Zh, "sensor_safe") => "🛡️ 防晃动降频: 已开启",
        (Lang::En, "sensor_safe") => "🛡️ Anti-Throttle: ON",
        (Lang::Zh, "sensor_warn") => "⚠️ 重力传感器: 启用中",
        (Lang::En, "sensor_warn") => "⚠️ Motion Sensor: ON",

        // Tuning tab
        (Lang::Zh, "tune_pick") => "选择要自定义的散热档位",
        (Lang::En, "tune_pick") => "Select Thermal Profile to Customize",
        (Lang::Zh, "tune_sub") => "独立子参数 (写入 config.json)",
        (Lang::En, "tune_sub") => "Profile Sub-Parameters (saved to config.json)",
        (Lang::Zh, "tune_cpu_on") => "☑ 应用 CPU 调校",
        (Lang::En, "tune_cpu_on") => "☑ Apply CPU Tuning",
        (Lang::Zh, "tune_cpu_off") => "☐ 应用 CPU 调校",
        (Lang::En, "tune_cpu_off") => "☐ Apply CPU Tuning",
        (Lang::Zh, "tune_apply_now") => "立即应用此档位全部参数",
        (Lang::En, "tune_apply_now") => "Apply Profile Now",
        (Lang::Zh, "tune_presets") => "拔电 CPU 预设一键套用",
        (Lang::En, "tune_presets") => "Quick Battery CPU Presets (DC)",
        (Lang::Zh, "tune_p4") => "应用 P4 甜点档 (DC)",
        (Lang::En, "tune_p4") => "Apply P4 Sweetspot",
        (Lang::Zh, "tune_p0") => "恢复 P0 出厂档 (DC)",
        (Lang::En, "tune_p0") => "Restore P0 Factory",

        // Power Automation tab
        (Lang::Zh, "auto_dc_tab") => "🔋 拔电时 (DC 省电规则)",
        (Lang::En, "auto_dc_tab") => "🔋 On Battery (DC Rules)",
        (Lang::Zh, "auto_ac_tab") => "🔌 插电时 (AC 性能规则)",
        (Lang::En, "auto_ac_tab") => "🔌 Plugged In (AC Rules)",
        (Lang::Zh, "auto_en_dc") => "☑ 启用拔电自动联动",
        (Lang::En, "auto_en_dc") => "☑ Enable Battery Automation",
        (Lang::Zh, "auto_dis_dc") => "☐ 启用拔电自动联动",
        (Lang::En, "auto_dis_dc") => "☐ Enable Battery Automation",
        (Lang::Zh, "auto_en_ac") => "☑ 启用插电自动联动",
        (Lang::En, "auto_en_ac") => "☑ Enable Plugged-In Automation",
        (Lang::Zh, "auto_dis_ac") => "☐ 启用插电自动联动",
        (Lang::En, "auto_dis_ac") => "☐ Enable Plugged-In Automation",
        (Lang::Zh, "auto_desc_dc") => "拔掉电源适配器时，自动按下方选择项调整硬件（选“保持不变”则不改动）",
        (Lang::En, "auto_desc_dc") => "Automatically applied when unplugging AC (items set to Unchanged are untouched)",
        (Lang::Zh, "auto_desc_ac") => "接通电源适配器时，自动按下方选择项恢复性能（选“保持不变”则不改动）",
        (Lang::En, "auto_desc_ac") => "Automatically applied when plugging in AC (items set to Unchanged are untouched)",
        (Lang::Zh, "auto_keep") => "保持不变",
        (Lang::En, "auto_keep") => "Unchanged",
        (Lang::Zh, "auto_apply_test") => "立即试运行当前规则",
        (Lang::En, "auto_apply_test") => "Test & Apply Preset Now",

        // Extra / Settings tab
        (Lang::Zh, "sec_appearance") => "外观主题 / 语言 / 快捷功能",
        (Lang::En, "sec_appearance") => "Theme / Language / Features",
        (Lang::Zh, "sec_bios_safe") => "BIOS 常用电源与硬件隐私开关 (安全项)",
        (Lang::En, "sec_bios_safe") => "Safe BIOS Power & Hardware Privacy",
        (Lang::Zh, "sec_services") => "后台服务巡检 (点击启停)",
        (Lang::En, "sec_services") => "Background Services (Click to Toggle)",
        (Lang::Zh, "sec_safety") => "配置重置 & 卸载前一键还原",
        (Lang::En, "sec_safety") => "Reset Config & Pre-Uninstall Baseline Restore",
        (Lang::Zh, "btn_reset_cfg") => "恢复软件默认配置",
        (Lang::En, "btn_reset_cfg") => "Reset App Config",
        (Lang::Zh, "btn_restore_base") => "一键还原初始状态",
        (Lang::En, "btn_restore_base") => "Restore Original State",
        (Lang::Zh, "btn_expert_bios") => "⚠️ 高级 BIOS 管理（隐藏危险项 · 二次确认）",
        (Lang::En, "btn_expert_bios") => "⚠️ Expert BIOS Admin (Danger · Confirm)",
        (Lang::Zh, "modal_cancel") => "取消返回",
        (Lang::En, "modal_cancel") => "Cancel",
        (Lang::Zh, "back") => "返回",
        (Lang::En, "back") => "Back",
        (Lang::Zh, "prev_page") => "▲ 上一页",
        (Lang::En, "prev_page") => "▲ Prev",
        (Lang::Zh, "next_page") => "▼ 下一页",
        (Lang::En, "next_page") => "▼ Next",

        _ => key,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn i18n_resolves_zh_and_en() {
        assert_eq!(Lang::resolve("zh"), Lang::Zh);
        assert_eq!(Lang::resolve("en"), Lang::En);
        assert_eq!(tr(Lang::Zh, "tab_auto"), "电源自动");
        assert_eq!(tr(Lang::En, "tab_auto"), "Auto");
        assert_eq!(thermal_name(Lang::En, ThermalMode::Ultra), "Ultra");
    }
}
