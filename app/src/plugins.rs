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
    tools: &'static [Tool],
    /// About how many tokens it adds to every request while it is on.
    pub adds: u32,
    /// Other names for it, as somebody would say them.
    #[serde(skip)]
    spoken: &'static [&'static str],
}

/// Something that a plugin can do.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Tool {
    #[serde(skip)]
    id: &'static str,
    /// What the user reads.
    name: &'static str,
    asks: Asks,
}

/// Does it need the user's OK?
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Asks {
    /// It changes nothing.
    Looks,
    /// At once, except when somebody else's text could have asked for it.
    Writes,
    /// Only for what could do harm, or what the user did not name.
    Sometimes,
    Always,
}
use Asks::{Always, Looks, Sometimes, Writes};

const fn tool(id: &'static str, name: &'static str, asks: Asks) -> Tool {
    Tool { id, name, asks }
}

const DAY: &str = "Your day";
const LOOK_UP: &str = "Look things up";
const COMPUTER: &str = "On this computer";

pub const ALL: [Plugin; 16] = [
    Plugin {
        id: "calendar",
        name: "Calendar",
        group: DAY,
        about: "Your own calendar with days and dates, next to the ones you connect",
        example: "Put the dentist on Friday at 3",
        page: "calendar",
        tools: &[
            tool("look_at_calendar", "Look at your calendar", Looks),
            tool("save_event", "Add or change an event", Writes),
            tool("remove_event", "Remove an event", Always),
        ],
        adds: 360,
        spoken: &["calendars"],
    },
    Plugin {
        id: "reminders",
        name: "Reminders",
        group: DAY,
        about: "Reminds you at a time you set, and before appointments. While this is off, nothing goes off",
        example: "Remind me to stretch in 20 minutes",
        page: "reminders",
        tools: &[
            tool("set_reminder", "Set a reminder", Writes),
            tool("list_reminders", "Look at your reminders", Looks),
            tool("cancel_reminder", "Cancel a reminder", Writes),
        ],
        adds: 220,
        spoken: &["reminder"],
    },
    Plugin {
        id: "focus",
        name: "Focus timer",
        group: DAY,
        about: "Work in rounds with breaks in between. Needs Reminders",
        example: "Start a focus timer",
        page: "reminders",
        tools: &[tool("focus_timer", "Start and stop the focus timer", Writes)],
        adds: 90,
        spoken: &["focus", "timer", "pomodoro"],
    },
    Plugin {
        id: "notes",
        name: "Notes and lists",
        group: DAY,
        about: "Keeps notes and lists, such as what to buy",
        example: "Add milk to my shopping list",
        page: "notes",
        tools: &[tool("notes", "Read, add to and cross off notes", Writes)],
        adds: 130,
        spoken: &["notes", "note", "lists", "list"],
    },
    Plugin {
        id: "web",
        name: "Web",
        group: LOOK_UP,
        about: "Searches the internet, reads pages and finds pictures",
        example: "What is new at NASA?",
        page: "",
        tools: &[
            tool("web_search", "Search the web and the news", Looks),
            tool("read_page", "Read a page", Looks),
            tool("research", "Compare several pages", Looks),
            tool("show_pictures", "Find pictures", Looks),
        ],
        adds: 390,
        spoken: &["web search", "internet", "search", "browsing"],
    },
    Plugin {
        id: "browser",
        name: "Browser",
        group: LOOK_UP,
        about: "A browser beside the chat, for you and for Eden. It asks first, unless you give it full access",
        example: "Open wikipedia.org and find the article of the day",
        page: "",
        tools: &[
            tool("show_page", "Show a page", Sometimes),
            tool("use_browser", "Click, type and search on a site", Sometimes),
            tool("read_browser", "Read the open page", Sometimes),
        ],
        adds: 270,
        spoken: &["browser", "web browser"],
    },
    Plugin {
        id: "weather",
        name: "Weather",
        group: LOOK_UP,
        about: "The weather now and in the next days",
        example: "Do I need an umbrella tomorrow?",
        page: "",
        tools: &[tool("get_weather", "Look up the weather", Looks)],
        adds: 70,
        spoken: &[],
    },
    Plugin {
        id: "money",
        name: "Currencies",
        group: LOOK_UP,
        about: "Converts money with the exchange rate of the day",
        example: "How much is 250 dollars in euros?",
        page: "",
        tools: &[tool("convert_money", "Look up an exchange rate", Looks)],
        adds: 80,
        spoken: &["currency", "money", "exchange rates"],
    },
    Plugin {
        id: "memory",
        name: "Memory",
        group: LOOK_UP,
        about: "Remembers what you ask it to, in every chat",
        example: "Remember that I am allergic to nuts",
        page: "memory",
        tools: &[
            tool("remember", "Remember something", Writes),
            tool("forget", "Forget something", Writes),
        ],
        adds: 130,
        spoken: &["memories"],
    },
    Plugin {
        id: "skills",
        name: "Skills",
        group: LOOK_UP,
        about: "Lets Eden choose a skill by itself when one fits",
        example: "Quiz me on photosynthesis",
        page: "skills",
        tools: &[tool("use_skill", "Read the instructions of a skill", Looks)],
        adds: 70,
        spoken: &["skill"],
    },
    Plugin {
        id: "apps",
        name: "Apps and files",
        group: COMPUTER,
        about: "Opens apps, websites and files, and finds files by name",
        example: "Open my latest invoice",
        page: "",
        tools: &[
            tool("open_app", "Open an app", Sometimes),
            tool("open_website", "Open a website", Sometimes),
            tool("find_files", "Find files by name", Looks),
            tool("open_file", "Open a file", Sometimes),
        ],
        adds: 250,
        spoken: &["apps", "app", "files", "file"],
    },
    Plugin {
        id: "documents",
        name: "Documents",
        group: COMPUTER,
        about: "Makes Word, Excel, PowerPoint and PDF files. They go to Eden in your Documents folder",
        example: "Make a presentation about volcanoes",
        page: "",
        tools: &[tool("make_document", "Make a document", Writes)],
        adds: 190,
        spoken: &["document", "office", "word", "excel", "powerpoint", "pdf"],
    },
    Plugin {
        id: "folders",
        name: "Work folders",
        group: COMPUTER,
        about: "Reads, searches and changes files in the folders you add",
        example: "What does my contract say about notice?",
        page: "folders",
        tools: &[
            tool("list_folder", "Look into a folder", Looks),
            tool("search_folders", "Search your folders", Looks),
            tool("read_file", "Read a file", Looks),
            tool("write_file", "Write a file", Always),
            tool("edit_file", "Change a file", Always),
        ],
        adds: 460,
        spoken: &["folders", "folder"],
    },
    Plugin {
        id: "sound",
        name: "Sound and music",
        group: COMPUTER,
        about: "Changes the volume, and controls what is playing",
        example: "A bit quieter",
        page: "",
        tools: &[
            tool("media", "Control what is playing", Writes),
            tool("set_volume", "Change the volume", Writes),
        ],
        adds: 140,
        spoken: &["sound", "music", "volume", "media"],
    },
    Plugin {
        id: "screen",
        name: "Screen",
        group: COMPUTER,
        about: "Looks at the window in front when you ask, and points at buttons",
        example: "Where is the export button?",
        page: "",
        tools: &[
            tool("look_at_screen", "Look at the window in front", Sometimes),
            tool("show_where", "Point at a button", Looks),
        ],
        adds: 170,
        spoken: &["screen reading"],
    },
    Plugin {
        id: "control",
        name: "Work in other apps",
        group: COMPUTER,
        about: "Clicks and types in other windows with NVIDIA’s NOCA. It always asks first",
        example: "Write hello in Notepad",
        page: "",
        tools: &[tool("use_app", "Click and type in an app", Always)],
        adds: 120,
        spoken: &["app control", "control", "noca"],
    },
];

pub fn get(id: &str) -> Option<&'static Plugin> {
    ALL.iter().find(|p| p.id == id)
}

/// The plugin that this tool belongs to.
pub fn with(tool: &str) -> Option<&'static Plugin> {
    ALL.iter().find(|p| p.tools.iter().any(|t| t.id == tool))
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
        // Which folders there are decides about these. They also read files that
        // came with a message, which need no plugin.
        if ["list_folder", "search_folders", "read_file"].contains(&tool) {
            return None;
        }
        with(tool).filter(|p| !self.on(p.id))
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
