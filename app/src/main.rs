#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod attached;
mod backup;
mod briefing;
mod browser;
mod calendar;
mod canvas;
mod claude;
mod clock;
mod connectors;
mod conversation;
mod dialog;
mod direct;
mod events;
mod focus;
mod found;
mod habits;
mod ical;
mod island;
mod keys;
mod log;
mod models;
mod notebook;
mod notes;
mod papers;
mod plugins;
mod pointer;
mod print;
mod screen;
mod selection;
mod services;
mod settings;
mod sheet;
mod shelf;
mod sounds;
mod startup;
mod store;
mod sun;
mod toast;
mod tools;
mod tray;
mod understand;
mod undo;
mod updates;
mod usage;
mod window;

use attached::Attached;
use calendar::Calendars;
use connectors::Connectors;
use conversation::{Input, Show, Speech, World};
use eden_brain::Brain;
use eden_listen::{Command, Event, Listener};
use eden_speech::client::Worker;
use eden_speech::protocol::{ToWorker, Turn};
use found::Found;
use habits::Habits;
use island::Island;
use notebook::Notebook;
use papers::Papers;
use serde::Serialize;
use settings::{Choices, Settings};
use sounds::Sound;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use store::Store;
use tauri::{AppHandle, Manager, RunEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use toast::Click;
use tray::Look;
use usage::Usage;

/// Eden starts a second copy of itself with this to hold the speech models.
const SPEECH_FLAG: &str = "--speech";
const KEYS_FLAG: &str = "--keys";
/// Opens the window. Without it, a first start stays in the tray.
const OPEN_FLAG: &str = "--open";
/// Ends the Eden that is running. The installer needs this.
const QUIT_FLAG: &str = "--quit";
/// Deletes all saved keys and sign-ins. For the uninstaller.
const FORGET_FLAG: &str = "--forget-keys";

struct Eden {
    listener: Listener,
    conversation: Sender<Input>,
    store: Arc<Store>,
    notebook: Arc<Notebook>,
    shelf: Arc<shelf::Shelf>,
    habits: Arc<Habits>,
    attached: Attached,
    papers: Papers,
    /// Where the old versions of changed files are kept.
    replaced: std::path::PathBuf,
    calendars: Arc<Calendars>,
    connectors: Arc<Connectors>,
    usage: Arc<Usage>,
    /// For what the window looks up.
    web: eden_web::Web,
    settings: Mutex<Settings>,
    /// The part of them that the user can change in the window.
    choices: Arc<Mutex<Choices>>,
    /// Who speaks, and how fast.
    voice: Arc<Mutex<(String, f32)>>,
    muted: AtomicBool,
    /// The name of the microphone that is open.
    microphone: Arc<Mutex<String>>,
}

/// Keys that work in every app.
#[derive(Clone, Serialize)]
pub struct Hotkey {
    what: &'static str,
    keys: String,
    /// No other program has them.
    ready: bool,
}

#[derive(Default)]
pub struct Hotkeys(Mutex<Vec<Hotkey>>);

/// Appends one line to `eden.log`. Never logs what was said.
pub fn log(text: &str) {
    let Ok(dir) = settings::data_dir() else {
        return;
    };
    let path = dir.join("eden.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 1_000_000) {
        let _ = std::fs::rename(&path, dir.join("eden.old.log"));
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(file, "{} {text}", clock::now());
    }
}

pub fn toggle_mute(app: &AppHandle) {
    if let Some(eden) = app.try_state::<Eden>() {
        let muted = !eden.muted.fetch_xor(true, Ordering::SeqCst);
        eden.listener.send(Command::Mute(muted));
    }
}

pub fn open_folder() {
    if let Ok(dir) = settings::data_dir() {
        let _ = std::process::Command::new("explorer").arg(dir).spawn();
    }
}

/// Connects the conversation to the tray, the sounds and the listener.
struct Desktop {
    app: AppHandle,
    choices: Arc<Mutex<Choices>>,
    voice: Arc<Mutex<(String, f32)>>,
    island: Island,
    /// The microphone opens right after Eden starts, which should be silent.
    ready_before: AtomicBool,
}

impl World for Desktop {
    fn look(&self, look: Look, text: &str, voice: bool) {
        tray::show(&self.app, look, text);
        let wanted = self.choices.lock().unwrap().island;
        self.island.show(look, voice && wanted);
    }

    fn found(&self, found: Option<&Found>, fresh: bool) {
        self.island.found(found.cloned(), fresh);
    }

    fn show(&self, show: Show) {
        self.app.state::<window::Line>().send(show);
    }

    fn attention(&self) {
        window::attention(&self.app, "");
    }

    fn muted(&self, muted: bool) {
        tray::show_muted(&self.app, muted);
        if !muted && self.ready_before.swap(true, Ordering::SeqCst) {
            self.sound(Sound::Unmuted);
        }
    }

    fn sound(&self, sound: Sound) {
        if self.choices.lock().unwrap().sounds {
            sounds::play(sound);
        }
    }

    fn keep(&self, choices: &Choices) -> anyhow::Result<()> {
        settings::save_choices(choices)?;
        self.choices.lock().unwrap().clone_from(choices);
        Ok(())
    }

    fn listener(&self, command: Command) {
        if let Some(eden) = self.app.try_state::<Eden>() {
            eden.listener.send(command);
        }
    }

    fn log(&self, text: &str) {
        log(text);
    }

    fn start_speech(&self, number: u32, to: Sender<Input>) -> anyhow::Result<Box<dyn Speech>> {
        let (voice, speed) = self.voice.lock().unwrap().clone();
        let worker = Worker::start(
            &std::env::current_exe()?,
            SPEECH_FLAG,
            &settings::data_dir()?,
            &voice,
            speed,
            move |message| drop(to.send(Input::Worker(number, message))),
        )?;
        Ok(Box::new(Process(worker)))
    }

    fn now(&self) -> String {
        clock::full(clock::now())
    }

    fn in_a_call(&self) -> bool {
        eden_hands::sound::others_are_recording().unwrap_or_default()
    }

    fn remind(&self, id: i64, title: &str, detail: &str) {
        let app = self.app.clone();
        let shown = toast::show(title, detail, move |click| match click {
            Click::Open => window::open(&app, "reminders"),
            Click::Snooze => {
                if let Some(eden) = app.try_state::<Eden>() {
                    let _ = eden.conversation.send(Input::Snooze(id));
                }
            }
            Click::Done => {}
        });
        if let Err(error) = shown {
            log(&format!("problem: no notification: {error}"));
            window::attention(&self.app, "reminders");
        }
    }

    fn brief(&self, text: &str) {
        let app = self.app.clone();
        let shown = toast::tell("Your day", text, move || window::open(&app, "calendar"));
        if let Err(error) = shown {
            log(&format!("problem: no notification: {error}"));
        }
    }
}

struct Process(Worker);

impl Speech for Process {
    fn send(&mut self, turn: Turn, message: ToWorker) -> anyhow::Result<()> {
        self.0.send(turn, message)
    }
}

fn brain(settings: &Settings, usage: &Arc<Usage>) -> Brain {
    let usage = usage.clone();
    Brain::new(services::providers(settings))
        .chosen(services::has_chosen(settings))
        .counted(move |used| usage.count(&used))
}

/// The web, with every search service that has a key.
fn web() -> eden_web::Web {
    eden_web::Web::new(services::searches()).logged(log)
}

/// Uses the keys and models as they are now saved.
pub fn reload_brain(app: &AppHandle) {
    if let Some(eden) = app.try_state::<Eden>() {
        let brain = brain(&eden.settings.lock().unwrap(), &eden.usage);
        let _ = eden.conversation.send(Input::Brain(brain, web()));
    }
}

fn start(app: &AppHandle) -> anyhow::Result<()> {
    let settings = settings::load()?;
    let data = settings::data_dir()?;
    let store = Arc::new(if settings.keep_chats {
        Store::open(&data.join("chats.db"))?
    } else {
        Store::in_memory()?
    });
    let notebook = Arc::new(Notebook::open(&data.join("memory.db"))?);
    let shelf = Arc::new(shelf::Shelf::open(&data.join("shelf.json"))?);
    let habits = Arc::new(if settings.keep_chats {
        Habits::open(data.join("habits.json"))
    } else {
        Habits::in_memory()
    });
    let calendars = Arc::<Calendars>::default();
    let connectors = Arc::new(Connectors::load(data.join("connectors.json")));
    let attached = Attached(data.join("attached"));
    attached.tidy_up(settings.keep_chats);
    let printer = app.clone();
    let papers = Papers {
        folder: Papers::own_folder(),
        texts: data.join("papers"),
        print: Arc::new(move |page| print::to_pdf(&printer, page)),
    };
    papers.tidy_up(settings.keep_chats);
    let usage = Arc::new(Usage::open(data.join("usage.json")));
    let (island, start_island) = Island::start(|url| {
        if let Err(error) = window::open_in_browser(url) {
            log(&format!("problem: a result was not opened: {error}"));
        }
    });
    // A voice from an older version may be gone.
    let known = eden_speech::engine::VOICES.contains(&settings.voice.as_str());
    let name = if known {
        &settings.voice
    } else {
        eden_speech::engine::BEST_VOICE
    };
    let voice = Arc::new(Mutex::new((name.to_owned(), settings.voice_speed)));
    let choices = Arc::new(Mutex::new(settings.choices()));
    let conversation = conversation::start(
        Desktop {
            app: app.clone(),
            choices: choices.clone(),
            voice: voice.clone(),
            island,
            ready_before: AtomicBool::new(false),
        },
        conversation::Config {
            waiting: "waiting for \"Hey Eden\"".into(),
            interrupt_with_voice: settings.interrupt_with_voice,
            unload_after: Duration::from_secs_f32(
                settings.unload_minutes.clamp(0.0, 1440.0) * 60.0,
            ),
            choices: settings.choices(),
            browser: Some(Arc::new(app.state::<browser::Browser>().inner().clone())),
            controller: eden_hands::noca::installed(&data)
                .filter(|_| settings.control_apps)
                .map(|program| tools::Controller {
                    program,
                    data: data.clone(),
                }),
            direct: conversation::Direct {
                act: direct::act,
                show: pointer::show,
                sight: tools::window_in_front,
            },
            wake_model: {
                let url = settings.local_url.clone();
                Arc::new(move || window::wake_ollama(&url))
            },
            calendars: calendars.clone(),
            connectors: connectors.clone(),
            shelf: shelf.clone(),
            habits: habits.clone(),
            replaced: data.join("replaced"),
            attached: attached.clone(),
            papers: papers.clone(),
        },
        brain(&settings, &usage),
        web(),
        store.clone(),
        notebook.clone(),
    )?;
    let ear = conversation.clone();
    let microphone = Arc::<Mutex<String>>::default();
    let name = microphone.clone();
    let listener = Listener::start(
        eden_listen::Settings {
            models: data.join("models"),
            microphone: settings.microphone.clone(),
            wake_boost: settings.wake_boost,
            wake_threshold: settings.wake_threshold,
            muted: false,
            quiet: settings.choices().quiet(),
        },
        move |event| {
            if let Event::Ready { microphone } = &event {
                name.lock().unwrap().clone_from(microphone);
            }
            drop(ear.send(Input::Ear(event)));
        },
    )?;
    start_island(listener.level());
    watch_calendars(
        calendars.clone(),
        notebook.clone(),
        choices.clone(),
        connectors.clone(),
        conversation.clone(),
    );
    app.manage(Eden {
        listener,
        conversation,
        store,
        notebook,
        shelf,
        habits,
        attached,
        papers,
        replaced: data.join("replaced"),
        calendars,
        connectors,
        usage,
        web: eden_web::Web::new(Vec::new()),
        settings: Mutex::new(settings.clone()),
        choices,
        voice,
        muted: AtomicBool::new(false),
        microphone,
    });

    // A hotkey that another app already owns should not stop Eden from starting.
    let bind = |what, keys: &str, action: fn(&AppHandle, ShortcutState)| {
        let result = keys
            .parse::<Shortcut>()
            .map_err(|e| e.to_string())
            .and_then(|shortcut| {
                app.global_shortcut()
                    .on_shortcut(shortcut, move |app, _, event| action(app, event.state))
                    .map_err(|e| e.to_string())
            });
        let ready = match result {
            Ok(()) => {
                log(&format!("hotkey {keys} ready"));
                true
            }
            Err(error) => {
                log(&format!("problem: hotkey {keys} is unavailable: {error}"));
                false
            }
        };
        app.state::<Hotkeys>().0.lock().unwrap().push(Hotkey {
            what,
            keys: keys.replace("Super", "Win"),
            ready,
        });
        ready
    };
    let talk_ready = bind("talk", &settings.talk_hotkey, |app, state| {
        if let Some(eden) = app.try_state::<Eden>() {
            eden.listener.send(match state {
                ShortcutState::Pressed => Command::TalkPressed,
                ShortcutState::Released => Command::TalkReleased,
            });
        }
    });
    let keys = settings.talk_hotkey.replace("Super", "Win");
    tray::show_talk_key(
        app,
        &if talk_ready {
            format!("Hold {keys} to talk")
        } else {
            format!("{keys} is used by another program")
        },
    );
    bind("mute", &settings.mute_hotkey, |app, state| {
        if state == ShortcutState::Pressed {
            toggle_mute(app);
        }
    });
    bind("selection", &settings.selection_hotkey, |app, state| {
        if let Some(eden) = app.try_state::<Eden>() {
            if state == ShortcutState::Pressed {
                selection::read(&eden.conversation);
            }
        }
    });
    updates::watch(app);
    Ok(())
}

/// Looks at the calendars again and again, and turns what begins soon into
/// reminders. Also closes connections that nobody uses.
fn watch_calendars(
    calendars: Arc<Calendars>,
    notebook: Arc<Notebook>,
    choices: Arc<Mutex<Choices>>,
    connectors: Arc<Connectors>,
    conversation: Sender<Input>,
) {
    let web = eden_web::Web::new(Vec::new());
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(20));
        connectors.rest();
        let (on, usual) = {
            let choices = choices.lock().unwrap();
            let usual = match choices.event_minutes {
                0.. => choices.event_minutes,
                _ => events::NO_REMINDER,
            };
            (choices.on("calendar") && choices.on("reminders"), usual)
        };
        if !on || !calendars.used(&notebook) {
            continue;
        }
        let now = clock::now();
        // An event of the user's own can have a reminder two weeks before.
        let (from, own_to) = (now - clock::DAY, now + 15 * clock::DAY);
        let own = notebook.events().unwrap_or_default();
        let mut all = notebook.events_between(from, own_to);
        if usual != events::NO_REMINDER {
            let to = now + usual * 60 + 60;
            let near = calendars.between(&web, &notebook, now - 3600, to).0;
            all.extend(near.into_iter().filter(|e| e.own.is_none()));
        }
        if notebook.remind_of(&events::soon(&all, &own, usual, now)) > 0 {
            let _ = conversation.send(Input::Reminders);
        }
    });
}

fn page(args: &[String]) -> &'static str {
    if args.iter().any(|a| a == KEYS_FLAG) {
        "keys"
    } else {
        ""
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == SPEECH_FLAG) {
        eden_speech::worker::run(&args[1..]);
    }
    if args.first().is_some_and(|a| a == FORGET_FLAG) {
        std::process::exit(keys::forget_all().is_err().into());
    }
    if args.first().is_some_and(|a| a == claude::FLAG) {
        if let Err(error) = claude::run() {
            eprintln!("{error:#}");
            std::process::exit(1);
        }
        return;
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if args.iter().any(|a| a == QUIT_FLAG) {
                return app.exit(0);
            }
            if args.iter().any(|a| a == claude::REFRESH_FLAG) {
                if let Some(eden) = app.try_state::<Eden>() {
                    let _ = eden.conversation.send(Input::Reminders);
                }
                return;
            }
            // Starting Eden again opens the window of the one that is running.
            window::open(app, page(&args));
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            services::services,
            services::service_models,
            services::set_service_model,
            services::chat_models,
            services::use_chat_model,
            keys::save_key,
            keys::remove_key,
            keys::open_key_page,
            window::connect,
            window::paint,
            window::voice,
            window::choose_voice,
            window::send,
            window::attach,
            window::unattach,
            window::can_answer,
            window::stop,
            window::decide,
            window::send_now,
            window::unsend,
            window::undo,
            window::open_document,
            browser::browse,
            browser::place_browser,
            browser::browser_do,
            browser::browser_access,
            browser::browser_now,
            window::targets,
            window::deeds,
            window::forget_deeds,
            window::hearing,
            window::about,
            window::save_backup,
            window::restore_backup,
            window::open_data_folder,
            window::memories,
            window::add_memory,
            window::forget_memory,
            window::reminders,
            window::add_reminder,
            window::remove_reminder,
            window::talk,
            window::open_chat,
            window::chats,
            window::delete_chat,
            window::search_chats,
            window::usage,
            window::offline_models,
            window::use_offline,
            window::start_ollama,
            window::find_models,
            window::install_model,
            window::installing,
            window::cancel_install,
            window::remove_model,
            window::calendars,
            window::add_calendar,
            window::remove_calendar,
            window::events,
            window::event,
            window::save_event,
            window::remove_event,
            window::export_calendar,
            window::connectors,
            window::connect_service,
            window::add_service,
            window::connecting,
            window::stop_connecting,
            window::disconnect_service,
            window::switch_service,
            window::save_google,
            window::forget_google,
            window::open_service_page,
            window::claude_command,
            window::add_to_claude,
            window::plugins,
            window::notes,
            window::save_note,
            window::remove_note,
            window::focus,
            window::start_focus,
            window::stop_focus,
            window::news,
            window::open_update,
            window::hotkeys,
            window::drop_selected,
            window::put_back,
            window::rename_chat,
            window::pin_chat,
            window::move_chat,
            window::new_chat_in,
            window::chat_folders,
            window::add_chat_folder,
            window::rename_chat_folder,
            window::delete_chat_folder,
            window::work_in,
            window::choices,
            window::choose,
            window::open_link,
            window::folders,
            window::add_folder,
            window::remove_folder,
            window::skills,
            window::skill_text,
            window::habits,
            window::forget_habit,
            window::switch_skill,
            window::write_skill,
            window::remove_skill
        ])
        .setup(move |app| {
            let app = app.handle();
            if args
                .iter()
                .any(|a| a == QUIT_FLAG || a == claude::REFRESH_FLAG)
            {
                // Nothing was running.
                std::process::exit(0);
            }
            log("starting");
            app.manage(window::Line::default());
            app.manage(browser::Browser::new(app));
            app.manage(Hotkeys::default());
            app.manage(updates::Newest::default());
            app.manage(models::Installer::default());
            tray::build(app)?;
            if let Err(error) = start(app) {
                log(&format!("problem: {error:#}"));
                tray::show(app, Look::Problem, &format!("{error:#}"));
            }
            if args.iter().any(|a| a == KEYS_FLAG || a == OPEN_FLAG) {
                window::open(app, page(&args));
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Eden could not start")
        .run(|_, event| {
            // Keep running with no window open; only "Quit Eden" sets a code.
            if let RunEvent::ExitRequested {
                code: None, api, ..
            } = event
            {
                api.prevent_exit();
            }
        });
}
