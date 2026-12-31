//! The chat window. It exists only while it is open, so that its browser
//! engine uses no memory the rest of the time.

use crate::backup::{self, Count};
use crate::clock::{self, Local};
use crate::conversation::{Input, Show, Written};
use crate::dialog;
use crate::notebook::{Memory, Reminder, Repeat};
use crate::shelf::Listed;
use crate::store::{Chat, Deed};
use crate::Eden;
use eden_listen::Command;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Mutex;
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

const LABEL: &str = "chat";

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
                paint_title_bar(&window);
                let handle = app.clone();
                window.on_window_event(move |event| {
                    if let WindowEvent::Destroyed = event {
                        handle.state::<Line>().set(None);
                    }
                });
            }
            Err(error) => crate::log(&format!("problem: the window did not open: {error}")),
        }
    });
}

/// Night, with white letters, like the menu below it. Older versions of Windows
/// only know the dark bar.
fn paint_title_bar(window: &WebviewWindow) {
    let Ok(handle) = window.hwnd() else { return };
    let handle = HWND(handle.0); // Tauri has another version of this type
    let night = 0x000A_1112_u32; // blue, green, red
    for (what, value) in [
        (DWMWA_USE_IMMERSIVE_DARK_MODE, 1),
        (DWMWA_CAPTION_COLOR, night),
        (DWMWA_TEXT_COLOR, 0x00FF_FFFF),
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

#[tauri::command(async)]
pub fn send(eden: State<Eden>, mut request: Written) -> Result<(), String> {
    request.text = request.text.trim().chars().take(20_000).collect();
    if request.text.is_empty() && request.pictures.is_empty() {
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
    tell(&eden, Input::Typed(request));
    Ok(())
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

#[tauri::command(async)]
pub fn add_folder(eden: State<Eden>, window: WebviewWindow) -> Result<(), String> {
    let add = || match dialog::folder(window.hwnd()?.0 as isize)? {
        Some(path) => eden.shelf.add_folder(&path),
        None => Ok(()),
    };
    add().map_err(|e: anyhow::Error| e.to_string())
}

#[tauri::command(async)]
pub fn remove_folder(eden: State<Eden>, name: String) -> Result<(), String> {
    eden.shelf.remove_folder(&name).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn skills(eden: State<Eden>) -> Vec<Listed> {
    eden.shelf.skills()
}

#[tauri::command(async)]
pub fn switch_skill(eden: State<Eden>, id: String, on: bool) -> Result<(), String> {
    eden.shelf.switch(&id, on).map_err(|e| e.to_string())
}

/// Adds a skill, or changes the user's own one with this id.
#[tauri::command(async)]
pub fn write_skill(
    eden: State<Eden>,
    id: String,
    name: String,
    about: String,
    text: String,
) -> Result<(), String> {
    let written = eden.shelf.write_skill(&id, &name, &about, &text);
    written.map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn remove_skill(eden: State<Eden>, id: String) -> Result<(), String> {
    eden.shelf.remove_skill(&id).map_err(|e| e.to_string())
}

/// Is any language model set up?
#[tauri::command(async)]
pub fn can_answer(eden: State<Eden>) -> bool {
    !crate::keys::providers(&eden.settings).is_empty()
}

#[tauri::command]
pub fn stop(eden: State<Eden>) {
    tell(&eden, Input::Stop);
}

/// The user's click on a question.
#[tauri::command]
pub fn decide(eden: State<Eden>, id: u32, yes: bool) {
    tell(&eden, Input::Decide(id, yes));
}

#[tauri::command(async)]
pub fn deeds(eden: State<Eden>) -> Result<Vec<Deed>, String> {
    eden.store.deeds().map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn forget_deeds(eden: State<Eden>) -> Result<(), String> {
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
