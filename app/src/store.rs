//! Saved chats, in one SQLite file on this computer.

use crate::clock::now;
use crate::log::{Act, State};
use anyhow::{ensure, Result};
use eden_web::Source;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

const TITLE_CHARS: usize = 60;
/// The user may choose a longer name.
const NAME_CHARS: usize = 100;

#[derive(Clone, Debug, Serialize)]
pub struct Chat {
    pub id: i64,
    pub title: String,
    /// Seconds since 1970.
    pub updated: i64,
    /// Stays at the top of the list.
    pub pinned: bool,
    /// The chat folder it is in.
    pub folder: Option<i64>,
}

/// A folder for chats. It has nothing to do with the folders on the computer.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ChatFolder {
    pub id: i64,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    pub mine: bool,
    pub text: String,
    pub sources: Vec<Source>,
    /// Small versions of the pictures that came with a request.
    #[serde(default)]
    pub pictures: Vec<String>,
    /// What Eden did on the way to the answer.
    #[serde(default)]
    pub acts: Vec<Act>,
    /// The same from an older Eden, which only kept its thoughts. They become
    /// acts as soon as the message is saved or read.
    #[serde(default, skip_serializing)]
    pub thoughts: Vec<Thought>,
}

impl Saved {
    fn all_acts(&self) -> Vec<Act> {
        let old = self.thoughts.iter().map(|t| Act {
            kind: "think".into(),
            title: t.title.clone(),
            detail: t.text.clone(),
            state: State::Done,
            ..Act::default()
        });
        old.chain(self.acts.iter().cloned()).collect()
    }
}

/// A change to a file that can be undone.
#[derive(Clone, Debug, PartialEq)]
pub struct FileChange {
    pub path: PathBuf,
    /// The copy of what was there before, or `None` if the file was new.
    pub before: Option<PathBuf>,
    /// Tells whether somebody has changed the file since then.
    pub mark: String,
    pub undone: bool,
}

/// One step on the way to an answer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Thought {
    pub title: String,
    pub text: String,
}

/// A whole chat, for a backup.
#[derive(Serialize, Deserialize)]
pub struct ChatCopy {
    pub title: String,
    pub updated: i64,
    #[serde(default)]
    pub pinned: bool,
    /// The name of its chat folder.
    #[serde(default)]
    pub folder: Option<String>,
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

/// A chat in which something was found.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Hit {
    pub chat: i64,
    pub title: String,
    /// The passage around what was found.
    pub text: String,
    /// Which message of the chat it is in, from 0. `None` if only the title fits.
    pub message: Option<usize>,
}

const HITS: usize = 50;
/// How much of a message is shown before and after what was found in it.
const BEFORE: usize = 30;
const AFTER: usize = 110;

/// Older deeds are forgotten.
const DEEDS: i64 = 2000;

pub struct Store(Mutex<Connection>);

/// What a chat that begins with this message is called.
fn title_of(first: &str) -> String {
    let line = first.lines().next().unwrap_or_default().trim();
    let mut title: String = line.chars().take(TITLE_CHARS).collect();
    if title.len() < line.len() {
        title.push('…');
    }
    title
}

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
             CREATE TABLE IF NOT EXISTS folders (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 name TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS chats (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 title TEXT NOT NULL,
                 updated INTEGER NOT NULL,
                 pinned INTEGER NOT NULL DEFAULT 0
             );
             CREATE TABLE IF NOT EXISTS messages (
                 id INTEGER PRIMARY KEY,
                 chat INTEGER NOT NULL REFERENCES chats(id) ON DELETE CASCADE,
                 mine INTEGER NOT NULL,
                 text TEXT NOT NULL,
                 sources TEXT NOT NULL,
                 pictures TEXT NOT NULL DEFAULT '[]',
                 thoughts TEXT NOT NULL DEFAULT '[]',
                 acts TEXT NOT NULL DEFAULT '[]'
             );
             CREATE TABLE IF NOT EXISTS changes (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 chat INTEGER REFERENCES chats(id) ON DELETE CASCADE,
                 path TEXT NOT NULL,
                 before TEXT,
                 mark TEXT NOT NULL,
                 undone INTEGER NOT NULL DEFAULT 0
             );
             CREATE TABLE IF NOT EXISTS deeds (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 at INTEGER NOT NULL,
                 what TEXT NOT NULL,
                 outcome TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS messages_by_chat ON messages(chat);",
        )?;
        // Chats from before Eden could see, think in steps, keep a log, pin and sort. `place`
        // is the folder on the computer that a chat is about.
        for (table, column, kind) in [
            ("messages", "pictures", "TEXT NOT NULL DEFAULT '[]'"),
            ("messages", "thoughts", "TEXT NOT NULL DEFAULT '[]'"),
            ("messages", "acts", "TEXT NOT NULL DEFAULT '[]'"),
            ("chats", "pinned", "INTEGER NOT NULL DEFAULT 0"),
            ("chats", "place", "TEXT"),
            (
                "chats",
                "folder",
                "INTEGER DEFAULT NULL REFERENCES folders(id) ON DELETE SET NULL",
            ),
        ] {
            let known: bool = db.query_row(
                "SELECT EXISTS (SELECT 1 FROM pragma_table_info(?1) WHERE name = ?2)",
                [table, column],
                |row| row.get(0),
            )?;
            if !known {
                db.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {kind}"))?;
            }
        }
        Ok(Self(Mutex::new(db)))
    }

    fn db(&self) -> MutexGuard<'_, Connection> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Starts a chat, named after its first message.
    pub fn create(&self, first: &str) -> Result<i64> {
        let db = self.db();
        db.execute(
            "INSERT INTO chats (title, updated) VALUES (?1, ?2)",
            params![title_of(first), now()],
        )?;
        Ok(db.last_insert_rowid())
    }

    /// Takes the user's last message back, because the user is still saying it.
    /// A chat that only consists of it gets its name from the `whole` message.
    pub fn take_back(&self, chat: i64, whole: &str) -> Result<()> {
        let mine = self.messages(chat)?.iter().filter(|m| m.mine).count();
        let Some(last) = mine.checked_sub(1) else {
            return Ok(());
        };
        self.cut(chat, last)?;
        if last == 0 {
            self.rename(chat, &title_of(whole))?;
        }
        Ok(())
    }

    pub fn add(&self, chat: i64, message: &Saved) -> Result<()> {
        let db = self.db();
        insert(&db, chat, message)?;
        db.execute(
            "UPDATE chats SET updated = ?2 WHERE id = ?1",
            params![chat, now()],
        )?;
        Ok(())
    }

    pub fn messages(&self, chat: i64) -> Result<Vec<Saved>> {
        let db = self.db();
        let mut query = db.prepare(
            "SELECT mine, text, sources, pictures, thoughts, acts FROM messages
             WHERE chat = ?1 ORDER BY id",
        )?;
        let rows = query.query_map([chat], |row| {
            Ok(Saved {
                mine: row.get(0)?,
                text: row.get(1)?,
                sources: serde_json::from_str(&row.get::<_, String>(2)?).unwrap_or_default(),
                pictures: serde_json::from_str(&row.get::<_, String>(3)?).unwrap_or_default(),
                thoughts: serde_json::from_str(&row.get::<_, String>(4)?).unwrap_or_default(),
                acts: serde_json::from_str(&row.get::<_, String>(5)?).unwrap_or_default(),
            })
        })?;
        let mut all = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        let mut undone = db.prepare("SELECT undone FROM changes WHERE id = ?1")?;
        for m in &mut all {
            m.acts = m.all_acts();
            m.thoughts.clear();
            for act in &mut m.acts {
                if let Some(id) = act.change {
                    act.undone = undone.query_row([id], |row| row.get(0)).unwrap_or(false);
                }
            }
        }
        Ok(all)
    }

    /// Takes away the user's message number `from` of this chat, counted from 0,
    /// and everything after it. Returns the changes to files that were made there
    /// and are still in place, newest first.
    pub fn cut(&self, chat: i64, from: usize) -> Result<Vec<i64>> {
        let changes = {
            let all = self.messages(chat)?;
            let mut mine = 0;
            let after = all.iter().skip_while(|m| {
                mine += usize::from(m.mine);
                mine <= from
            });
            let acts = after.flat_map(|m| &m.acts).filter(|a| !a.undone);
            let mut changes: Vec<i64> = acts.filter_map(|a| a.change).collect();
            changes.reverse();
            changes
        };
        self.db().execute(
            "DELETE FROM messages WHERE chat = ?1 AND id >=
                 (SELECT id FROM messages WHERE chat = ?1 AND mine ORDER BY id LIMIT 1 OFFSET ?2)",
            params![chat, from as i64],
        )?;
        Ok(changes)
    }

    pub fn add_change(&self, chat: Option<i64>, change: &FileChange) -> Result<i64> {
        let text = |path: &Path| path.to_string_lossy().into_owned();
        let db = self.db();
        db.execute(
            "INSERT INTO changes (chat, path, before, mark) VALUES (?1, ?2, ?3, ?4)",
            params![
                chat,
                text(&change.path),
                change.before.as_deref().map(text),
                change.mark
            ],
        )?;
        Ok(db.last_insert_rowid())
    }

    pub fn change(&self, id: i64) -> Result<Option<FileChange>> {
        let find = "SELECT path, before, mark, undone FROM changes WHERE id = ?1";
        let found = self.db().query_row(find, [id], |row| {
            Ok(FileChange {
                path: row.get::<_, String>(0)?.into(),
                before: row.get::<_, Option<String>>(1)?.map(PathBuf::from),
                mark: row.get(2)?,
                undone: row.get(3)?,
            })
        });
        Ok(found.optional()?)
    }

    /// How Eden has last left this file in this chat, if it has written it there.
    pub fn left(&self, chat: Option<i64>, path: &Path) -> Result<Option<String>> {
        let find = "SELECT mark FROM changes WHERE chat IS ?1 AND path = ?2 AND undone = 0
            ORDER BY id DESC LIMIT 1";
        let path = path.to_string_lossy();
        let found = self
            .db()
            .query_row(find, params![chat, path], |row| row.get(0));
        Ok(found.optional()?)
    }

    /// The files that Eden has written in a chat, newest last.
    pub fn written(&self, chat: i64) -> Result<Vec<PathBuf>> {
        let db = self.db();
        let mut query = db.prepare(
            "SELECT path FROM changes WHERE chat = ?1 AND undone = 0 GROUP BY path ORDER BY MAX(id)",
        )?;
        let paths = query.query_map([chat], |row| row.get::<_, String>(0))?;
        Ok(paths
            .map(|p| p.map(PathBuf::from))
            .collect::<Result<_, _>>()?)
    }

    pub fn set_undone(&self, id: i64) -> Result<()> {
        self.db()
            .execute("UPDATE changes SET undone = 1 WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Newest first.
    pub fn chats(&self) -> Result<Vec<Chat>> {
        let db = self.db();
        let mut query = db.prepare(
            "SELECT id, title, updated, pinned, folder FROM chats ORDER BY updated DESC, id DESC",
        )?;
        let rows = query.query_map([], |row| {
            Ok(Chat {
                id: row.get(0)?,
                title: row.get(1)?,
                updated: row.get(2)?,
                pinned: row.get(3)?,
                folder: row.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The chats that contain all of these words, newest first. Capital letters
    /// make no difference.
    pub fn search(&self, words: &str) -> Result<Vec<Hit>> {
        let words: Vec<String> = words.split_whitespace().map(str::to_lowercase).collect();
        if words.is_empty() {
            return Ok(Vec::new());
        }
        let chats = self.chats()?;
        let db = self.db();
        let mut query = db.prepare("SELECT text FROM messages WHERE chat = ?1 ORDER BY id")?;
        let mut hits = Vec::new();
        for chat in chats {
            let texts = query.query_map([chat.id], |row| row.get::<_, String>(0))?;
            let title = chat.title.to_lowercase();
            let mut missing: Vec<&String> = words.iter().collect();
            missing.retain(|word| !title.contains(word.as_str()));
            // The message with the most of them, and of several the last one, as
            // that is what the chat came to.
            let (mut most, mut best) = (1, None);
            for (i, text) in texts.enumerate() {
                let text = text?;
                let small = text.to_lowercase();
                missing.retain(|word| !small.contains(word.as_str()));
                let has = words.iter().filter(|w| small.contains(w.as_str())).count();
                if has >= most {
                    (most, best) = (has, Some((i, text)));
                }
            }
            if !missing.is_empty() {
                continue;
            }
            let (message, text) = best.map(|(i, text)| (i, passage(&text, &words))).unzip();
            hits.push(Hit {
                chat: chat.id,
                title: chat.title,
                text: text.unwrap_or_default(),
                message,
            });
            if hits.len() == HITS {
                break;
            }
        }
        Ok(hits)
    }

    /// Oldest first.
    pub fn copy_all(&self) -> Result<Vec<ChatCopy>> {
        let folders = self.folders()?;
        let named = |id: i64| Some(folders.iter().find(|f| f.id == id)?.name.clone());
        self.chats()?
            .into_iter()
            .rev()
            .map(|chat| {
                Ok(ChatCopy {
                    messages: self.messages(chat.id)?,
                    title: chat.title,
                    updated: chat.updated,
                    pinned: chat.pinned,
                    folder: chat.folder.and_then(named),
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
            // It may have been renamed since the backup, but it begins the same.
            let first = chat.messages.first().map(|m| &m.text);
            let known: bool = all.query_row(
                "SELECT EXISTS (SELECT 1 FROM chats WHERE updated = ?2 AND (title = ?1 OR ?3 =
                     (SELECT text FROM messages WHERE chat = chats.id ORDER BY id LIMIT 1)))",
                params![chat.title, chat.updated, first],
                |row| row.get(0),
            )?;
            if known {
                continue;
            }
            all.execute(
                "INSERT INTO chats (title, updated, pinned) VALUES (?1, ?2, ?3)",
                params![chat.title, chat.updated, chat.pinned],
            )?;
            let id = all.last_insert_rowid();
            if let Some(name) = &chat.folder {
                let folder = folder(&all, name)?;
                all.execute(
                    "UPDATE chats SET folder = ?2 WHERE id = ?1",
                    params![id, folder],
                )?;
            }
            for m in &chat.messages {
                let mut m = m.clone();
                // The numbers of these belong to the files on another computer.
                m.acts.iter_mut().for_each(|act| act.change = None);
                insert(&all, id, &m)?;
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

    /// Gives a chat another name. An empty one changes nothing.
    pub fn rename(&self, chat: i64, name: &str) -> Result<()> {
        let name = tidy(name);
        if !name.is_empty() {
            let new = params![chat, name];
            self.db()
                .execute("UPDATE chats SET title = ?2 WHERE id = ?1", new)?;
        }
        Ok(())
    }

    pub fn pin(&self, chat: i64, pinned: bool) -> Result<()> {
        let new = params![chat, pinned];
        self.db()
            .execute("UPDATE chats SET pinned = ?2 WHERE id = ?1", new)?;
        Ok(())
    }

    /// By name.
    pub fn folders(&self) -> Result<Vec<ChatFolder>> {
        let db = self.db();
        let mut query = db.prepare("SELECT id, name FROM folders ORDER BY name COLLATE NOCASE")?;
        let rows = query.query_map([], |row| {
            Ok(ChatFolder {
                id: row.get(0)?,
                name: row.get(1)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Returns the folder with this name, which may be new.
    pub fn add_folder(&self, name: &str) -> Result<i64> {
        folder(&self.db(), name)
    }

    pub fn rename_folder(&self, id: i64, name: &str) -> Result<()> {
        let name = tidy(name);
        ensure!(!name.is_empty(), "the folder needs a name");
        let new = params![id, name];
        self.db()
            .execute("UPDATE folders SET name = ?2 WHERE id = ?1", new)?;
        Ok(())
    }

    /// The chats in it stay.
    pub fn delete_folder(&self, id: i64) -> Result<()> {
        self.db()
            .execute("DELETE FROM folders WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Puts a chat into a chat folder, or takes it out.
    pub fn move_chat(&self, chat: i64, folder: Option<i64>) -> Result<()> {
        let new = params![chat, folder];
        self.db()
            .execute("UPDATE chats SET folder = ?2 WHERE id = ?1", new)?;
        Ok(())
    }

    /// The folder on the computer that this chat is about.
    pub fn place(&self, chat: i64) -> Result<Option<String>> {
        let find = "SELECT place FROM chats WHERE id = ?1";
        Ok(self.db().query_row(find, [chat], |row| row.get(0))?)
    }

    pub fn set_place(&self, chat: i64, place: Option<&str>) -> Result<()> {
        let new = params![chat, place];
        self.db()
            .execute("UPDATE chats SET place = ?2 WHERE id = ?1", new)?;
        Ok(())
    }

    pub fn delete(&self, chat: i64) -> Result<()> {
        self.db()
            .execute("DELETE FROM chats WHERE id = ?1", [chat])?;
        Ok(())
    }
}

/// The part of a text around the first of these words that is in it.
fn passage(text: &str, words: &[String]) -> String {
    let text: Vec<&str> = text.split_whitespace().collect();
    let has = |part: &&str| {
        let part = part.to_lowercase();
        words.iter().any(|w| part.contains(w.as_str()))
    };
    let at = text.iter().position(has).unwrap_or(0);
    let mut from = at;
    let mut before = 0;
    while from > 0 && before < BEFORE {
        from -= 1;
        before += text[from].chars().count() + 1;
    }
    let all = text[from..].join(" ");
    let short: String = all.chars().take(before + AFTER).collect();
    let start = if from > 0 { "…" } else { "" };
    let end = if short.len() < all.len() { "…" } else { "" };
    format!("{start}{short}{end}")
}

fn tidy(name: &str) -> String {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    name.chars().take(NAME_CHARS).collect()
}

fn folder(db: &Connection, name: &str) -> Result<i64> {
    let name = tidy(name);
    ensure!(!name.is_empty(), "the folder needs a name");
    let find = "SELECT id FROM folders WHERE name = ?1 COLLATE NOCASE";
    if let Some(id) = db.query_row(find, [&name], |row| row.get(0)).optional()? {
        return Ok(id);
    }
    db.execute("INSERT INTO folders (name) VALUES (?1)", [&name])?;
    Ok(db.last_insert_rowid())
}

fn insert(db: &Connection, chat: i64, m: &Saved) -> Result<()> {
    db.execute(
        "INSERT INTO messages (chat, mine, text, sources, pictures, acts)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            chat,
            m.mine,
            m.text,
            serde_json::to_string(&m.sources)?,
            serde_json::to_string(&m.pictures)?,
            serde_json::to_string(&m.all_acts())?,
        ],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_chats_by_their_words() {
        let store = Store::in_memory().unwrap();
        let say = |chat, mine, text: &str| {
            let text = text.into();
            let message = Saved {
                mine,
                text,
                ..Default::default()
            };
            store.add(chat, &message).unwrap();
        };
        let bread = store.create("How do I bake bread?").unwrap();
        say(bread, true, "How do I bake bread?");
        say(bread, false, "Mix flour and water, knead well, and let the dough rest. Then bake it in the oven at 230 degrees for half an hour, until the crust is dark, and let it cool.");
        let other = store.create("Über Käse").unwrap();
        say(other, true, "Über Käse");
        say(other, false, "Cheese goes well with bread.");
        let find = |words: &str| store.search(words).unwrap();
        assert_eq!(find("BREAD").len(), 2);
        let oven = find("oven dough");
        assert_eq!(
            (oven.len(), oven[0].chat, oven[0].message),
            (1, bread, Some(1))
        );
        assert!(oven[0].text.starts_with('…') && oven[0].text.contains("dough"));
        assert_eq!(find("über KÄSE")[0].message, Some(0));
        store.rename(bread, "Sunday loaf").unwrap();
        let named = &find("loaf")[0];
        assert_eq!(
            (named.chat, named.message, named.text.as_str()),
            (bread, None, "")
        );
        // One word in the question, the other in the answer.
        assert_eq!(find("bake dough")[0].message, Some(1));
        assert_eq!(find("käse bread").len(), 1);
        // Not across several chats, and no signs with a special meaning.
        assert!(find("flour cheese").is_empty() && find("%").is_empty() && find(" ").is_empty());
    }

    #[test]
    fn chats_from_an_older_eden_still_open() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE chats (id INTEGER PRIMARY KEY, title TEXT NOT NULL, updated INTEGER NOT NULL);
             CREATE TABLE messages (id INTEGER PRIMARY KEY, chat INTEGER NOT NULL,
                 mine INTEGER NOT NULL, text TEXT NOT NULL, sources TEXT NOT NULL);
             INSERT INTO chats VALUES (1, 'Old', 5);
             INSERT INTO messages VALUES (1, 1, 1, 'Hi', '[]');",
        )
        .unwrap();
        let store = Store::prepare(db).unwrap();
        let new = Saved {
            text: "Hello".into(),
            thoughts: vec![Thought {
                title: "Plan".into(),
                text: "Greet.".into(),
            }],
            ..Default::default()
        };
        store.add(1, &new).unwrap();
        let all = store.messages(1).unwrap();
        assert_eq!((all[0].text.as_str(), all[0].mine), ("Hi", true));
        let act = &all[1].acts[0];
        assert_eq!(
            (act.title.as_str(), act.detail.as_str()),
            ("Plan", "Greet.")
        );
        assert!(!store.chats().unwrap()[0].pinned);
        store.pin(1, true).unwrap();
        assert!(store.chats().unwrap()[0].pinned);
        assert_eq!(store.place(1).unwrap(), None);
        store.set_place(1, Some("C:/Uni")).unwrap();
        assert_eq!(store.place(1).unwrap().unwrap(), "C:/Uni");
        let folder = store.add_folder("Uni").unwrap();
        store.move_chat(1, Some(folder)).unwrap();
        store.delete_folder(folder).unwrap();
        assert_eq!(store.chats().unwrap()[0].folder, None);
    }

    #[test]
    fn a_chat_can_go_back_to_an_earlier_message() {
        let store = Store::in_memory().unwrap();
        let chat = store.create("One").unwrap();
        let change = |path: &str| {
            let change = FileChange {
                path: path.into(),
                before: None,
                mark: "m".into(),
                undone: false,
            };
            store.add_change(Some(chat), &change).unwrap()
        };
        let (a, b, c) = (change("a"), change("b"), change("c"));
        let acts = |ids: &[i64]| {
            let act = |id: &i64| Act {
                change: Some(*id),
                ..Act::default()
            };
            ids.iter().map(act).collect::<Vec<_>>()
        };
        for (mine, text, ids) in [
            (true, "One", vec![]),
            (false, "1", vec![a]),
            (true, "Two", vec![]),
            (true, "Three", vec![]),
            (false, "3", vec![b, c]),
        ] {
            let message = Saved {
                mine,
                text: text.into(),
                acts: acts(&ids),
                ..Default::default()
            };
            store.add(chat, &message).unwrap();
        }
        store.set_undone(c).unwrap();
        assert!(store.change(c).unwrap().unwrap().undone);
        assert!(store.messages(chat).unwrap()[4].acts[1].undone);
        // A copy in another Eden knows nothing about the files here.
        let other = Store::in_memory().unwrap();
        other.add_copies(&store.copy_all().unwrap()).unwrap();
        let there = other.chats().unwrap()[0].id;
        let there = other.messages(there).unwrap();
        assert!(there
            .iter()
            .flat_map(|m| &m.acts)
            .all(|a| a.change.is_none()));

        assert!(store.cut(chat, 9).unwrap().is_empty());
        assert_eq!(store.messages(chat).unwrap().len(), 5);
        assert_eq!(store.cut(chat, 1).unwrap(), [b]);
        let left: Vec<_> = store.messages(chat).unwrap();
        assert_eq!(left.len(), 2);
        assert_eq!(store.cut(chat, 0).unwrap(), [a]);
        assert!(store.messages(chat).unwrap().is_empty());
        store.delete(chat).unwrap();
        assert_eq!(store.change(a).unwrap(), None);
    }

    #[test]
    fn a_chat_can_be_renamed_and_pinned() {
        let store = Store::in_memory().unwrap();
        let chat = store.create("which bike?").unwrap();
        let hi = Saved {
            mine: true,
            text: "which bike?".into(),
            ..Default::default()
        };
        store.add(chat, &hi).unwrap();
        let before = store.copy_all().unwrap();
        let updated = store.chats().unwrap()[0].updated;

        store.rename(chat, "  My new\n bike ").unwrap();
        store.rename(chat, "  ").unwrap();
        store.pin(chat, true).unwrap();
        let now = &store.chats().unwrap()[0];
        assert_eq!((now.title.as_str(), now.pinned), ("My new bike", true));
        assert_eq!(now.updated, updated, "its place in time stays");
        // A backup from before that has the same chat under its old name.
        assert_eq!(store.add_copies(&before).unwrap(), 0);

        let other = Store::in_memory().unwrap();
        assert_eq!(other.add_copies(&store.copy_all().unwrap()).unwrap(), 1);
        let copy = &other.chats().unwrap()[0];
        assert_eq!((copy.title.as_str(), copy.pinned), ("My new bike", true));
        store.rename(chat, &"x".repeat(500)).unwrap();
        assert_eq!(store.chats().unwrap()[0].title.len(), NAME_CHARS);
    }

    #[test]
    fn chats_can_be_sorted_into_folders() {
        let store = Store::in_memory().unwrap();
        let (a, b) = (store.create("a").unwrap(), store.create("b").unwrap());
        let uni = store.add_folder(" Uni ").unwrap();
        assert_eq!(store.add_folder("uni").unwrap(), uni, "one of each name");
        assert!(store.add_folder("  ").is_err());
        store.move_chat(a, Some(uni)).unwrap();
        assert!(store.move_chat(b, Some(99)).is_err());
        let of = |store: &Store, title: &str| {
            let chats = store.chats().unwrap();
            chats.iter().find(|c| c.title == title).unwrap().folder
        };
        assert_eq!((of(&store, "a"), of(&store, "b")), (Some(uni), None));

        // A backup knows the folder by its name.
        let other = Store::in_memory().unwrap();
        other.add_folder("Work").unwrap();
        other.add_copies(&store.copy_all().unwrap()).unwrap();
        let there = other.folders().unwrap();
        assert_eq!(there[0].name, "Uni");
        assert_eq!(of(&other, "a"), Some(there[0].id));

        store.rename_folder(uni, "Studies").unwrap();
        assert_eq!(store.folders().unwrap()[0].name, "Studies");
        store.delete_folder(uni).unwrap();
        assert_eq!(of(&store, "a"), None, "the chat itself stays");
        assert_eq!(store.chats().unwrap().len(), 2);
    }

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
            date: "2026-12-31".into(),
        };
        let mine = Saved {
            mine: true,
            text: "Hi".into(),
            ..Default::default()
        };
        let answer = Saved {
            text: "Hello".into(),
            sources: vec![source.clone()],
            ..Default::default()
        };
        store.add(first, &mine).unwrap();
        store.add(first, &answer).unwrap();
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
