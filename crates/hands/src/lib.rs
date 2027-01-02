//! What Eden can do on this computer. Nothing here asks for permission: that
//! is the caller's job, and the functions say where it is needed.

pub mod apps;
pub mod files;
pub mod folder;
pub mod front;
pub mod machine;
pub mod noca;
pub mod picture;
pub mod selected;
pub mod sound;
pub mod spot;
mod table;
pub mod windows_open;

use anyhow::{bail, Result};
use windows::core::{w, HSTRING};
use windows::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};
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

/// Opens the folder of a file, with the file selected.
pub fn show_in_folder(file: &std::path::Path) -> Result<()> {
    use std::os::windows::process::CommandExt;
    // A name cannot have quotation marks in it.
    let what = format!("/select,\"{}\"", file.display());
    std::process::Command::new("explorer")
        .raw_arg(what)
        .spawn()?;
    Ok(())
}

/// A number that nobody can guess, from 0 up to but not including `limit`.
pub fn random_below(limit: u32) -> Result<u32> {
    let mut bytes = [0u8; 8];
    // SAFETY: fills exactly the given buffer.
    unsafe { BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG).ok()? };
    Ok((u64::from_le_bytes(bytes) % u64::from(limit)) as u32)
}

/// Lower case, with everything but letters and digits turned into spaces.
fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}
