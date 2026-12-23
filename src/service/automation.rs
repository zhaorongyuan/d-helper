use crate::service::controller::HardwareController;

pub struct PowerTransitionOutcome {
    pub osd_message: String,
    pub osd_accent: (f32, f32, f32),
}

/// Pure service-layer AC/DC automation engine — completely decoupled from GUI.
pub struct AutomationEngine {
    ctrl: HardwareController,
    last_power_online: bool,
}

impl AutomationEngine {
    pub fn new(ctrl: HardwareController, initial_power_online: bool) -> Self {
        Self {
            ctrl,
            last_power_online: initial_power_online,
        }
    }

    /// Evaluates current AC/DC power state and applies configured rules if a transition occurred.
    pub fn on_power_status_changed(&mut self) -> Option<PowerTransitionOutcome> {
        let on_ac = self.ctrl.is_power_online(self.last_power_online);
        if on_ac == self.last_power_online {
            return None;
        }
        self.last_power_online = on_ac;

        if !self.ctrl.apply_power_auto_preset(on_ac, false) {
            return None;
        }

        let is_en = self.ctrl.current_lang().is_en();
        Some(PowerTransitionOutcome {
            osd_message: if on_ac {
                if is_en {
                    "🔌 Plugged In · Applied AC Preset".into()
                } else {
                    "🔌 已插电 · 应用 AC 性能预设".into()
                }
            } else if is_en {
                "🔋 On Battery · Applied DC Power-Save Preset".into()
            } else {
                "🔋 已拔电 · 应用 DC 省电预设".into()
            },
            osd_accent: if on_ac {
                (0.024, 0.706, 0.541)
            } else {
                (1.0, 0.502, 0.0)
            },
        })
    }
}
