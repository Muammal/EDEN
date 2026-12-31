#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod backup;
mod canvas;
mod clock;
mod conversation;
mod dialog;
mod direct;
mod island;
mod keys;
mod notebook;
mod pointer;
mod screen;
mod settings;
mod shelf;
mod sounds;
mod startup;
mod store;
mod sun;
mod toast;
mod tools;
mod tray;
mod understand;
mod window;

use conversation::{Input, Show, Speech, World};
use eden_brain::Brain;
use eden_listen::{Command, Event, Listener};
use eden_speech::client::Worker;
use eden_speech::protocol::{ToWorker, Turn};
use island::Island;
use notebook::Notebook;
use settings::Settings;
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

/// Eden starts a second copy of itself with this to hold the speech models.
const SPEECH_FLAG: &str = "--speech";
const KEYS_FLAG: &str = "--keys";
/// Opens the window. Without it, a first start stays in the tray.
const OPEN_FLAG: &str = "--open";
/// Ends the Eden that is running. The installer needs this.
const QUIT_FLAG: &str = "--quit";

struct Eden {
    listener: Listener,
    conversation: Sender<Input>,
    store: Arc<Store>,
    notebook: Arc<Notebook>,
    shelf: Arc<shelf::Shelf>,
    settings: Settings,
    /// Who speaks, and how fast.
    voice: Arc<Mutex<(String, f32)>>,
    muted: AtomicBool,
    /// The name of the microphone that is open.
    microphone: Arc<Mutex<String>>,
}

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
    settings: Settings,
    voice: Arc<Mutex<(String, f32)>>,
    island: Island,
    /// The microphone opens right after Eden starts, which should be silent.
    ready_before: AtomicBool,
}

impl World for Desktop {
    fn look(&self, look: Look, text: &str, voice: bool) {
        tray::show(&self.app, look, text);
        self.island.show(look, voice);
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
        if self.settings.sounds {
            sounds::play(sound);
        }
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
}

struct Process(Worker);

impl Speech for Process {
    fn send(&mut self, turn: Turn, message: ToWorker) -> anyhow::Result<()> {
        self.0.send(turn, message)
    }
}

/// Uses the keys as they are now saved.
pub fn reload_brain(app: &AppHandle) {
    if let Some(eden) = app.try_state::<Eden>() {
        let brain = Brain::new(keys::providers(&eden.settings));
        let _ = eden.conversation.send(Input::Brain(brain, keys::web()));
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
    let (island, start_island) = Island::start();
    // A voice from an older version may be gone.
    let known = eden_speech::engine::VOICES.contains(&settings.voice.as_str());
    let name = if known {
        &settings.voice
    } else {
        eden_speech::engine::BEST_VOICE
    };
    let voice = Arc::new(Mutex::new((name.to_owned(), settings.voice_speed)));
    let conversation = conversation::start(
        Desktop {
            app: app.clone(),
            settings: settings.clone(),
            voice: voice.clone(),
            island,
            ready_before: AtomicBool::new(false),
        },
        conversation::Config {
            waiting: "waiting for \"Hey Eden\"".into(),
            follow_up: Duration::from_secs_f32(settings.follow_up_seconds.clamp(0.0, 60.0)),
            interrupt_with_voice: settings.interrupt_with_voice,
            unload_after: Duration::from_secs_f32(
                settings.unload_minutes.clamp(0.0, 1440.0) * 60.0,
            ),
            home: settings.home.clone(),
            speak_reminders: settings.speak_reminders,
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
            shelf: shelf.clone(),
            replaced: data.join("replaced"),
        },
        Brain::new(keys::providers(&settings)),
        keys::web(),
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
        },
        move |event| {
            if let Event::Ready { microphone } = &event {
                name.lock().unwrap().clone_from(microphone);
            }
            drop(ear.send(Input::Ear(event)));
        },
    )?;
    start_island(listener.level());
    app.manage(Eden {
        listener,
        conversation,
        store,
        notebook,
        shelf,
        settings: settings.clone(),
        voice,
        muted: AtomicBool::new(false),
        microphone,
    });

    // A hotkey that another app already owns should not stop Eden from starting.
    let bind = |keys: &str, action: fn(&AppHandle, ShortcutState)| {
        let result = keys
            .parse::<Shortcut>()
            .map_err(|e| e.to_string())
            .and_then(|shortcut| {
                app.global_shortcut()
                    .on_shortcut(shortcut, move |app, _, event| action(app, event.state))
                    .map_err(|e| e.to_string())
            });
        match result {
            Ok(()) => {
                log(&format!("hotkey {keys} ready"));
                true
            }
            Err(error) => {
                log(&format!("problem: hotkey {keys} is unavailable: {error}"));
                false
            }
        }
    };
    let talk_ready = bind(&settings.talk_hotkey, |app, state| {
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
    bind(&settings.mute_hotkey, |app, state| {
        if state == ShortcutState::Pressed {
            toggle_mute(app);
        }
    });
    Ok(())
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
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if args.iter().any(|a| a == QUIT_FLAG) {
                return app.exit(0);
            }
            // Starting Eden again opens the window of the one that is running.
            window::open(app, page(&args));
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            keys::key_status,
            keys::save_key,
            keys::remove_key,
            keys::open_key_page,
            window::connect,
            window::voice,
            window::choose_voice,
            window::send,
            window::can_answer,
            window::stop,
            window::decide,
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
            window::open_link,
            window::folders,
            window::add_folder,
            window::remove_folder,
            window::skills,
            window::switch_skill,
            window::write_skill,
            window::remove_skill
        ])
        .setup(move |app| {
            let app = app.handle();
            if args.iter().any(|a| a == QUIT_FLAG) {
                // Nothing was running.
                std::process::exit(0);
            }
            log("starting");
            app.manage(window::Line::default());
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
