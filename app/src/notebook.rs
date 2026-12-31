//! What Eden keeps for the user: things to remember, and reminders. It has its
//! own file, because it must outlast the chats.

use crate::clock::{self, Local, DAY};
use anyhow::{bail, ensure, Context, Result};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

/// Every request carries the whole memory, and free plans count every word.
const MEMORY_CHARS: usize = 4000;
const TEXT_CHARS: usize = 300;
const REMINDERS: usize = 200;
/// Reminders that went off stay listed for this long.
const KEEP: i64 = 7 * DAY;
const FARTHEST: i64 = 5 * 366 * DAY;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Memory {
    pub id: i64,
    pub text: String,
    pub at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    Never,
    Daily,
    Weekdays,
    Weekly,
    Monthly,
    Yearly,
}

impl Repeat {
    pub const NAMES: [&str; 6] = ["never", "daily", "weekdays", "weekly", "monthly", "yearly"];

    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "" | "never" => Self::Never,
            "daily" => Self::Daily,
            "weekdays" => Self::Weekdays,
            "weekly" => Self::Weekly,
            "monthly" => Self::Monthly,
            "yearly" => Self::Yearly,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Never => "never",
            Self::Daily => "daily",
            Self::Weekdays => "weekdays",
            Self::Weekly => "weekly",
            Self::Monthly => "monthly",
            Self::Yearly => "yearly",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reminder {
    pub id: i64,
    pub text: String,
    /// When it goes off next. `None` once it is over.
    pub due: Option<i64>,
    /// When it last should have gone off.
    pub rang: Option<i64>,
    pub repeat: Repeat,
}

pub struct Notebook(Mutex<Connection>);

impl Notebook {
    pub fn open(path: &Path) -> Result<Self> {
        Self::prepare(Connection::open(path)?)
    }

    #[cfg(test)]
    pub fn in_memory() -> Self {
        Self::prepare(Connection::open_in_memory().unwrap()).unwrap()
    }

    fn prepare(db: Connection) -> Result<Self> {
        // `minute` is the time of day of a repeated reminder, so that it stays
        // the same when the clocks change.
        db.execute_batch(
            "PRAGMA secure_delete = ON;
             CREATE TABLE IF NOT EXISTS memories (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 text TEXT NOT NULL,
                 at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS reminders (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 text TEXT NOT NULL,
                 due INTEGER,
                 rang INTEGER,
                 repeat TEXT NOT NULL,
                 minute INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS events (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 title TEXT NOT NULL,
                 place TEXT NOT NULL,
                 notes TEXT NOT NULL,
                 start TEXT NOT NULL,
                 last TEXT NOT NULL,
                 all_day INTEGER NOT NULL,
                 repeat TEXT NOT NULL,
                 until TEXT NOT NULL,
                 remind INTEGER,
                 skip TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS told (
                 event TEXT PRIMARY KEY,
                 at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS notes (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 title TEXT NOT NULL,
                 text TEXT NOT NULL,
                 changed INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS marks (
                 name TEXT PRIMARY KEY,
                 value TEXT NOT NULL
             );",
        )?;
        Ok(Self(Mutex::new(db)))
    }

    pub fn db(&self) -> MutexGuard<'_, Connection> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Notes that something has happened, such as today's briefing, and returns
    /// whether that is new.
    pub fn first_time(&self, what: &str, value: &str) -> bool {
        let changed = self.db().execute(
            "INSERT INTO marks (name, value) VALUES (?1, ?2)
             ON CONFLICT (name) DO UPDATE SET value = ?2 WHERE value <> ?2",
            [what, value],
        );
        changed.is_ok_and(|n| n > 0)
    }

    /// What was noted for `first_time`, or empty.
    pub fn mark(&self, what: &str) -> String {
        let found = self
            .db()
            .query_row("SELECT value FROM marks WHERE name = ?1", [what], |row| {
                row.get(0)
            });
        found.unwrap_or_default()
    }

    /// Oldest first.
    pub fn memories(&self) -> Result<Vec<Memory>> {
        let db = self.db();
        let mut query = db.prepare("SELECT id, text, at FROM memories ORDER BY id")?;
        let rows = query.query_map([], |row| {
            Ok(Memory {
                id: row.get(0)?,
                text: row.get(1)?,
                at: row.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn remember(&self, text: &str) -> Result<()> {
        let text = tidy(text)?;
        let known = self.memories()?;
        ensure!(
            !known
                .iter()
                .any(|m| m.text.to_lowercase() == text.to_lowercase()),
            "this is already remembered"
        );
        let used: usize = known.iter().map(|m| m.text.chars().count()).sum();
        ensure!(
            used + text.chars().count() <= MEMORY_CHARS,
            "the memory is full, so something has to be forgotten first"
        );
        self.db().execute(
            "INSERT INTO memories (text, at) VALUES (?1, ?2)",
            params![text, clock::now()],
        )?;
        Ok(())
    }

    /// Returns what was forgotten.
    pub fn forget(&self, id: i64) -> Result<Option<String>> {
        Ok(self
            .db()
            .query_row(
                "DELETE FROM memories WHERE id = ?1 RETURNING text",
                [id],
                |row| row.get(0),
            )
            .optional()?)
    }

    pub fn add_reminder(&self, text: &str, due: i64, repeat: Repeat) -> Result<Reminder> {
        let text = tidy(text)?;
        let now = clock::now();
        ensure!(
            due > now - 60,
            "{} is in the past, it is now {}",
            clock::full(due),
            clock::full(now)
        );
        ensure!(due < now + FARTHEST, "that is too far away");
        ensure!(
            self.reminders()?.len() < REMINDERS,
            "there are too many reminders"
        );
        let first = Local::of(due).context("that time does not exist")?;
        let minute = first.minute;
        let mut set = Reminder {
            id: 0,
            text,
            due: Some(due),
            rang: None,
            repeat,
        };
        if repeat == Repeat::Weekdays && first.is_weekend() {
            set.due = next(&set, minute, now);
        }
        let db = self.db();
        db.execute(
            "INSERT INTO reminders (text, due, repeat, minute) VALUES (?1, ?2, ?3, ?4)",
            params![set.text, set.due, repeat.name(), minute],
        )?;
        set.id = db.last_insert_rowid();
        Ok(set)
    }

    /// Sets a reminder from a backup, unless it is over or already here. One
    /// that repeats goes on from now.
    pub fn restore(&self, r: &Reminder) -> Result<bool> {
        let now = clock::now();
        let due = match r.due.filter(|due| *due <= now) {
            Some(past) => Local::of(past).and_then(|first| next(r, first.minute, now)),
            None => r.due,
        };
        let known = self.reminders()?;
        let same = |k: &Reminder| {
            k.due.is_some() && k.text == r.text && k.repeat == r.repeat && k.due == due
        };
        match due {
            Some(due) if !known.iter().any(same) => {
                Ok(self.add_reminder(&r.text, due, r.repeat).is_ok())
            }
            _ => Ok(false),
        }
    }

    /// What is still to come, soonest first, then what is over, newest first.
    pub fn reminders(&self) -> Result<Vec<Reminder>> {
        self.select("ORDER BY due IS NULL, due, rang DESC", 0)
    }

    fn select(&self, which: &str, number: i64) -> Result<Vec<Reminder>> {
        let db = self.db();
        let mut query = db.prepare(&format!(
            "SELECT id, text, due, rang, repeat FROM reminders WHERE ?1 = ?1 {which}"
        ))?;
        let rows = query.query_map([number], reminder)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Returns what was cancelled.
    pub fn cancel(&self, id: i64) -> Result<Option<Reminder>> {
        Ok(self
            .db()
            .query_row(
                "DELETE FROM reminders WHERE id = ?1 RETURNING id, text, due, rang, repeat",
                [id],
                reminder,
            )
            .optional()?)
    }

    pub fn next_due(&self) -> Option<i64> {
        self.db()
            .query_row("SELECT MIN(due) FROM reminders", [], |row| row.get(0))
            .unwrap_or_default()
    }

    /// Everything that is due by now, as it was. Repeated reminders move on to
    /// their next time after now, however many they missed.
    pub fn ring(&self, now: i64) -> Result<Vec<Reminder>> {
        let due = self.select("AND due <= ?1 ORDER BY due", now)?;
        let db = self.db();
        for r in &due {
            let minute: i64 = db.query_row(
                "SELECT minute FROM reminders WHERE id = ?1",
                [r.id],
                |row| row.get(0),
            )?;
            db.execute(
                "UPDATE reminders SET due = ?2, rang = due WHERE id = ?1",
                params![r.id, next(r, minute, now)],
            )?;
        }
        if !due.is_empty() {
            db.execute(
                "DELETE FROM reminders WHERE due IS NULL AND rang < ?1",
                [now - KEEP],
            )?;
        }
        Ok(due)
    }

    /// What went off recently, so that "remind me again" makes sense.
    pub fn just_rang(&self, now: i64) -> Vec<Reminder> {
        self.select("AND rang > ?1 ORDER BY rang", now - 1800)
            .unwrap_or_default()
    }

    /// Sets a copy of a reminder that went off.
    pub fn snooze(&self, id: i64, seconds: i64) -> Result<()> {
        let found = self.select("AND id = ?1", id)?;
        let Some(old) = found.first() else {
            bail!("the reminder is gone");
        };
        self.add_reminder(&old.text, clock::now() + seconds, Repeat::Never)?;
        Ok(())
    }
}

fn reminder(row: &Row) -> rusqlite::Result<Reminder> {
    Ok(Reminder {
        id: row.get(0)?,
        text: row.get(1)?,
        due: row.get(2)?,
        rang: row.get(3)?,
        repeat: Repeat::parse(&row.get::<_, String>(4)?).unwrap_or(Repeat::Never),
    })
}

fn next(r: &Reminder, minute: i64, now: i64) -> Option<i64> {
    let first = Local::of(r.due?)?;
    let step = match r.repeat {
        Repeat::Never => return None,
        Repeat::Daily | Repeat::Weekdays => 1,
        Repeat::Weekly => 7,
        Repeat::Monthly | Repeat::Yearly => {
            let step = if r.repeat == Repeat::Monthly { 1 } else { 12 };
            return (1..200)
                .filter_map(|n| first.at(minute, 0).months_later(n * step)?.moment())
                .find(|due| *due > now);
        }
    };
    (1..4000)
        .map(|n| first.at(minute, n * step))
        .filter(|day| r.repeat != Repeat::Weekdays || !day.is_weekend())
        .filter_map(Local::moment)
        .find(|due| *due > now)
}

/// One line of reasonable length.
fn tidy(text: &str) -> Result<String> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    ensure!(!text.is_empty(), "the text is missing");
    ensure!(
        text.chars().count() <= TEXT_CHARS,
        "the text is longer than {TEXT_CHARS} characters"
    );
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moment(text: &str) -> i64 {
        Local::parse(text).unwrap().moment().unwrap()
    }

    #[test]
    fn some_things_happen_once() {
        let book = Notebook::in_memory();
        let day = |day| book.first_time("briefing", day);
        assert!(day("Monday") && !day("Monday") && day("Tuesday"));
        assert!(book.first_time("version", "Tuesday"));
    }

    #[test]
    fn remembers_once_and_forgets() {
        let book = Notebook::in_memory();
        book.remember(" Likes  tea\n").unwrap();
        assert!(book.remember("likes TEA").is_err());
        assert!(book.remember("  ").is_err() && book.remember(&"x".repeat(301)).is_err());
        let id = book.memories().unwrap()[0].id;
        assert_eq!(book.forget(id).unwrap().as_deref(), Some("Likes tea"));
        assert_eq!(book.forget(id).unwrap(), None);
        for n in 0..13 {
            book.remember(&format!("{n:02}{}", "x".repeat(298)))
                .unwrap();
        }
        assert!(book.remember(&"y".repeat(300)).is_err(), "it is full");
    }

    #[test]
    fn a_reminder_goes_off_once() {
        let book = Notebook::in_memory();
        let due = clock::now() + 100;
        let set = book.add_reminder("Tea", due, Repeat::Never).unwrap();
        assert!(book.ring(due - 1).unwrap().is_empty());
        assert_eq!(book.next_due(), Some(due));
        assert_eq!(book.ring(due + 5).unwrap(), std::slice::from_ref(&set));
        assert!(book.ring(due + 5).unwrap().is_empty());
        assert_eq!(book.next_due(), None);
        assert_eq!(book.just_rang(due + 60)[0].text, "Tea");
        assert!(book.just_rang(due + 3600).is_empty());
        book.snooze(set.id, 600).unwrap();
        assert!(book.next_due().unwrap() >= clock::now() + 599);
        assert!(book
            .add_reminder("Late", due - 1000, Repeat::Never)
            .is_err());
    }

    #[test]
    fn repeated_reminders_move_on() {
        let r = |due, repeat| Reminder {
            id: 1,
            text: String::new(),
            due: Some(moment(due)),
            rang: None,
            repeat,
        };
        let nine = 9 * 60;
        // 2026-12-31 is a Thursday.
        let after =
            |due, repeat, now| clock::full(next(&r(due, repeat), nine, moment(now)).unwrap());
        assert_eq!(
            after("2026-12-31 09:00", Repeat::Daily, "2026-12-31 09:00"),
            "Friday, 2027-01-01, 09:00"
        );
        assert_eq!(
            after("2027-01-01 09:00", Repeat::Weekdays, "2027-01-01 09:01"),
            "Monday, 2027-01-04, 09:00"
        );
        // The computer was off for two weeks.
        assert_eq!(
            after("2026-12-31 09:00", Repeat::Weekly, "2027-01-15 12:00"),
            "Thursday, 2027-01-21, 09:00"
        );
        assert_eq!(
            after("2026-12-31 09:00", Repeat::Monthly, "2027-02-01 12:00"),
            "Wednesday, 2027-03-31, 09:00",
            "February has no 31st"
        );
        assert_eq!(
            after("2026-12-31 09:00", Repeat::Yearly, "2027-02-01 12:00"),
            "Friday, 2027-12-31, 09:00"
        );
        // Daylight saving begins and ends in between, wherever that is.
        assert_eq!(
            after("2026-12-31 09:00", Repeat::Daily, "2027-07-01 10:00"),
            "Friday, 2027-07-02, 09:00"
        );
    }
}
