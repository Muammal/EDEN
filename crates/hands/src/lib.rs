//! What Eden can do on this computer. Nothing here asks for permission: that
//! is the caller's job, and the functions say where it is needed.

pub mod apps;
pub mod files;
pub mod noca;
pub mod sound;
pub mod windows_open;

use anyhow::{bail, Result};
use windows::core::{w, HSTRING};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// Windows components need this once on every thread that uses them.
struct Com(bool);

impl Com {
    fn start() -> Self {
        // SAFETY: balanced by the call in `drop`, on the same thread.
        Self(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: only reached if the matching call succeeded.
            unsafe { CoUninitialize() }
        }
    }
}

/// Opens something the way a double click would.
pub fn open(target: &str) -> Result<()> {
    let _com = Com::start();
    // SAFETY: both strings outlive the call.
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(target),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    // Windows reports success as any number above 32.
    if result.0 as usize <= 32 {
        bail!("Windows could not open it");
    }
    Ok(())
}

/// Lower case, with everything but letters and digits turned into spaces.
fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}
