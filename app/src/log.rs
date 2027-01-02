//! The running log of an answer: one line for each thing that Eden does on the
//! way, with what there is to see when the user opens it.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

/// This much of what a line opens to is kept.
const DETAIL_CHARS: usize = 6000;
const ABOUT_CHARS: usize = 160;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    #[default]
    Running,
    Done,
    Failed,
    /// The user did not allow it.
    Refused,
    /// The answer ended before it was done.
    Stopped,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Act {
    /// Chooses the drawing: "web", "file", "plan", "you" and so on.
    pub kind: String,
    pub title: String,
    pub about: String,
    pub detail: String,
    pub state: State,
    /// How long it took, without the time the user needed to answer.
    pub ms: u64,
    /// Where in the answer it happened, in UTF-16 units, as JavaScript counts.
    pub at: usize,
    /// The detail shows what changes in a file, line by line.
    pub diff: bool,
    /// The steps of a plan, and how many are done.
    pub steps: Vec<String>,
    pub done: usize,
    /// The file change that can be undone, by its number in the store.
    pub change: Option<i64>,
    pub undone: bool,
    /// The name of the document that was made, which the user can open.
    pub file: String,
}

impl Act {
    pub fn new(kind: &str, title: &str, about: &str) -> Self {
        let about = about.split_whitespace().collect::<Vec<_>>().join(" ");
        Self {
            kind: kind.into(),
            title: title.into(),
            about: short(&about, ABOUT_CHARS),
            ..Self::default()
        }
    }

    /// The line for a tool, or `None` if it writes its own or is not worth one.
    pub fn of(tool: &str, arguments: &Value) -> Option<Self> {
        let text = |key: &str| arguments[key].as_str().unwrap_or_default().trim();
        let all = |key: &str| {
            let all = arguments[key].as_array().into_iter().flatten();
            let all: Vec<_> = all.filter_map(Value::as_str).collect();
            all.join(", ")
        };
        let changes = arguments["number"].as_i64().is_some_and(|n| n != 0);
        let (kind, title, about) = match tool {
            "web_search" => {
                let news = arguments["news"].as_bool().unwrap_or_default();
                let title = if news {
                    "Search the news"
                } else {
                    "Search the web"
                };
                let mut about = text("query").to_owned();
                if let Some(since) = eden_web::Since::named(text("since")) {
                    about += &format!(", last {}", since.name());
                }
                if !text("site").is_empty() {
                    about += &format!(", on {}", eden_web::site(text("site")));
                }
                ("web", title, about)
            }
            "research" => ("web", "Research", all("searches")),
            "read_page" => ("web", "Read", eden_web::site(text("url")).to_owned()),
            "show_pictures" => ("picture", "Look for pictures", text("of").into()),
            "get_weather" => ("weather", "Check the weather", text("place").into()),
            "convert_money" => {
                let amount = arguments["amount"].as_f64().unwrap_or(1.0);
                let about = format!("{amount} {} to {}", text("from"), text("to"));
                ("money", "Convert", about)
            }
            "open_app" => ("open", "Open", text("name").into()),
            "open_website" => ("open", "Open", text("url").into()),
            "open_file" => ("open", "Open", text("path").into()),
            "find_files" => ("file", "Look for files", text("name").into()),
            "list_folder" => ("file", "Look in", text("path").into()),
            "search_folders" => ("file", "Search your folders", text("words").into()),
            "read_file" => ("file", "Read", text("path").into()),
            "write_file" => ("file", "Write", text("path").into()),
            "make_document" => {
                let name = text("name").rsplit(['/', '\\']).next();
                ("file", "Create", name.unwrap_or_default().into())
            }
            "edit_file" => ("file", "Change", text("path").into()),
            "show_where" => ("screen", "Point at", all("names")),
            "look_at_screen" => ("screen", "Look at", String::new()),
            "look_again" => ("picture", "Look at your picture", String::new()),
            "show_page" => ("web", "Show", eden_web::site(text("url")).to_owned()),
            "use_browser" => {
                let site = match text("url") {
                    "" => "the open page",
                    url => eden_web::site(url),
                };
                ("web", "Work on", site.to_owned())
            }
            "read_browser" => ("web", "Read", "the open page".into()),
            "use_app" => ("screen", "Work in", text("app").into()),
            "media" => ("sound", "Control the music", String::new()),
            "set_volume" => ("sound", "Look at the volume", String::new()),
            "remember" => ("note", "Remember", text("fact").into()),
            "forget" => ("note", "Forget", String::new()),
            "set_reminder" => ("time", "Set a reminder", text("text").into()),
            "list_reminders" => ("time", "Look at your reminders", String::new()),
            "cancel_reminder" => ("time", "Cancel a reminder", String::new()),
            "focus_timer" if text("action") == "stop" => {
                ("time", "Stop the focus timer", String::new())
            }
            "focus_timer" => ("time", "Start a focus timer", String::new()),
            "look_at_calendar" => ("calendar", "Look at your calendar", text("from").into()),
            "save_event" if changes => ("calendar", "Change an event", text("title").into()),
            "save_event" => ("calendar", "Add an event", text("title").into()),
            "remove_event" => ("calendar", "Remove an event", String::new()),
            "notes" => {
                let title = match text("action") {
                    "read" => "Read a note",
                    "add" => "Add to a note",
                    "strike" => "Cross off a note",
                    _ => "Look at your notes",
                };
                ("note", title, text("title").into())
            }
            "use_connector" => ("service", "Use", text("tool").into()),
            "use_skill" => ("think", "Use the skill", text("name").into()),
            _ => return None,
        };
        Some(Self::new(kind, title, &about))
    }
}

/// At most this many characters, with a mark where something is missing.
pub fn short(text: &str, limit: usize) -> String {
    match text.char_indices().nth(limit) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text.to_owned(),
    }
}

/// Did the tool say that it could not do it?
pub fn went_wrong(result: &str) -> bool {
    const STARTS: [&str; 17] = [
        "That did not work",
        "There is no ",
        "No installed app",
        "No open window",
        "No picture is shown",
        "No skill called",
        "Nothing was opened",
        "Nothing visible",
        "Only ",
        "Give ",
        "Say what",
        "Eden never",
        "Eden cannot",
        "Reminders can only",
        "Events can only",
        "The action must",
        "It does not take place",
    ];
    STARTS.iter().any(|start| result.starts_with(start)) || result.contains(" reported a problem: ")
}

/// Why something that should work did not. A wish that Eden cannot fulfil, or a
/// mistake of the language model, is no such problem.
pub fn problem(result: &str) -> Option<&str> {
    let why = result.strip_prefix("That did not work: ");
    let why = why.or_else(|| Some(result.split_once(" reported a problem: ")?.1));
    why.map(|why| why.lines().next().unwrap_or_default().trim_end_matches('.'))
}

/// Keeps the log of one turn, and passes on every change to it.
pub struct Log<'a> {
    acts: RefCell<Vec<Act>>,
    /// The line of the tool that runs now, since when, and how long of that the
    /// user was thinking.
    open: Cell<Option<(usize, Instant, Duration)>>,
    tell: &'a dyn Fn(usize, Act),
}

impl<'a> Log<'a> {
    pub fn new(tell: &'a dyn Fn(usize, Act)) -> Self {
        Self {
            acts: RefCell::default(),
            open: Cell::new(None),
            tell,
        }
    }

    /// Adds a line, and returns its number.
    pub fn add(&self, act: Act) -> usize {
        let number = self.acts.borrow().len();
        self.acts.borrow_mut().push(act.clone());
        (self.tell)(number, act);
        number
    }

    /// Adds a line for something that is already over.
    pub fn add_done(&self, mut act: Act) {
        act.state = State::Done;
        act.detail = short(&act.detail, DETAIL_CHARS);
        self.add(act);
    }

    pub fn update(&self, number: usize, change: impl FnOnce(&mut Act)) {
        let mut acts = self.acts.borrow_mut();
        let Some(act) = acts.get_mut(number) else {
            return;
        };
        let before = act.clone();
        change(act);
        act.detail = short(&act.detail, DETAIL_CHARS);
        let new = (*act != before).then(|| act.clone());
        drop(acts);
        if let Some(act) = new {
            (self.tell)(number, act);
        }
    }

    /// Something begins that the next calls are about.
    pub fn begin(&self, act: Act) -> usize {
        let number = self.add(act);
        self.open
            .set(Some((number, Instant::now(), Duration::ZERO)));
        number
    }

    /// Changes the line of what is being done now, if there is one.
    pub fn now(&self, change: impl FnOnce(&mut Act)) {
        if let Some((number, ..)) = self.open.get() {
            self.update(number, change);
        }
    }

    /// What the line opens to.
    pub fn detail(&self, text: impl Into<String>) {
        self.now(|act| act.detail = text.into());
    }

    pub fn waited(&self, time: Duration) {
        if let Some((number, since, waited)) = self.open.get() {
            self.open.set(Some((number, since, waited + time)));
        }
    }

    pub fn end(&self, state: State) {
        let Some((number, since, waited)) = self.open.take() else {
            return;
        };
        let time = since.elapsed().saturating_sub(waited);
        self.update(number, |act| {
            act.state = state;
            act.ms = time.as_millis() as u64;
        });
    }

    #[cfg(test)]
    pub fn all(&self) -> Vec<Act> {
        self.acts.borrow().clone()
    }
}

/// What changes between two texts, line by line, with a little of what is
/// around it. Every line begins with "+ ", "- " or two spaces.
pub fn diff(before: &str, after: &str) -> String {
    const AROUND: usize = 2;
    const LARGEST: usize = 4_000_000;
    let (a, b): (Vec<_>, Vec<_>) = (before.lines().collect(), after.lines().collect());
    let same = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let rest = a.len().min(b.len()) - same;
    let ends = a.iter().rev().zip(b.iter().rev());
    let end = ends.take(rest).take_while(|(x, y)| x == y).count();
    let (old, new) = (&a[same..a.len() - end], &b[same..b.len() - end]);

    let mut lines: Vec<(char, &str)> = a[..same].iter().map(|l| (' ', *l)).collect();
    if old.len().saturating_mul(new.len()) > LARGEST {
        lines.extend(old.iter().map(|l| ('-', *l)));
        lines.extend(new.iter().map(|l| ('+', *l)));
    } else {
        // How many lines the rest of both texts have in common, from i and j on.
        let wide = new.len() + 1;
        let mut common = vec![0u32; (old.len() + 1) * wide];
        for i in (0..old.len()).rev() {
            for j in (0..new.len()).rev() {
                common[i * wide + j] = match old[i] == new[j] {
                    true => common[(i + 1) * wide + j + 1] + 1,
                    false => common[(i + 1) * wide + j].max(common[i * wide + j + 1]),
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < old.len() || j < new.len() {
            let both = i < old.len() && j < new.len();
            if both && old[i] == new[j] {
                lines.push((' ', old[i]));
                (i, j) = (i + 1, j + 1);
            } else if j == new.len()
                || (both && common[(i + 1) * wide + j] >= common[i * wide + j + 1])
            {
                lines.push(('-', old[i]));
                i += 1;
            } else {
                lines.push(('+', new[j]));
                j += 1;
            }
        }
    }
    lines.extend(a[a.len() - end..].iter().map(|l| (' ', *l)));

    let changed: Vec<bool> = lines.iter().map(|(sign, _)| *sign != ' ').collect();
    let near = |i: usize| {
        let to = (i + AROUND + 1).min(lines.len());
        changed[i.saturating_sub(AROUND)..to].contains(&true)
    };
    let mut text = String::new();
    let mut gap = false;
    for (i, (sign, line)) in lines.iter().enumerate() {
        if near(i) {
            text += &format!("{sign} {line}\n");
            gap = false;
        } else if !gap {
            text += "…\n";
            gap = true;
        }
    }
    text.truncate(text.trim_end_matches('\n').len());
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn shows_only_what_changes_in_a_file() {
        assert_eq!(diff("", "One\nTwo"), "+ One\n+ Two");
        let before = "a\nb\nc\nd\ne\nf\ng";
        assert_eq!(
            diff(before, "a\nb\nc\nD\nnew\ne\nf\ng"),
            "…\n  b\n  c\n- d\n+ D\n+ new\n  e\n  f\n…"
        );
        assert_eq!(diff("a\nx\nb\ny", "x\ny"), "- a\n  x\n- b\n  y");
        assert_eq!(diff("a\n", "a\n"), "…");
        assert_eq!(diff("a", ""), "- a");
    }

    #[test]
    fn a_line_is_told_when_it_begins_and_when_it_ends() {
        let told = RefCell::new(Vec::new());
        let tell = |number, act: Act| told.borrow_mut().push((number, act.state, act.detail));
        let log = Log::new(&tell);
        log.detail("for nobody");
        log.begin(Act::of("web_search", &json!({ "query": " tea \n shops " })).unwrap());
        log.detail("found");
        log.detail("found");
        log.end(State::Done);
        log.end(State::Failed);
        assert_eq!(log.all()[0].about, "tea shops");
        let told = told.borrow();
        let states: Vec<_> = told.iter().map(|(n, s, d)| (*n, *s, d.as_str())).collect();
        assert_eq!(
            states,
            [
                (0, State::Running, ""),
                (0, State::Running, "found"),
                (0, State::Done, "found")
            ]
        );
    }

    #[test]
    fn says_when_something_went_wrong() {
        assert!(went_wrong("That did not work: no."));
        assert!(went_wrong("Gmail reported a problem: busy."));
        assert!(!went_wrong("Done: Open Notepad."));
        assert!(!went_wrong("No reminders are set."));
    }
}
