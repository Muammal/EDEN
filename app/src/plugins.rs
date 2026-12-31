//! What Eden can do, in parts that the user can switch off. What is off is not
//! offered to the language model, and its page leaves the menu.

use crate::settings::Choices;
use serde::Serialize;

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Plugin {
    pub id: &'static str,
    pub name: &'static str,
    group: &'static str,
    about: &'static str,
    /// Something to say to Eden with it.
    example: &'static str,
    /// The page in the window that belongs to it, or empty.
    page: &'static str,
    #[serde(skip)]
    tools: &'static [&'static str],
    /// Other names for it, as somebody would say them.
    #[serde(skip)]
    spoken: &'static [&'static str],
}

const DAY: &str = "Your day";
const LOOK_UP: &str = "Look things up";
const COMPUTER: &str = "On this computer";

pub const ALL: [Plugin; 14] = [
    Plugin {
        id: "calendar",
        name: "Calendar",
        group: DAY,
        about: "Your own calendar with days and dates, next to the ones you connect",
        example: "Put the dentist on Friday at 3",
        page: "calendar",
        tools: &["look_at_calendar", "save_event", "remove_event"],
        spoken: &["calendars"],
    },
    Plugin {
        id: "reminders",
        name: "Reminders",
        group: DAY,
        about: "Reminds you at a time you set, and before appointments. While this is off, nothing goes off",
        example: "Remind me to stretch in 20 minutes",
        page: "reminders",
        tools: &["set_reminder", "list_reminders", "cancel_reminder"],
        spoken: &["reminder"],
    },
    Plugin {
        id: "focus",
        name: "Focus timer",
        group: DAY,
        about: "Work in rounds with breaks in between. Needs Reminders",
        example: "Start a focus timer",
        page: "reminders",
        tools: &["focus_timer"],
        spoken: &["focus", "timer", "pomodoro"],
    },
    Plugin {
        id: "notes",
        name: "Notes and lists",
        group: DAY,
        about: "Keeps notes and lists, such as what to buy",
        example: "Add milk to my shopping list",
        page: "notes",
        tools: &["notes"],
        spoken: &["notes", "note", "lists", "list"],
    },
    Plugin {
        id: "web",
        name: "Web",
        group: LOOK_UP,
        about: "Searches the internet, reads pages and finds pictures",
        example: "What is new at NASA?",
        page: "",
        tools: &["web_search", "read_page", "research", "show_pictures"],
        spoken: &["web search", "internet", "search", "browsing", "browser"],
    },
    Plugin {
        id: "weather",
        name: "Weather",
        group: LOOK_UP,
        about: "The weather now and in the next days",
        example: "Do I need an umbrella tomorrow?",
        page: "",
        tools: &["get_weather"],
        spoken: &[],
    },
    Plugin {
        id: "money",
        name: "Currencies",
        group: LOOK_UP,
        about: "Converts money with the exchange rate of the day",
        example: "How much is 250 dollars in euros?",
        page: "",
        tools: &["convert_money"],
        spoken: &["currency", "money", "exchange rates"],
    },
    Plugin {
        id: "memory",
        name: "Memory",
        group: LOOK_UP,
        about: "Remembers what you ask it to, in every chat",
        example: "Remember that I am allergic to nuts",
        page: "memory",
        tools: &["remember", "forget"],
        spoken: &["memories"],
    },
    Plugin {
        id: "skills",
        name: "Skills",
        group: LOOK_UP,
        about: "Lets Eden choose from the skills you have switched on",
        example: "Quiz me on photosynthesis",
        page: "skills",
        tools: &["use_skill"],
        spoken: &["skill"],
    },
    Plugin {
        id: "apps",
        name: "Apps and files",
        group: COMPUTER,
        about: "Opens apps, websites and files, and finds files by name",
        example: "Open my latest invoice",
        page: "",
        tools: &["open_app", "open_website", "find_files", "open_file"],
        spoken: &["apps", "app", "files", "file"],
    },
    Plugin {
        id: "folders",
        name: "Work folders",
        group: COMPUTER,
        about: "Reads, searches and changes files in the folders you add",
        example: "What does my contract say about notice?",
        page: "folders",
        // These depend on which folders there are, not on this list.
        tools: &["write_file", "edit_file"],
        spoken: &["folders", "folder"],
    },
    Plugin {
        id: "sound",
        name: "Sound and music",
        group: COMPUTER,
        about: "Changes the volume, and controls what is playing",
        example: "A bit quieter",
        page: "",
        tools: &["media", "set_volume"],
        spoken: &["sound", "music", "volume", "media"],
    },
    Plugin {
        id: "screen",
        name: "Screen",
        group: COMPUTER,
        about: "Looks at the window in front when you ask, and points at buttons",
        example: "Where is the export button?",
        page: "",
        tools: &["look_at_screen", "show_where"],
        spoken: &["screen reading"],
    },
    Plugin {
        id: "control",
        name: "Work in other apps",
        group: COMPUTER,
        about: "Clicks and types in other windows with NVIDIA’s NOCA. It always asks first",
        example: "Write hello in Notepad",
        page: "",
        tools: &["use_app"],
        spoken: &["app control", "control", "noca"],
    },
];

pub fn get(id: &str) -> Option<&'static Plugin> {
    ALL.iter().find(|p| p.id == id)
}

/// The plugin that somebody means by these words, in lower case.
pub fn named(words: &str) -> Option<&'static Plugin> {
    ALL.iter()
        .find(|p| p.name.to_lowercase() == words || p.id == words || p.spoken.contains(&words))
}

impl Choices {
    /// Is this plugin switched on?
    pub fn on(&self, id: &str) -> bool {
        let off = |id: &str| self.plugins_off.iter().any(|other| other == id);
        !off(id) && (id != "focus" || !off("reminders"))
    }

    pub fn switch(&mut self, id: &str, on: bool) {
        self.plugins_off.retain(|other| other != id);
        if !on {
            self.plugins_off.push(id.to_owned());
        }
    }

    /// Why this tool must not be used now, if there is a reason.
    pub fn switched_off(&self, tool: &str) -> Option<&'static Plugin> {
        ALL.iter()
            .find(|p| p.tools.contains(&tool) && !self.on(p.id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_off_takes_its_tools_with_it() {
        let mut choices = crate::settings::parse("").unwrap().choices();
        assert!(ALL.iter().all(|p| choices.on(p.id)));
        choices.switch("reminders", false);
        choices.switch("reminders", false);
        assert_eq!(choices.plugins_off, ["reminders"]);
        assert!(!choices.on("focus") && choices.on("calendar"));
        assert_eq!(
            choices.switched_off("set_reminder").unwrap().id,
            "reminders"
        );
        assert!(choices.switched_off("think").is_none());
        choices.switch("reminders", true);
        assert!(choices.plugins_off.is_empty());
        assert_eq!(named("currency").unwrap().id, "money");
        assert_eq!(named("focus timer").unwrap().id, "focus");
        assert!(named("light").is_none());
    }
}
