//! Notes and lists. A list is a note with one thing on each line.

use crate::clock;
use crate::notebook::Notebook;
use anyhow::{ensure, Context, Result};
use rusqlite::params;
use serde::{Deserialize, Serialize};

const TEXT_CHARS: usize = 20_000;
const MOST: usize = 500;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub id: i64,
    pub title: String,
    pub text: String,
    pub changed: i64,
}

/// "my shopping list" and "Shopping" are the same note.
fn plain(title: &str) -> String {
    let title = title.to_lowercase();
    let words = title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !matches!(*w, "" | "my" | "the" | "list" | "note" | "notes"));
    words.collect::<Vec<_>>().join(" ")
}

impl Notebook {
    /// The one that was changed last comes first.
    pub fn notes(&self) -> Result<Vec<Note>> {
        let db = self.db();
        let mut query = db
            .prepare("SELECT id, title, text, changed FROM notes ORDER BY changed DESC, id DESC")?;
        let rows = query.query_map([], |row| {
            Ok(Note {
                id: row.get(0)?,
                title: row.get(1)?,
                text: row.get(2)?,
                changed: row.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn note(&self, title: &str) -> Result<Option<Note>> {
        let wanted = plain(title);
        let same = |n: &Note| {
            n.title.to_lowercase() == title.trim().to_lowercase()
                || (!wanted.is_empty() && plain(&n.title) == wanted)
        };
        Ok(self.notes()?.into_iter().find(same))
    }

    /// Changes the note with this number, or adds one if it is 0.
    pub fn save_note(&self, id: i64, title: &str, text: &str) -> Result<Note> {
        let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
        let title: String = title.chars().take(80).collect();
        ensure!(!title.is_empty(), "the note needs a title");
        ensure!(
            text.chars().count() <= TEXT_CHARS,
            "the note is longer than {TEXT_CHARS} characters"
        );
        let mut note = Note {
            id,
            title,
            text: text.trim_end().replace("\r\n", "\n"),
            changed: clock::now(),
        };
        if id == 0 {
            ensure!(self.notes()?.len() < MOST, "there are too many notes");
            let db = self.db();
            db.execute(
                "INSERT INTO notes (title, text, changed) VALUES (?1, ?2, ?3)",
                params![note.title, note.text, note.changed],
            )?;
            note.id = db.last_insert_rowid();
            return Ok(note);
        }
        let changed = self.db().execute(
            "UPDATE notes SET title = ?1, text = ?2, changed = ?3 WHERE id = ?4",
            params![note.title, note.text, note.changed, id],
        )?;
        ensure!(changed == 1, "this note is gone");
        Ok(note)
    }

    /// Adds lines to a note, which is created if there is none.
    pub fn add_to_note(&self, title: &str, lines: &str) -> Result<Note> {
        ensure!(!lines.trim().is_empty(), "there is nothing to add");
        let old = self.note(title)?.unwrap_or(Note {
            id: 0,
            title: title.to_owned(),
            text: String::new(),
            changed: 0,
        });
        let text = match old.text.is_empty() {
            true => lines.trim().to_owned(),
            false => format!("{}\n{}", old.text, lines.trim()),
        };
        self.save_note(old.id, &old.title, &text)
    }

    /// Takes the lines with these words off a note, and returns them.
    pub fn strike(&self, title: &str, words: &str) -> Result<Vec<String>> {
        let note = self.note(title)?.context("there is no such note")?;
        let wanted: Vec<String> = words
            .lines()
            .map(|w| w.trim().to_lowercase())
            .filter(|w| !w.is_empty())
            .collect();
        ensure!(!wanted.is_empty(), "say which line");
        let has = |line: &&str| {
            let line = line.to_lowercase();
            wanted.iter().any(|w| line.contains(w.as_str()))
        };
        let (gone, rest): (Vec<&str>, Vec<&str>) = note.text.lines().partition(has);
        ensure!(!gone.is_empty(), "no line has these words");
        self.save_note(note.id, &note.title, &rest.join("\n"))?;
        Ok(gone.into_iter().map(str::to_owned).collect())
    }

    pub fn remove_note(&self, id: i64) -> Result<()> {
        self.db().execute("DELETE FROM notes WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Brings back a note from a backup, unless it is already there.
    pub fn restore_note(&self, note: &Note) -> Result<bool> {
        let same = |n: &Note| n.title == note.title && n.text == note.text;
        if self.notes()?.iter().any(same) {
            return Ok(false);
        }
        Ok(self.save_note(0, &note.title, &note.text).is_ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_grows_and_shrinks() {
        let book = Notebook::in_memory();
        book.add_to_note("Shopping list", "Milk\nBread").unwrap();
        let list = book.add_to_note("my shopping", "Oat milk").unwrap();
        assert_eq!(
            (list.title.as_str(), list.text.as_str()),
            ("Shopping list", "Milk\nBread\nOat milk")
        );
        assert_eq!(book.strike("shopping list", "bread").unwrap(), ["Bread"]);
        assert!(book.strike("shopping list", "eggs").is_err());
        assert!(book.strike("travel", "x").is_err() && book.add_to_note("A", " ").is_err());
        assert_eq!(book.notes().unwrap().len(), 1);
        assert!(!book.restore_note(&book.notes().unwrap()[0]).unwrap());
        book.remove_note(list.id).unwrap();
        assert!(
            book.save_note(list.id, "Shopping", "x").is_err(),
            "it is gone"
        );
    }
}
