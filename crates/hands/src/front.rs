//! The window the user is looking at: scrolling, going back, and pictures of
//! the screen. All of it can be undone, so none of it needs approval.

use crate::files;
use crate::windows_open::{self, Window};
use anyhow::{bail, Result};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_MOVE, MOUSEEVENTF_VIRTUALDESK,
    MOUSEEVENTF_WHEEL, MOUSEINPUT, MOUSE_EVENT_FLAGS, VIRTUAL_KEY, VK_ADD, VK_CONTROL, VK_INSERT,
    VK_LEFT, VK_LWIN, VK_MENU, VK_RIGHT, VK_SNAPSHOT, VK_SUBTRACT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetAncestor, GetCursorPos, GetForegroundWindow, GetSystemMetrics, GetWindowRect,
    SetForegroundWindow, ShowWindow, WindowFromPoint, GA_ROOT, SM_CXVIRTUALSCREEN,
    SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_MINIMIZE,
};

/// The window in front. If that is Eden's own, the one behind it comes forward.
pub fn window() -> Result<Window> {
    let (window, behind) = pick()?;
    if behind {
        bring_forward(&window)?;
    }
    Ok(window)
}

/// The same window, but it stays where it is.
pub fn seen() -> Result<Window> {
    pick().map(|(window, _)| window)
}

/// The window the user means, and whether it is behind Eden's own.
fn pick() -> Result<(Window, bool)> {
    // SAFETY: only asks.
    let front = unsafe { GetForegroundWindow() };
    let (window, behind) = match windows_open::describe(front) {
        Some(window) if window.pid != std::process::id() => (window, false),
        Some(_) => {
            let behind = windows_open::all()
                .into_iter()
                .find(|w| w.pid != std::process::id() && !w.minimized && !w.desktop());
            let Some(window) = behind else {
                bail!("there is no window behind mine");
            };
            (window, true)
        }
        None => bail!("there is no window in front"),
    };
    if window.desktop() {
        bail!("there is no window in front");
    }
    if window.off_limits() {
        bail!("I never work in {}, for safety", window.spoken());
    }
    Ok((window, behind))
}

/// Works while Eden's own window is in front, and otherwise only if Windows
/// allows it.
pub(crate) fn bring_forward(window: &Window) -> Result<()> {
    let started = Instant::now();
    // SAFETY: a window that has been closed only makes these calls fail.
    unsafe {
        let _ = SetForegroundWindow(window.hwnd());
        while GetForegroundWindow() != window.hwnd() {
            if started.elapsed() > Duration::from_millis(800) {
                bail!("the window behind mine did not come forward");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    Ok(())
}

fn send(inputs: &[INPUT]) -> Result<()> {
    // SAFETY: the array lives through the call.
    if unsafe { SendInput(inputs, size_of::<INPUT>() as i32) } as usize != inputs.len() {
        bail!("Windows did not accept it");
    }
    Ok(())
}

/// Presses the keys together and lets go of them.
pub(crate) fn press(keys: &[VIRTUAL_KEY]) -> Result<()> {
    let key = |key: VIRTUAL_KEY, up: bool| {
        let mut flags = Default::default();
        if [VK_LEFT, VK_RIGHT, VK_LWIN, VK_SNAPSHOT, VK_INSERT].contains(&key) {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        if up {
            flags |= KEYEVENTF_KEYUP;
        }
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: key,
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        }
    };
    let down = keys.iter().map(|k| key(*k, false));
    let up = keys.iter().rev().map(|k| key(*k, true));
    send(&down.chain(up).collect::<Vec<_>>())
}

pub fn back() -> Result<()> {
    window()?;
    press(&[VK_MENU, VK_LEFT])
}

pub fn forward() -> Result<()> {
    window()?;
    press(&[VK_MENU, VK_RIGHT])
}

pub fn zoom(closer: bool) -> Result<()> {
    window()?;
    press(&[VK_CONTROL, if closer { VK_ADD } else { VK_SUBTRACT }])
}

pub fn minimize() -> Result<()> {
    let window = window()?;
    // SAFETY: a window that has been closed only makes the call fail.
    let _ = unsafe { ShowWindow(window.hwnd(), SW_MINIMIZE) };
    Ok(())
}

/// Turns the mouse wheel over the window, `times` times by `amount`. The wheel
/// goes to whatever is under the pointer, so that moves there for a moment if
/// it is somewhere else.
pub fn scroll(amount: i32, times: usize) -> Result<()> {
    let window = window()?;
    let mouse = |dx: i32, dy: i32, data: i32, flags: MOUSE_EVENT_FLAGS| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: data as u32,
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let mut pointer = POINT::default();
    // SAFETY: `pointer` outlives the call.
    unsafe { GetCursorPos(&mut pointer) }?;
    let wheel = mouse(0, 0, amount, MOUSEEVENTF_WHEEL);
    if shows_at(window.hwnd(), pointer) {
        return send(&vec![wheel; times]);
    }
    let Some(place) = visible_place(window.hwnd()) else {
        bail!("the window is covered by another one");
    };
    let go = |to: POINT| {
        let (x, y) = on_whole_screen(to);
        mouse(
            x,
            y,
            0,
            MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
        )
    };
    let mut inputs = vec![go(place)];
    inputs.extend(vec![wheel; times]);
    inputs.push(go(pointer));
    send(&inputs)
}

/// Is this window what can be seen at this point?
fn shows_at(window: HWND, point: POINT) -> bool {
    // SAFETY: only asks.
    unsafe { GetAncestor(WindowFromPoint(point), GA_ROOT) == window }
}

fn visible_place(window: HWND) -> Option<POINT> {
    let mut area = RECT::default();
    // SAFETY: `area` outlives the call.
    unsafe { GetWindowRect(window, &mut area) }.ok()?;
    let (wide, high) = (area.right - area.left, area.bottom - area.top);
    [(2, 2), (2, 3), (3, 2), (1, 2), (2, 1), (3, 3), (1, 1)]
        .into_iter()
        .map(|(x, y)| POINT {
            x: area.left + wide * x / 4,
            y: area.top + high * y / 4,
        })
        .find(|p| shows_at(window, *p))
}

/// Windows counts from 0 to 65535 across all screens together.
fn on_whole_screen(point: POINT) -> (i32, i32) {
    // SAFETY: only asks.
    let [left, top, wide, high] = [
        SM_XVIRTUALSCREEN,
        SM_YVIRTUALSCREEN,
        SM_CXVIRTUALSCREEN,
        SM_CYVIRTUALSCREEN,
    ]
    .map(|what| unsafe { GetSystemMetrics(what) });
    let scale = |at: i32, size: i32| {
        // The middle of the pixel, so that rounding cannot reach the next one.
        ((2 * i64::from(at) + 1) * 65536 / (2 * i64::from(size.max(1)))) as i32
    };
    (scale(point.x - left, wide), scale(point.y - top, high))
}

/// Lets Windows save a picture of the screen, as with its own keys, and waits
/// until the file is there.
pub fn screenshot() -> Result<()> {
    let folder = files::screenshots();
    let count = || {
        folder
            .as_ref()
            .and_then(|folder| std::fs::read_dir(folder).ok())
            .map_or(0, Iterator::count)
    };
    let before = count();
    press(&[VK_LWIN, VK_SNAPSHOT])?;
    let started = Instant::now();
    while count() <= before {
        if started.elapsed() > Duration::from_secs(5) {
            bail!("Windows did not save a picture");
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}
