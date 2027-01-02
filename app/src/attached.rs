//! Files that the user has added to a message. Eden keeps a copy for as long as
//! the chat exists, so that later questions can be about them too.

use anyhow::{ensure, Context, Result};
use eden_hands::folder::{self, Place};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// What the language model calls the folder.
pub const PLACE: &str = "Attached";
/// In front of the name of each file, in the text of the request.
const MARK: &str = "Attached: ";
pub const MOST: usize = 5;
pub const LARGEST: usize = 40 << 20;
/// A file that was chosen but never sent.
const FORGOTTEN: Duration = Duration::from_secs(24 * 3600);

/// Where the copies are.
#[derive(Clone, Debug, Default)]
pub struct Attached(pub PathBuf);

impl Attached {
    /// Before the message is sent.
    fn waiting(&self) -> PathBuf {
        self.0.join("new")
    }

    fn of(&self, chat: i64) -> PathBuf {
        self.0.join(chat.to_string())
    }

    /// Keeps a copy, if there is text in it, and returns its name.
    pub fn add(&self, name: &str, bytes: &[u8]) -> Result<String> {
        ensure!(bytes.len() <= LARGEST, "the file is larger than 40 MB");
        let folder = self.waiting();
        std::fs::create_dir_all(&folder)?;
        let name = free(&folder, &tidy(name));
        let path = folder.join(&name);
        std::fs::write(&path, bytes).context("the file could not be copied")?;
        let place = Place {
            name: PLACE.into(),
            path: folder,
        };
        folder::read(&[place], &format!("{PLACE}/{name}"))
            .map(|_| name)
            .inspect_err(|_| drop(std::fs::remove_file(&path)))
    }

    /// The user does not want to send this one.
    pub fn drop_new(&self, name: &str) {
        let _ = std::fs::remove_file(self.waiting().join(tidy(name)));
    }

    /// The message is sent, so its files belong to the chat from now on. Returns
    /// their names there.
    pub fn send(&self, chat: i64, names: &[String]) -> Vec<String> {
        let folder = self.of(chat);
        let _ = std::fs::create_dir_all(&folder);
        let names = names.iter().take(MOST).map(|n| tidy(n));
        names
            .filter_map(|name| {
                let new = free(&folder, &name);
                let from = self.waiting().join(&name);
                std::fs::rename(from, folder.join(&new)).ok()?;
                Some(new)
            })
            .collect()
    }

    /// Those of these names that are files of the chat.
    pub fn known(&self, chat: i64, names: &[String]) -> Vec<String> {
        let folder = self.of(chat);
        let names = names.iter().take(MOST).map(|n| tidy(n));
        names.filter(|n| folder.join(n).is_file()).collect()
    }

    /// The folder with the files of this chat, if there are any.
    pub fn place(&self, chat: Option<i64>) -> Option<Place> {
        let path = self.of(chat?);
        let mut files = std::fs::read_dir(&path).ok()?;
        files.next()?.ok()?;
        Some(Place {
            name: PLACE.into(),
            path,
        })
    }

    pub fn forget(&self, chat: i64) {
        let _ = std::fs::remove_dir_all(self.of(chat));
    }

    /// Deletes what was chosen long ago but never sent, and everything if the
    /// chats are not kept.
    pub fn tidy_up(&self, chats_are_kept: bool) {
        if !chats_are_kept {
            for folder in std::fs::read_dir(&self.0).into_iter().flatten().flatten() {
                let _ = std::fs::remove_dir_all(folder.path());
            }
        }
        let files = std::fs::read_dir(self.waiting()).into_iter().flatten();
        for file in files.flatten() {
            let changed = file.metadata().and_then(|m| m.modified());
            let changed = changed.unwrap_or(SystemTime::now());
            if changed.elapsed().is_ok_and(|age| age > FORGOTTEN) {
                let _ = std::fs::remove_file(file.path());
            }
        }
    }
}

/// The request as it is shown, with the names of its files.
pub fn with_names(text: &str, names: &[String]) -> String {
    let names: Vec<_> = names.iter().map(|n| format!("{MARK}{n}")).collect();
    match names.is_empty() {
        true => text.to_owned(),
        false => format!("{text}\n\n{}", names.join("\n")),
    }
}

/// A name that Windows takes, and that cannot lead anywhere else.
pub fn tidy(name: &str) -> String {
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let name: String = name
        .chars()
        .filter(|c| !c.is_control() && !"<>:\"|?*".contains(*c))
        .collect();
    let name = name.trim_matches(['.', ' ', '~', '$']);
    let (stem, ending) = name.rsplit_once('.').unwrap_or((name, "txt"));
    let stem: String = stem.chars().take(80).collect();
    let ending: String = ending.chars().take(10).collect();
    let device = ["con", "prn", "aux", "nul"].contains(&stem.to_lowercase().as_str())
        || (stem.len() == 4
            && ["com", "lpt"]
                .iter()
                .any(|d| stem.to_lowercase().starts_with(d)));
    let stem = match stem.trim() {
        "" => "file".to_owned(),
        stem if device => format!("{stem}_"),
        stem => stem.to_owned(),
    };
    format!("{stem}.{ending}")
}

/// The name, or one with a number if there is already such a file.
pub fn free(folder: &Path, name: &str) -> String {
    let (stem, ending) = name.rsplit_once('.').unwrap_or((name, ""));
    let others = (2..).map(|n| format!("{stem} {n}.{ending}"));
    std::iter::once(name.to_owned())
        .chain(others)
        .find(|name| !folder.join(name).exists())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_move_into_their_chat_and_go_with_it() {
        let root = std::env::temp_dir().join(format!("eden-attached-{}", std::process::id()));
        let all = Attached(root.clone());
        assert_eq!(all.add(r"..\..\a.txt", b"One").unwrap(), "a.txt");
        assert_eq!(all.add("a.txt", b"Two").unwrap(), "a 2.txt");
        assert!(all.add("b.pdf", b"\0\x01").is_err(), "nothing to read");
        assert!(all.add("server.pem", b"KEY").is_err());
        assert!(all.place(Some(4)).is_none());
        assert_eq!(all.send(4, &["a.txt".into(), "gone.txt".into()]), ["a.txt"]);
        let place = all.place(Some(4)).unwrap();
        assert_eq!(folder::read(&[place], "Attached/a.txt").unwrap(), "One");
        all.drop_new("a 2.txt");
        assert_eq!(std::fs::read_dir(root.join("new")).unwrap().count(), 0);
        all.forget(4);
        assert!(all.place(Some(4)).is_none());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn names_are_harmless() {
        for (name, wanted) in [
            ("Contract 2026.pdf", "Contract 2026.pdf"),
            ("/etc/.env", "env.txt"),
            ("a:b?.docx", "ab.docx"),
            ("NUL.txt", "NUL_.txt"),
            ("...", "file.txt"),
            ("notes", "notes.txt"),
        ] {
            assert_eq!(tidy(name), wanted);
        }
        let both = with_names("Read these", &["a.pdf".into(), "b.pdf".into()]);
        assert_eq!(both, "Read these\n\nAttached: a.pdf\nAttached: b.pdf");
    }
}
