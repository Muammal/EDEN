//! Saved chats, in one SQLite file on this computer.

use crate::clock::now;
use anyhow::Result;
use eden_brain::Role;
use eden_web::Source;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

const TITLE_CHARS: usize = 60;

#[derive(Clone, Debug, Serialize)]
pub struct Chat {
    pub id: i64,
    pub title: String,
    /// Seconds since 1970.
    pub updated: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    pub mine: bool,
    pub text: String,
    pub sources: Vec<Source>,
}

/// A whole chat, for a backup.
#[derive(Serialize, Deserialize)]
pub struct ChatCopy {
    pub title: String,
    pub updated: i64,
    pub messages: Vec<Saved>,
}

/// Something Eden did on this computer, or was not allowed to do.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Deed {
    /// Seconds since 1970.
    pub at: i64,
    pub what: String,
    pub outcome: String,
}

/// Older deeds are forgotten.
const DEEDS: i64 = 2000;

pub struct Store(Mutex<Connection>);

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        Self::prepare(Connection::open(path)?)
    }

    /// Chats that are gone once Eden closes.
    pub fn in_memory() -> Result<Self> {
        Self::prepare(Connection::open_in_memory()?)
    }

    fn prepare(db: Connection) -> Result<Self> {
        // `secure_delete` overwrites deleted chats instead of only unlinking them.
        db.execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA secure_delete = ON;
             CREATE TABLE IF NOT EXISTS chats (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 title TEXT NOT NULL,
                 updated INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS messages (
                 id INTEGER PRIMARY KEY,
                 chat INTEGER NOT NULL REFERENCES chats(id) ON DELETE CASCADE,
                 mine INTEGER NOT NULL,
                 text TEXT NOT NULL,
                 sources TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS deeds (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 at INTEGER NOT NULL,
                 what TEXT NOT NULL,
                 outcome TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS messages_by_chat ON messages(chat);",
        )?;
        Ok(Self(Mutex::new(db)))
    }

    fn db(&self) -> MutexGuard<'_, Connection> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Starts a chat, named after its first message.
    pub fn create(&self, first: &str) -> Result<i64> {
        let line = first.lines().next().unwrap_or_default().trim();
        let mut title: String = line.chars().take(TITLE_CHARS).collect();
        if title.len() < line.len() {
            title.push('…');
        }
        let db = self.db();
        db.execute(
            "INSERT INTO chats (title, updated) VALUES (?1, ?2)",
            params![title, now()],
        )?;
        Ok(db.last_insert_rowid())
    }

    pub fn add(&self, chat: i64, role: Role, text: &str, sources: &[Source]) -> Result<()> {
        let db = self.db();
        db.execute(
            "INSERT INTO messages (chat, mine, text, sources) VALUES (?1, ?2, ?3, ?4)",
            params![
                chat,
                role == Role::User,
                text,
                serde_json::to_string(sources)?
            ],
        )?;
        db.execute(
            "UPDATE chats SET updated = ?2 WHERE id = ?1",
            params![chat, now()],
        )?;
        Ok(())
    }

    pub fn messages(&self, chat: i64) -> Result<Vec<Saved>> {
        let db = self.db();
        let mut query =
            db.prepare("SELECT mine, text, sources FROM messages WHERE chat = ?1 ORDER BY id")?;
        let rows = query.query_map([chat], |row| {
            Ok(Saved {
                mine: row.get(0)?,
                text: row.get(1)?,
                sources: serde_json::from_str(&row.get::<_, String>(2)?).unwrap_or_default(),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Newest first.
    pub fn chats(&self) -> Result<Vec<Chat>> {
        let db = self.db();
        let mut query =
            db.prepare("SELECT id, title, updated FROM chats ORDER BY updated DESC, id DESC")?;
        let rows = query.query_map([], |row| {
            Ok(Chat {
                id: row.get(0)?,
                title: row.get(1)?,
                updated: row.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Oldest first.
    pub fn copy_all(&self) -> Result<Vec<ChatCopy>> {
        self.chats()?
            .into_iter()
            .rev()
            .map(|chat| {
                Ok(ChatCopy {
                    messages: self.messages(chat.id)?,
                    title: chat.title,
                    updated: chat.updated,
                })
            })
            .collect()
    }

    /// Adds the chats that are not here yet, all or none. Returns how many.
    pub fn add_copies(&self, copies: &[ChatCopy]) -> Result<usize> {
        let mut db = self.db();
        let all = db.transaction()?;
        let mut added = 0;
        for chat in copies {
            let known: bool = all.query_row(
                "SELECT EXISTS (SELECT 1 FROM chats WHERE title = ?1 AND updated = ?2)",
                params![chat.title, chat.updated],
                |row| row.get(0),
            )?;
            if known {
                continue;
            }
            all.execute(
                "INSERT INTO chats (title, updated) VALUES (?1, ?2)",
                params![chat.title, chat.updated],
            )?;
            let id = all.last_insert_rowid();
            for m in &chat.messages {
                all.execute(
                    "INSERT INTO messages (chat, mine, text, sources) VALUES (?1, ?2, ?3, ?4)",
                    params![id, m.mine, m.text, serde_json::to_string(&m.sources)?],
                )?;
            }
            added += 1;
        }
        all.commit()?;
        Ok(added)
    }

    pub fn add_deed(&self, what: &str, outcome: &str) -> Result<()> {
        let db = self.db();
        db.execute(
            "INSERT INTO deeds (at, what, outcome) VALUES (?1, ?2, ?3)",
            params![now(), what, outcome],
        )?;
        db.execute(
            "DELETE FROM deeds WHERE id <= ?1",
            [db.last_insert_rowid() - DEEDS],
        )?;
        Ok(())
    }

    /// Newest first.
    pub fn deeds(&self) -> Result<Vec<Deed>> {
        let db = self.db();
        let mut query =
            db.prepare("SELECT at, what, outcome FROM deeds ORDER BY id DESC LIMIT 300")?;
        let rows = query.query_map([], |row| {
            Ok(Deed {
                at: row.get(0)?,
                what: row.get(1)?,
                outcome: row.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn forget_deeds(&self) -> Result<()> {
        self.db().execute("DELETE FROM deeds", [])?;
        Ok(())
    }

    pub fn delete(&self, chat: i64) -> Result<()> {
        self.db()
            .execute("DELETE FROM chats WHERE id = ?1", [chat])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deeds_are_listed_newest_first_and_can_be_forgotten() {
        let store = Store::in_memory().unwrap();
        store.add_deed("Opened Notepad", "done").unwrap();
        store.add_deed("Press “Send”", "not allowed").unwrap();
        let deeds = store.deeds().unwrap();
        assert_eq!(deeds[0].what, "Press “Send”");
        assert_eq!(deeds.len(), 2);
        store.forget_deeds().unwrap();
        assert!(store.deeds().unwrap().is_empty());
    }

    #[test]
    fn chats_are_kept_listed_and_deleted() {
        let store = Store::in_memory().unwrap();
        let first = store.create(&"long ".repeat(40)).unwrap();
        let second = store.create("Second\nline").unwrap();
        let source = Source {
            title: "T".into(),
            url: "https://a.example/".into(),
            text: "x".into(),
        };
        store.add(first, Role::User, "Hi", &[]).unwrap();
        store
            .add(
                first,
                Role::Assistant,
                "Hello",
                std::slice::from_ref(&source),
            )
            .unwrap();
        let messages = store.messages(first).unwrap();
        assert!(messages[0].mine && !messages[1].mine);
        assert_eq!(messages[1].sources, [source]);
        let titles: Vec<_> = store
            .chats()
            .unwrap()
            .into_iter()
            .map(|c| c.title)
            .collect();
        assert!(titles.contains(&"Second".to_owned()));
        assert!(titles
            .iter()
            .any(|t| t.ends_with('…') && t.chars().count() <= 61));
        store.delete(first).unwrap();
        assert!(store.messages(first).unwrap().is_empty());
        assert_eq!(store.chats().unwrap()[0].id, second);
    }
}
