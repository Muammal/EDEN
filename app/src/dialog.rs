//! The usual Windows dialogs for choosing a file or a folder.

use anyhow::{anyhow, Result};
use std::path::PathBuf;
use windows::core::{w, HRESULT, HSTRING};
use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FileOpenDialog, FileSaveDialog, IFileDialog, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS,
    SIGDN_FILESYSPATH,
};

enum Wanted {
    /// The user's calendar, for other programs.
    Calendar,
    /// With this name to begin with.
    Save(String),
    Open,
    Folder,
}

/// Where to save. `None` if the user cancels.
pub fn save(owner: isize, name: &str) -> Result<Option<PathBuf>> {
    ask(owner, Wanted::Save(name.to_owned()))
}

/// Where to save the calendar. `None` if the user cancels.
pub fn save_calendar(owner: isize) -> Result<Option<PathBuf>> {
    ask(owner, Wanted::Calendar)
}

/// Which folder. `None` if the user cancels.
pub fn folder(owner: isize) -> Result<Option<PathBuf>> {
    ask(owner, Wanted::Folder)
}

/// Which file to open. `None` if the user cancels.
pub fn open(owner: isize) -> Result<Option<PathBuf>> {
    ask(owner, Wanted::Open)
}

fn ask(owner: isize, wanted: Wanted) -> Result<Option<PathBuf>> {
    // These dialogs need a thread of their own kind.
    std::thread::spawn(move || {
        // SAFETY: every COM object is gone before `CoUninitialize`.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            let chosen = show(HWND(owner as _), wanted);
            CoUninitialize();
            chosen
        }
    })
    .join()
    .map_err(|_| anyhow!("the dialog failed"))?
}

unsafe fn show(owner: HWND, wanted: Wanted) -> Result<Option<PathBuf>> {
    let kind = match wanted {
        Wanted::Save(_) | Wanted::Calendar => &FileSaveDialog,
        Wanted::Open | Wanted::Folder => &FileOpenDialog,
    };
    let dialog: IFileDialog = CoCreateInstance(kind, None, CLSCTX_ALL)?;
    let mut options = dialog.GetOptions()? | FOS_FORCEFILESYSTEM;
    if matches!(wanted, Wanted::Folder) {
        options |= FOS_PICKFOLDERS;
    } else {
        let (name, files, ending) = match wanted {
            Wanted::Calendar => (w!("Calendar"), w!("*.ics"), w!("ics")),
            _ => (w!("Eden backup"), w!("*.json"), w!("json")),
        };
        dialog.SetFileTypes(&[COMDLG_FILTERSPEC {
            pszName: name,
            pszSpec: files,
        }])?;
        dialog.SetDefaultExtension(ending)?;
    }
    dialog.SetOptions(options)?;
    match wanted {
        Wanted::Save(name) => dialog.SetFileName(&HSTRING::from(name))?,
        Wanted::Calendar => dialog.SetFileName(w!("Eden calendar"))?,
        Wanted::Open | Wanted::Folder => {}
    }
    if let Err(error) = dialog.Show(Some(owner)) {
        if error.code() == HRESULT::from_win32(ERROR_CANCELLED.0) {
            return Ok(None);
        }
        return Err(error.into());
    }
    let path = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
    let text = path.to_string();
    CoTaskMemFree(Some(path.0.cast()));
    Ok(Some(text?.into()))
}
