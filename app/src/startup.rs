//! Eden's few entries in the registry, all of them under the current user.

use anyhow::Result;
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_DWORD,
    RRF_RT_REG_SZ,
};

/// The same as in `tauri.conf.json` and the installer.
pub const APP_ID: &str = "app.eden.assistant";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "Eden";

pub fn set_text(key: &str, name: &str, text: &str) -> Result<()> {
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    // SAFETY: `wide` is a zero-terminated string of the given length in bytes.
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(key),
            &HSTRING::from(name),
            REG_SZ.0,
            Some(wide.as_ptr().cast()),
            wide.len() as u32 * 2,
        )
    }
    .ok()?;
    Ok(())
}

/// Does Eden start when the user signs in?
pub fn enabled() -> bool {
    // SAFETY: only asks whether the value exists.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(RUN),
            &HSTRING::from(NAME),
            RRF_RT_REG_SZ,
            None,
            None,
            None,
        )
    }
    .is_ok()
}

/// Has the user chosen a light taskbar?
pub fn light_taskbar() -> bool {
    let mut light = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: the value is written into `light`, which has the given size.
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut light).cast()),
            Some(&mut size),
        )
    };
    read.is_ok() && light == 1
}

pub fn enable(on: bool) -> Result<()> {
    if on {
        let program = std::env::current_exe()?;
        return set_text(RUN, NAME, &format!("\"{}\"", program.display()));
    }
    // SAFETY: only names the value.
    let result =
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(RUN), &HSTRING::from(NAME)) };
    if result != ERROR_FILE_NOT_FOUND {
        result.ok()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Changes the registry of whoever runs it, and puts it back.
    #[test]
    #[ignore = "changes what starts with Windows"]
    fn starting_with_windows_can_be_switched() {
        let before = enabled();
        for on in [true, false, false, true] {
            enable(on).unwrap();
            assert_eq!(enabled(), on);
        }
        enable(before).unwrap();
    }
}
