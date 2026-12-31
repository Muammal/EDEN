//! API keys. They are typed into Eden's own window and kept in the Windows
//! Credential Manager, never in a file or the log.

use crate::services::{self, service};
use base64::Engine;
use tauri::AppHandle;
use windows::core::{HSTRING, PWSTR};
use windows::Win32::Foundation::ERROR_NOT_FOUND;
use windows::Win32::Security::Credentials::{
    CredDeleteW, CredEnumerateW, CredFree, CredReadW, CredWriteW, CREDENTIALW,
    CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
};

fn target(id: &str) -> HSTRING {
    // With another data folder, for trying things out, Eden is another Eden.
    match std::env::var_os("EDEN_DATA") {
        _ if cfg!(test) => HSTRING::from(format!("Eden test/{id}")),
        Some(_) => HSTRING::from(format!("Eden with other data/{id}")),
        None => HSTRING::from(format!("Eden/{id}")),
    }
}

pub fn read(id: &str) -> Option<String> {
    let mut found: *mut CREDENTIALW = std::ptr::null_mut();
    // SAFETY: on success Windows returns one credential, whose blob is copied
    // before the credential is freed.
    unsafe {
        CredReadW(&target(id), CRED_TYPE_GENERIC, None, &mut found).ok()?;
        let c = &*found;
        let bytes = if c.CredentialBlobSize == 0 {
            Vec::new()
        } else {
            std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec()
        };
        CredFree(found.cast());
        String::from_utf8(bytes).ok().filter(|k| !k.is_empty())
    }
}

pub fn write(id: &str, key: &str) -> windows::core::Result<()> {
    let (mut target, mut user) = (target(id).to_vec(), HSTRING::from("Eden").to_vec());
    target.push(0);
    user.push(0);
    let mut blob = key.as_bytes().to_vec();
    let credential = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target.as_mut_ptr()),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        UserName: PWSTR(user.as_mut_ptr()),
        ..Default::default()
    };
    // SAFETY: every pointer refers to a local that outlives the call.
    unsafe { CredWriteW(&credential, 0) }
}

pub fn delete(id: &str) -> windows::core::Result<()> {
    // SAFETY: the name is a valid string for the duration of the call.
    match unsafe { CredDeleteW(&target(id), CRED_TYPE_GENERIC, None) } {
        Err(e) if e.code() == ERROR_NOT_FOUND.to_hresult() => Ok(()),
        other => other,
    }
}

/// Deletes every key and sign-in that Eden has saved. The uninstaller asks for
/// this when nothing of Eden shall stay.
pub fn forget_all() -> windows::core::Result<()> {
    let (mut count, mut found) = (0, std::ptr::null_mut());
    // SAFETY: on success Windows returns this many credentials with their names,
    // which are copied before all of it is freed.
    let names: Vec<HSTRING> = unsafe {
        match CredEnumerateW(&target("*"), None, &mut count, &mut found) {
            Err(e) if e.code() == ERROR_NOT_FOUND.to_hresult() => return Ok(()),
            other => other?,
        }
        let all = std::slice::from_raw_parts(found, count as usize);
        let names = all.iter().map(|c| (**c).TargetName.to_hstring());
        let names = names.collect();
        CredFree(found.cast());
        names
    };
    for name in names {
        // SAFETY: the name is a valid string for the duration of the call.
        unsafe { CredDeleteW(&name, CRED_TYPE_GENERIC, None)? };
    }
    Ok(())
}

/// Windows keeps at most 2560 bytes under one name.
const PART: usize = 2400;

fn part(id: &str, number: usize) -> String {
    match number {
        0 => id.to_owned(),
        number => format!("{id}-{number}"),
    }
}

/// Like `write`, for what can be longer. The first part says how many there are.
pub fn write_long(id: &str, text: &str) -> windows::core::Result<()> {
    let text = base64::engine::general_purpose::STANDARD_NO_PAD.encode(text);
    let parts: Vec<_> = text.as_bytes().chunks(PART).collect();
    delete_long(id)?;
    // The first one comes last, so that nothing unfinished is ever read.
    for (number, bytes) in parts.iter().enumerate().rev() {
        let bytes = std::str::from_utf8(bytes).unwrap_or_default();
        write(
            &part(id, number),
            &match number {
                0 => format!("{}:{bytes}", parts.len()),
                _ => bytes.to_owned(),
            },
        )?;
    }
    Ok(())
}

pub fn read_long(id: &str) -> Option<String> {
    let first = read(id)?;
    let (count, first) = first.split_once(':')?;
    let mut text = first.to_owned();
    for number in 1..count.parse().ok()? {
        text += &read(&part(id, number))?;
    }
    let bytes = base64::engine::general_purpose::STANDARD_NO_PAD.decode(text);
    String::from_utf8(bytes.ok()?).ok()
}

pub fn delete_long(id: &str) -> windows::core::Result<()> {
    let count = read(id).and_then(|first| first.split_once(':')?.0.parse().ok());
    for number in 0..count.unwrap_or(1) {
        delete(&part(id, number))?;
    }
    Ok(())
}

/// Checks a key with its service and saves it. Returns what to tell the user.
#[tauri::command(async)]
pub fn save_key(app: AppHandle, id: String, key: String) -> Result<String, String> {
    let service = service(&id)?;
    let key = key.trim();
    if key.is_empty() || key.len() > 500 || !key.chars().all(|c| c.is_ascii_graphic()) {
        return Err("That does not look like an API key.".into());
    }
    let note = match services::try_key(&app, service, key) {
        Ok(note) => note,
        Err(None) => return Err(format!("{} did not accept this key.", service.name)),
        Err(Some(why)) => format!("Saved, but not checked: {} {why}.", service.name),
    };
    write(service.id, key)
        .map_err(|e| format!("Windows could not save the key: {}", e.message()))?;
    crate::reload_brain(&app);
    Ok(note)
}

#[tauri::command(async)]
pub fn remove_key(app: AppHandle, id: String) -> Result<(), String> {
    let id = service(&id)?.id;
    delete(id).map_err(|e| e.message())?;
    services::gone(&app, Some(id), None)?;
    crate::reload_brain(&app);
    Ok(())
}

#[tauri::command(async)]
pub fn open_key_page(id: String) -> Result<(), String> {
    crate::window::open_in_browser(service(&id)?.key_page)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_can_be_saved_read_and_removed() {
        let id = "self-test";
        write(id, "made-up-value").unwrap();
        assert_eq!(read(id).as_deref(), Some("made-up-value"));
        delete(id).unwrap();
        assert_eq!(read(id), None);
        delete(id).unwrap();
    }
}
