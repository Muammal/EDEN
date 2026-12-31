//! The text that the user has selected in another app. It is read, and replaced,
//! the way the user would do it: over the clipboard, which afterwards holds again
//! what was in it.

use crate::front;
use crate::windows_open::{self, Window};
use anyhow::{bail, ensure, Result};
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
    GetClipboardSequenceNumber, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VIRTUAL_KEY, VK_C, VK_CONTROL, VK_INSERT, VK_LWIN, VK_MENU, VK_RWIN,
    VK_SHIFT, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, IsIconic, ShowWindow, SW_RESTORE,
};

const CF_UNICODETEXT: u32 = 13;
/// More than this is not kept while the clipboard is needed.
const LARGEST: usize = 64 << 20;
/// How long an app may take to copy, and to read what it is to paste.
const COPY_TIME: Duration = Duration::from_millis(500);
const PASTE_TIME: Duration = Duration::from_millis(500);
const RELEASE_TIME: Duration = Duration::from_secs(2);
/// Without a selection, Ctrl+C would stop what runs in the terminals of these.
const WITH_TERMINAL: [&str; 14] = [
    "code",
    "code - insiders",
    "vscodium",
    "cursor",
    "windsurf",
    "zed",
    "devenv",
    "idea64",
    "pycharm64",
    "webstorm64",
    "clion64",
    "rider64",
    "rustrover64",
    "studio64",
];

/// Everything in the clipboard that can be put back, by its format.
type Contents = Vec<(u32, Vec<u8>)>;

/// The clipboard, which only one program at a time can use.
struct Clipboard;

impl Clipboard {
    fn open() -> Result<Self> {
        for _ in 0..25 {
            // SAFETY: closed again in `drop`, on the same thread.
            if unsafe { OpenClipboard(None) }.is_ok() {
                return Ok(Self);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        bail!("another program is using the clipboard");
    }

    fn contents(&self) -> Contents {
        let mut all = Contents::new();
        let (mut format, mut size) = (0, 0);
        loop {
            // SAFETY: the clipboard is open.
            format = unsafe { EnumClipboardFormats(format) };
            if format == 0 {
                return all;
            }
            // Drawings are not plain memory. Windows makes the usual ones again
            // from the formats that are.
            if matches!(format, 2 | 3 | 9 | 14 | 0x80..=0x8E | 0x200..=0x3FF) {
                continue;
            }
            if let Some(bytes) = self.get(format, LARGEST - size) {
                size += bytes.len();
                all.push((format, bytes));
            }
        }
    }

    fn get(&self, format: u32, most: usize) -> Option<Vec<u8>> {
        // SAFETY: the clipboard is open, and the memory stays valid until it is
        // closed or changed. Exactly the size that Windows names is copied.
        unsafe {
            let memory = HGLOBAL(GetClipboardData(format).ok()?.0);
            let size = GlobalSize(memory);
            if size > most {
                return None;
            }
            let from = GlobalLock(memory);
            if from.is_null() {
                return None;
            }
            let bytes = std::slice::from_raw_parts(from.cast::<u8>(), size).to_vec();
            let _ = GlobalUnlock(memory);
            Some(bytes)
        }
    }

    fn text(&self) -> String {
        let bytes = self.get(CF_UNICODETEXT, LARGEST).unwrap_or_default();
        let units = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes(*b));
        let units: Vec<u16> = units.take_while(|u| *u != 0).collect();
        String::from_utf16_lossy(&units)
    }

    fn put(&self, contents: &Contents) -> Result<()> {
        // SAFETY: the clipboard is open. Each block of memory is filled before it
        // is handed over, and freed if Windows does not take it.
        unsafe {
            EmptyClipboard()?;
            for (format, bytes) in contents {
                let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1))?;
                let to = GlobalLock(memory);
                if !to.is_null() {
                    std::ptr::copy_nonoverlapping(bytes.as_ptr(), to.cast(), bytes.len());
                    let _ = GlobalUnlock(memory);
                }
                if SetClipboardData(*format, Some(HANDLE(memory.0))).is_err() {
                    let _ = GlobalFree(Some(memory));
                }
            }
        }
        Ok(())
    }
}

impl Drop for Clipboard {
    fn drop(&mut self) {
        // SAFETY: it was opened in `open`.
        let _ = unsafe { CloseClipboard() };
    }
}

/// What Eden puts there is not for the clipboard's history.
fn quietly(mut contents: Contents) -> Contents {
    // SAFETY: only registers names.
    let [ignore, history, cloud] = unsafe {
        [
            RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing")),
            RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory")),
            RegisterClipboardFormatW(w!("CanUploadToCloudClipboard")),
        ]
    };
    for format in [ignore, history, cloud] {
        if format != 0 && !contents.iter().any(|(f, _)| *f == format) {
            contents.push((format, vec![0; 4]));
        }
    }
    contents
}

fn put_back(contents: Contents) -> Result<()> {
    // Windows forbids nothing here, but an app may still hold the clipboard.
    let clipboard = Clipboard::open()?;
    match contents.is_empty() {
        true => clipboard.put(&contents),
        false => clipboard.put(&quietly(contents)),
    }
}

/// The user has just pressed a hotkey, whose keys would mix with Eden's.
fn wait_for_release() -> Result<()> {
    let started = Instant::now();
    let held = |key: VIRTUAL_KEY| {
        // SAFETY: only asks.
        unsafe { GetAsyncKeyState(i32::from(key.0)) < 0 }
    };
    while [VK_CONTROL, VK_LWIN, VK_RWIN, VK_MENU, VK_SHIFT]
        .into_iter()
        .any(held)
    {
        ensure!(
            started.elapsed() < RELEASE_TIME,
            "the keys were held down for too long"
        );
        std::thread::sleep(Duration::from_millis(15));
    }
    Ok(())
}

fn in_front() -> Result<Window> {
    // SAFETY: only asks.
    let window = windows_open::describe(unsafe { GetForegroundWindow() });
    let window = window.filter(|w| w.pid != std::process::id() && !w.desktop());
    let Some(window) = window else {
        bail!("no other app is in front");
    };
    ensure!(
        !window.off_limits(),
        "I never work in {}, for safety",
        window.spoken()
    );
    Ok(window)
}

/// The selected text in the window in front, which is empty if nothing is
/// selected.
pub fn copy() -> Result<(Window, String)> {
    wait_for_release()?;
    let window = in_front()?;
    let before = Clipboard::open()?.contents();
    // SAFETY: only asks.
    let number = || unsafe { GetClipboardSequenceNumber() };
    let old = number();
    let mut ways = vec![[VK_CONTROL, VK_INSERT], [VK_CONTROL, VK_C]];
    if WITH_TERMINAL.contains(&window.program.as_str()) {
        ways.pop();
    }
    for keys in ways {
        front::press(&keys)?;
        let started = Instant::now();
        while number() == old && started.elapsed() < COPY_TIME {
            std::thread::sleep(Duration::from_millis(15));
        }
        if number() != old {
            // Some apps fill it in several steps.
            std::thread::sleep(Duration::from_millis(60));
            let text = Clipboard::open()?.text();
            put_back(before)?;
            return Ok((window, text));
        }
    }
    Ok((window, String::new()))
}

/// Puts this text in place of what is selected in the window. The user can undo
/// it there. Needs the user's click.
pub fn replace(window: &Window, text: &str) -> Result<()> {
    let now = windows_open::describe(window.hwnd());
    let same = now.is_some_and(|now| now.pid == window.pid && !now.off_limits());
    ensure!(same, "the window is no longer open");
    // SAFETY: a window that has been closed only makes these calls fail.
    unsafe {
        if IsIconic(window.hwnd()).as_bool() {
            let _ = ShowWindow(window.hwnd(), SW_RESTORE);
        }
    }
    front::bring_forward(window)?;
    wait_for_release()?;
    // The app needs a moment to give its text the keyboard again.
    std::thread::sleep(Duration::from_millis(150));
    let text = text.replace("\r\n", "\n").replace('\n', "\r\n");
    let bytes = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes);
    let clipboard = Clipboard::open()?;
    let before = clipboard.contents();
    clipboard.put(&quietly(vec![(CF_UNICODETEXT, bytes.collect())]))?;
    drop(clipboard);
    // SAFETY: only asks.
    let pasted = if unsafe { GetForegroundWindow() } == window.hwnd() {
        let pressed = front::press(&[VK_CONTROL, VK_V]);
        std::thread::sleep(PASTE_TIME);
        pressed
    } else {
        Err(anyhow::anyhow!("another window came in front"))
    };
    put_back(before)?;
    pasted
}
