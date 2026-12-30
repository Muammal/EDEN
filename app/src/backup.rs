//! One readable file with the chats, memories and reminders. Restoring adds
//! what is missing and never replaces or deletes anything.

use crate::notebook::{Memory, Notebook, Reminder};
use crate::store::{ChatCopy, Store};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

const FORMAT: u32 = 1;
const LARGEST: u64 = 200_000_000;

#[derive(Serialize, Deserialize)]
struct Backup {
    eden_backup: u32,
    chats: Vec<ChatCopy>,
    memories: Vec<Memory>,
    reminders: Vec<Reminder>,
}

/// What was saved or restored.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Count {
    pub chats: usize,
    pub memories: usize,
    pub reminders: usize,
    /// Already there, or in the past.
    pub skipped: usize,
}

pub fn save(path: &Path, store: &Store, notebook: &Notebook) -> Result<Count> {
    let backup = Backup {
        eden_backup: FORMAT,
        chats: store.copy_all()?,
        memories: notebook.memories()?,
        reminders: notebook
            .reminders()?
            .into_iter()
            .filter(|r| r.due.is_some())
            .collect(),
    };
    // An older backup of the same name must survive a full disk.
    let unfinished = path.with_extension("unfinished");
    std::fs::write(&unfinished, serde_json::to_vec_pretty(&backup)?)
        .and_then(|()| std::fs::rename(&unfinished, path))
        .inspect_err(|_| drop(std::fs::remove_file(&unfinished)))
        .context("the file could not be written")?;
    Ok(Count {
        chats: backup.chats.len(),
        memories: backup.memories.len(),
        reminders: backup.reminders.len(),
        skipped: 0,
    })
}

pub fn restore(path: &Path, store: &Store, notebook: &Notebook) -> Result<Count> {
    let size = std::fs::metadata(path)
        .context("the file cannot be read")?
        .len();
    ensure!(size <= LARGEST, "the file is too large");
    let text = std::fs::read(path).context("the file cannot be read")?;
    let backup: Backup = serde_json::from_slice(&text)
        .ok()
        .context("this is not a backup from Eden")?;
    ensure!(
        backup.eden_backup == FORMAT,
        "this backup was made by a newer Eden"
    );
    let all = backup.chats.len() + backup.memories.len() + backup.reminders.len();
    let mut count = Count {
        chats: store.add_copies(&backup.chats)?,
        ..Default::default()
    };
    for m in &backup.memories {
        count.memories += usize::from(notebook.remember(&m.text).is_ok());
    }
    for r in &backup.reminders {
        count.reminders += usize::from(notebook.restore(r)?);
    }
    count.skipped = all - count.chats - count.memories - count.reminders;
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock;
    use crate::notebook::Repeat;
    use eden_brain::Role;

    #[test]
    fn everything_comes_back_once() {
        let path = std::env::temp_dir().join(format!("eden-backup-{}.json", std::process::id()));
        let (store, book) = (Store::in_memory().unwrap(), Notebook::in_memory());
        let chat = store.create("Tea?").unwrap();
        store.add(chat, Role::User, "Tea?", &[]).unwrap();
        store.add(chat, Role::Assistant, "Yes.", &[]).unwrap();
        book.remember("Likes tea").unwrap();
        let soon = clock::now() + 500;
        book.add_reminder("Once", soon, Repeat::Never).unwrap();
        book.add_reminder("Often", soon, Repeat::Daily).unwrap();
        let count = save(&path, &store, &book).unwrap();
        assert_eq!((count.chats, count.memories, count.reminders), (1, 1, 2));

        // Into an empty Eden, and then once more.
        let (new_store, new_book) = (Store::in_memory().unwrap(), Notebook::in_memory());
        assert_eq!(restore(&path, &new_store, &new_book).unwrap(), count);
        let id = new_store.chats().unwrap()[0].id;
        assert_eq!(
            new_store.messages(id).unwrap(),
            store.messages(chat).unwrap()
        );
        assert_eq!(new_book.reminders().unwrap(), book.reminders().unwrap());
        let again = restore(&path, &new_store, &new_book).unwrap();
        let nothing_new = Count {
            skipped: 4,
            ..Default::default()
        };
        assert_eq!(again, nothing_new);

        // An old backup: what has passed stays away, what repeats goes on.
        let old = std::fs::read_to_string(&path)
            .unwrap()
            .replace(&soon.to_string(), &(soon - 10 * clock::DAY).to_string());
        std::fs::write(&path, old).unwrap();
        let late = Notebook::in_memory();
        assert_eq!(restore(&path, &store, &late).unwrap().reminders, 1);
        assert!(late.next_due().unwrap() > clock::now());

        std::fs::write(&path, r#"{"other": 1}"#).unwrap();
        let error = restore(&path, &store, &book).unwrap_err().to_string();
        assert_eq!(error, "this is not a backup from Eden");
        std::fs::remove_file(path).unwrap();
    }
}
