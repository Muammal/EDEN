//! The tray icon: Eden's only visible part while idle.

use crate::sun::Sun;
use crate::{startup, window};
use serde::Serialize;
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi};
use windows::Win32::UI::WindowsAndMessaging::SM_CXSMICON;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Look {
    Waiting,
    Listening,
    Thinking,
    /// Only a click by the user goes on from here.
    Asking,
    Speaking,
    Muted,
    Problem,
}

pub struct Tray {
    status: MenuItem<Wry>,
    mute: CheckMenuItem<Wry>,
    talk: MenuItem<Wry>,
}

pub fn build(app: &AppHandle) -> tauri::Result<()> {
    let status = MenuItem::with_id(app, "status", "Starting…", false, None::<&str>)?;
    let talk = MenuItem::with_id(app, "talk", "Talk key: none", false, None::<&str>)?;
    let open = MenuItem::with_id(app, "open", "Open Eden", true, None::<&str>)?;
    let mute = CheckMenuItem::with_id(app, "mute", "Mute microphone", true, false, None::<&str>)?;
    let login = CheckMenuItem::with_id(
        app,
        "login",
        "Start with Windows",
        true,
        startup::enabled(),
        None::<&str>,
    )?;
    let keys = MenuItem::with_id(app, "keys", "Set API keys…", true, None::<&str>)?;
    let folder = MenuItem::with_id(app, "folder", "Open settings folder", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Eden", true, None::<&str>)?;
    let line = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(
        app,
        &[
            &status, &talk, &line, &open, &mute, &keys, &login, &folder, &line, &quit,
        ],
    )?;
    TrayIconBuilder::with_id("eden")
        .icon(icon(Look::Muted))
        .tooltip("Eden is starting")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                window::open(tray.app_handle(), "");
            }
        })
        .on_menu_event(move |app, event| match event.id().as_ref() {
            "mute" => crate::toggle_mute(app),
            "open" => window::open(app, ""),
            "keys" => window::open(app, "keys"),
            "login" => {
                if let Err(error) = startup::enable(!startup::enabled()) {
                    crate::log(&format!("problem: start with Windows not changed: {error}"));
                }
                let _ = login.set_checked(startup::enabled());
            }
            "folder" => crate::open_folder(),
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app)?;
    app.manage(Tray { status, mute, talk });
    Ok(())
}

pub fn show(app: &AppHandle, look: Look, text: &str) {
    if let Some(tray) = app.try_state::<Tray>() {
        let _ = tray.status.set_text(text);
    }
    if let Some(tray) = app.tray_by_id("eden") {
        let _ = tray.set_icon(Some(icon(look)));
        // Windows cuts tooltips off at 127 characters.
        let tip: String = format!("Eden: {text}").chars().take(120).collect();
        let _ = tray.set_tooltip(Some(tip));
    }
}

pub fn show_muted(app: &AppHandle, muted: bool) {
    if let Some(tray) = app.try_state::<Tray>() {
        let _ = tray.mute.set_checked(muted);
    }
}

/// Tells the user which key to hold, or that another program already uses it.
pub fn show_talk_key(app: &AppHandle, text: &str) {
    if let Some(tray) = app.try_state::<Tray>() {
        let _ = tray.talk.set_text(text);
    }
}

/// The sun, in the colour that stands out on the taskbar: gold on a dark one,
/// night on a light one. Its rays are out while Eden is muted, and it has a
/// ring when it needs the user.
fn icon(look: Look) -> Image<'static> {
    // SAFETY: only asks for the size of a small icon.
    let n = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()) }.max(16);
    let [r, g, b] = if startup::light_taskbar() {
        [18, 17, 10]
    } else {
        [249, 193, 6]
    };
    let sun = Sun::still(look);
    // The rays are longest while Eden speaks: 114 units.
    let pixel = 2.0 * 115.0 / n as f32;
    let place = |i: i32| (i as f32 + 0.5 - n as f32 / 2.0) * pixel;
    let mut pixels = Vec::with_capacity((n * n * 4) as usize);
    for y in 0..n {
        for x in 0..n {
            let cover = sun.at(place(x), place(y), pixel);
            pixels.extend([r, g, b, (cover * 255.0) as u8]);
        }
    }
    Image::new_owned(pixels, n as u32, n as u32)
}
