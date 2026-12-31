//! API keys. They are typed into Eden's own window and kept in the Windows
//! Credential Manager, never in a file or the log.

use crate::settings::Settings;
use eden_brain::{Failure, Provider};
use eden_web::Web;
use serde::Serialize;
use serde_json::{json, Map, Value};
use tauri::AppHandle;
use windows::core::{HSTRING, PWSTR};
use windows::Win32::Foundation::ERROR_NOT_FOUND;
use windows::Win32::Security::Credentials::{
    CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
    CRED_TYPE_GENERIC,
};

pub struct Service {
    id: &'static str,
    name: &'static str,
    /// Where the language model is reached. Empty for the search service.
    url: &'static str,
    key_page: &'static str,
}

const SERVICES: [Service; 3] = [
    Service {
        id: "groq",
        name: "Groq",
        url: "https://api.groq.com/openai/v1",
        key_page: "https://console.groq.com/keys",
    },
    Service {
        id: "gemini",
        name: "Gemini",
        url: "https://generativelanguage.googleapis.com/v1beta/openai",
        key_page: "https://aistudio.google.com/apikey",
    },
    Service {
        id: "tavily",
        name: "Tavily",
        url: "",
        key_page: "https://app.tavily.com/home",
    },
];

fn service(id: &str) -> Result<&'static Service, String> {
    SERVICES
        .iter()
        .find(|s| s.id == id)
        .ok_or_else(|| "unknown service".into())
}

fn target(id: &str) -> HSTRING {
    HSTRING::from(format!("Eden/{id}"))
}

fn read(id: &str) -> Option<String> {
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

fn write(id: &str, key: &str) -> windows::core::Result<()> {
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

fn delete(id: &str) -> windows::core::Result<()> {
    // SAFETY: the name is a valid string for the duration of the call.
    match unsafe { CredDeleteW(&target(id), CRED_TYPE_GENERIC, None) } {
        Err(e) if e.code() == ERROR_NOT_FOUND.to_hresult() => Ok(()),
        other => other,
    }
}

/// Every language model that is set up, in the order Eden tries them.
pub fn providers(settings: &Settings) -> Vec<Provider> {
    let mut all = Vec::new();
    for service in SERVICES.iter().filter(|s| !s.url.is_empty()) {
        let Some(key) = read(service.id) else {
            continue;
        };
        let models = match service.id {
            "groq" => vec![
                (service.name, &settings.groq_model, false),
                ("Groq's second model", &settings.groq_vision_model, true),
            ],
            _ => vec![(service.name, &settings.gemini_model, true)],
        };
        for (name, model, sees) in models {
            if model.is_empty() {
                continue;
            }
            all.push(Provider {
                name: name.into(),
                url: service.url.into(),
                model: model.clone(),
                key: Some(key.clone()),
                extra: fields(match service.id {
                    "groq" => groq_options(model),
                    _ => json!({ "reasoning_effort": "low" }),
                }),
                plain_tool_results: service.id == "gemini",
                sees,
            });
        }
    }
    if !settings.local_model.is_empty() {
        all.push(Provider {
            name: "the local model".into(),
            url: settings.local_url.clone(),
            model: settings.local_model.clone(),
            key: None,
            extra: Map::new(),
            plain_tool_results: false,
            sees: settings.local_sees,
        });
    }
    all
}

pub fn web() -> Web {
    Web::new(read("tavily"))
}

/// Every family of models on Groq has its own switches for thinking.
fn groq_options(model: &str) -> Value {
    if model.contains("gpt-oss") {
        json!({ "reasoning_effort": "low", "include_reasoning": false })
    } else if model.contains("qwen3") {
        json!({ "reasoning_effort": "none", "reasoning_format": "hidden" })
    } else {
        json!({})
    }
}

fn fields(value: Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

#[derive(Serialize)]
pub struct KeyStatus {
    id: &'static str,
    saved: bool,
}

/// Tells the window which keys exist. The keys themselves never go back to it.
#[tauri::command(async)]
pub fn key_status() -> Vec<KeyStatus> {
    SERVICES
        .iter()
        .map(|s| KeyStatus {
            id: s.id,
            saved: read(s.id).is_some(),
        })
        .collect()
}

/// Checks a key with its service and saves it. Returns what to tell the user.
#[tauri::command(async)]
pub fn save_key(app: AppHandle, id: String, key: String) -> Result<String, String> {
    let service = service(&id)?;
    let key = key.trim();
    if key.is_empty() || key.len() > 500 || !key.chars().all(|c| c.is_ascii_graphic()) {
        return Err("That does not look like an API key.".into());
    }
    let checked = if service.url.is_empty() {
        eden_web::check_tavily_key(key)
    } else {
        match eden_brain::check_key(service.url, key) {
            Ok(()) | Err(Failure::LimitReached) => Ok(()),
            Err(Failure::KeyRejected) => Err(None),
            Err(why) => Err(Some(why.to_string())),
        }
    };
    let note = match checked {
        Ok(()) => "The key works and is saved.".to_owned(),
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
    delete(service(&id)?.id).map_err(|e| e.message())?;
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
