//! Finds files by name in the user's own folders.

use crate::words;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};
use windows::core::GUID;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures,
    FOLDERID_Screenshots, FOLDERID_Videos, SHGetKnownFolderPath, KF_FLAG_DEFAULT,
};

/// Folders full of files that no person named.
const SKIP: [&str; 5] = [
    "node_modules",
    "target",
    "site-packages",
    "__pycache__",
    "venv",
];

/// Files that only show something. Everything else could run a program.
const HARMLESS: [&str; 34] = [
    "pdf", "txt", "md", "rtf", "csv", "log", "doc", "docx", "odt", "xls", "xlsx", "ods", "ppt",
    "pptx", "odp", "epub", "jpg", "jpeg", "png", "gif", "webp", "bmp", "heic", "tif", "tiff",
    "mp3", "wav", "flac", "m4a", "ogg", "mp4", "mkv", "mov", "avi",
];

#[derive(Clone, Debug)]
pub struct Found {
    pub path: PathBuf,
    pub changed: SystemTime,
    pub folder: bool,
}

/// Is this the name of a folder that no person fills? In lower case.
pub(crate) fn is_generated(name: &str) -> bool {
    SKIP.contains(&name)
}

fn known(id: &GUID) -> Option<PathBuf> {
    // SAFETY: the returned text is freed after it has been copied.
    unsafe {
        let raw = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let text = raw.to_string().ok();
        CoTaskMemFree(Some(raw.0 as _));
        text.map(PathBuf::from)
    }
}

/// Where Windows saves pictures of the screen, if it has done so before.
pub(crate) fn screenshots() -> Option<PathBuf> {
    known(&FOLDERID_Screenshots)
}

/// Where the user keeps documents.
pub fn documents() -> Option<PathBuf> {
    known(&FOLDERID_Documents)
}

/// Desktop, Documents, Downloads, Music, Pictures and Videos, wherever they are.
pub fn own_folders() -> Vec<PathBuf> {
    [
        &FOLDERID_Desktop,
        &FOLDERID_Documents,
        &FOLDERID_Downloads,
        &FOLDERID_Pictures,
        &FOLDERID_Music,
        &FOLDERID_Videos,
    ]
    .into_iter()
    .filter_map(known)
    .collect()
}

/// Newest first, and folders near the top of the tree are searched first, so
/// that running out of time loses the least.
pub fn find(folders: &[PathBuf], name: &str, limit: usize, time: Duration) -> Vec<Found> {
    let wanted = words(name);
    if wanted.is_empty() {
        return Vec::new();
    }
    let started = Instant::now();
    let mut found = Vec::new();
    let mut queue: VecDeque<PathBuf> = folders.iter().cloned().collect();
    while let Some(folder) = queue.pop_front() {
        if started.elapsed() > time {
            break;
        }
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let file = entry.file_name().to_string_lossy().into_owned();
            // A link could lead anywhere, also in circles.
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_symlink() || file.starts_with(['.', '$', '~']) {
                continue;
            }
            if kind.is_dir() && !is_generated(&file.to_lowercase()) {
                queue.push_back(entry.path());
            }
            let lower = file.to_lowercase();
            if wanted.iter().all(|w| lower.contains(w.as_str())) {
                let changed = entry.metadata().and_then(|m| m.modified());
                found.push(Found {
                    path: entry.path(),
                    changed: changed.unwrap_or(SystemTime::UNIX_EPOCH),
                    folder: kind.is_dir(),
                });
            }
        }
    }
    found.sort_by_key(|f| std::cmp::Reverse(f.changed));
    found.truncate(limit);
    found
}

/// True if opening this can only show something. Anything else needs approval.
pub fn is_harmless(path: &Path) -> bool {
    path.is_dir()
        || path
            .extension()
            .is_some_and(|e| HARMLESS.contains(&e.to_string_lossy().to_lowercase().as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_by_words_newest_first() {
        let root = std::env::temp_dir().join(format!("eden-files-{}", std::process::id()));
        std::fs::create_dir_all(root.join("Uni/node_modules")).unwrap();
        for f in [
            "Uni/Lab_Report 2.pdf",
            "report old.docx",
            "other.txt",
            "Uni/node_modules/report lab.js",
        ] {
            std::fs::write(root.join(f), "x").unwrap();
            std::thread::sleep(Duration::from_millis(15));
        }
        let folders = [root.clone()];
        let look = |name: &str| -> Vec<String> {
            find(&folders, name, 5, Duration::from_secs(5))
                .iter()
                .map(|f| f.path.file_name().unwrap().to_string_lossy().into_owned())
                .collect()
        };
        assert_eq!(look("report"), ["report old.docx", "Lab_Report 2.pdf"]);
        assert_eq!(look("lab report"), ["Lab_Report 2.pdf"]);
        assert!(look("  ").is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn programs_are_not_harmless() {
        for bad in [
            "a.exe",
            "a.PDF.exe",
            "a.bat",
            "a.lnk",
            "a.docm",
            "a.html",
            "a",
            "a.js",
        ] {
            assert!(!is_harmless(Path::new(bad)), "{bad}");
        }
        assert!(is_harmless(Path::new("a.PDF")));
    }

    #[test]
    fn the_users_folders_exist() {
        assert!(own_folders().iter().filter(|f| f.is_dir()).count() >= 3);
    }
}
