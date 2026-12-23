use crate::domain::types::DisplayInfo;
use std::collections::BTreeSet;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::{
    ChangeDisplaySettingsExW, EnumDisplaySettingsW, CDS_UPDATEREGISTRY, DEVMODEW,
    DISP_CHANGE_SUCCESSFUL, DM_DISPLAYFREQUENCY, ENUM_CURRENT_SETTINGS,
    ENUM_DISPLAY_SETTINGS_MODE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    PostMessageW, HWND_BROADCAST, SC_MONITORPOWER, WM_SYSCOMMAND,
};

pub fn get_display_info() -> Result<DisplayInfo, String> {
    unsafe {
        let mut cur = DEVMODEW {
            dmSize: std::mem::size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        if !EnumDisplaySettingsW(PCWSTR::null(), ENUM_CURRENT_SETTINGS, &mut cur).as_bool() {
            return Err("EnumDisplaySettingsW(CURRENT) failed".into());
        }
        let w = cur.dmPelsWidth;
        let h = cur.dmPelsHeight;
        let hz = cur.dmDisplayFrequency;

        let mut rates = BTreeSet::new();
        rates.insert(hz);
        let mut idx = 0u32;
        loop {
            let mut dm = DEVMODEW {
                dmSize: std::mem::size_of::<DEVMODEW>() as u16,
                ..Default::default()
            };
            if !EnumDisplaySettingsW(
                PCWSTR::null(),
                ENUM_DISPLAY_SETTINGS_MODE(idx),
                &mut dm,
            )
            .as_bool()
            {
                break;
            }
            if dm.dmPelsWidth == w && dm.dmPelsHeight == h && dm.dmBitsPerPel == cur.dmBitsPerPel {
                rates.insert(dm.dmDisplayFrequency);
            }
            idx += 1;
            if idx > 2000 {
                break;
            }
        }
        Ok(DisplayInfo {
            width: w,
            height: h,
            refresh_hz: hz,
            supported_rates: rates.into_iter().collect(),
        })
    }
}

pub fn set_refresh_rate(target_hz: u32) -> Result<u32, String> {
    unsafe {
        let mut cur = DEVMODEW {
            dmSize: std::mem::size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        if !EnumDisplaySettingsW(PCWSTR::null(), ENUM_CURRENT_SETTINGS, &mut cur).as_bool() {
            return Err("EnumDisplaySettingsW(CURRENT) failed".into());
        }
        if cur.dmDisplayFrequency == target_hz {
            return Ok(target_hz);
        }
        let info = get_display_info()?;
        let best = if info.supported_rates.contains(&target_hz) {
            target_hz
        } else {
            *info
                .supported_rates
                .iter()
                .min_by_key(|&&r| (r as i64 - target_hz as i64).abs())
                .ok_or("No supported refresh rate found")?
        };
        cur.dmDisplayFrequency = best;
        cur.dmFields = DM_DISPLAYFREQUENCY;
        let rc = ChangeDisplaySettingsExW(
            PCWSTR::null(),
            Some(&cur),
            None,
            CDS_UPDATEREGISTRY,
            None,
        );
        if rc != DISP_CHANGE_SUCCESSFUL {
            return Err(format!(
                "ChangeDisplaySettingsExW({best}Hz) failed: code={}",
                rc.0
            ));
        }
        Ok(best)
    }
}

pub fn turn_off_display() {
    unsafe {
        let _ = PostMessageW(
            HWND_BROADCAST,
            WM_SYSCOMMAND,
            WPARAM(SC_MONITORPOWER as usize),
            LPARAM(2),
        );
    }
}
