//! The chat window. It exists only while it is open, so that its browser
//! engine uses no memory the rest of the time.

use crate::backup::{self, Count};
use crate::browser::Browser;
use crate::calendar::Listed as ListedCalendar;
use crate::claude;
use crate::clock::{self, Local};
use crate::connectors::{self, Overview};
use crate::conversation::{Input, Show, Written};
use crate::dialog;
use crate::events::Entry;
use crate::focus::{self, Plan, Running};
use crate::habits;
use crate::ical::Event;
use crate::models::{self, Installer};
use crate::notebook::{Memory, Reminder, Repeat};
use crate::notes::Note;
use crate::papers;
use crate::plugins::Plugin;
use crate::screen::Verdict;
use crate::services;
use crate::settings::Choices;
use crate::shelf::Card;
use crate::store::{Chat, ChatFolder, Deed, Hit};
use crate::undo;
use crate::updates::{self, News};
use crate::usage::Used;
use crate::{Eden, Hotkey, Hotkeys};
use eden_brain::offline::{self, Model};
use eden_hands::folder;
use eden_listen::Command;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Mutex;
use std::time::Duration;
use tauri::ipc::Channel;
use tauri::window::Color;
use tauri::{
    AppHandle, Manager, State, UserAttentionType, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    WindowEvent,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
};

pub const LABEL: &str = "chat";
/// Blue, green, red.
const NIGHT: u32 = 0x000A_1112;

/// The way to the open window, if there is one.
#[derive(Default)]
pub struct Line(Mutex<Option<Channel<Show>>>);

impl Line {
    pub fn send(&self, show: Show) {
        if let Some(channel) = &*self.0.lock().unwrap() {
            let _ = channel.send(show);
        }
    }

    fn set(&self, channel: Option<Channel<Show>>) {
        *self.0.lock().unwrap() = channel;
    }
}

/// Opens the window or brings it to the front. `page` is where to go, such as
/// "keys", or empty.
pub fn open(app: &AppHandle, page: &'static str) {
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.unminimize();
        let _ = window.set_focus();
        if !page.is_empty() {
            app.state::<Line>().send(Show::Page { page: page.into() });
        }
        return;
    }
    let app = app.clone();
    // Creating a window from a menu handler can deadlock on Windows.
    std::thread::spawn(move || {
        let page = format!("index.html#{page}");
        let result = WebviewWindowBuilder::new(&app, LABEL, WebviewUrl::App(page.into()))
            .title("Eden")
            .inner_size(1040.0, 760.0)
            .min_inner_size(420.0, 480.0)
            .center()
            .background_color(Color(18, 17, 10, 255))
            // Otherwise pictures cannot be dropped into the page.
            .disable_drag_drop_handler()
            .build();
        match result {
            Ok(window) => {
                paint_title_bar(&window, NIGHT, true);
                if let Some(eden) = app.try_state::<Eden>() {
                    let size = eden.choices.lock().unwrap().text_size;
                    let _ = window.set_zoom(size.into());
                }
                let handle = app.clone();
                window.on_window_event(move |event| {
                    if let WindowEvent::Destroyed = event {
                        handle.state::<Line>().set(None);
                        handle.state::<Browser>().close();
                    }
                });
            }
            Err(error) => crate::log(&format!("problem: the window did not open: {error}")),
        }
    });
}

/// Like the menu below it. Older versions of Windows only know a light bar and a
/// dark one.
#[tauri::command]
pub fn paint(window: WebviewWindow, color: String, dark: bool) {
    if let Some(color) = as_windows_color(&color) {
        paint_title_bar(&window, color, dark);
    }
}

/// "#RRGGBB" or "#RGB", as blue, green and red.
fn as_windows_color(text: &str) -> Option<u32> {
    let digits = text.strip_prefix('#')?;
    let number = u32::from_str_radix(digits, 16).ok()?;
    let (r, g, b) = match digits.len() {
        6 => (number >> 16, number >> 8 & 0xff, number & 0xff),
        // "#fc0" is short for "#ffcc00".
        3 => (
            (number >> 8) * 17,
            (number >> 4 & 15) * 17,
            (number & 15) * 17,
        ),
        _ => return None,
    };
    Some(b << 16 | g << 8 | r)
}

fn paint_title_bar(window: &WebviewWindow, color: u32, dark: bool) {
    let Ok(handle) = window.hwnd() else { return };
    let handle = HWND(handle.0); // Tauri has another version of this type
    let letters = if dark { 0x00FF_FFFF } else { NIGHT };
    for (what, value) in [
        (DWMWA_USE_IMMERSIVE_DARK_MODE, dark.into()),
        (DWMWA_CAPTION_COLOR, color),
        (DWMWA_TEXT_COLOR, letters),
    ] {
        // SAFETY: each of these settings is a 32-bit number.
        let _ = unsafe { DwmSetWindowAttribute(handle, what, (&raw const value).cast(), 4) };
    }
}

/// Opens a web address in the user's own browser.
pub fn open_in_browser(url: &str) -> Result<(), String> {
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err("Only web addresses can be opened.".into());
    }
    eden_hands::open(url).map_err(|e| e.to_string())
}

/// Brings the window in front of the user, or makes its taskbar button flash
/// if Windows does not allow that.
pub fn attention(app: &AppHandle, page: &'static str) {
    open(app, page);
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.request_user_attention(Some(UserAttentionType::Critical));
    }
}

fn tell(eden: &Eden, input: Input) {
    let _ = eden.conversation.send(input);
}

#[tauri::command]
pub fn connect(eden: State<Eden>, line: State<Line>, channel: Channel<Show>) {
    line.set(Some(channel));
    tell(&eden, Input::Hello);
}

/// A request can hold this many pictures. More do not fit into what a free plan
/// allows in a minute.
const PICTURES: usize = 2;
const LARGEST_PICTURE: usize = 4 << 20;
const MENTIONS: usize = 4;

#[tauri::command(async)]
pub fn send(eden: State<Eden>, mut request: Written) -> Result<(), String> {
    request.text = request.text.trim().chars().take(20_000).collect();
    if request.text.is_empty() && request.pictures.is_empty() && request.files.is_empty() {
        return Ok(());
    }
    let whole = request.pictures.iter().all(|p| {
        [(&p.full, LARGEST_PICTURE), (&p.small, 200_000)]
            .into_iter()
            .all(|(url, limit)| url.starts_with("data:image/jpeg;base64,") && url.len() <= limit)
    });
    if !whole || request.pictures.len() > PICTURES {
        return Err("Eden cannot use these pictures".into());
    }
    request.mentions.truncate(MENTIONS);
    tell(&eden, Input::Typed(request));
    Ok(())
}

/// Keeps a copy of a file for the next message. Its name is in the header
/// "name", written like in a web address.
#[tauri::command(async)]
pub fn attach(eden: State<Eden>, request: tauri::ipc::Request) -> Result<String, String> {
    let name = request.headers().get("name").and_then(|n| n.to_str().ok());
    let name = eden_web::decode(name.unwrap_or_default()).unwrap_or_default();
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("the file did not arrive".into());
    };
    eden.attached.add(&name, bytes).map_err(|e| e.to_string())
}

/// Forgets that copy again.
#[tauri::command(async)]
pub fn unattach(eden: State<Eden>, name: String) {
    eden.attached.drop_new(&name);
}

/// The names of the added folders, and where they are.
#[tauri::command(async)]
pub fn folders(eden: State<Eden>) -> Vec<(String, String)> {
    let places = eden.shelf.places().into_iter();
    places
        .map(|p| {
            let path = p.path.to_string_lossy().replacen(r"\\?\", "", 1);
            (p.name, path)
        })
        .collect()
}

/// Returns what the new folder is called, or `None` if the user cancels.
#[tauri::command(async)]
pub fn add_folder(eden: State<Eden>, window: WebviewWindow) -> Result<Option<String>, String> {
    let add = || match dialog::folder(window.hwnd()?.0 as isize)? {
        Some(path) => eden.shelf.add_folder(&path).map(Some),
        None => Ok(None),
    };
    add().map_err(|e: anyhow::Error| e.to_string())
}

/// The open chat is about this added folder, or about none.
#[tauri::command]
pub fn work_in(eden: State<Eden>, name: Option<String>) {
    tell(&eden, Input::Place(name));
}

#[tauri::command]
pub fn choices(eden: State<Eden>) -> Choices {
    eden.choices.lock().unwrap().clone()
}

/// Keeps what the user has chosen, and returns it as it was understood.
#[tauri::command(async)]
pub fn choose(
    eden: State<Eden>,
    window: WebviewWindow,
    choices: Choices,
) -> Result<Choices, String> {
    let choices = choices.tidy();
    crate::settings::save_choices(&choices).map_err(|e| e.to_string())?;
    eden.choices.lock().unwrap().clone_from(&choices);
    tell(&eden, Input::Choices(choices.clone()));
    let _ = window.set_zoom(choices.text_size.into());
    Ok(choices)
}

#[tauri::command(async)]
pub fn remove_folder(eden: State<Eden>, name: String) -> Result<(), String> {
    eden.shelf.remove_folder(&name).map_err(|e| e.to_string())?;
    tell(&eden, Input::Places);
    Ok(())
}

#[tauri::command(async)]
pub fn skills(eden: State<Eden>) -> Vec<Card> {
    eden.shelf.cards()
}

/// The instructions of a skill, for the user to read.
#[tauri::command(async)]
pub fn skill_text(eden: State<Eden>, id: String) -> Result<String, String> {
    let skill = eden.shelf.skill(&id).map(|s| s.text);
    skill.ok_or_else(|| "there is no such skill".into())
}

/// How often plugins, skills and services were used.
#[tauri::command(async)]
pub fn habits(eden: State<Eden>) -> habits::All {
    eden.habits.all()
}

#[tauri::command(async)]
pub fn forget_habit(eden: State<Eden>, name: String) {
    eden.habits.forget(Some(&name));
}

#[tauri::command(async)]
pub fn switch_skill(eden: State<Eden>, id: String, on: bool) -> Result<(), String> {
    eden.shelf.switch(&id, on).map_err(|e| e.to_string())
}

/// Adds a skill, or changes the user's own one with this id. Returns the id.
#[tauri::command(async)]
pub fn write_skill(
    eden: State<Eden>,
    id: String,
    name: String,
    about: String,
    text: String,
) -> Result<String, String> {
    let written = eden.shelf.write_skill(&id, &name, &about, &text);
    written.map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn remove_skill(eden: State<Eden>, id: String) -> Result<(), String> {
    eden.shelf.remove_skill(&id).map_err(|e| e.to_string())?;
    // Another skill may get this id one day.
    eden.habits.forget(Some(&format!("skill:{id}")));
    Ok(())
}

/// Is any language model set up?
#[tauri::command(async)]
pub fn can_answer(eden: State<Eden>) -> bool {
    !services::providers(&eden.settings.lock().unwrap()).is_empty()
}

#[tauri::command]
pub fn stop(eden: State<Eden>) {
    tell(&eden, Input::Stop);
}

/// The user's click on a question.
#[tauri::command]
pub fn decide(eden: State<Eden>, id: u32, answer: String, instead: String, key: bool) {
    let verdict = match answer.as_str() {
        "once" => Verdict::Once,
        "always" => Verdict::Always,
        _ => Verdict::No(instead.trim().chars().take(2000).collect()),
    };
    tell(&eden, Input::Decide(id, verdict, key));
}

/// Gives a waiting message to Eden now.
#[tauri::command]
pub fn send_now(eden: State<Eden>, id: u32) {
    tell(&eden, Input::Now(id));
}

/// Takes a waiting message back.
#[tauri::command]
pub fn unsend(eden: State<Eden>, id: u32) {
    tell(&eden, Input::Unsend(id));
}

/// Takes back a change that Eden has made to a file.
#[tauri::command(async)]
pub fn undo(eden: State<Eden>, id: i64) -> Result<(), String> {
    let (shelf, papers) = (&eden.shelf, &eden.papers);
    undo::change(&eden.store, shelf, papers, &eden.replaced, id).map_err(|e| format!("{e:#}"))
}

/// Opens a document that Eden has made, or the folder it is in.
#[tauri::command(async)]
pub fn open_document(eden: State<Eden>, id: i64, in_folder: bool) -> Result<(), String> {
    let change = eden.store.change(id).map_err(|e| e.to_string())?;
    let change = change.ok_or("Nothing is known about this file.")?;
    papers::open(&change.path, in_folder).map_err(|e| format!("{e:#}"))
}

/// The files and notes that "@" can point at.
#[derive(Serialize)]
pub struct Targets {
    files: Vec<String>,
    notes: Vec<String>,
}

const TARGETS: usize = 8;

/// Whatever has all of these words in its name. `place` is the folder that the
/// chat is about.
#[tauri::command(async)]
pub fn targets(eden: State<Eden>, words: String, place: Option<String>) -> Targets {
    let choices = eden.choices.lock().unwrap().clone();
    let mut places = match choices.on("folders") {
        true => eden.shelf.places(),
        false => Vec::new(),
    };
    places.retain(|p| place.as_ref().is_none_or(|name| p.name == *name));
    let notes = match choices.on("notes") {
        true => eden.notebook.notes().unwrap_or_default(),
        false => Vec::new(),
    };
    let wanted = words.to_lowercase();
    let fits = |title: &String| {
        let title = title.to_lowercase();
        wanted.split_whitespace().all(|w| title.contains(w))
    };
    Targets {
        files: folder::names(&places, &words, TARGETS, Duration::from_millis(600)),
        notes: notes
            .into_iter()
            .map(|n| n.title)
            .filter(fits)
            .take(TARGETS / 2)
            .collect(),
    }
}

#[tauri::command(async)]
pub fn deeds(eden: State<Eden>) -> Result<Vec<Deed>, String> {
    eden.store.deeds().map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn forget_deeds(eden: State<Eden>) -> Result<(), String> {
    eden.habits.forget(None);
    eden.store.forget_deeds().map_err(|e| e.to_string())
}

/// What the microphone hears right now.
#[derive(Serialize)]
pub struct Hearing {
    /// 0 to 1.
    level: f32,
    /// Empty if no microphone has been found yet.
    microphone: String,
    muted: bool,
}

#[tauri::command]
pub fn hearing(eden: State<Eden>) -> Hearing {
    Hearing {
        level: eden.listener.level().get(),
        microphone: eden.microphone.lock().unwrap().clone(),
        muted: eden.muted.load(Ordering::SeqCst),
    }
}

#[derive(Serialize)]
pub struct About {
    version: &'static str,
    folder: String,
}

#[tauri::command]
pub fn about() -> About {
    About {
        version: env!("CARGO_PKG_VERSION"),
        folder: crate::settings::data_dir()
            .map_or_else(|_| String::new(), |dir| dir.display().to_string()),
    }
}

#[tauri::command(async)]
pub fn open_data_folder() {
    crate::open_folder();
}

/// What was saved or restored, and the file.
#[derive(Serialize)]
pub struct BackedUp {
    count: Count,
    path: String,
}

/// `None` if the user cancels.
#[tauri::command(async)]
pub fn save_backup(eden: State<Eden>, window: WebviewWindow) -> Result<Option<BackedUp>, String> {
    let day = clock::full(clock::now());
    let day = day.split(", ").nth(1).unwrap_or("today");
    let name = format!("Eden backup {day}.json");
    with_file(
        &window,
        |owner| dialog::save(owner, &name),
        |path| backup::save(path, &eden.store, &eden.notebook, &eden.shelf),
    )
}

/// `None` if the user cancels.
#[tauri::command(async)]
pub fn restore_backup(
    eden: State<Eden>,
    window: WebviewWindow,
) -> Result<Option<BackedUp>, String> {
    let done = with_file(&window, dialog::open, |path| {
        backup::restore(path, &eden.store, &eden.notebook, &eden.shelf)
    });
    tell(&eden, Input::Reminders);
    done
}

fn with_file(
    window: &WebviewWindow,
    choose: impl FnOnce(isize) -> anyhow::Result<Option<PathBuf>>,
    action: impl FnOnce(&Path) -> anyhow::Result<Count>,
) -> Result<Option<BackedUp>, String> {
    let run = || {
        let Some(path) = choose(window.hwnd()?.0 as isize)? else {
            return Ok(None);
        };
        Ok(Some(BackedUp {
            count: action(&path)?,
            path: path.display().to_string(),
        }))
    };
    run().map_err(|e: anyhow::Error| e.to_string())
}

#[tauri::command]
pub fn voice(eden: State<Eden>) -> (String, f32) {
    eden.voice.lock().unwrap().clone()
}

/// Keeps the voice, and lets the user hear it.
#[tauri::command(async)]
pub fn choose_voice(eden: State<Eden>, voice: String, speed: f32) -> Result<(), String> {
    if !eden_speech::engine::VOICES.contains(&voice.as_str()) || !(0.5..=2.0).contains(&speed) {
        return Err("Eden does not have this voice".into());
    }
    crate::settings::save_voice(&voice, speed).map_err(|e| e.to_string())?;
    *eden.voice.lock().unwrap() = (voice.clone(), speed);
    tell(&eden, Input::Voice(voice, speed));
    Ok(())
}

#[tauri::command(async)]
pub fn memories(eden: State<Eden>) -> Result<Vec<Memory>, String> {
    eden.notebook.memories().map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn add_memory(eden: State<Eden>, text: String) -> Result<(), String> {
    eden.notebook.remember(&text).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn forget_memory(eden: State<Eden>, id: i64) -> Result<(), String> {
    eden.notebook.forget(id).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command(async)]
pub fn reminders(eden: State<Eden>) -> Result<Vec<Reminder>, String> {
    eden.notebook.reminders().map_err(|e| e.to_string())
}

/// `at` is a local time, such as "2026-12-31T14:00".
#[tauri::command(async)]
pub fn add_reminder(
    eden: State<Eden>,
    text: String,
    at: String,
    repeat: Repeat,
) -> Result<(), String> {
    let due = Local::parse(&at)
        .and_then(Local::moment)
        .ok_or("choose a date and a time")?;
    eden.notebook
        .add_reminder(&text, due, repeat)
        .map_err(|e| e.to_string())?;
    tell(&eden, Input::Reminders);
    Ok(())
}

#[tauri::command(async)]
pub fn remove_reminder(eden: State<Eden>, id: i64) -> Result<(), String> {
    eden.notebook.cancel(id).map_err(|e| e.to_string())?;
    tell(&eden, Input::Reminders);
    Ok(())
}

#[tauri::command]
pub fn talk(eden: State<Eden>) {
    eden.listener.send(Command::Talk);
}

#[tauri::command]
pub fn open_chat(eden: State<Eden>, id: Option<i64>) {
    tell(&eden, Input::Open(id));
}

#[tauri::command(async)]
pub fn chats(eden: State<Eden>) -> Result<Vec<Chat>, String> {
    eden.store.chats().map_err(|e| e.to_string())
}

/// The chats in which all of these words are.
#[tauri::command(async)]
pub fn search_chats(eden: State<Eden>, words: String) -> Result<Vec<Hit>, String> {
    eden.store.search(&words).map_err(|e| e.to_string())
}

/// How many of the free requests are left, for the models that are set up.
#[tauri::command(async)]
pub fn usage(eden: State<Eden>) -> Vec<Used> {
    let free = services::free_names(&eden.settings.lock().unwrap());
    let used = eden.usage.today().into_iter();
    used.filter(|u| free.contains(&u.name)).collect()
}

/// The models on this computer.
#[derive(Serialize)]
pub struct Offline {
    /// `None` if Ollama is not running.
    models: Option<Vec<Model>>,
    /// Ollama is on this computer.
    installed: bool,
    /// The one that steps in, or empty.
    chosen: String,
}

#[tauri::command(async)]
pub fn offline_models(eden: State<Eden>) -> Offline {
    let settings = eden.settings.lock().unwrap().clone();
    Offline {
        models: offline::models(&settings.local_url),
        installed: ollama().is_some(),
        chosen: settings.local_model,
    }
}

/// Lets this model answer when no other one does, or none if it is empty.
#[tauri::command(async)]
pub fn use_offline(app: AppHandle, name: String) -> Result<(), String> {
    choose_offline(&app, &name)
}

pub fn choose_offline(app: &AppHandle, name: &str) -> Result<(), String> {
    let eden = app.state::<Eden>();
    let mut settings = eden.settings.lock().unwrap();
    let sees = if name.is_empty() {
        false
    } else {
        let models = offline::models(&settings.local_url).unwrap_or_default();
        let model = models.into_iter().find(|m| m.name == name);
        model.ok_or("this model is no longer there")?.sees
    };
    crate::settings::save_offline(name, sees).map_err(|e| e.to_string())?;
    (settings.local_model, settings.local_sees) = (name.into(), sees);
    drop(settings);
    crate::reload_brain(app);
    Ok(())
}

/// Models on Hugging Face with these words in their name, or the best ones for
/// this computer.
#[tauri::command(async)]
pub fn find_models(eden: State<Eden>, words: String) -> Result<models::Search, String> {
    let url = eden.settings.lock().unwrap().local_url.clone();
    models::search(&eden.web, &url, &words)
}

/// Downloads a model that the user has clicked on.
#[tauri::command(async)]
pub fn install_model(
    app: AppHandle,
    name: String,
    title: String,
    bytes: u64,
) -> Result<(), String> {
    models::install(&app, name, title, bytes)
}

/// The installation that is going on, or the last one.
#[tauri::command]
pub fn installing(installer: State<Installer>) -> Option<models::Job> {
    installer.job()
}

#[tauri::command]
pub fn cancel_install(installer: State<Installer>) {
    installer.cancel();
}

/// Deletes a model from this computer, after the user has clicked twice.
#[tauri::command(async)]
pub fn remove_model(app: AppHandle, eden: State<Eden>, name: String) -> Result<(), String> {
    let settings = eden.settings.lock().unwrap().clone();
    offline::remove(&settings.local_url, &name)?;
    if settings.local_model == name {
        choose_offline(&app, "")?;
    }
    services::gone(&app, None, Some(&name))
}

pub fn ollama() -> Option<PathBuf> {
    let programs = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Programs");
    Some(programs.join("Ollama").join("ollama app.exe")).filter(|p| p.is_file())
}

/// Starts Ollama if it is installed, and shows where to get it otherwise.
#[tauri::command(async)]
pub fn start_ollama() -> Result<(), String> {
    match ollama() {
        Some(program) => serve(&program).map_err(|e| e.to_string()),
        None => open_in_browser("https://ollama.com/download"),
    }
}

/// Starts the part of Ollama that answers. Its app would open a window of its own.
fn serve(app: &Path) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    use std::process::Stdio;
    const NO_WINDOW: u32 = 0x0800_0000;
    std::process::Command::new(app.with_file_name("ollama.exe"))
        .arg("serve")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(NO_WINDOW)
        .spawn()
        .map(drop)
}

/// Has Ollama running, if it is installed, and waits until it answers.
pub fn wake_ollama(url: &str) {
    const TRIES: u32 = 40;
    if offline::version(url).is_some() {
        return;
    }
    let Some(program) = ollama() else { return };
    crate::log("starting Ollama");
    if serve(&program).is_err() {
        return;
    }
    for _ in 0..TRIES {
        std::thread::sleep(std::time::Duration::from_millis(500));
        if offline::version(url).is_some() {
            return;
        }
    }
    crate::log("problem: Ollama does not start");
}

#[tauri::command(async)]
pub fn calendars(eden: State<Eden>) -> Vec<ListedCalendar> {
    eden.calendars.list(&eden.web)
}

/// Returns the name of the calendar, which may be empty.
#[tauri::command(async)]
pub fn add_calendar(eden: State<Eden>, address: String) -> Result<String, String> {
    eden.calendars.add(&eden.web, &address)
}

#[tauri::command(async)]
pub fn remove_calendar(eden: State<Eden>, slot: usize) -> Result<(), String> {
    eden.calendars.remove(slot)
}

/// The appointments of so many days, from this date on.
#[tauri::command(async)]
pub fn events(eden: State<Eden>, from: String, days: i64) -> Result<Vec<Event>, String> {
    let first = Local::parse(&format!("{from} 00:00")).ok_or("this is not a date")?;
    let end = first.at(0, days.clamp(1, 400)).moment();
    let (from, to) = first.moment().zip(end).ok_or("this is not a date")?;
    Ok(eden
        .calendars
        .between(&eden.web, &eden.notebook, from, to)
        .0)
}

/// An event of the user's own calendar, as it can be changed.
#[tauri::command(async)]
pub fn event(eden: State<Eden>, id: i64) -> Result<Option<Entry>, String> {
    eden.notebook.event(id).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn save_event(eden: State<Eden>, event: Entry) -> Result<Entry, String> {
    eden.notebook.save_event(event).map_err(|e| e.to_string())
}

/// `only` is the moment at which the one time begins that should not take place.
#[tauri::command(async)]
pub fn remove_event(eden: State<Eden>, id: i64, only: Option<i64>) -> Result<(), String> {
    let gone = eden.notebook.remove_event(id, only);
    gone.map(|_| ()).map_err(|e| e.to_string())
}

/// Saves the user's own calendar as a file. Returns where, or `None` if the
/// user cancels.
#[tauri::command(async)]
pub fn export_calendar(eden: State<Eden>, window: WebviewWindow) -> Result<Option<String>, String> {
    let run = || {
        let Some(path) = dialog::save_calendar(window.hwnd()?.0 as isize)? else {
            return Ok(None);
        };
        std::fs::write(&path, eden.notebook.calendar_file()?)?;
        Ok(Some(path.display().to_string()))
    };
    run().map_err(|e: anyhow::Error| e.to_string())
}

#[tauri::command(async)]
pub fn connectors(eden: State<Eden>) -> Overview {
    eden.connectors.overview()
}

fn open_page(url: &str) {
    if let Err(error) = open_in_browser(url) {
        crate::log(&format!("problem: a page was not opened: {error}"));
    }
}

/// Returns after the user has signed in.
#[tauri::command(async)]
pub fn connect_service(eden: State<Eden>, id: String, token: String) -> Result<(), String> {
    eden.connectors.connect(&id, &token, &open_page)
}

/// `place` is an address, or a command.
#[tauri::command(async)]
pub fn add_service(eden: State<Eden>, name: String, place: String) -> Result<(), String> {
    eden.connectors.add(&name, &place, &open_page)
}

/// What the user has to do now, while a service is being connected.
#[tauri::command(async)]
pub fn connecting(eden: State<Eden>) -> String {
    eden.connectors.telling()
}

#[tauri::command(async)]
pub fn stop_connecting(eden: State<Eden>) {
    eden.connectors.stop();
}

#[tauri::command(async)]
pub fn disconnect_service(eden: State<Eden>, id: String) -> Result<(), String> {
    eden.connectors.disconnect(&id)?;
    eden.habits.forget(Some(&format!("connector:{id}")));
    Ok(())
}

#[tauri::command(async)]
pub fn switch_service(eden: State<Eden>, id: String, on: bool) -> Result<(), String> {
    eden.connectors.switch(&id, on)
}

#[tauri::command(async)]
pub fn save_google(id: String, secret: String) -> Result<(), String> {
    connectors::save_google(&id, &secret)
}

#[tauri::command(async)]
pub fn forget_google() -> Result<(), String> {
    connectors::forget_google()
}

#[tauri::command(async)]
pub fn open_service_page(id: String) -> Result<(), String> {
    open_in_browser(connectors::page_of(&id).ok_or("there is no page")?)
}

#[tauri::command(async)]
pub fn claude_command() -> Result<String, String> {
    let eden = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(claude::command(&eden))
}

/// Opens the extension for the Claude app, which then asks the user.
#[tauri::command(async)]
pub fn add_to_claude() -> Result<(), String> {
    let run = || {
        let eden = std::env::current_exe()?;
        let path = claude::extension(&eden, &crate::settings::data_dir()?)?;
        eden_hands::open(&path.display().to_string())
    };
    run().map_err(|e: anyhow::Error| e.to_string())
}

#[tauri::command]
pub fn plugins() -> Vec<Plugin> {
    crate::plugins::ALL.to_vec()
}

#[tauri::command(async)]
pub fn notes(eden: State<Eden>) -> Result<Vec<Note>, String> {
    eden.notebook.notes().map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn save_note(eden: State<Eden>, id: i64, title: String, text: String) -> Result<Note, String> {
    let saved = eden.notebook.save_note(id, &title, &text);
    saved.map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn remove_note(eden: State<Eden>, id: i64) -> Result<(), String> {
    eden.notebook.remove_note(id).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn focus(eden: State<Eden>) -> Option<Running> {
    focus::running(&eden.notebook)
}

#[tauri::command(async)]
pub fn start_focus(eden: State<Eden>, minutes: i64, pause: i64, rounds: i64) -> Result<(), String> {
    let plan = Plan {
        minutes,
        pause,
        rounds,
    };
    focus::start(&eden.notebook, plan).map_err(|e| e.to_string())?;
    tell(&eden, Input::Reminders);
    Ok(())
}

#[tauri::command(async)]
pub fn stop_focus(eden: State<Eden>) -> Result<(), String> {
    focus::stop(&eden.notebook).map_err(|e| e.to_string())?;
    tell(&eden, Input::Reminders);
    Ok(())
}

/// What is known about newer versions, or what GitHub says if `look` is set.
#[tauri::command(async)]
pub fn news(app: AppHandle, look: bool) -> Result<Option<News>, String> {
    match look {
        true => updates::look(&app).map(Some),
        false => Ok(updates::known(&app)),
    }
}

#[tauri::command(async)]
pub fn open_update() -> Result<(), String> {
    updates::open_page()
}

#[tauri::command]
pub fn hotkeys(keys: State<Hotkeys>) -> Vec<Hotkey> {
    keys.0.lock().unwrap().clone()
}

/// The next request is not about the selected text after all.
#[tauri::command]
pub fn drop_selected(eden: State<Eden>) {
    tell(&eden, Input::Selected(None));
}

/// Puts an answer in place of the text that is selected in the other app.
#[tauri::command(async)]
pub fn put_back(eden: State<Eden>, text: String) -> Result<(), String> {
    let done = crate::selection::put_back(&text);
    let (what, outcome) = match &done {
        Ok(app) => (format!("Replace the selected text in {app}"), "done".into()),
        Err(why) => ("Replace the selected text".into(), format!("failed: {why}")),
    };
    let _ = eden.store.add_deed(&what, &outcome);
    done.map(drop)
}

#[tauri::command(async)]
pub fn rename_chat(eden: State<Eden>, id: i64, name: String) -> Result<(), String> {
    eden.store.rename(id, &name).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn pin_chat(eden: State<Eden>, id: i64, pinned: bool) -> Result<(), String> {
    eden.store.pin(id, pinned).map_err(|e| e.to_string())
}

/// Puts a chat into a chat folder, or takes it out.
#[tauri::command(async)]
pub fn move_chat(eden: State<Eden>, id: i64, folder: Option<i64>) -> Result<(), String> {
    eden.store.move_chat(id, folder).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn new_chat_in(eden: State<Eden>, folder: i64) {
    tell(&eden, Input::NewIn(folder));
}

#[tauri::command(async)]
pub fn chat_folders(eden: State<Eden>) -> Result<Vec<ChatFolder>, String> {
    eden.store.folders().map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn add_chat_folder(eden: State<Eden>, name: String) -> Result<i64, String> {
    eden.store.add_folder(&name).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn rename_chat_folder(eden: State<Eden>, id: i64, name: String) -> Result<(), String> {
    let renamed = eden.store.rename_folder(id, &name);
    renamed.map_err(|e| e.to_string())
}

/// The chats in it stay.
#[tauri::command(async)]
pub fn delete_chat_folder(eden: State<Eden>, id: i64) -> Result<(), String> {
    eden.store.delete_folder(id).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn delete_chat(eden: State<Eden>, id: i64) -> Result<(), String> {
    eden.store.delete(id).map_err(|e| e.to_string())?;
    tell(&eden, Input::Deleted(id));
    Ok(())
}

#[tauri::command(async)]
pub fn open_link(url: String) -> Result<(), String> {
    open_in_browser(&url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_wants_colours_the_other_way_round() {
        assert_eq!(as_windows_color("#12110A"), Some(NIGHT));
        assert_eq!(as_windows_color("#fc0"), Some(0x0000_CCFF));
        for bad in ["", "#", "red", "#12345", "#12110A80", "rgb(1, 2, 3)"] {
            assert_eq!(as_windows_color(bad), None, "{bad}");
        }
    }
}
