//! API keys. They are typed into Eden's own window and kept in the Windows
//! Credential Manager, never in a file or the log.

use crate::services::{self, service};
use tauri::AppHandle;
use windows::core::{HSTRING, PWSTR};
use windows::Win32::Foundation::ERROR_NOT_FOUND;
use windows::Win32::Security::Credentials::{
    CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
    CRED_TYPE_GENERIC,
};

fn target(id: &str) -> HSTRING {
    // With another data folder, for trying things out, Eden is another Eden.
    match std::env::var_os("EDEN_DATA") {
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
