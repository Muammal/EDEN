use super::*;
use std::cell::{Cell, RefCell};
use std::time::Instant;

fn item(id: &str, role: &str, name: &str, actions: &[&str]) -> Item {
    Item {
        id: id.into(),
        role: role.into(),
        name: name.into(),
        actions: actions.iter().map(|a| a.to_string()).collect(),
        ..Item::default()
    }
}

fn items() -> Vec<Item> {
    vec![
        item("@e1", "textbox", "Message", &["set_text"]),
        item("@e2", "button", "Send", &["press"]),
        item("@e3", "button", "Bold", &["press"]),
        Item {
            protected: true,
            ..item("@e4", "textbox", "Password", &["set_text"])
        },
    ]
}

#[derive(Default)]
struct Fake {
    acted: RefCell<Vec<String>>,
    looks: Cell<usize>,
    /// From this look on, the Send button is something else.
    changes_at: Option<usize>,
}

impl Hands for Fake {
    fn look(&self) -> anyhow::Result<View> {
        self.looks.set(self.looks.get() + 1);
        let mut items = items();
        if self.changes_at.is_some_and(|n| self.looks.get() >= n) {
            items[1].name = "Send to everyone".into();
        }
        Ok(View {
            state: String::new(),
            taken: Instant::now(),
            items,
        })
    }
    fn act(&self, _: &View, item: &Item, action: &Action) -> anyhow::Result<()> {
        self.acted.borrow_mut().push(in_words(action, item));
        Ok(())
    }
}

fn act(id: &str, action: &str) -> Call {
    Call {
        name: "act".into(),
        arguments: json!({ "ref": id, "action": action, "text": "Hi" }),
    }
}

fn finish() -> Call {
    Call {
        name: "finish".into(),
        arguments: json!({ "done": true, "report": "All good." }),
    }
}

/// Runs a job whose model makes these calls in turn. Returns the report and
/// the questions that were asked.
fn run(hands: &Fake, delicate: bool, answer: bool, calls: Vec<Call>) -> (String, Vec<Question>) {
    let calls = RefCell::new(calls.into_iter());
    let asked = RefCell::new(Vec::new());
    let report = Job {
        task: "Say hi",
        words: "",
        app: "chat",
        title: "Ada - chat",
        delicate,
        minimized: false,
        web: false,
        hands,
        model: &|_, _| Ok(calls.borrow_mut().next().into_iter().collect()),
        allowed: &|question| {
            asked.borrow_mut().push(question);
            answer
        },
        note: &|_, _| {},
        cancelled: &|| false,
        settle: Duration::ZERO,
    }
    .run();
    let asked = asked.into_inner();
    // What happens inside a window is never allowed by voice.
    assert!(asked.iter().all(|q| q.aloud.is_empty()));
    (report, asked)
}

#[test]
fn harmless_steps_run_and_sending_needs_a_click() {
    let hands = Fake::default();
    let (report, asked) = run(
        &hands,
        false,
        true,
        vec![
            act("@e1", "type"),
            act("@e3", "press"),
            act("@e2", "press"),
            finish(),
        ],
    );
    assert!(report.starts_with("Finished."), "{report}");
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].title, "Press “Send” in “Ada - chat”?");
    assert_eq!(asked[0].detail, "Eden wrote: Hi");
    assert_eq!(
        *hands.acted.borrow(),
        ["Type in “Message”", "Press “Bold”", "Press “Send”"]
    );
}

#[test]
fn a_refusal_ends_the_task_without_acting() {
    let hands = Fake::default();
    let (report, _) = run(&hands, false, false, vec![act("@e2", "press"), finish()]);
    assert!(report.contains("did not allow"), "{report}");
    assert!(hands.acted.borrow().is_empty());
}

#[test]
fn approval_is_void_if_the_button_changed() {
    let hands = Fake {
        changes_at: Some(2),
        ..Fake::default()
    };
    run(&hands, false, true, vec![act("@e2", "press"), finish()]);
    assert!(hands.acted.borrow().is_empty());
}

#[test]
fn passwords_are_never_typed_and_delicate_windows_always_ask() {
    let hands = Fake::default();
    run(
        &hands,
        false,
        true,
        vec![act("@e4", "type"), act("@e99", "press"), finish()],
    );
    assert!(hands.acted.borrow().is_empty());
    let (_, asked) = run(&hands, true, true, vec![act("@e3", "press"), finish()]);
    assert_eq!(asked.len(), 1);
}

#[test]
fn a_model_that_goes_in_circles_is_stopped() {
    let hands = Fake::default();
    let (report, _) = run(&hands, false, true, vec![act("@e3", "press"); 12]);
    assert!(report.contains("repeated"), "{report}");
    assert_eq!(hands.acted.borrow().len(), 3);
    let (report, _) = run(&Fake::default(), false, true, vec![]);
    assert!(report.contains("no clear next step"), "{report}");
}

#[test]
fn serious_labels_are_recognised() {
    let button = |name: &str| is_serious(&item("@e1", "button", name, &["press"]));
    for name in [
        "Send",
        "Delete permanently",
        "Don't save",
        "Place order",
        "OK",
        "Sign in",
        "إرسال",
        "Löschen",
        "",
        "✕",
    ] {
        assert!(button(name), "{name}");
    }
    for name in ["Bold", "Next", "Save", "Search", "Five", "7", "Settings"] {
        assert!(!button(name), "{name}");
    }
}

struct Site {
    acted: RefCell<Vec<String>>,
    moves: bool,
}

impl Hands for Site {
    fn look(&self) -> anyhow::Result<View> {
        let items = vec![
            item("@e1", "searchbox", "Search", &["set_text", "press"]),
            item("@e2", "textbox", "Your message", &["set_text", "press"]),
            item("@e3", "link", "Blog post about cells", &["press"]),
            item("@e4", "link", "Order now", &["press"]),
            item("@e5", "button", "Post", &["press"]),
        ];
        Ok(View {
            state: String::new(),
            taken: Instant::now(),
            items,
        })
    }
    fn act(&self, _: &View, item: &Item, action: &Action) -> anyhow::Result<()> {
        self.acted.borrow_mut().push(in_words(action, item));
        Ok(())
    }
    fn back(&self) -> anyhow::Result<()> {
        self.acted.borrow_mut().push("Back".into());
        Ok(())
    }
    fn text(&self) -> anyhow::Result<String> {
        Ok("Cells are small.\n\nPlants have walls.".into())
    }
    fn title(&self) -> Option<String> {
        let moved = self.moves && self.acted.borrow().iter().any(|a| a.contains("Blog"));
        Some(if moved { "Shop" } else { "Cells" }.into())
    }
}

/// Searching, following links and going back need no click, also with full
/// access. Sending and ordering always do.
#[test]
fn on_the_web_only_serious_steps_ask() {
    let site = Site {
        acted: RefCell::default(),
        moves: false,
    };
    let back = Call {
        name: "go_back".into(),
        arguments: json!({}),
    };
    let all = [
        act("@e1", "enter"),
        act("@e3", "press"),
        back,
        act("@e2", "enter"),
        act("@e4", "press"),
        act("@e5", "press"),
        finish(),
    ];
    let calls = RefCell::new(all.into_iter());
    let asked = RefCell::new(Vec::new());
    let report = Job {
        task: "Look around",
        words: "",
        app: "Eden's browser",
        title: "Cells",
        delicate: false,
        minimized: false,
        web: true,
        hands: &site,
        model: &|_, functions| {
            assert!(functions.to_string().contains("go_back"));
            Ok(calls.borrow_mut().next().into_iter().collect())
        },
        allowed: &|question| {
            assert!(question.click && question.note.contains("page"));
            asked.borrow_mut().push(question.title);
            true
        },
        note: &|_, _| (),
        cancelled: &|| false,
        settle: Duration::ZERO,
    }
    .run();
    assert!(report.starts_with("Finished"), "{report}");
    assert_eq!(site.acted.borrow().len(), 6);
    assert_eq!(
        asked.take(),
        [
            "Type in “Your message” and press Enter in “Cells”?",
            "Press “Order now” in “Cells”?",
            "Press “Post” in “Cells”?"
        ]
    );
}

/// The question names the page that is open by then, and a yes is only for that one.
#[test]
fn a_question_is_about_the_page_that_is_open() {
    let site = Site {
        acted: RefCell::default(),
        moves: true,
    };
    let read = Call {
        name: "read_text".into(),
        arguments: json!({ "about": "walls" }),
    };
    let all = [read, act("@e3", "press"), act("@e4", "press"), finish()];
    let calls = RefCell::new(all.into_iter());
    let told = RefCell::new(Vec::new());
    let report = Job {
        task: "Look around",
        words: "Look around and read",
        app: "Eden's browser",
        title: "Cells",
        delicate: false,
        minimized: false,
        web: true,
        hands: &site,
        model: &|messages, _| {
            told.borrow_mut().push(messages[1].text.clone());
            Ok(calls.borrow_mut().next().into_iter().collect())
        },
        allowed: &|question| {
            assert_eq!(question.title, "Press “Order now” in “Shop”?");
            // Meanwhile the page goes somewhere else.
            site.acted.borrow_mut().clear();
            true
        },
        note: &|_, _| (),
        cancelled: &|| false,
        settle: Duration::ZERO,
    }
    .run();
    assert!(report.starts_with("Finished"), "{report}");
    assert!(site.acted.borrow().is_empty());
    let told = told.take();
    assert!(told[0].contains("Look around and read") && !told[0].contains("Plants"));
    assert!(told[1].contains("Plants have walls.") && !told[2].contains("Plants"));
    assert!(told[3].contains("another page is open now"));
}

#[test]
fn long_texts_are_read_in_parts() {
    let text = format!("Start\n{}\nWalls\nEnd", "word\n".repeat(2000));
    let first = excerpt(&text, "");
    assert!(first.starts_with("Start") && first.contains("There is more"));
    assert!(excerpt(&text, "walls").ends_with("Walls\nEnd"));
    assert!(excerpt(&text, "roof").starts_with("(These words are not"));
}

#[test]
fn the_window_is_described_briefly() {
    let mut all = vec![
        item("@e1", "titlebar", "Chat", &[]),
        Item {
            depth: 1,
            ..item("@e2", "button", "Close", &["press"])
        },
    ];
    all.extend(items());
    all.push(Item {
        states: vec!["offscreen".into()],
        ..item("@e9", "text", "Far below", &[])
    });
    let text = describe(&all, None, false, false);
    assert_eq!(
        text,
        "@e1 textbox \"Message\" [type]\n@e2 button \"Send\" [press]\n@e3 button \"Bold\" [press]\n\
         @e4 textbox \"Password\" (secret, hidden) [type]\n"
    );
    assert_eq!(
        describe(&all, Some("below"), false, false),
        "@e9 text \"Far below\"\n"
    );
    let many: Vec<Item> = (0..2000)
        .map(|i| item(&format!("@e{i}"), "text", "Some words", &[]))
        .collect();
    let text = describe(&many, None, false, false);
    assert!(text.len() < VIEW_CHARS + 100 && text.ends_with("use look_for)"));
}

#[test]
fn a_button_that_worked_is_not_pressed_again_by_mistake() {
    let press = || act("@e2", "press");
    let hands = Fake::default();
    run(&hands, false, true, vec![press(), press(), finish()]);
    assert_eq!(hands.acted.borrow().len(), 1);

    // Insisting works, for tasks that need it twice.
    let hands = Fake::default();
    run(
        &hands,
        false,
        true,
        vec![press(), press(), press(), finish()],
    );
    assert_eq!(hands.acted.borrow().len(), 2);
}
