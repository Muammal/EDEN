//! Eden's settings file and data folder.

use anyhow::{Context, Result};
use serde::Deserialize;
use std::path::PathBuf;

const DEFAULT_FILE: &str = r#"# Eden settings. Restart Eden after changing them.

# "auto" uses the Windows default microphone, but avoids Bluetooth headsets
# because an open Bluetooth microphone makes music sound like a phone call.
# To pick one yourself, write part of its name, for example "USB Condenser".
microphone = "auto"

# How sure Eden must be that it heard "Hey Eden", from 0 to 1.
# Raise it if Eden wakes by accident, lower it if Eden misses you.
wake_threshold = 0.08

# Extra help for the wake phrase. Higher wakes more easily.
wake_boost = 2.0

# Hold to talk without saying "Hey Eden". "Super" is the Windows key.
talk_hotkey = "Ctrl+Super+H"
mute_hotkey = "Ctrl+Super+Shift+H"

# Reply sounds.
sounds = true

# Eden's voice and pace. Eden's window has a page to hear and choose them.
voice = "af_heart"
voice_speed = 1.0

# After a reply you can answer without "Hey Eden" for this many seconds.
# 0 turns this off.
follow_up_seconds = 6

# With headphones on, talking over Eden interrupts it. Over loudspeakers, use
# "Hey Eden" or the talk key instead.
interrupt_with_voice = true

# The speech models leave memory after this many minutes without use.
unload_minutes = 2

# Your town, for questions about the weather and the like, for example
# "Berlin, Germany". It is sent to the language model. Empty means Eden asks.
home = ""

# Keep past chats in chats.db in this folder. false forgets them when Eden closes.
keep_chats = true

# Say reminders aloud when they are due. false shows them and only plays a chime,
# as Eden also does while another program is using a microphone, as in a call.
speak_reminders = true

# Let Eden click and type in other apps with NVIDIA's NOCA, if it is in the noca
# folder next to this file. Eden asks before every such task, and again before
# anything is sent, deleted or bought.
control_apps = true

# Language models, tried in this order. An empty name skips one. Keys belong in
# the tray menu under "Set API keys", not in this file.
groq_model = "openai/gpt-oss-120b"
# Looks at pictures, and takes over when the limit of the first is used up. Each
# has free requests of its own.
groq_vision_model = "qwen/qwen3.8-27b"
gemini_model = "gemini-3.8-flash"
# A model on this computer, through Ollama.
local_model = ""
local_url = "http://127.0.0.1:11434/v1"
# Set this to true if that model can look at pictures.
local_sees = false
"#;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub microphone: String,
    pub wake_threshold: f32,
    pub wake_boost: f32,
    pub talk_hotkey: String,
    pub mute_hotkey: String,
    pub sounds: bool,
    pub voice: String,
    pub voice_speed: f32,
    pub follow_up_seconds: f32,
    pub interrupt_with_voice: bool,
    pub unload_minutes: f32,
    pub home: String,
    pub keep_chats: bool,
    pub speak_reminders: bool,
    pub control_apps: bool,
    pub groq_model: String,
    pub groq_vision_model: String,
    pub gemini_model: String,
    pub local_model: String,
    pub local_url: String,
    pub local_sees: bool,
}

/// `EDEN_DATA` if set, otherwise `EdenData` in the user's folder. Deliberately
/// outside OneDrive: it holds models that should not be synced.
pub fn data_dir() -> Result<PathBuf> {
    if let Some(dir) = std::env::var_os("EDEN_DATA") {
        return Ok(dir.into());
    }
    let home = std::env::var_os("USERPROFILE").context("USERPROFILE is not set")?;
    Ok(PathBuf::from(home).join("EdenData"))
}

/// Settings missing from the file keep their default value.
pub fn parse(text: &str) -> Result<Settings> {
    let mut merged: toml::Table = DEFAULT_FILE.parse()?;
    merged.extend(text.parse::<toml::Table>()?);
    Ok(merged.try_into()?)
}

pub fn load() -> Result<Settings> {
    let path = data_dir()?.join("settings.toml");
    if !path.exists() {
        std::fs::create_dir_all(data_dir()?)?;
        std::fs::write(&path, DEFAULT_FILE)?;
    }
    let text = std::fs::read_to_string(&path)?;
    parse(&text).with_context(|| format!("problem in {}", path.display()))
}

/// Writes the voice into the file and leaves everything else as it is.
pub fn save_voice(voice: &str, speed: f32) -> Result<()> {
    let path = data_dir()?.join("settings.toml");
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let text = replace(&text, "voice", &format!("\"{voice}\""));
    let text = replace(&text, "voice_speed", &format!("{speed:.2}"));
    parse(&text)?;
    let new = path.with_extension("new");
    std::fs::write(&new, text)?;
    std::fs::rename(new, path)?;
    Ok(())
}

fn replace(text: &str, name: &str, value: &str) -> String {
    let is_it = |line: &str| {
        line.split_once('=')
            .is_some_and(|(key, _)| key.trim() == name)
    };
    let new = format!("{name} = {value}");
    let mut lines: Vec<&str> = text.lines().collect();
    match lines.iter().position(|line| is_it(line)) {
        Some(at) => lines[at] = &new,
        None => lines.push(&new),
    }
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_file_is_valid() {
        let s = parse("").unwrap();
        assert_eq!(s.microphone, "auto");
        assert!(s.sounds);
        assert!(eden_speech::engine::VOICES.contains(&s.voice.as_str()));
    }

    #[test]
    fn file_overrides_only_what_it_mentions() {
        let s = parse("sounds = false").unwrap();
        assert!(!s.sounds);
        assert_eq!(s.talk_hotkey, "Ctrl+Super+H");
    }

    #[test]
    fn a_new_voice_changes_nothing_else() {
        let text = "# voice = none\nsounds = false\nvoice = \"bf_emma\"\n";
        let text = replace(text, "voice", "\"af_bella\"");
        let text = replace(&text, "voice_speed", "1.10");
        assert_eq!(
            text,
            "# voice = none\nsounds = false\nvoice = \"af_bella\"\nvoice_speed = 1.10\n"
        );
        assert_eq!(parse(&text).unwrap().voice_speed, 1.1);
    }

    #[test]
    fn misspelled_setting_is_reported() {
        assert!(parse("microfone = \"x\"").is_err());
    }
}
