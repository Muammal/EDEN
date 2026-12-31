//! Lets Claude use Eden's calendar, reminders and notes, through the Model
//! Context Protocol. Claude starts Eden with `--mcp` for that, which opens no
//! window and no microphone, and ends when Claude does.

use crate::calendar::{self, Calendars};
use crate::clock::{self, Local};
use crate::events::Entry;
use crate::notebook::{Notebook, Repeat};
use crate::settings::{self, Choices};
use anyhow::{bail, ensure, Context, Result};
use eden_connect::serve::{serve, Offer};
use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Tells the Eden that is running that something has changed.
pub const REFRESH_FLAG: &str = "--refresh";
pub const FLAG: &str = "--mcp";

const ABOUT: &str =
    "Eden is the user's voice assistant on this Windows computer. These tools read \
    and add to the calendar, reminders and notes that the user keeps in Eden. Times are local, \
    written as YYYY-MM-DD HH:MM. Eden says reminders aloud when they are due.";

/// Which plugin has to be on for each tool, and whether it only reads.
const TOOLS: [(&str, &str, bool); 7] = [
    ("list_events", "calendar", true),
    ("add_event", "calendar", false),
    ("list_reminders", "reminders", true),
    ("add_reminder", "reminders", false),
    ("list_notes", "notes", true),
    ("read_note", "notes", true),
    ("add_to_note", "notes", false),
];

fn tools(choices: &Choices) -> Vec<Value> {
    let text = |about: &str| json!({ "type": "string", "description": about });
    let repeat = json!({ "type": "string", "enum": Repeat::NAMES });
    let all = TOOLS.iter().filter(|(_, plugin, _)| choices.on(plugin));
    all.map(|(name, _, reads)| {
        let (title, about, needed, arguments) = match *name {
            "list_events" => (
                "Look at the calendar",
                "The user's appointments in Eden's own calendar and in the calendars connected to it.",
                json!([]),
                json!({
                    "from": text("The first day, as YYYY-MM-DD. Today if left out"),
                    "days": { "type": "integer", "description": "How many days, 7 if left out" },
                }),
            ),
            "add_event" => (
                "Add an event",
                "Add an event to Eden's own calendar.",
                json!(["title", "start"]),
                json!({
                    "title": text("What it is"),
                    "start": text("YYYY-MM-DD HH:MM, or YYYY-MM-DD for a whole day"),
                    "end": text("The same way. One hour later if left out"),
                    "place": text("Where it is"),
                    "notes": text("Anything else"),
                    "repeat": repeat,
                    "until": text("The last day it repeats on, as YYYY-MM-DD"),
                }),
            ),
            "list_reminders" => (
                "Look at the reminders",
                "The reminders that are still to come.",
                json!([]),
                json!({}),
            ),
            "add_reminder" => (
                "Set a reminder",
                "Eden says it aloud and shows it at that time.",
                json!(["text", "at"]),
                json!({
                    "text": text("What to remind of"),
                    "at": text("YYYY-MM-DD HH:MM"),
                    "repeat": repeat,
                }),
            ),
            "list_notes" => (
                "List the notes",
                "The titles of the user's notes and lists.",
                json!([]),
                json!({}),
            ),
            "read_note" => (
                "Read a note",
                "The text of one note or list.",
                json!(["title"]),
                json!({ "title": text("Which one") }),
            ),
            _ => (
                "Add to a note",
                "Add lines to a note or list, which is made if there is none.",
                json!(["title", "text"]),
                json!({
                    "title": text("Which one, such as Shopping"),
                    "text": text("What to add, one thing on each line"),
                }),
            ),
        };
        json!({
            "name": name, "title": title, "description": about,
            "inputSchema": { "type": "object", "properties": arguments, "required": needed },
            "annotations": {
                "title": title, "readOnlyHint": reads, "destructiveHint": false, "openWorldHint": false,
            },
        })
    })
    .collect()
}

/// Returns what to answer, and whether anything has changed.
fn call(
    notebook: &Notebook,
    choices: &Choices,
    name: &str,
    arguments: &Value,
) -> Result<(String, bool)> {
    let text = |key: &str| {
        let text = arguments[key].as_str().unwrap_or_default();
        text.trim().to_owned()
    };
    let (_, plugin, reads) = TOOLS
        .iter()
        .find(|(tool, ..)| *tool == name)
        .context("There is no such tool")?;
    ensure!(
        choices.claude,
        "The user has not allowed this in Eden, on the page Connectors in its settings"
    );
    ensure!(
        choices.on(plugin),
        "The user has switched off this plugin in Eden"
    );
    let repeat = || match text("repeat").as_str() {
        "" => Ok(Repeat::Never),
        name => Repeat::parse(name).context("It cannot repeat like that"),
    };
    let said = match name {
        "list_events" => {
            let days = arguments["days"].as_i64().unwrap_or(7);
            let web = eden_web::Web::new(Vec::new());
            calendar::as_text(&Calendars::default(), &web, notebook, &text("from"), days).0
        }
        "add_event" => {
            let start = text("start");
            let event = notebook.save_event(Entry {
                title: text("title"),
                place: text("place"),
                notes: text("notes"),
                all_day: start.len() == 10,
                end: text("end"),
                repeat: repeat()?,
                until: text("until"),
                start,
                ..Default::default()
            })?;
            let first = event.first().map(|e| calendar::when(&e));
            format!("Added: {}, {}", event.title, first.unwrap_or_default())
        }
        "list_reminders" => {
            let coming = notebook.reminders()?.into_iter();
            let lines: Vec<_> = coming
                .filter_map(|r| Some((r.due?, r)))
                .map(|(due, r)| match r.repeat {
                    Repeat::Never => format!("- {}: {}", clock::full(due), r.text),
                    repeat => format!("- {}, {}: {}", clock::full(due), repeat.name(), r.text),
                })
                .collect();
            match lines.is_empty() {
                true => "No reminder is set.".into(),
                false => lines.join("\n"),
            }
        }
        "add_reminder" => {
            let at = Local::parse(&text("at")).and_then(Local::moment);
            let at = at.context("Give the time as YYYY-MM-DD HH:MM")?;
            let reminder = notebook.add_reminder(&text("text"), at, repeat()?)?;
            format!("Set for {}", clock::full(reminder.due.unwrap_or(at)))
        }
        "list_notes" => {
            let titles: Vec<_> = notebook.notes()?.into_iter().map(|n| n.title).collect();
            match titles.is_empty() {
                true => "There are no notes yet.".into(),
                false => titles.join("\n"),
            }
        }
        "read_note" => match notebook.note(&text("title"))? {
            Some(note) => format!("{}\n\n{}", note.title, note.text),
            None => bail!("There is no note with this title"),
        },
        _ => {
            let note = notebook.add_to_note(&text("title"), &text("text"))?;
            format!("Added to \"{}\"", note.title)
        }
    };
    Ok((said, !reads))
}

/// Answers Claude until it has had enough.
pub fn run() -> Result<()> {
    let choices = || settings::load().map(|s| s.choices());
    let notebook = Notebook::open(&settings::data_dir()?.join("memory.db"))?;
    let offer = Offer {
        about: ABOUT,
        // Without the user's permission there is still a list, so that Claude can
        // say what is missing.
        tools: &|| choices().map_or_else(|_| Vec::new(), |c| tools(&c)),
        call: &|name, arguments| {
            // The user can change this at any time.
            let result = choices().and_then(|c| call(&notebook, &c, name, arguments));
            let (said, changed) = result.map_err(|e| format!("{e:#}."))?;
            if changed {
                let eden = std::env::current_exe();
                let _ = eden.and_then(|eden| Command::new(eden).arg(REFRESH_FLAG).spawn());
            }
            Ok(said)
        },
    };
    serve(std::io::stdin().lock(), std::io::stdout().lock(), &offer);
    Ok(())
}

/// What the user can run to add Eden to Claude Code.
pub fn command(eden: &Path) -> String {
    format!(
        "claude mcp add --scope user eden -- \"{}\" {FLAG}",
        eden.display()
    )
}

/// Makes the extension that adds Eden to the Claude app.
pub fn extension(eden: &Path, folder: &Path) -> Result<PathBuf> {
    let about = "Your calendar, reminders and notes in Eden, the voice assistant on this computer.";
    let offered: Vec<_> = tools(&settings::parse("")?.choices())
        .iter()
        .map(|t| json!({ "name": t["name"], "description": t["description"] }))
        .collect();
    let manifest = json!({
        "manifest_version": "0.3",
        "name": "eden",
        "display_name": "Eden",
        "version": env!("CARGO_PKG_VERSION"),
        "description": about,
        "author": { "name": "Eden" },
        "homepage": "https://github.com/Muammal/EDEN",
        "license": "GPL-3.0-only",
        "icon": "icon.png",
        "server": {
            "type": "binary",
            "entry_point": "server/eden.txt",
            // Eden is already here, so the extension only says where.
            "mcp_config": { "command": eden, "args": [FLAG], "env": {} },
        },
        "tools": offered,
        "compatibility": { "platforms": ["win32"] },
    });
    let path = folder.join("Eden.mcpb");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path)?);
    let options = zip::write::SimpleFileOptions::default();
    for (name, bytes) in [
        ("manifest.json", serde_json::to_vec_pretty(&manifest)?),
        ("icon.png", include_bytes!("../icons/icon.png").to_vec()),
        (
            "server/eden.txt",
            b"This extension starts the Eden that is installed on this computer.\r\n".to_vec(),
        ),
    ] {
        zip.start_file(name, options)?;
        zip.write_all(&bytes)?;
    }
    zip.finish()?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_can_add_but_only_if_it_may() {
        let book = Notebook::in_memory();
        let mut choices = settings::parse("").unwrap().choices();
        let event = json!({ "title": "Dentist", "start": "2027-03-05 15:00" });
        let refused = call(&book, &choices, "add_event", &event).unwrap_err();
        assert!(refused.to_string().contains("not allowed this"));
        choices.claude = true;
        let ask = |choices: &Choices, name: &str, arguments: Value| {
            call(&book, choices, name, &arguments).map_err(|e| e.to_string())
        };
        let added = ask(&choices, "add_event", event).unwrap();
        assert_eq!(
            added,
            (
                "Added: Dentist, Friday, 2027-03-05, 15:00 to 16:00".into(),
                true
            )
        );
        let seen = ask(&choices, "list_events", json!({ "from": "2027-03-01" })).unwrap();
        assert!(seen.0.contains("Dentist") && !seen.1);
        ask(
            &choices,
            "add_to_note",
            json!({ "title": "Shopping", "text": "Milk" }),
        )
        .unwrap();
        let note = ask(&choices, "read_note", json!({ "title": "shopping list" })).unwrap();
        assert_eq!(note.0, "Shopping\n\nMilk");
        let old = json!({ "text": "x", "at": "2020-01-01 10:00" });
        assert!(ask(&choices, "add_reminder", old).is_err());
        assert!(ask(&choices, "format", json!({})).is_err());
        assert_eq!(tools(&choices).len(), TOOLS.len());
        choices.switch("notes", false);
        assert_eq!(tools(&choices).len(), TOOLS.len() - 3);
        assert!(ask(&choices, "list_notes", json!({})).is_err());
    }

    #[test]
    fn the_extension_says_where_eden_is() {
        let folder = std::env::temp_dir().join(format!("eden-claude-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let eden = Path::new("C:\\Program Files\\Eden\\eden.exe");
        let path = extension(eden, &folder).unwrap();
        let mut zip = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
        let manifest: Value =
            serde_json::from_reader(zip.by_name("manifest.json").unwrap()).unwrap();
        let start = &manifest["server"]["mcp_config"];
        assert_eq!(
            (&start["command"], &start["args"][0]),
            (&json!(eden), &json!("--mcp"))
        );
        drop(zip);
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(command(eden).ends_with("eden -- \"C:\\Program Files\\Eden\\eden.exe\" --mcp"));
    }
}
