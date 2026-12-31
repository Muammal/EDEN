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
        app: "chat",
        title: "Ada - chat",
        delicate,
        minimized: false,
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
    let text = describe(&all, None, false);
    assert_eq!(
        text,
        "@e1 textbox \"Message\" [type]\n@e2 button \"Send\" [press]\n@e3 button \"Bold\" [press]\n\
         @e4 textbox \"Password\" (password, hidden) [type]\n"
    );
    assert_eq!(
        describe(&all, Some("below"), false),
        "@e9 text \"Far below\"\n"
    );
    let many: Vec<Item> = (0..2000)
        .map(|i| item(&format!("@e{i}"), "text", "Some words", &[]))
        .collect();
    let text = describe(&many, None, false);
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
