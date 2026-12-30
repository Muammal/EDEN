//! The tray icon: Eden's only visible part while idle.

use crate::{startup, window};
use serde::Serialize;
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Look {
    Waiting,
    Listening,
    Thinking,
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

/// A ring with a core: always gold while Eden is well. The core turns dark
/// while it listens, and the ring pale while it thinks and deep while it speaks.
/// Muted is grey with a slash, and a problem is red.
fn icon(look: Look) -> Image<'static> {
    const N: usize = 32;
    let (ring, core, slash) = match look {
        Look::Waiting => ([204, 156, 48], [255, 248, 228], false),
        Look::Listening => ([255, 204, 77], [96, 64, 8], false),
        Look::Thinking => ([240, 221, 170], [204, 156, 48], false),
        Look::Speaking => ([158, 106, 18], [255, 212, 98], false),
        Look::Muted => ([128, 128, 128], [70, 70, 70], true),
        Look::Problem => ([200, 66, 58], [250, 235, 230], false),
    };
    let mix = |a: [i32; 3], b: [i32; 3], t: f32| -> [f32; 3] {
        std::array::from_fn(|i| a[i] as f32 * (1.0 - t) + b[i] as f32 * t)
    };
    let mut pixels = Vec::with_capacity(N * N * 4);
    for y in 0..N {
        for x in 0..N {
            let (dx, dy) = (x as f32 - 15.5, y as f32 - 15.5);
            let r = (dx * dx + dy * dy).sqrt();
            let mut rgb = mix(ring, core, (7.0 - r).clamp(0.0, 1.0));
            let mut alpha = (15.0 - r).clamp(0.0, 1.0);
            if slash {
                let d = (dx + dy).abs() / std::f32::consts::SQRT_2;
                let on = (2.4 - d).clamp(0.0, 1.0);
                rgb = rgb.map(|c| c * (1.0 - on) + 235.0 * on);
                alpha = alpha.max(on * (16.0 - r).clamp(0.0, 1.0));
            }
            pixels.extend(rgb.map(|c| c as u8));
            pixels.push((alpha * 255.0) as u8);
        }
    }
    Image::new_owned(pixels, N as u32, N as u32)
}
