use crate::domain::baseline::HardwareBaseline;
use crate::domain::gpu::{
    GpuAppGroup, GpuPrefRule, GpuPreference, GpuPrefsBackup, GpuProcessScope,
};
use crate::domain::types::GpuStatus;
use crate::hal::{gpu_dispatch, pnp};
use crate::service::controller::HardwareController;
use std::collections::BTreeMap;

/// Cohesive GPU power-state & Windows DirectX GPU preference dispatch service.
/// Guarantees automatic pre-modification snapshot of `HKCU\Software\Microsoft\DirectX\UserGpuPreferences`
/// and lossless 1-click restoration anytime.
impl HardwareController {
    pub fn get_gpu_status(&self) -> GpuStatus {
        pnp::get_discrete_gpu_status()
    }

    pub fn set_gpu_eco(&self, eco: bool, persist_pref: bool) -> Result<GpuStatus, String> {
        let st = pnp::set_gpu_eco_mode(eco)?;
        if persist_pref {
            self.update_config(|c| {
                c.ui.gpu_mode_pref = if eco { "eco" } else { "standard" }.into();
            });
        }
        Ok(st)
    }

    /// True Dell Optimus 0W power-saving mode (CLI / DC automation):
    /// Ensures dGPU driver stays loaded (so nvlddmkm puts hardware into D3cold 0W) and stops dGPU apps.
    pub fn enter_gpu_d3_sleep(&self, persist_pref: bool) -> Result<(GpuStatus, usize), String> {
        let cur = pnp::get_discrete_gpu_status();
        if cur.present && !cur.enabled {
            let _ = pnp::set_gpu_eco_mode(false)?;
        }
        let killed = gpu_dispatch::kill_all_dgpu_apps();
        if persist_pref {
            self.update_config(|c| {
                c.ui.gpu_mode_pref = "d3_sleep".into();
            });
        }
        Ok((pnp::get_discrete_gpu_status(), killed.len()))
    }

    /// Safe interactive D3 Sleep prep for GUI:
    /// Ensures dGPU is enabled, saves preference, and returns any active dGPU apps WITHOUT blindly killing them.
    pub fn prepare_gpu_d3_sleep(
        &self,
        persist_pref: bool,
    ) -> Result<(GpuStatus, Vec<GpuAppGroup>), String> {
        let cur = pnp::get_discrete_gpu_status();
        if cur.present && !cur.enabled {
            let _ = pnp::set_gpu_eco_mode(false)?;
        }
        if persist_pref {
            self.update_config(|c| {
                c.ui.gpu_mode_pref = "d3_sleep".into();
            });
        }
        let st = pnp::get_discrete_gpu_status();
        let apps = gpu_dispatch::scan_gpu_app_groups(GpuProcessScope::Discrete);
        Ok((st, apps))
    }

    pub fn enable_gpu_auto_optimized(&self) {
        self.update_config(|c| {
            c.ui.gpu_mode_pref = "optimized".into();
            c.dc_auto.set_gpu_mode = true;
            c.dc_auto.gpu_mode = "d3_sleep".into();
            c.ac_auto.set_gpu_mode = true;
            c.ac_auto.gpu_mode = "standard".into();
        });
    }

    pub fn scan_gpu_apps(&self, scope: GpuProcessScope) -> Vec<GpuAppGroup> {
        gpu_dispatch::scan_gpu_app_groups(scope)
    }

    pub fn list_gpu_pref_rules(&self) -> Vec<GpuPrefRule> {
        gpu_dispatch::list_configured_gpu_prefs()
    }

    pub fn kill_gpu_apps(&self) -> Vec<GpuAppGroup> {
        gpu_dispatch::kill_all_dgpu_apps()
    }

    pub fn kill_gpu_app_group(&self, pids: &[u32]) -> Vec<u32> {
        gpu_dispatch::kill_pids(pids)
    }

    pub fn kill_gpu_app_by_pid(&self, pid: u32) -> Result<(), String> {
        gpu_dispatch::kill_single_pid(pid)
    }

    /// Captures a one-time pre-modification snapshot of `UserGpuPreferences` before D-Helper ever
    /// writes a single entry (never overwrites an existing backup!).
    pub fn ensure_gpu_prefs_backed_up(&self) -> Result<(), String> {
        if GpuPrefsBackup::exists() {
            return Ok(());
        }
        let entries = gpu_dispatch::read_all_user_gpu_prefs_raw();
        GpuPrefsBackup::new_now(entries).save()
    }

    pub fn load_gpu_prefs_backup_entries(&self) -> Option<BTreeMap<String, String>> {
        if let Some(b) = GpuPrefsBackup::load() {
            return Some(b.entries);
        }
        HardwareBaseline::load().and_then(|b| b.gpu_prefs_backup)
    }

    pub fn gpu_prefs_backup_count(&self) -> Option<usize> {
        self.load_gpu_prefs_backup_entries().map(|m| m.len())
    }

    /// Safely updates an application's Windows Graphics preference (`Auto` / `iGPU` / `dGPU`)
    /// after guaranteeing the pre-modification registry backup is saved on disk.
    pub fn set_app_gpu_preference(&self, target: &str, pref: GpuPreference) -> Result<(), String> {
        self.ensure_gpu_prefs_backed_up()?;
        gpu_dispatch::set_user_gpu_preference(target, pref)
    }

    /// Restores `HKCU\Software\Microsoft\DirectX\UserGpuPreferences` byte-for-byte back to the
    /// pre-modification snapshot (removes entries added by D-Helper and restores modified entries).
    pub fn restore_gpu_prefs_registry(&self) -> Result<(usize, usize), String> {
        let snap = self.load_gpu_prefs_backup_entries().ok_or_else(|| -> String {
            if self.current_lang().is_en() {
                "No UserGpuPreferences registry backup found (nothing modified by D-Helper yet)".into()
            } else {
                "未找到显卡注册表原始备份（D-Helper 尚未修改过任何显卡偏好）".into()
            }
        })?;
        gpu_dispatch::restore_user_gpu_prefs_exact(&snap)
    }
}
