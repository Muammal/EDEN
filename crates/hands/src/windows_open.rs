//! The windows that are open right now.

use crate::words;
use std::ffi::c_void;
use windows::core::{BOOL, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, GetClassNameW, GetWindowTextW, GetWindowThreadProcessId,
    IsIconic, IsWindowVisible,
};

/// Never controlled, not even with approval. A terminal can do anything, and
/// the others hold passwords or guard this computer.
const OFF_LIMITS: [&str; 30] = [
    "eden",
    "computer_controller",
    "cmd",
    "powershell",
    "powershell_ise",
    "pwsh",
    "windowsterminal",
    "openconsole",
    "conhost",
    "wsl",
    "bash",
    "mintty",
    "putty",
    "mstsc",
    "regedit",
    "mmc",
    "taskmgr",
    "consent",
    "credentialuibroker",
    "sechealthui",
    "lockapp",
    "logonui",
    "1password",
    "bitwarden",
    "keepass",
    "keepassxc",
    "lastpass",
    "dashlane",
    "nordpass",
    "protonpass",
];

/// Store apps all live in this process.
const FRAME: &str = "applicationframehost";

#[derive(Clone, Debug)]
pub struct Window {
    pub title: String,
    /// The program's file name without its ending, in lower case.
    pub program: String,
    pub pid: u32,
    /// Shares its process with windows of other apps.
    pub shared: bool,
    pub minimized: bool,
    handle: isize,
}

impl Window {
    /// What to call the app without repeating what is open in it.
    pub fn app(&self) -> &str {
        if self.shared {
            &self.title
        } else {
            &self.program
        }
    }

    /// What to call it aloud: "Notepad" for "letter.txt - Notepad".
    pub fn spoken(&self) -> String {
        let name = self
            .title
            .rsplit(['-', '–', '—'])
            .next()
            .unwrap_or_default();
        let name = if self.shared { &self.title } else { name };
        // Edge has an invisible character in its name.
        let visible = name.trim().chars().filter(|c| *c != '\u{200b}');
        visible.take(40).collect()
    }

    pub(crate) fn hwnd(&self) -> HWND {
        HWND(self.handle as *mut c_void)
    }

    /// The desktop itself is a window too.
    pub(crate) fn desktop(&self) -> bool {
        self.program == "explorer" && self.title == "Program Manager"
    }

    pub(crate) fn browser(&self) -> bool {
        const KNOWN: [&str; 7] = [
            "chrome", "msedge", "firefox", "brave", "opera", "vivaldi", "arc",
        ];
        KNOWN.contains(&self.program.as_str()) || class(self.hwnd()).starts_with("Chrome_")
    }

    pub fn off_limits(&self) -> bool {
        OFF_LIMITS.contains(&self.program.as_str())
    }

    /// Windows' own settings can weaken this computer.
    pub fn delicate(&self) -> bool {
        self.program == "systemsettings"
    }

    fn fits(&self, wanted: &[String]) -> bool {
        let mut has = words(&self.title);
        has.extend(words(&self.program));
        let whole = has.concat();
        wanted.iter().all(|w| has.contains(w)) || whole.contains(&wanted.concat())
    }
}

/// Front to back.
pub fn all() -> Vec<Window> {
    extern "system" fn collect(window: HWND, list: LPARAM) -> BOOL {
        // SAFETY: `list` is the vector below, which outlives the enumeration.
        let list = unsafe { &mut *(list.0 as *mut Vec<HWND>) };
        list.push(window);
        true.into()
    }
    let mut handles: Vec<HWND> = Vec::new();
    // SAFETY: the callback only touches `handles`.
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&raw mut handles as isize)) };
    handles.into_iter().filter_map(describe).collect()
}

/// The frontmost window that fits a name such as "Notepad".
pub fn find(name: &str) -> Option<Window> {
    let wanted = words(name);
    if wanted.is_empty() {
        return None;
    }
    let mut fitting: Vec<Window> = all().into_iter().filter(|w| w.fits(&wanted)).collect();
    // A browser tab about Notepad is not Notepad.
    let joined = wanted.concat();
    let exact = fitting
        .iter()
        .position(|w| words(w.app()).concat() == joined)
        .unwrap_or(0);
    (!fitting.is_empty()).then(|| fitting.swap_remove(exact))
}

pub(crate) fn describe(window: HWND) -> Option<Window> {
    // SAFETY: a handle that has become invalid only makes these calls fail.
    unsafe {
        if !IsWindowVisible(window).as_bool() {
            return None;
        }
        // Store apps in the background are "visible" but hidden by this.
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast::<c_void>(),
            4,
        );
        let mut text = [0u16; 300];
        let length = GetWindowTextW(window, &mut text) as usize;
        if cloaked != 0 || length == 0 {
            return None;
        }
        let pid = process(window);
        let mut program = program(pid)?;
        let shared = program == FRAME;
        if shared {
            if let Some(inner) = inner_program(window, pid) {
                program = inner;
            }
        }
        Some(Window {
            title: String::from_utf16_lossy(&text[..length]),
            program,
            pid,
            shared,
            minimized: IsIconic(window).as_bool(),
            handle: window.0 as isize,
        })
    }
}

fn class(window: HWND) -> String {
    let mut text = [0u16; 100];
    // SAFETY: the buffer outlives the call.
    let length = unsafe { GetClassNameW(window, &mut text) } as usize;
    String::from_utf16_lossy(&text[..length])
}

fn process(window: HWND) -> u32 {
    let mut pid = 0;
    // SAFETY: `pid` outlives the call.
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    pid
}

/// The program that draws inside a store app's frame.
fn inner_program(frame: HWND, frame_pid: u32) -> Option<String> {
    extern "system" fn look(window: HWND, found: LPARAM) -> BOOL {
        // SAFETY: `found` is the pair below, which outlives the enumeration.
        let found = unsafe { &mut *(found.0 as *mut (u32, u32)) };
        let pid = process(window);
        if pid != found.0 {
            found.1 = pid;
        }
        (found.1 == 0).into()
    }
    let mut found = (frame_pid, 0u32);
    // SAFETY: the callback only touches `found`.
    let _ = unsafe { EnumChildWindows(Some(frame), Some(look), LPARAM(&raw mut found as isize)) };
    program(found.1)
}

fn program(pid: u32) -> Option<String> {
    // SAFETY: the handle is closed again, and the buffer outlives the call.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut path = [0u16; 1024];
        let mut length = path.len() as u32;
        let result = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut length,
        );
        let _ = CloseHandle(handle);
        result.ok()?;
        let path = String::from_utf16_lossy(&path[..length as usize]);
        let file = path.rsplit('\\').next()?.to_lowercase();
        Some(file.strip_suffix(".exe").unwrap_or(&file).to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(title: &str, program: &str) -> Window {
        Window {
            title: title.into(),
            program: program.into(),
            pid: 1,
            shared: false,
            minimized: false,
            handle: 0,
        }
    }

    #[test]
    fn matches_title_or_program() {
        let edge = window("News - Personal - Microsoft Edge", "msedge");
        for name in ["edge", "Microsoft Edge", "msedge"] {
            assert!(edge.fits(&words(name)), "{name}");
        }
        assert!(!edge.fits(&words("notepad")));
    }

    #[test]
    fn a_window_is_called_by_its_app() {
        for (title, spoken) in [
            ("letter.txt - Notepad", "Notepad"),
            ("News - Personal - Microsoft\u{200b} Edge", "Microsoft Edge"),
            ("Mail — Mozilla Firefox", "Mozilla Firefox"),
            ("Paint", "Paint"),
        ] {
            assert_eq!(window(title, "x").spoken(), spoken);
        }
    }

    #[test]
    fn terminals_and_password_managers_are_off_limits() {
        for program in [
            "windowsterminal",
            "powershell",
            "eden",
            "keepassxc",
            "consent",
        ] {
            assert!(window("x", program).off_limits());
        }
        assert!(!window("x", "notepad").off_limits());
    }
}
