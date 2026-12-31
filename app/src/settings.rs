//! Eden's settings file and data folder.

use crate::plugins;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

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
# Select text in any app and press this to have Eden change or explain it.
selection_hotkey = "Ctrl+Super+J"

# Reply sounds.
sounds = true

# Eden's voice and pace. Eden's window has a page to hear and choose them.
voice = "af_heart"
voice_speed = 1.0

# After a reply you can answer without "Hey Eden".
keep_listening = true

# Eden stops listening when it has heard nothing from you for this many seconds.
quiet_seconds = 10

# With headphones on, talking over Eden interrupts it. Over loudspeakers, use
# "Hey Eden" or the talk key instead.
interrupt_with_voice = true

# The speech models leave memory after this many minutes without use.
unload_minutes = 2

# What Eden calls you, and what it should know about you, in your own words. The
# page "Settings" in Eden's window has these and the next ones too.
name = ""
about_me = ""

# How much Eden says: "short", "normal" or "long".
answers = "normal"

# How large everything in Eden's window is. 1.0 is normal.
text_size = 1.0

# Show the small sun at the top of the screen while you talk with Eden.
island = true

# Your town, for questions about the weather and the like, for example
# "Berlin, Germany". It is sent to the language model. Empty means Eden asks.
home = ""

# Keep past chats in chats.db in this folder. false forgets them when Eden closes.
keep_chats = true

# Say reminders aloud when they are due. false shows them and only plays a chime,
# as Eden also does while another program is using a microphone, as in a call.
speak_reminders = true

# So many minutes before an appointment in a calendar, Eden reminds you of it.
# -1 turns this off.
event_minutes = 10

# Whether Claude, on this computer, may read and add to the calendar, reminders
# and notes. "Connectors" in Eden's window says how to add Eden to Claude.
claude = false

# Plugins that are switched off, such as "calendar" or "web". The page "Plugins"
# in Eden's window has them all.
plugins_off = []

# When Eden tells you every day what it brings: appointments, reminders and the
# weather, for example "07:30". Empty turns this off.
briefing = ""

# Look once a day on GitHub whether there is a newer Eden. It is never installed
# by itself.
check_updates = true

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
# The models of the other services, as chosen in Eden's window.
service_models = {}
# The model that answers in the chat: "" for the free ones above in their order,
# "groq", "openai" and so on for one service, or "local:" and the name of a model
# on this computer.
chat_model = ""
chat_model_sees = false
# A model on this computer, through Ollama.
local_model = ""
local_url = "http://127.0.0.1:11434/v1"
# Set this to true if that model can look at pictures.
local_sees = false
"#;

/// How much Eden says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Answers {
    Short,
    #[default]
    Normal,
    Long,
}

/// What the user can change in the window, without restarting Eden.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Choices {
    pub name: String,
    /// Where the user lives.
    pub home: String,
    /// What Eden should know about the user, in their own words.
    pub about_me: String,
    pub answers: Answers,
    pub text_size: f32,
    pub island: bool,
    pub sounds: bool,
    pub speak_reminders: bool,
    /// How long before an appointment Eden reminds of it. Below 0 it does not.
    pub event_minutes: i64,
    /// Claude may use the calendar, reminders and notes.
    pub claude: bool,
    pub plugins_off: Vec<String>,
    /// The user can answer without the wake word.
    pub keep_listening: bool,
    /// Eden stops listening after this many seconds without a word.
    pub quiet_seconds: f32,
    /// "07:30", or empty for no briefing.
    pub briefing: String,
    pub check_updates: bool,
}

impl Choices {
    /// The minute of the day at which the briefing is due.
    pub fn briefing_minute(&self) -> Option<i64> {
        let (hour, minute) = self.briefing.split_once(':')?;
        let (hour, minute): (i64, i64) = (hour.parse().ok()?, minute.parse().ok()?);
        ((0..24).contains(&hour) && (0..60).contains(&minute)).then_some(hour * 60 + minute)
    }

    /// How long Eden listens when it hears nothing.
    pub fn quiet(&self) -> Duration {
        Duration::from_secs_f32(self.quiet_seconds.clamp(3.0, 30.0))
    }

    /// The same without needless spaces and lines, and not longer than sensible.
    /// All of it goes to the language model with every request.
    pub fn tidy(self) -> Self {
        let line = |text: String, limit: usize| -> String {
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            text.chars().take(limit).collect()
        };
        let briefing = self
            .briefing_minute()
            .map_or_else(String::new, |at| format!("{:02}:{:02}", at / 60, at % 60));
        Self {
            name: line(self.name, 40),
            home: line(self.home, 80),
            about_me: line(self.about_me, 600),
            text_size: self.text_size.clamp(0.8, 1.5),
            quiet_seconds: self.quiet_seconds.clamp(3.0, 30.0),
            event_minutes: self.event_minutes.clamp(-1, 1440),
            plugins_off: plugins::ALL
                .iter()
                .filter(|p| self.plugins_off.iter().any(|id| id == p.id))
                .map(|p| p.id.to_owned())
                .collect(),
            briefing,
            ..self
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub microphone: String,
    pub wake_threshold: f32,
    pub wake_boost: f32,
    pub talk_hotkey: String,
    pub mute_hotkey: String,
    pub selection_hotkey: String,
    pub sounds: bool,
    pub voice: String,
    pub voice_speed: f32,
    pub keep_listening: bool,
    pub quiet_seconds: f32,
    pub interrupt_with_voice: bool,
    pub unload_minutes: f32,
    pub name: String,
    pub about_me: String,
    pub answers: Answers,
    pub text_size: f32,
    pub island: bool,
    pub home: String,
    pub keep_chats: bool,
    pub speak_reminders: bool,
    pub event_minutes: i64,
    pub claude: bool,
    pub plugins_off: Vec<String>,
    pub briefing: String,
    pub check_updates: bool,
    pub control_apps: bool,
    pub groq_model: String,
    pub groq_vision_model: String,
    pub gemini_model: String,
    pub service_models: BTreeMap<String, String>,
    pub chat_model: String,
    pub chat_model_sees: bool,
    pub local_model: String,
    pub local_url: String,
    pub local_sees: bool,
}

impl Settings {
    pub fn choices(&self) -> Choices {
        Choices {
            name: self.name.clone(),
            home: self.home.clone(),
            about_me: self.about_me.clone(),
            answers: self.answers,
            text_size: self.text_size,
            island: self.island,
            sounds: self.sounds,
            speak_reminders: self.speak_reminders,
            event_minutes: self.event_minutes,
            claude: self.claude,
            plugins_off: self.plugins_off.clone(),
            keep_listening: self.keep_listening,
            quiet_seconds: self.quiet_seconds,
            briefing: self.briefing.clone(),
            check_updates: self.check_updates,
        }
        .tidy()
    }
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
    // Older versions had one number for this, and 0 turned it off.
    if let Some(old) = merged.remove("follow_up_seconds") {
        let off = old.as_float().or(old.as_integer().map(|n| n as f64)) == Some(0.0);
        if off && !text.contains("keep_listening") {
            merged.insert("keep_listening".into(), false.into());
        }
    }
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

pub fn save_voice(voice: &str, speed: f32) -> Result<()> {
    save(&[
        ("voice", format!("\"{voice}\"")),
        ("voice_speed", format!("{speed:.2}")),
    ])
}

/// Keeps which model on this computer steps in, or none if it is empty.
pub fn save_offline(model: &str, sees: bool) -> Result<()> {
    save(&[
        ("local_model", toml::Value::from(model).to_string()),
        ("local_sees", sees.to_string()),
    ])
}

/// Keeps which model each service answers with.
pub fn save_models(settings: &Settings) -> Result<()> {
    save(&models_in_file(settings))
}

fn models_in_file(settings: &Settings) -> [(&'static str, String); 3] {
    let quoted = |text: &String| toml::Value::from(text.as_str()).to_string();
    let all = settings.service_models.iter();
    let all: Vec<_> = all.map(|(id, m)| format!("{id} = {}", quoted(m))).collect();
    [
        ("groq_model", quoted(&settings.groq_model)),
        ("gemini_model", quoted(&settings.gemini_model)),
        ("service_models", format!("{{ {} }}", all.join(", "))),
    ]
}

/// Keeps which model answers in the chat.
pub fn save_chat_model(settings: &Settings) -> Result<()> {
    let model = toml::Value::from(settings.chat_model.as_str()).to_string();
    save(&[
        ("chat_model", model),
        ("chat_model_sees", settings.chat_model_sees.to_string()),
    ])
}

pub fn save_choices(choices: &Choices) -> Result<()> {
    save(&in_file(choices))
}

/// The choices as they are written in the file.
fn in_file(choices: &Choices) -> [(&'static str, String); 15] {
    let quoted = |text: &str| toml::Value::from(text).to_string();
    let answers = match choices.answers {
        Answers::Short => "short",
        Answers::Normal => "normal",
        Answers::Long => "long",
    };
    [
        ("name", quoted(&choices.name)),
        ("home", quoted(&choices.home)),
        ("about_me", quoted(&choices.about_me)),
        ("answers", quoted(answers)),
        ("text_size", format!("{:.2}", choices.text_size)),
        ("island", choices.island.to_string()),
        ("sounds", choices.sounds.to_string()),
        ("speak_reminders", choices.speak_reminders.to_string()),
        ("event_minutes", choices.event_minutes.to_string()),
        ("claude", choices.claude.to_string()),
        ("plugins_off", format!("{:?}", choices.plugins_off)),
        ("keep_listening", choices.keep_listening.to_string()),
        ("quiet_seconds", format!("{:.1}", choices.quiet_seconds)),
        ("briefing", quoted(&choices.briefing)),
        ("check_updates", choices.check_updates.to_string()),
    ]
}

/// Writes these values into the file and leaves everything else as it is.
fn save(values: &[(&str, String)]) -> Result<()> {
    let path = data_dir()?.join("settings.toml");
    let mut text = std::fs::read_to_string(&path).unwrap_or_default();
    for (name, value) in values {
        text = replace(&text, name, value);
    }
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
    fn choices_survive_the_file() {
        let choices = Choices {
            name: " Ada \n \"the\" 'first' ".into(),
            home: "Köln".into(),
            about_me: "I'm a nurse.\nC:\\temp = \"x\" # no comment".into(),
            answers: Answers::Long,
            text_size: 9.0,
            island: false,
            sounds: false,
            speak_reminders: false,
            event_minutes: 30,
            claude: true,
            plugins_off: vec!["web".into(), "money".into()],
            keep_listening: false,
            quiet_seconds: 15.0,
            briefing: "7:05".into(),
            check_updates: false,
        }
        .tidy();
        assert_eq!(choices.name, "Ada \"the\" 'first'");
        assert_eq!(choices.text_size, 1.5);
        assert_eq!(
            (choices.briefing.as_str(), choices.briefing_minute()),
            ("07:05", Some(425))
        );
        for bad in ["", "25:00", "7", "7:60", "x:y"] {
            let choices = Choices {
                briefing: bad.into(),
                ..choices.clone()
            };
            assert_eq!(choices.tidy().briefing, "", "{bad}");
        }
        // Twice, because the second time the lines are already there.
        let mut text = "# mine\nwake_boost = 3.0\n".to_owned();
        for _ in 0..2 {
            for (name, value) in in_file(&choices) {
                text = replace(&text, name, &value);
            }
        }
        assert_eq!(text.lines().count(), 17, "{text}");
        let all = parse(&text).unwrap();
        assert_eq!((all.choices(), all.wake_boost), (choices, 3.0));
    }

    #[test]
    fn models_survive_the_file() {
        let mut settings = parse("").unwrap();
        settings.groq_model = "a/b".into();
        for (id, model) in [("openai", "gpt \"6\""), ("xai", "grok:free")] {
            settings.service_models.insert(id.into(), model.into());
        }
        let mut text = "service_models = {}\n".to_owned();
        for _ in 0..2 {
            for (name, value) in models_in_file(&settings) {
                text = replace(&text, name, &value);
            }
        }
        let all = parse(&text).unwrap();
        assert_eq!(all.service_models, settings.service_models);
        assert_eq!((all.groq_model.as_str(), text.lines().count()), ("a/b", 3));
    }

    #[test]
    fn misspelled_setting_is_reported() {
        assert!(parse("microfone = \"x\"").is_err());
    }
}
