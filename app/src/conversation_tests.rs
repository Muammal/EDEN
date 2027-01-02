use super::*;
use std::sync::Mutex;

#[derive(Clone, Default)]
struct Stage(Arc<Mutex<Vec<String>>>, Arc<AtomicU32>);

impl Stage {
    fn note(&self, text: String) {
        self.0.lock().unwrap().push(text);
    }
    /// What happened since the last call.
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut self.0.lock().unwrap())
    }
}

struct FakeSpeech(Stage);

impl Speech for FakeSpeech {
    fn send(&mut self, turn: Turn, message: ToWorker) -> anyhow::Result<()> {
        self.0.note(match message {
            ToWorker::Transcribe(s) => format!("{turn} transcribe {}", s.len()),
            ToWorker::Speak(text) => format!("{turn} speak {text}"),
            ToWorker::Stop => format!("{turn} stop"),
            ToWorker::Voice(name, speed) => format!("{turn} voice {name} {speed}"),
        });
        Ok(())
    }
}

impl Drop for FakeSpeech {
    fn drop(&mut self) {
        self.0.note("unload".into());
    }
}

impl World for Stage {
    fn look(&self, look: Look, _: &str, _: bool) {
        self.note(format!("look {look:?}"));
    }
    fn found(&self, found: Option<&Found>, fresh: bool) {
        let cards = found.map_or(0, |f| f.cards.len());
        self.note(format!("island {cards} {fresh}"));
    }
    fn show(&self, show: Show) {
        match show {
            Show::Found { found, fresh } => {
                let has = |f: Found| f.cards.iter().filter(|c| c.picture.is_some()).count();
                self.note(format!("found {:?} {fresh}", found.map(has)));
            }
            Show::Opened { messages, .. } => self.note(format!("opened {}", messages.len())),
            Show::Request { text, .. } => self.note(format!("request {text}")),
            Show::Notice { needs_key, .. } => self.note(format!("notice {needs_key}")),
            Show::Done => self.note("done".into()),
            Show::Ask { id, question, .. } => self.note(format!("ask {id} {}", question.title)),
            Show::Selected { selected } => {
                self.note(format!("selected {:?}", selected.map(|s| s.text)))
            }
            Show::Draft { app } => self.note(format!("draft {app}")),
            Show::Settled => self.note("settled".into()),
            Show::Step { step } => self.note(format!("{step:?}")),
            _ => {}
        }
    }
    fn attention(&self) {
        self.note("attention".into());
    }
    fn muted(&self, _: bool) {}
    fn sound(&self, sound: Sound) {
        self.note(format!("sound {sound:?}"));
    }
    fn in_a_call(&self) -> bool {
        self.1.load(Ordering::SeqCst) > 0
    }
    fn remind(&self, id: i64, title: &str, _: &str) {
        self.note(format!("remind {id} {title}"));
    }
    fn brief(&self, text: &str) {
        self.note(format!("brief {text}"));
    }
    fn keep(&self, choices: &Choices) -> anyhow::Result<()> {
        self.note(format!("keep {:?}", choices.plugins_off));
        Ok(())
    }
    fn listener(&self, command: Command) {
        self.note(match command {
            Command::Expect(trigger, _) => format!("expect {trigger:?}"),
            other => format!("{other:?}"),
        });
    }
    fn log(&self, _: &str) {}
    fn start_speech(&self, _: u32, _: Sender<Input>) -> anyhow::Result<Box<dyn Speech>> {
        self.note("load".into());
        Ok(Box::new(FakeSpeech(self.clone())))
    }
    fn now(&self) -> String {
        "Monday".into()
    }
}

const DIRECT: Direct = Direct {
    act: |quick| match quick {
        Quick::Back => anyhow::bail!("there is no window in front"),
        Quick::Screenshot => Ok("Saved.".into()),
        _ => Ok(String::new()),
    },
    show: |names| Ok(names.iter().find(|n| *n == "export").cloned()),
    sight: || anyhow::bail!("there is no window in this test"),
};

fn choices() -> Choices {
    crate::settings::parse("").unwrap().choices()
}

fn typed(text: &str) -> Input {
    Input::Typed(Written {
        text: text.into(),
        ..Default::default()
    })
}

fn setup() -> (Conversation<Stage>, Stage, Receiver<Input>) {
    let stage = Stage::default();
    let (tx, rx) = channel();
    let config = Config {
        waiting: String::new(),
        interrupt_with_voice: true,
        unload_after: Duration::ZERO,
        choices: choices(),
        controller: None,
        direct: DIRECT,
        wake_model: Arc::new(|| {}),
        calendars: Arc::default(),
        connectors: Arc::new(crate::connectors::Connectors::empty()),
        shelf: Arc::new(Shelf::in_memory()),
        habits: Arc::new(Habits::in_memory()),
        replaced: Default::default(),
        attached: Default::default(),
        papers: Papers::in_memory(),
        browser: None,
    };
    (
        Conversation::new(
            stage.clone(),
            config,
            Brain::new(vec![]),
            Web::new(Vec::new()),
            Arc::new(Store::in_memory().unwrap()),
            Arc::new(Notebook::in_memory()),
            tx,
        ),
        stage,
        rx,
    )
}

fn from_worker(c: &mut Conversation<Stage>, message: FromWorker) {
    let (number, turn) = (c.speech_number, c.voice);
    c.handle(Input::Worker(number, Some((turn, message))));
}

/// Puts the conversation in the middle of answering `request`.
fn answering(c: &mut Conversation<Stage>, request: &str, pieces: &[&str]) {
    c.handle(Input::Ear(Event::Listening(Trigger::WakeWord)));
    c.handle(Input::Ear(Event::Heard(Trigger::WakeWord, vec![0.0; 10])));
    c.request = request.into();
    c.said = request.into();
    c.unheard = false;
    for p in pieces {
        c.handle(Input::Delta(c.turn, format!("{p} ")));
        c.handle(Input::Piece(c.turn, p.to_string()));
    }
    from_worker(c, FromWorker::Playing { headphones: true });
}

#[test]
fn a_whole_turn_then_follow_up_then_unload() {
    let (mut c, stage, _rx) = setup();
    answering(&mut c, "hi", &["Hello.", "How are you?"]);
    assert_eq!(
        stage.take(),
        [
            "look Listening",
            "sound Wake",
            "load",
            "look Thinking",
            "sound Heard",
            "1 transcribe 10",
            "expect More",
            "request hi",
            "1 speak Hello.",
            "1 speak How are you?",
            "look Speaking",
            "expect Interruption",
        ]
    );
    c.handle(Input::Answered(
        1,
        Reply::Said(Outcome::Answered("A".into())),
    ));
    from_worker(&mut c, FromWorker::Spoken);
    assert!(stage.take().is_empty(), "one sentence is still playing");
    from_worker(&mut c, FromWorker::Spoken);
    assert_eq!(stage.take(), ["StopExpecting", "done", "look Waiting"]);
    assert_eq!(c.history[1].text, "Hello. How are you? ");
    assert_eq!(c.store.messages(c.chat.unwrap()).unwrap().len(), 2);

    std::thread::sleep(ECHO);
    c.on_time();
    assert_eq!(stage.take(), ["expect FollowUp", "look Listening"]);
    c.handle(Input::Ear(Event::NoReply));
    c.on_time();
    assert_eq!(stage.take(), ["look Waiting", "unload"]);
}

#[test]
fn interrupting_silences_eden_and_remembers_what_was_heard() {
    let (mut c, stage, _rx) = setup();
    answering(&mut c, "tell me a story", &["Once.", "Upon.", "A time."]);
    from_worker(&mut c, FromWorker::Spoken);
    stage.take();
    c.handle(Input::Ear(Event::Listening(Trigger::Interruption)));
    assert_eq!(stage.take(), ["2 stop", "look Listening"]);
    c.handle(Input::Ear(Event::Heard(
        Trigger::Interruption,
        vec![0.0; 10],
    )));
    from_worker(&mut c, FromWorker::Text("What is the time?".into()));
    assert_eq!(c.history[1].text, "Once. Upon. —");
    let all = stage.take();
    assert!(all.contains(&"done".to_owned()), "{all:?}");
    // Leftovers of the old turn change nothing.
    c.handle(Input::Piece(1, "Late.".into()));
    c.handle(Input::Worker(
        c.speech_number,
        Some((1, FromWorker::Spoken)),
    ));
    c.handle(Input::Answered(1, Reply::Said(Outcome::Cancelled)));
    assert!(stage.take().is_empty());
}

#[test]
fn speech_for_somebody_else_is_ignored() {
    let (mut c, stage, _rx) = setup();
    c.handle(Input::Ear(Event::Listening(Trigger::FollowUp)));
    c.request = "dinner is ready".into();
    stage.take();
    c.handle(Input::Answered(1, Reply::NotForEden));
    assert_eq!(stage.take(), ["look Waiting"]);
    assert!(c.history.is_empty() && c.follow_up_at.is_none());
}

#[test]
fn explains_a_missing_key_out_loud() {
    let (mut c, stage, _rx) = setup();
    c.handle(Input::Ear(Event::Listening(Trigger::Hotkey)));
    c.unheard = true;
    stage.take();
    from_worker(&mut c, FromWorker::Text("What time is it?".into()));
    assert!(stage.take().join(" ").contains("Set API keys"));
    for _ in 0..c.pieces.len() {
        from_worker(&mut c, FromWorker::Spoken);
    }
    assert!(c.state == State::Waiting && c.history.is_empty());
}

#[test]
fn a_crashed_worker_is_reported_and_replaced() {
    let (mut c, stage, _rx) = setup();
    answering(&mut c, "hi", &["Hello."]);
    stage.take();
    c.handle(Input::Worker(c.speech_number, None));
    assert_eq!(
        stage.take(),
        [
            "unload",
            "done",
            "StopExpecting",
            "look Problem",
            "sound Problem"
        ]
    );
    c.handle(Input::Ear(Event::Listening(Trigger::WakeWord)));
    assert!(stage.take().contains(&"load".to_string()));
    // The old worker's end must not stop the new one.
    c.handle(Input::Worker(c.speech_number - 1, None));
    assert!(c.speech.is_some());
}

#[test]
fn muting_lets_the_reply_finish_but_does_not_reopen_the_microphone() {
    let (mut c, stage, _rx) = setup();
    answering(&mut c, "hi", &["Hello."]);
    c.handle(Input::Ear(Event::Muted));
    c.handle(Input::Answered(
        1,
        Reply::Said(Outcome::Answered("A".into())),
    ));
    stage.take();
    from_worker(&mut c, FromWorker::Spoken);
    assert_eq!(stage.take(), ["StopExpecting", "done", "look Muted"]);
    assert!(c.follow_up_at.is_none());
}

#[test]
fn gate_only_swallows_ignore() {
    let run = |parts: &[&str]| {
        let mut gate = Gate {
            open: false,
            held: String::new(),
        };
        let mut out: String = parts.iter().map(|p| gate.pass(p)).collect();
        let ignored = gate.is_ignore();
        out += &gate.release();
        (out, ignored)
    };
    assert_eq!(run(&["[ig", "nore]"]), (String::new(), true));
    assert_eq!(run(&["[Ignore]", " "]), (String::new(), true));
    assert_eq!(run(&["It", " is", " five."]), ("It is five.".into(), false));
    assert_eq!(run(&["[i"]), ("[i".into(), false));
}

#[test]
fn typing_answers_in_the_window_without_a_sound() {
    let (mut c, stage, _rx) = setup();
    c.handle(typed("hi"));
    // There is no model in this test, so Eden says that at once.
    assert_eq!(
        stage.take(),
        [
            "Cancel",
            "look Thinking",
            "request hi",
            "done",
            "notice true",
            "StopExpecting",
            "look Waiting"
        ]
    );
    assert!(c.speech.is_none() && c.follow_up_at.is_none());
}

#[test]
fn stopping_a_typed_answer_keeps_what_was_written() {
    let (mut c, stage, _rx) = setup();
    (c.typed, c.aloud, c.state) = (true, false, State::Thinking);
    c.request = "list".into();
    c.handle(Input::Delta(0, "One, two".into()));
    stage.take();
    c.handle(Input::Stop);
    assert_eq!(stage.take(), ["Cancel", "done", "look Waiting"]);
    assert_eq!(c.history[1].text, "One, two —");
    let chat = c.chat.unwrap();
    assert_eq!(c.store.messages(chat).unwrap()[1].text, "One, two");
    // Reopening the chat brings the memory back, and deleting it clears it.
    c.handle(Input::Open(None));
    assert!(c.history.is_empty());
    c.handle(Input::Open(Some(chat)));
    assert_eq!(c.history.len(), 2);
    c.store.delete(chat).unwrap();
    c.handle(Input::Deleted(chat));
    assert!(c.chat.is_none() && c.history.is_empty());
}

#[test]
fn typing_during_a_recording_drops_the_recording() {
    let (mut c, stage, _rx) = setup();
    c.handle(Input::Ear(Event::Listening(Trigger::WakeWord)));
    c.handle(typed("hi"));
    stage.take();
    c.handle(Input::Ear(Event::Heard(Trigger::WakeWord, vec![0.0; 10])));
    assert!(stage.take().is_empty());
}

#[test]
fn fills_the_pause_while_searching_but_does_not_remember_it() {
    let (mut c, stage, _rx) = setup();
    c.handle(Input::Ear(Event::Listening(Trigger::WakeWord)));
    c.handle(Input::Ear(Event::Heard(Trigger::WakeWord, vec![0.0; 10])));
    c.request = "news?".into();
    stage.take();
    c.handle(Input::Step(1, Step::Search("news".into())));
    c.handle(Input::Step(1, Step::Read("https://a.example".into())));
    assert_eq!(
        stage.take(),
        [
            "request news?",
            "1 speak Let me look that up.",
            "look Thinking",
            "Search(\"news\")",
            "look Thinking",
            "Read(\"https://a.example\")",
        ]
    );
    c.handle(Input::Delta(1, "Rain. More.".into()));
    c.handle(Input::Piece(1, "Rain.".into()));
    c.handle(Input::Piece(1, "More.".into()));
    from_worker(&mut c, FromWorker::Playing { headphones: false });
    from_worker(&mut c, FromWorker::Spoken);
    c.handle(Input::Ear(Event::Listening(Trigger::Hotkey)));
    assert_eq!(c.history[1].text, "Rain. —");
}

#[test]
fn overheard_speech_stays_out_of_the_chat_until_it_is_answered() {
    let (mut c, _stage, _rx) = setup();
    c.handle(Input::Ear(Event::Listening(Trigger::FollowUp)));
    c.request = "somebody else".into();
    c.handle(Input::Answered(1, Reply::NotForEden));
    assert!(c.chat.is_none() && c.store.chats().unwrap().is_empty());
}

/// The real speech worker and a real language model, out loud. Needs a built
/// eden.exe and an OpenAI-compatible server:
///
///     EDEN_LIVE_URL=http://127.0.0.1:11434/v1 EDEN_LIVE_MODEL=... \
///     cargo test --release -p eden live -- --ignored --nocapture
#[test]
#[ignore]
fn live() {
    use eden_speech::client::Worker;
    struct Real(Worker);
    impl Speech for Real {
        fn send(&mut self, turn: Turn, message: ToWorker) -> anyhow::Result<()> {
            if let ToWorker::Speak(text) = &message {
                println!("            says: {text}");
            }
            self.0.send(turn, message)
        }
    }
    struct Live(Instant, Sender<Look>);
    impl World for Live {
        fn look(&self, look: Look, _: &str, _: bool) {
            println!("{:7.2} s   {look:?}", self.0.elapsed().as_secs_f32());
            let _ = self.1.send(look);
        }
        fn found(&self, _: Option<&Found>, _: bool) {}
        fn show(&self, _: Show) {}
        fn attention(&self) {}
        fn muted(&self, _: bool) {}
        fn sound(&self, _: Sound) {}
        fn in_a_call(&self) -> bool {
            false
        }
        fn remind(&self, _: i64, _: &str, _: &str) {}
        fn brief(&self, _: &str) {}
        fn keep(&self, _: &Choices) -> anyhow::Result<()> {
            Ok(())
        }
        fn listener(&self, _: Command) {}
        fn log(&self, text: &str) {
            println!("{:7.2} s   log: {text}", self.0.elapsed().as_secs_f32());
        }
        fn start_speech(&self, number: u32, to: Sender<Input>) -> anyhow::Result<Box<dyn Speech>> {
            let program = std::env::current_exe()?
                .ancestors()
                .map(|dir| dir.join("eden.exe"))
                .find(|p| p.is_file())
                .expect("build eden.exe first");
            let data = crate::settings::data_dir()?;
            let worker = Worker::start(&program, "--speech", &data, "bf_emma", 1.0, move |m| {
                if let Some((_, FromWorker::Text(text))) = &m {
                    println!("            heard: {text}");
                }
                drop(to.send(Input::Worker(number, m)))
            })?;
            Ok(Box::new(Real(worker)))
        }
        fn now(&self) -> String {
            "Wednesday, 2026-12-30, 14:05".into()
        }
    }
    let var = |name| std::env::var(name).unwrap_or_else(|_| panic!("set {name}"));
    let brain = Brain::new(vec![eden_brain::Provider {
        name: "test model".into(),
        url: var("EDEN_LIVE_URL"),
        model: var("EDEN_LIVE_MODEL"),
        key: None,
        extra: Default::default(),
        plain_tool_results: false,
        sees: false,
    }]);
    let clip = |name: &str| {
        let path = crate::settings::data_dir()
            .unwrap()
            .join("setup/wavs")
            .join(name);
        sherpa_wave(&path)
    };
    let (looks, seen) = channel();
    let config = Config {
        waiting: "waiting".into(),
        interrupt_with_voice: true,
        unload_after: Duration::from_secs(2),
        choices: choices(),
        controller: None,
        direct: DIRECT,
        wake_model: Arc::new(|| {}),
        calendars: Arc::default(),
        connectors: Arc::new(crate::connectors::Connectors::empty()),
        shelf: Arc::new(Shelf::in_memory()),
        habits: Arc::new(Habits::in_memory()),
        replaced: Default::default(),
        attached: Default::default(),
        papers: Papers::in_memory(),
        browser: None,
    };
    let tx = start(
        Live(Instant::now(), looks),
        config,
        brain,
        eden_web::Web::new(Vec::new()),
        Arc::new(Store::in_memory().unwrap()),
        Arc::new(Notebook::in_memory()),
    )
    .unwrap();
    let until = |look: Look| {
        while seen
            .recv_timeout(Duration::from_secs(60))
            .expect("nothing happened")
            != look
        {}
    };
    let ask = |trigger, name: &str| {
        let samples = clip(name);
        tx.send(Input::Ear(Event::Listening(trigger))).unwrap();
        // As long as the user would have been talking.
        std::thread::sleep(Duration::from_secs_f32(
            samples.len() as f32 / 16_000.0 + 0.9,
        ));
        tx.send(Input::Ear(Event::Heard(trigger, samples))).unwrap();
    };
    ask(Trigger::WakeWord, "live_1.wav");
    until(Look::Speaking);
    until(Look::Listening); // the follow-up window
    ask(Trigger::FollowUp, "live_2.wav");
    until(Look::Speaking);
    std::thread::sleep(Duration::from_millis(1500));
    println!("            (interrupting)");
    ask(Trigger::Interruption, "live_3.wav");
    until(Look::Waiting);
    std::thread::sleep(Duration::from_secs(8)); // unloads
}

fn sherpa_wave(path: &std::path::Path) -> Vec<f32> {
    let bytes = std::fs::read(path).unwrap();
    bytes[44..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| i16::from_le_bytes(*b) as f32 / 32768.0)
        .collect()
}

fn ask(c: &mut Conversation<Stage>, title: &str) -> Receiver<Verdict> {
    ask_aloud(c, title, "")
}

fn ask_aloud(c: &mut Conversation<Stage>, title: &str, aloud: &str) -> Receiver<Verdict> {
    let (answer, answered) = channel();
    let question = Question {
        title: title.into(),
        yes: "Allow".into(),
        aloud: aloud.into(),
        ..Default::default()
    };
    c.handle(Input::Ask(c.turn, question, answer));
    answered
}

#[test]
fn only_a_click_on_the_open_question_counts() {
    let (mut c, stage, _rx) = setup();
    c.handle(Input::Ear(Event::Listening(Trigger::WakeWord)));
    c.handle(Input::Ear(Event::Heard(Trigger::WakeWord, vec![0.0; 10])));
    c.request = "send it".into();
    stage.take();
    let answered = ask(&mut c, "Send?");
    assert_eq!(
        stage.take(),
        [
            "request send it",
            "StopExpecting",
            "ask 1 Send?",
            "attention",
            "1 speak I need your OK for that. Please click in my window.",
            "look Asking",
        ]
    );
    // Eden's own voice must not open the microphone for a spoken "yes".
    from_worker(&mut c, FromWorker::Playing { headphones: true });
    assert_eq!(stage.take(), ["look Speaking"]);
    // A window that has just opened learns about the question.
    c.handle(Input::Hello);
    assert!(stage.take().contains(&"ask 1 Send?".to_owned()));
    // Waiting for a person is not being stuck.
    c.last_active = Instant::now() - STUCK * 2;
    c.on_time();
    assert!(c.pending.is_some());

    c.handle(Input::Decide(7, Verdict::Once, false));
    assert!(answered.try_recv().is_err(), "an old card was clicked");
    c.handle(Input::Decide(1, Verdict::Once, false));
    assert_eq!(answered.try_recv(), Ok(Verdict::Once));
    assert_eq!(stage.take(), ["settled"]);
}

#[test]
fn ending_the_turn_or_waiting_too_long_means_no() {
    let (mut c, stage, _rx) = setup();
    c.handle(typed("send it"));
    let answered = ask(&mut c, "Send?");
    c.handle(Input::Stop);
    assert_eq!(answered.recv(), Err(std::sync::mpsc::RecvError));
    c.handle(Input::Decide(1, Verdict::Once, false));
    assert!(stage.take().contains(&"settled".to_owned()));

    let answered = ask(&mut c, "Again?");
    c.handle(Input::AskOver(c.turn));
    assert!(answered.recv().is_err() && c.pending.is_none());
}

#[test]
fn a_reminder_waits_for_the_end_of_the_conversation_and_is_then_spoken() {
    let (mut c, stage, _rx) = setup();
    let now = clock::now();
    assert_eq!(c.next_check(), Duration::from_secs(3600));
    c.notebook
        .add_reminder("Call Ada", now + 5, crate::notebook::Repeat::Never)
        .unwrap();
    assert!(c.next_check() <= Duration::from_secs(5));
    c.on_time();
    assert!(stage.take().is_empty(), "it is too early");
    c.notebook
        .add_reminder("Tea.", now, crate::notebook::Repeat::Never)
        .unwrap();
    answering(&mut c, "hi", &["Hello."]);
    stage.take();
    c.on_time();
    assert!(stage.take().is_empty(), "Eden is talking");
    c.handle(Input::Stop);
    stage.take();
    c.on_time();
    assert_eq!(
        stage.take(),
        [
            "unload",
            "StopExpecting",
            "look Thinking",
            "remind 2 Tea.",
            "sound Reminder",
            "load",
            "notice false",
            "3 speak A reminder: Tea.",
        ]
    );
    // The speech models stay until it has been said, however short their time.
    c.on_time();
    assert!(c.speech.is_some() && stage.take().is_empty());
    from_worker(&mut c, FromWorker::Spoken);
    assert_eq!(stage.take(), ["StopExpecting", "look Waiting"]);
    assert!(c.follow_up_at.is_none());

    c.handle(Input::Snooze(2));
    let all = c.notebook.reminders().unwrap();
    assert_eq!(all[1].text, "Tea.");
    assert!(all[1].due.unwrap() >= now + SNOOZE_SECS);
}

#[test]
fn late_reminders_say_when_they_were_due() {
    let now = clock::now();
    let r = |text: &str, due| Reminder {
        id: 1,
        text: text.into(),
        due: Some(due),
        rang: None,
        repeat: crate::notebook::Repeat::Never,
    };
    let old = now - 3 * clock::DAY;
    assert_eq!(
        reminding(&[r("Fed the cat?", now), r("Pay rent", old)], now),
        format!(
            "You have 2 reminders: Fed the cat? Pay rent. That was for {}.",
            clock::full(old)
        )
    );
}

#[test]
fn the_model_is_told_what_to_remember() {
    let book = Notebook::in_memory();
    book.remember("Likes tea").unwrap();
    let text = instructions(&Briefing {
        now: "Monday",
        who: &choices(),
        typed: true,
        may_ignore: false,
        apps: true,
        sees: false,
        seeing: false,
        selected: None,
        mode: Mode::Auto,
        skill: None,
        skills: &[],
        places: &[],
        chosen_place: false,
        attached: &[],
        made: &[],
        page: None,
        memories: &book.memories().unwrap(),
        services: &[],
        rang: &[],
    });
    assert!(text.contains("asked you to remember:\n[1] Likes tea\n"));
    assert!(!text.contains("just gone off"));
}

#[test]
fn a_reminder_is_not_spoken_during_a_call() {
    let (mut c, stage, _rx) = setup();
    stage.1.store(1, Ordering::SeqCst);
    c.notebook
        .add_reminder("Tea", clock::now(), crate::notebook::Repeat::Never)
        .unwrap();
    c.on_time();
    let seen = stage.take();
    assert!(seen.contains(&"remind 1 Tea".to_owned()) && c.speech.is_none());
    assert!(c.state == State::Waiting, "{seen:?}");
}

#[test]
fn a_used_up_limit_is_explained() {
    let limit = [("A".to_owned(), Failure::LimitReached)];
    let say = |done: &[String], secs| explain(&limit, done, Some(Duration::from_secs(secs)));
    assert!(say(&[], 25).ends_with("try again in about a minute."));
    assert!(say(&[], 850).ends_with("try again in about 15 minutes."));
    assert!(say(&[], 3600).ends_with("try again in an hour or more."));
    assert!(
        say(&["Set a reminder".into()], 25).starts_with("Done: Set a reminder. But then: My free")
    );
}

#[test]
fn a_chosen_voice_is_heard_and_leaves_no_trace_in_the_chat() {
    let (mut c, stage, _rx) = setup();
    c.handle(Input::Voice("af_heart".into(), 1.0));
    let seen = stage.take();
    let at = |what: &str| seen.iter().position(|s| s.starts_with(what)).unwrap();
    assert!(at("load") < at("1 voice af_heart 1") && at("1 voice") < at("1 speak Hi"));
    let sentences = c.pieces.len();
    from_worker(&mut c, FromWorker::Playing { headphones: false });
    for _ in 0..sentences {
        from_worker(&mut c, FromWorker::Spoken);
    }
    assert!(c.state == State::Waiting && c.follow_up_at.is_none());
    assert!(c.history.is_empty() && c.chat.is_none());
}

#[test]
fn listens_again_and_then_says_that_it_understood_nothing() {
    let (mut c, stage, _rx) = setup();
    c.handle(Input::Ear(Event::Listening(Trigger::WakeWord)));
    c.handle(Input::Ear(Event::Heard(Trigger::WakeWord, vec![0.0; 10])));
    stage.take();
    from_worker(&mut c, FromWorker::Text(String::new()));
    assert_eq!(stage.take(), ["look Waiting", "Talk"]);
    c.handle(Input::Ear(Event::Listening(Trigger::Button)));
    c.handle(Input::Ear(Event::Heard(Trigger::Button, vec![0.0; 10])));
    from_worker(&mut c, FromWorker::Text(" ".into()));
    assert!(stage.take().join(" ").contains("speak Sorry, I didn't"));
    // After a cough or other noise Eden still waits for the answer, but not forever.
    let (mut c, stage, _rx) = setup();
    for again in [true, true, false] {
        hear(&mut c, Trigger::FollowUp, "");
        stage.take();
        assert_eq!(c.follow_up_at.is_some(), again);
        c.on_time();
        let heard = stage.take().contains(&"expect FollowUp".to_owned());
        assert_eq!(heard, again);
    }
}

#[test]
fn numbers_of_sources_are_not_read_aloud() {
    for (written, spoken) in [
        ("It rains [1]. Take care [2, 3][4].", "It rains. Take care."),
        ("Press [Enter] or [x].", "Press [Enter] or [x]."),
        ("An open [ bracket", "An open [ bracket"),
    ] {
        assert_eq!(without_numbers(written), spoken);
    }
}

#[test]
fn carries_on_after_a_noise() {
    let (mut c, stage, _rx) = setup();
    answering(&mut c, "tell me a story", &["Once.", "Upon."]);
    from_worker(&mut c, FromWorker::Spoken);
    c.handle(Input::Ear(Event::Listening(Trigger::Interruption)));
    // The model goes on writing meanwhile.
    c.handle(Input::Delta(1, "A time.".into()));
    c.handle(Input::Piece(1, "A time.".into()));
    c.handle(Input::Answered(
        1,
        Reply::Said(Outcome::Answered("A".into())),
    ));
    stage.take();
    c.handle(Input::Ear(Event::Heard(
        Trigger::Interruption,
        vec![0.0; 10],
    )));
    from_worker(&mut c, FromWorker::Text(" . ".into()));
    assert_eq!(
        stage.take(),
        [
            "look Thinking",
            "2 transcribe 10",
            "look Thinking",
            "2 speak Upon.",
            "2 speak A time.",
        ]
    );
    from_worker(&mut c, FromWorker::Playing { headphones: true });
    assert_eq!(stage.take(), ["look Speaking", "expect Interruption"]);
    from_worker(&mut c, FromWorker::Spoken);
    from_worker(&mut c, FromWorker::Spoken);
    assert!(c.state == State::Waiting && c.follow_up_at.is_some());
    assert_eq!(c.history[1].text, "Once. Upon. A time.");
}

#[test]
fn a_noisy_room_cannot_hold_up_an_answer_forever() {
    let (mut c, stage, _rx) = setup();
    answering(&mut c, "tell me a story", &["Once."]);
    for again in [true, false] {
        hear(&mut c, Trigger::Interruption, "");
        stage.take();
        from_worker(&mut c, FromWorker::Playing { headphones: true });
        let listens = stage.take().contains(&"expect Interruption".to_owned());
        assert_eq!(listens, again);
    }
}

#[test]
fn a_request_with_a_pause_in_it_is_one_request() {
    let (mut c, stage, _rx) = setup();
    answering(&mut c, "Tell me about.", &[]);
    c.state = State::Thinking;
    c.show_request();
    let old = c.turn;
    assert!(stage.take().contains(&"request Tell me about.".to_owned()));
    hear(&mut c, Trigger::More, "the history of Rome.");
    let all = stage.take();
    let whole = "request Tell me about the history of Rome.";
    assert!(all.contains(&whole.to_owned()), "{all:?}");
    assert!(c.turn > old);
    // The first half of it is nowhere any more.
    let chats = c.store.chats().unwrap();
    assert_eq!(chats.len(), 1);
    assert_eq!(chats[0].title, "Tell me about the history of Rome.");
    let mine = c.store.messages(chats[0].id).unwrap();
    assert_eq!(mine.iter().filter(|m| m.mine).count(), 1);
}

#[test]
fn a_request_waits_for_its_second_half() {
    let (mut c, _stage, _rx) = setup();
    c.handle(Input::Ear(Event::Listening(Trigger::WakeWord)));
    c.handle(Input::Ear(Event::Heard(Trigger::WakeWord, vec![0.0; 10])));
    c.handle(Input::Ear(Event::Listening(Trigger::More)));
    from_worker(&mut c, FromWorker::Text("What is the.".into()));
    assert!(c.chat.is_none(), "only half of it was asked");
    c.handle(Input::Ear(Event::Heard(Trigger::More, vec![0.0; 10])));
    from_worker(&mut c, FromWorker::Text("Capital of Peru?".into()));
    let chats = c.store.chats().unwrap();
    assert_eq!(chats[0].title, "What is the Capital of Peru?");
}

#[test]
fn what_was_already_done_is_not_done_twice() {
    let (mut c, _stage, _rx) = setup();
    answering(&mut c, "Remind me at five.", &[]);
    c.state = State::Thinking;
    let mut act = Act::new("time", "Set a reminder", "call");
    act.state = ActState::Done;
    c.handle(Input::Act(c.turn, 0, act));
    hear(&mut c, Trigger::More, "And open the browser.");
    assert_eq!(c.history[0].text, "Remind me at five.");
    assert_eq!(c.history[1].text, "Done: Set a reminder call.");
    let chat = c.chat.unwrap();
    let all = c.store.messages(chat).unwrap();
    let mine: Vec<_> = all.iter().filter(|m| m.mine).map(|m| &m.text).collect();
    assert_eq!(mine, ["Remind me at five.", "And open the browser."]);
}

#[test]
fn finishes_what_it_was_saying_when_somebody_else_spoke() {
    let (mut c, stage, _rx) = setup();
    answering(&mut c, "tell me a story", &["Once.", "Upon.", "A time."]);
    c.handle(Input::Answered(
        1,
        Reply::Said(Outcome::Answered("A".into())),
    ));
    from_worker(&mut c, FromWorker::Spoken);
    c.handle(Input::Ear(Event::Listening(Trigger::Interruption)));
    c.handle(Input::Ear(Event::Heard(
        Trigger::Interruption,
        vec![0.0; 10],
    )));
    c.brain = Arc::new(Brain::new(vec![nobody()]));
    from_worker(&mut c, FromWorker::Text("Dinner is ready.".into()));
    stage.take();
    c.handle(Input::Answered(c.turn, Reply::NotForEden));
    let all = stage.take();
    assert!(all[0].ends_with("speak Upon.") && all[1].ends_with("speak A time."));
    from_worker(&mut c, FromWorker::Spoken);
    from_worker(&mut c, FromWorker::Spoken);
    assert!(c.state == State::Waiting);
    assert_eq!(c.history[1].text, "Once. Upon. A time.");
}

#[test]
fn stop_ends_an_answer_at_once() {
    let (mut c, stage, _rx) = setup();
    answering(&mut c, "tell me a story", &["Once.", "Upon."]);
    hear(&mut c, Trigger::Interruption, "Stop.");
    assert!(c.state == State::Waiting && c.follow_up_at.is_none());
    assert!(!stage
        .take()
        .iter()
        .any(|l| l.ends_with("speak Upon.") && l.starts_with('2')));
}

/// Eden has asked by voice whether it may work in Notepad.
fn asking_by_voice(c: &mut Conversation<Stage>, stage: &Stage) -> (Receiver<Verdict>, u32) {
    c.handle(Input::Ear(Event::Listening(Trigger::WakeWord)));
    c.handle(Input::Ear(Event::Heard(Trigger::WakeWord, vec![0.0; 10])));
    c.request = "write hello in Notepad".into();
    c.recognising = None;
    stage.take();
    let answered = ask_aloud(c, "Work?", "May I work in Notepad?");
    let number = c.pending.as_ref().unwrap().number.unwrap();
    assert!((21..100).contains(&number) && number % 10 != 0);
    assert!(stage.take().contains(&format!(
        "1 speak May I work in Notepad? If so, say allow and the number {number}."
    )));
    finish_asking(c, stage);
    (answered, number)
}

fn finish_asking(c: &mut Conversation<Stage>, stage: &Stage) {
    from_worker(c, FromWorker::Playing { headphones: true });
    c.on_time();
    assert_eq!(stage.take(), ["look Speaking"], "the microphone is closed");
    from_worker(c, FromWorker::Spoken);
    assert!(c.next_check() <= ECHO);
    c.on_time();
    assert_eq!(stage.take(), ["look Asking"], "Eden still echoes");
    std::thread::sleep(ECHO);
    c.on_time();
    assert_eq!(stage.take(), ["expect Answer"]);
}

fn hear(c: &mut Conversation<Stage>, trigger: Trigger, text: &str) {
    c.handle(Input::Ear(Event::Listening(trigger)));
    c.handle(Input::Ear(Event::Heard(trigger, vec![0.0; 10])));
    from_worker(c, FromWorker::Text(text.into()));
}

#[test]
fn allow_and_the_number_counts_as_a_click() {
    let (mut c, stage, _rx) = setup();
    let (answered, number) = asking_by_voice(&mut c, &stage);
    // Talk in the room, or in a video.
    for text in ["Allow notifications?", "And then she said allow it.", ""] {
        hear(&mut c, Trigger::Answer, text);
        assert_eq!(stage.take(), ["1 transcribe 10", "expect Answer"], "{text}");
    }
    assert!(answered.try_recv().is_err());
    hear(&mut c, Trigger::Answer, &format!("Allow {number}."));
    assert_eq!(answered.try_recv(), Ok(Verdict::Once));
    assert_eq!(
        stage.take(),
        ["1 transcribe 10", "Cancel", "settled", "look Thinking"]
    );
    // Nothing of it went into the chat, and what is heard late changes nothing.
    assert_eq!(c.request, "write hello in Notepad");
    c.handle(Input::Ear(Event::Listening(Trigger::Answer)));
    c.handle(Input::Ear(Event::Heard(Trigger::Answer, vec![0.0; 10])));
    assert!(stage.take().is_empty());
}

#[test]
fn plugins_can_be_switched_by_voice() {
    let (mut c, stage, _rx) = setup();
    c.handle(typed("Turn off the sound plugin."));
    let done = stage.take();
    assert!(done.contains(&"keep [\"sound\"]".to_owned()), "{done:?}");
    assert!(!c.config.choices.on("sound"));
    // "Louder" now goes to the model, which knows what is off.
    c.handle(typed("Louder"));
    assert!(stage.take().contains(&"notice true".to_owned()));
}

#[test]
fn files_go_into_the_chat() {
    let (mut c, stage, _rx) = setup();
    let root = std::env::temp_dir().join(format!("eden-files-{}", std::process::id()));
    c.config.attached = Attached(root.clone());
    let name = c
        .config
        .attached
        .add("rent.txt", b"The rent is 700.")
        .unwrap();
    c.handle(Input::Typed(Written {
        files: vec![name],
        ..Default::default()
    }));
    let shown = "request What is this about?\n\nAttached: rent.txt".to_owned();
    assert!(stage.take().contains(&shown));
    let place = c.config.attached.place(c.chat).unwrap();
    assert!(folder::read(&[place], "Attached/rent.txt").is_ok());
    c.handle(Input::Deleted(c.chat.unwrap()));
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1, "only \"new\"");
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_question_that_nobody_answers_closes_the_microphone_and_stays() {
    let (mut c, stage, _rx) = setup();
    let (answered, number) = asking_by_voice(&mut c, &stage);
    c.handle(Input::Ear(Event::NoReply));
    c.on_time();
    assert!(stage.take().is_empty(), "the microphone stays closed");
    assert!(c.pending.is_some());
    // Calling Eden still answers it.
    hear(&mut c, Trigger::WakeWord, &format!("Allow {number}."));
    assert_eq!(answered.try_recv(), Ok(Verdict::Once));
}

#[test]
fn a_plain_yes_is_not_enough_and_a_no_is() {
    let (mut c, stage, _rx) = setup();
    let (answered, number) = asking_by_voice(&mut c, &stage);
    hear(&mut c, Trigger::Answer, "Yes.");
    assert_eq!(
        stage.take(),
        [
            "1 transcribe 10".to_owned(),
            format!("1 speak I need the number too. Say allow and the number {number}."),
        ]
    );
    finish_asking(&mut c, &stage);
    // Eden says so only once, so that a video cannot keep it talking.
    hear(&mut c, Trigger::Answer, "Okay.");
    assert_eq!(stage.take(), ["1 transcribe 10", "expect Answer"]);
    // Calling Eden to answer works too.
    hear(&mut c, Trigger::WakeWord, "No, thanks.");
    assert_eq!(answered.try_recv(), Ok(Verdict::No(String::new())));
}

#[test]
fn three_wrong_numbers_are_a_no() {
    let (mut c, stage, _rx) = setup();
    let (answered, number) = asking_by_voice(&mut c, &stage);
    for guess in 1..=3 {
        assert!(answered.try_recv().is_err());
        hear(&mut c, Trigger::Answer, &format!("Allow {}", number % 10));
        if guess < 3 {
            stage.take();
            finish_asking(&mut c, &stage);
        }
    }
    assert_eq!(answered.try_recv(), Ok(Verdict::No(String::new())));
    assert!(stage.take().join(" ").contains("three times"));
}

#[test]
fn another_request_ends_the_question() {
    let (mut c, stage, _rx) = setup();
    let (answered, _) = asking_by_voice(&mut c, &stage);
    hear(&mut c, Trigger::Hotkey, "What time is it?");
    assert!(answered.recv().is_err() && c.pending.is_none());
    assert!(stage
        .take()
        .contains(&"request What time is it?".to_owned()));
}

#[test]
fn some_questions_have_no_number() {
    let (mut c, stage, _rx) = setup();
    answering(&mut c, "send it", &[]);
    // What sends, deletes or buys something has no spoken question.
    ask(&mut c, "Send?");
    assert_eq!(c.pending.as_ref().unwrap().number, None);
    from_worker(&mut c, FromWorker::Spoken);
    stage.take();
    std::thread::sleep(ECHO);
    c.on_time();
    assert!(stage.take().is_empty(), "the microphone stays closed");
    // Nobody can answer by voice while the microphone is off, or while typing.
    c.muted = true;
    ask_aloud(&mut c, "Work?", "May I?");
    assert_eq!(c.pending.as_ref().unwrap().number, None);
    (c.muted, c.typed) = (false, true);
    ask_aloud(&mut c, "Work?", "May I?");
    assert_eq!(c.pending.as_ref().unwrap().number, None);
}

#[test]
fn unmuting_opens_the_microphone_for_the_answer_again() {
    let (mut c, stage, _rx) = setup();
    let (_answered, _) = asking_by_voice(&mut c, &stage);
    c.handle(Input::Ear(Event::Muted));
    assert!(c.pending.is_some());
    stage.take();
    c.handle(Input::Ear(Event::Ready {
        microphone: "Mic".into(),
    }));
    assert_eq!(stage.take(), ["expect Answer"]);
}

/// Runs a command that Eden understands by itself to its end.
fn command(c: &mut Conversation<Stage>, rx: &Receiver<Input>, text: &str) {
    c.handle(Input::Ear(Event::Listening(Trigger::WakeWord)));
    c.handle(Input::Ear(Event::Heard(Trigger::WakeWord, vec![0.0; 10])));
    from_worker(c, FromWorker::Text(text.into()));
    c.handle(rx.recv_timeout(Duration::from_secs(5)).unwrap());
}

#[test]
fn a_command_needs_no_model_and_leaves_no_chat() {
    let (mut c, stage, rx) = setup();
    command(&mut c, &rx, "Scroll down.");
    let seen = stage.take();
    assert!(!seen
        .iter()
        .any(|s| s.contains("speak") || s.contains("notice")));
    assert_eq!(seen.last().unwrap(), "look Waiting");
    assert!(
        c.chat.is_none() && c.follow_up_at.is_some(),
        "and once more"
    );
    assert_eq!(c.store.deeds().unwrap()[0].what, "Scroll down");

    command(&mut c, &rx, "Take a screenshot.");
    assert!(stage.take().contains(&"2 speak Saved.".to_owned()));
    command(&mut c, &rx, "Go back.");
    assert!(stage
        .take()
        .join(" ")
        .contains("there is no window in front"));
    assert!(c.store.deeds().unwrap()[0].outcome.starts_with("failed"));
}

#[test]
fn what_is_not_found_on_the_screen_is_a_question_for_the_model() {
    let (mut c, stage, rx) = setup();
    command(&mut c, &rx, "Where is the export button?");
    assert!(stage.take().contains(&"1 speak Here it is.".to_owned()));
    command(&mut c, &rx, "Where is the import button?");
    // There is no model in this test, so Eden says that.
    let seen = stage.take();
    assert!(seen.contains(&"request Where is the import button?".to_owned()));
    assert!(seen.contains(&"notice true".to_owned()));
}

#[test]
fn a_typed_command_is_confirmed_in_writing() {
    let (mut c, stage, rx) = setup();
    c.handle(typed("volume 30"));
    c.handle(rx.recv_timeout(Duration::from_secs(5)).unwrap());
    let seen = stage.take();
    assert!(seen.contains(&"request volume 30".to_owned()));
    assert!(seen.contains(&"notice false".to_owned()));
}

#[test]
fn the_log_and_pictures_are_kept_with_the_chat() {
    let (mut c, _stage, _rx) = setup();
    c.handle(typed("hi"));
    c.end_turn();
    (c.typed, c.aloud, c.state) = (true, false, State::Thinking);
    c.request = "What is this?".into();
    c.pictures = vec![Picture {
        full: "large".into(),
        small: "small".into(),
    }];
    let look = Act::new("picture", "Look at your picture", "");
    c.handle(Input::Act(c.turn, 0, look.clone()));
    c.handle(Input::Delta(c.turn, "Hm. ".into()));
    let done = Act {
        state: ActState::Done,
        ..look.clone()
    };
    c.handle(Input::Act(c.turn, 0, done.clone()));
    c.handle(Input::Act(c.turn, 1, look.clone()));
    c.handle(Input::Delta(c.turn, "A cat.".into()));
    c.complete = true;
    c.finish_if_done();
    let saved = c.saved();
    let [.., request, answer] = saved.as_slice() else {
        panic!("nothing was saved");
    };
    assert_eq!(request.pictures, ["small"]);
    // The second one began after four letters, and was never finished.
    let cut = Act {
        state: ActState::Stopped,
        at: 4,
        ..look
    };
    assert_eq!(answer.acts, [done, cut]);
    assert!(c.history.iter().any(|m| m.text.contains("a picture came")));
    c.end_turn();
    assert!(c.acts.is_empty() && c.pictures.is_empty());
}

fn results(urls: &[&str]) -> Found {
    let source = |url: &&str| Source {
        title: "T".into(),
        url: url.to_string(),
        text: String::new(),
        ..Default::default()
    };
    Found::results("bikes", &urls.iter().map(source).collect::<Vec<_>>())
}

#[test]
fn results_are_shown_until_the_next_request() {
    let (mut c, stage, _rx) = setup();
    answering(&mut c, "which bike?", &["This one."]);
    stage.take();
    let picture = Arc::new(vec![1]);
    c.handle(Input::Found(1, results(&["a", "b"])));
    c.handle(Input::Picture(1, "b".into(), picture.clone()));
    // No result has this address.
    c.handle(Input::Picture(1, "z".into(), picture.clone()));
    assert_eq!(
        stage.take(),
        [
            "island 2 true",
            "found Some(0) true",
            "island 2 false",
            "found Some(1) false"
        ]
    );
    c.complete = true;
    from_worker(&mut c, FromWorker::Spoken);
    assert!(c.found.is_some(), "the user may still be looking");
    // Results have pictures too, but those are not what was asked for.
    assert!(c.saved()[1].pictures.is_empty());
    stage.take();

    c.handle(Input::Ear(Event::Listening(Trigger::FollowUp)));
    let notes = stage.take();
    assert!(notes.contains(&"island 0 true".to_owned()), "{notes:?}");
    c.handle(Input::Picture(1, "a".into(), picture));
    assert!(stage.take().is_empty(), "too late");
}

#[test]
fn pictures_stay_in_the_chat_and_typing_leaves_the_screen_alone() {
    let (mut c, stage, _rx) = setup();
    c.handle(typed("hi"));
    c.end_turn();
    (c.typed, c.aloud, c.state) = (true, false, State::Thinking);
    c.request = "show me a bike".into();
    let mut found = results(&["a"]);
    found.pictures = true;
    found.add("a", &Arc::new(vec![1]));
    stage.take();
    c.handle(Input::Found(c.turn, found));
    assert_eq!(
        stage.take(),
        ["request show me a bike", "found Some(1) true"]
    );
    c.handle(Input::Delta(c.turn, "Here it is.".into()));
    c.complete = true;
    c.finish_if_done();
    let saved = c.saved();
    assert_eq!(
        saved.last().unwrap().pictures,
        ["data:image/jpeg;base64,AQ=="]
    );
}

#[test]
fn a_mode_a_skill_or_a_picture_goes_to_the_model() {
    for written in [
        Written {
            mode: Mode::Think,
            ..Default::default()
        },
        Written {
            skill: Some("quiz".into()),
            ..Default::default()
        },
        Written {
            pictures: vec![Picture::default()],
            ..Default::default()
        },
    ] {
        let (mut c, stage, _rx) = setup();
        c.handle(Input::Typed(Written {
            text: "volume 30".into(),
            ..written
        }));
        // There is no model in this test, so Eden says that.
        assert!(stage.take().contains(&"notice true".to_owned()));
    }
}

#[test]
fn the_beginning_of_the_instructions_stays_the_same() {
    let text = |now: &str, mode: Mode| {
        instructions(&Briefing {
            now,
            who: &choices(),
            typed: true,
            may_ignore: false,
            apps: false,
            sees: true,
            seeing: false,
            selected: None,
            mode,
            skill: None,
            skills: &[],
            places: &["Uni".into()],
            chosen_place: false,
            attached: &[],
            made: &[],
            page: None,
            memories: &[],
            services: &[],
            rang: &[],
        })
    };
    let (a, b) = (text("Monday", Mode::Auto), text("Tuesday", Mode::Research));
    let same = a.bytes().zip(b.bytes()).take_while(|(a, b)| a == b).count();
    // Everything up to the date.
    assert!(a[..same].ends_with("It is "), "{}", &a[..same]);
    assert!(a[..same].contains("Uni"));
    assert!(b.contains("thorough research") && !a.contains("thorough research"));
}

#[test]
fn a_chat_keeps_the_folder_it_is_about() {
    let (mut c, _stage, _rx) = setup();
    let own = eden_hands::files::own_folders();
    let uni = c.config.shelf.add_folder(&own[0]).unwrap();
    let other = c.config.shelf.add_folder(&own[1]).unwrap();
    // Chosen before the first message, together with a chat folder.
    let sorted = c.store.add_folder("Studies").unwrap();
    c.handle(Input::NewIn(sorted));
    c.handle(Input::Place(Some(uni.clone())));
    c.handle(typed("what is in here?"));
    let chat = c.chat.unwrap();
    assert_eq!(c.store.chats().unwrap()[0].folder, Some(sorted));

    c.handle(Input::Open(None));
    assert_eq!(c.place_name(), None);
    c.handle(typed("hi"));
    assert_eq!(c.store.chats().unwrap()[0].folder, None);
    c.handle(Input::Open(Some(chat)));
    assert_eq!(c.place_name(), Some(uni.clone()));
    c.handle(Input::Place(Some(other.clone())));
    assert_eq!(c.place_name(), Some(other.clone()));
    // Off the list means that Eden may not work there.
    c.config.shelf.remove_folder(&other).unwrap();
    assert_eq!(c.place_name(), None);
    c.handle(Input::Place(Some("nothing".into())));
    assert!(c.place.is_none() && c.store.place(chat).unwrap().is_none());
}

#[test]
fn the_model_knows_the_user_and_the_chosen_folder() {
    let text = |who: &Choices, chosen_place: bool| {
        instructions(&Briefing {
            now: "Monday",
            who,
            typed: true,
            may_ignore: false,
            apps: false,
            sees: true,
            seeing: false,
            selected: None,
            mode: Mode::Auto,
            skill: None,
            skills: &[],
            places: &["Uni".into()],
            chosen_place,
            attached: &[],
            made: &[],
            page: None,
            memories: &[],
            services: &[],
            rang: &[],
        })
    };
    let nobody = text(&choices(), false);
    for part in ["name is", "lives in", "about themselves", "likes", "chosen"] {
        assert!(!nobody.contains(part), "{part}");
    }
    let who = Choices {
        name: "Ada".into(),
        about_me: "I am a nurse.".into(),
        answers: Answers::Short,
        ..choices()
    };
    let ada = text(&who, true);
    for part in [
        "name is Ada.",
        "I am a nurse.",
        "very short",
        "folder \"Uni\"",
    ] {
        assert!(ada.contains(part), "{part}");
    }
}

#[test]
fn selected_text_comes_with_the_next_request_only() {
    let (mut c, stage, _rx) = setup();
    let select = |c: &mut Conversation<Stage>| {
        c.handle(Input::Selected(Some(Selected {
            app: "Notepad".into(),
            text: "send it now!!".into(),
        })));
    };
    select(&mut c);
    let seen = stage.take();
    assert!(
        seen.contains(&"selected Some(\"send it now!!\")".to_owned()),
        "{seen:?}"
    );
    assert_eq!(seen.last().unwrap(), "Talk");
    c.handle(Input::Ear(Event::Listening(Trigger::Button)));
    c.handle(Input::Ear(Event::Heard(Trigger::Button, vec![0.0; 160])));
    stage.take();
    // Without a selection this would scroll.
    from_worker(&mut c, FromWorker::Text("Scroll down".into()));
    let seen = stage.take();
    for expected in [
        "selected None",
        "draft Notepad",
        "attention",
        "request Scroll down\n\n“send it now!!”",
    ] {
        assert!(seen.contains(&expected.to_owned()), "{expected}: {seen:?}");
    }
    assert!(!c.aloud && c.selected.is_none());
    // Its answers can be put back until another chat is opened.
    c.handle(Input::Hello);
    assert!(stage.take().contains(&"draft Notepad".to_owned()));
    c.handle(Input::Open(None));
    c.handle(Input::Hello);
    assert!(!stage.take().contains(&"draft Notepad".to_owned()));

    // Whoever says nothing can still type.
    select(&mut c);
    c.handle(Input::Ear(Event::Listening(Trigger::Button)));
    stage.take();
    c.handle(Input::Ear(Event::NothingHeard(Trigger::Button)));
    assert!(stage.take().contains(&"attention".to_owned()) && c.selected.is_some());
    c.handle(Input::Selected(None));
    c.handle(typed("hello"));
    assert!(stage.take().contains(&"request hello".to_owned()));

    // A click on a suggestion counts even while Eden listens.
    select(&mut c);
    c.handle(Input::Ear(Event::Listening(Trigger::Button)));
    stage.take();
    c.handle(typed("Make it shorter"));
    let seen = stage.take();
    for expected in ["Cancel", "draft Notepad"] {
        assert!(seen.contains(&expected.to_owned()), "{expected}: {seen:?}");
    }

    c.handle(Input::NothingSelected("Nothing there.".into()));
    let seen = stage.take();
    assert!(
        seen.iter().any(|s| s.ends_with("speak Nothing there.")),
        "{seen:?}"
    );
}

#[test]
fn the_day_is_told_without_a_model() {
    let (mut c, stage, rx) = setup();
    c.notebook
        .add_reminder("Call mum", clock::now() + 1, crate::notebook::Repeat::Never)
        .unwrap();
    c.handle(typed("What's on today?"));
    let result = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    c.handle(result);
    let seen = stage.take();
    assert!(
        seen.contains(&"request What's on today?".to_owned()),
        "{seen:?}"
    );
    assert!(!seen.iter().any(|s| s.starts_with("notice")), "{seen:?}");
    // It is an answer, so that the user can ask about it.
    let answer = &c.history.last().unwrap().text;
    assert!(
        answer.starts_with("Good ") && answer.contains("connect it"),
        "{answer}"
    );
    assert_eq!(c.store.messages(c.chat.unwrap()).unwrap().len(), 2);
}

#[test]
fn a_briefing_comes_once_a_day_at_its_time() {
    let (mut c, stage, rx) = setup();
    let minute = Local::of(clock::now()).unwrap().minute;
    let at = |minute: i64| Choices {
        briefing: format!("{:02}:{:02}", minute / 60, minute % 60),
        ..choices()
    };
    // Chosen for a time that is over: not today any more.
    c.handle(Input::Choices(at(minute)));
    c.on_time();
    assert!(rx.recv_timeout(Duration::from_millis(100)).is_err());
    // As if it had been chosen yesterday.
    c.notebook.first_time("briefing", "yesterday");
    c.on_time();
    let ready = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    // It waits for the end of a conversation.
    c.state = State::Listening;
    c.handle(ready);
    c.on_time();
    assert!(c.briefing.is_some());
    c.state = State::Waiting;
    stage.take();
    c.on_time();
    let seen = stage.take();
    assert!(
        seen.iter().any(|s| s.starts_with("brief Good ")),
        "{seen:?}"
    );
    assert!(seen.iter().any(|s| s.contains("speak Good ")), "{seen:?}");
    c.on_time();
    assert!(rx.recv_timeout(Duration::from_millis(100)).is_err());
}

#[test]
fn the_model_knows_about_a_selection_and_the_calendar() {
    let about = |calendar, selected| {
        let mut who = choices();
        who.switch("calendar", calendar);
        instructions(&Briefing {
            now: "Monday",
            who: &who,
            typed: true,
            may_ignore: false,
            apps: false,
            sees: false,
            seeing: false,
            selected,
            mode: Mode::Auto,
            skill: None,
            skills: &[],
            places: &[],
            chosen_place: false,
            attached: &[],
            made: &[],
            page: None,
            memories: &[],
            services: &[],
            rang: &[],
        })
    };
    let text = about(true, Some("Word"));
    assert!(text.contains("selected text in Word") && text.contains("save_event"));
    let text = about(false, None);
    assert!(!text.contains("<<<") && text.contains("switched off these plugins: Calendar."));
}

/// The messages that wait, as the window shows them.
fn waiting(c: &Conversation<Stage>) -> Vec<(String, bool)> {
    let soon = c.added.lock().unwrap();
    let soon = soon.iter().map(|q| (q.written.text.clone(), true));
    let later = c.queue.iter().map(|q| (q.written.text.clone(), false));
    soon.chain(later).collect()
}

fn later(c: &mut Conversation<Stage>, text: &str) {
    let text = text.into();
    c.handle(Input::Typed(Written {
        text,
        ..Default::default()
    }));
}

/// In the middle of answering a typed request, as if a model were there.
fn writing(c: &mut Conversation<Stage>, request: &str) {
    c.handle(Input::Stop);
    (c.typed, c.aloud, c.state) = (true, false, State::Thinking);
    c.request = request.into();
    c.show_request();
    c.working = true;
}

#[test]
fn a_message_waits_its_turn_or_joins_the_job() {
    let (mut c, stage, _rx) = setup();
    writing(&mut c, "first");
    later(&mut c, "second");
    later(&mut c, "third");
    later(&mut c, "fourth");
    c.handle(Input::Now(2));
    c.handle(Input::Unsend(3));
    let item = |text: &str, soon| (text.to_owned(), soon);
    assert_eq!(waiting(&c), [item("third", true), item("second", false)]);
    assert!(!stage.take().contains(&"request second".to_owned()));

    // The job ends before it has heard of the third, which then comes first.
    c.handle(Input::Delta(c.turn, "Done.".into()));
    let done = Reply::Said(Outcome::Answered("test".into()));
    c.handle(Input::Answered(c.turn, done));
    assert!(stage.take().contains(&"request third".to_owned()));
    // Without a model nothing else would work either, so that one waits.
    assert_eq!(waiting(&c), [item("second", false)]);
    c.handle(Input::Now(1));
    assert!(stage.take().contains(&"request second".to_owned()));
    assert!(c.queue.is_empty());
}

#[test]
fn stopping_keeps_what_waits_in_its_chat() {
    let (mut c, stage, _rx) = setup();
    writing(&mut c, "first");
    later(&mut c, "second");
    c.handle(Input::Now(1));
    let job = c.added.clone();
    c.handle(Input::Stop);
    assert!(job.lock().unwrap().is_empty());
    assert_eq!(waiting(&c), [("second".to_owned(), false)]);
    assert!(!stage.take().contains(&"request second".to_owned()));
    let chat = c.chat;
    c.handle(Input::Open(None));
    c.go_on();
    assert_eq!(c.queue.len(), 1, "it belongs to another chat");
    c.handle(Input::Open(chat));
    c.handle(Input::Deleted(chat.unwrap()));
    assert!(c.queue.is_empty());
}

#[test]
fn an_earlier_message_can_be_written_again() {
    let (mut c, stage, _rx) = setup();
    for (ask, say) in [("one", "1"), ("two", "2"), ("three", "3")] {
        writing(&mut c, ask);
        c.handle(Input::Delta(c.turn, say.into()));
        let done = Reply::Said(Outcome::Answered("test".into()));
        c.handle(Input::Answered(c.turn, done));
    }
    assert_eq!(c.history.len(), 6);
    c.handle(Input::Typed(Written {
        text: "zwei".into(),
        from: Some(1),
        ..Default::default()
    }));
    assert!(stage.take().contains(&"request zwei".to_owned()));
    let texts: Vec<_> = c.saved().into_iter().map(|m| m.text).collect();
    assert_eq!(texts, ["one", "1", "zwei"]);
    assert_eq!(c.history.len(), 2);
}

#[test]
fn an_answer_can_hold_for_the_chat_or_say_what_to_do_instead() {
    let (mut c, _stage, _rx) = setup();
    c.handle(typed("write it"));
    let mut pose = |always: &str, click: bool| {
        let (answer, answered) = channel();
        let question = Question {
            always: always.into(),
            click,
            ..Default::default()
        };
        c.handle(Input::Ask(c.turn, question, answer));
        (c.questions, answered)
    };
    let (first, one) = pose("changing notes", false);
    let (second, two) = pose("", false);
    let (third, three) = pose("", true);
    let _ = (first, one, second);
    // Only the last one is open. A key does not count for it, but a click does.
    c.handle(Input::Decide(third, Verdict::Once, true));
    assert!(three.try_recv().is_err());
    c.handle(Input::Decide(third, Verdict::Always, false));
    assert_eq!(three.try_recv(), Ok(Verdict::Once), "never for the chat");
    assert!(two.try_recv().is_err());

    let (answer, answered) = channel();
    let question = Question {
        always: "changing notes".into(),
        ..Default::default()
    };
    c.handle(Input::Ask(c.turn, question.clone(), answer));
    c.handle(Input::Decide(c.questions, Verdict::Always, true));
    assert_eq!(answered.try_recv(), Ok(Verdict::Always));
    let (answer, answered) = channel();
    c.handle(Input::Ask(c.turn, question, answer));
    c.handle(Input::Decide(c.questions, Verdict::No("b.md".into()), true));
    assert_eq!(answered.try_recv(), Ok(Verdict::No("b.md".into())));
}

/// A provider that cannot be reached, for tests that only need to have one.
fn nobody() -> eden_brain::Provider {
    eden_brain::Provider {
        name: "A".into(),
        url: "http://127.0.0.1:9/v1".into(),
        model: "m".into(),
        key: None,
        extra: Default::default(),
        plain_tool_results: false,
        sees: false,
    }
}
