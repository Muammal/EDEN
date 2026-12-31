//! The user's own calendar, which lives in Eden's notebook. Times are kept as
//! they are on the clock, so that they stay the same when the clocks change.

use crate::clock::{self, Local, DAY};
use crate::ical::{Calendar, Event};
use crate::notebook::{Notebook, Repeat};
use anyhow::{ensure, Context, Result};
use rusqlite::{params, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

const MOST: i64 = 5000;
/// In front of the number of an event, in the calendar file.
const UID: &str = "eden-";
/// Instead of the minutes before an event: do not remind of it at all.
pub const NO_REMINDER: i64 = -100_000;
/// Someone who is this late still wants to know.
const LATE: i64 = 1800;
/// A reminder can come this many minutes before.
const EARLIEST: i64 = 14 * 24 * 60;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    /// 0 for a new one.
    pub id: i64,
    pub title: String,
    pub place: String,
    pub notes: String,
    /// "2026-12-31 14:00". Only the date counts for a whole day.
    pub start: String,
    /// When it ends. For a whole day this is the last one of them.
    pub end: String,
    pub all_day: bool,
    pub repeat: Repeat,
    /// The last day on which it can repeat, as "2027-06-30", or empty.
    pub until: String,
    /// So many minutes before, or `None` for what is usual.
    pub remind: Option<i64>,
    /// These times of a repeated event do not take place.
    pub skip: Vec<String>,
}

impl Default for Entry {
    fn default() -> Self {
        Self {
            id: 0,
            title: String::new(),
            place: String::new(),
            notes: String::new(),
            start: String::new(),
            end: String::new(),
            all_day: false,
            repeat: Repeat::Never,
            until: String::new(),
            remind: None,
            skip: Vec::new(),
        }
    }
}

/// "2026-12-31" or "2026-12-31 14:00", and also with a "T" between them.
fn read(time: &str) -> Option<Local> {
    match time.trim() {
        date if date.len() == 10 => Local::parse(&format!("{date} 00:00")),
        time => Local::parse(time),
    }
}

impl Entry {
    /// Checks what somebody has written, and fills in what is missing.
    fn tidy(mut self) -> Result<Self> {
        let line = |text: &str, limit: usize| -> String {
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            text.chars().take(limit).collect()
        };
        self.title = line(&self.title, 120);
        self.place = line(&self.place, 160);
        self.notes = self.notes.trim().chars().take(2000).collect();
        ensure!(!self.title.is_empty(), "the title is missing");
        let mut start = read(&self.start).context("choose a date that exists")?;
        let mut end = match self.end.trim() {
            "" if self.all_day => start,
            "" => start.at((start.minute + 60) % 1440, (start.minute + 60) / 1440),
            end => read(end).context("the end is not a date that exists")?,
        };
        if self.all_day {
            (start, end) = (start.at(0, 0), end.at(0, 0));
        }
        let moments = start.moment().zip(end.moment());
        let (from, to) = moments.context("that time does not exist")?;
        ensure!(to >= from, "it ends before it starts");
        ensure!(to - from < 400 * DAY, "it takes more than a year");
        (self.start, self.end) = (start.stamp(), end.stamp());
        self.until = match self.until.trim() {
            _ if self.repeat == Repeat::Never => String::new(),
            "" => String::new(),
            day => {
                let last = read(day).context("the last day is not a date that exists")?;
                ensure!(
                    last.at(0, 0).moment() >= start.at(0, 0).moment(),
                    "it stops repeating before it starts"
                );
                last.stamp()[..10].to_owned()
            }
        };
        self.remind = self.remind.map(|before| match before {
            NO_REMINDER => NO_REMINDER,
            before => before.clamp(-DAY / 60, EARLIEST),
        });
        if self.repeat == Repeat::Never {
            self.skip.clear();
        }
        Ok(self)
    }

    /// The first time that it takes place.
    pub fn first(&self) -> Option<Event> {
        let once = Self {
            repeat: Repeat::Never,
            skip: Vec::new(),
            ..self.clone()
        };
        let calendar = Calendar::read(&format!("BEGIN:VCALENDAR\r\n{}", once.as_ical()))?;
        let start = read(&self.start)?.moment()?;
        calendar.between(start, start + 1).into_iter().next()
    }

    /// As it stands in a calendar file.
    fn as_ical(&self) -> String {
        let digits = |time: &str| -> String { time.chars().filter(char::is_ascii_digit).collect() };
        let time = |name: &str, time: &str| match self.all_day {
            true => format!("{name};VALUE=DATE:{}", &digits(time)[..8]),
            false => {
                let all = digits(time);
                format!("{name}:{}T{}00", &all[..8], &all[8..])
            }
        };
        let end = match self.all_day {
            true => read(&self.end).map(|day| day.at(0, 1).stamp()),
            false => Some(self.end.clone()),
        };
        let mut lines = vec![
            "BEGIN:VEVENT".to_owned(),
            format!("UID:{UID}{}", self.id),
            format!("DTSTAMP:{}T000000Z", &digits(&self.start)[..8]),
            time("DTSTART", &self.start),
            time("DTEND", &end.unwrap_or_default()),
            format!("SUMMARY:{}", escaped(&self.title)),
        ];
        if !self.place.is_empty() {
            lines.push(format!("LOCATION:{}", escaped(&self.place)));
        }
        if !self.notes.is_empty() {
            lines.push(format!("DESCRIPTION:{}", escaped(&self.notes)));
        }
        let every = match self.repeat {
            Repeat::Never => "",
            Repeat::Daily => "DAILY",
            Repeat::Weekdays => "WEEKLY;BYDAY=MO,TU,WE,TH,FR",
            Repeat::Weekly => "WEEKLY",
            Repeat::Monthly => "MONTHLY",
            Repeat::Yearly => "YEARLY",
        };
        if !every.is_empty() {
            let until = match self.until.is_empty() {
                true => String::new(),
                false => format!(";UNTIL={}", digits(&self.until)),
            };
            lines.push(format!("RRULE:FREQ={every}{until}"));
        }
        lines.extend(self.skip.iter().map(|s| time("EXDATE", s)));
        lines.push("END:VEVENT".into());
        lines.join("\r\n")
    }
}

fn escaped(text: &str) -> String {
    let text = text.replace('\\', "\\\\").replace(',', "\\,");
    text.replace(';', "\\;")
        .replace("\r\n", "\n")
        .replace('\n', "\\n")
}

/// Something that begins soon.
#[derive(Debug, PartialEq)]
pub struct Soon {
    /// Tells it apart from the same event on another day.
    key: String,
    pub text: String,
}

/// What to remind of now. `usual` is how many minutes before, unless an event
/// says otherwise.
pub fn soon(events: &[Event], own: &[Entry], usual: i64, now: i64) -> Vec<Soon> {
    let due = events.iter().filter_map(|e| {
        let entry = own.iter().find(|entry| Some(entry.id) == e.own);
        let before = match entry.and_then(|entry| entry.remind) {
            Some(before) => before,
            // Whole days are for the briefing.
            None if e.all_day => NO_REMINDER,
            None => usual,
        };
        let over = if e.all_day { e.end } else { e.start + LATE };
        if before == NO_REMINDER || now < e.start - before * 60 || now >= over {
            return None;
        }
        let title = crate::calendar::title(e);
        let place = match e.place.as_str() {
            place if place.is_empty() || place.contains("://") => String::new(),
            place => format!(", {place}"),
        };
        let day = |moment| Local::of(moment).map(|d| d.at(0, 0));
        let (today, start) = (day(now)?, Local::of(e.start)?);
        let date = match start.at(0, 0) {
            that if that == today => String::new(),
            that if that == today.at(0, 1) => " tomorrow".into(),
            _ => format!(" on {}", start.spoken_date()),
        };
        let text = match (e.all_day, e.start - now) {
            (true, _) if date.is_empty() => format!("Today: {title}{place}"),
            (true, _) => format!("{title}{date}{place}"),
            (false, left) if left < 0 => format!("{title} began at {}{place}", start.time()),
            (false, left) if left <= 60 => format!("{title} begins now{place}"),
            (false, left) if left < 5400 => {
                let left = clock::length((left + 30) / 60 * 60);
                format!("{title} in {left}, at {}{place}", start.time())
            }
            _ => format!("{title}{date} at {}{place}", start.time()),
        };
        Some(Soon {
            key: format!("{} {title}", e.start),
            text,
        })
    });
    due.collect()
}

impl Notebook {
    pub fn events(&self) -> Result<Vec<Entry>> {
        let db = self.db();
        let mut query = db.prepare(
            "SELECT id, title, place, notes, start, last, all_day, repeat, until, remind, skip
             FROM events ORDER BY start",
        )?;
        let rows = query.query_map([], entry)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn event(&self, id: i64) -> Result<Option<Entry>> {
        Ok(self.events()?.into_iter().find(|e| e.id == id))
    }

    /// Adds an event, or changes the one with its number.
    pub fn save_event(&self, event: Entry) -> Result<Entry> {
        let mut event = event.tidy()?;
        let db = self.db();
        let values = params![
            event.title,
            event.place,
            event.notes,
            event.start,
            event.end,
            event.all_day,
            event.repeat.name(),
            event.until,
            event.remind,
            event.skip.join(","),
            event.id,
        ];
        if event.id != 0 {
            let changed = db.execute(
                "UPDATE events SET title = ?1, place = ?2, notes = ?3, start = ?4, last = ?5,
                 all_day = ?6, repeat = ?7, until = ?8, remind = ?9, skip = ?10 WHERE id = ?11",
                values,
            )?;
            ensure!(changed == 1, "this event is gone");
            return Ok(event);
        }
        let count: i64 = db.query_row("SELECT COUNT(*) FROM events", [], |row| row.get(0))?;
        ensure!(count < MOST, "the calendar is full");
        db.execute(
            "INSERT INTO events (title, place, notes, start, last, all_day, repeat, until, remind,
             skip) SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10 WHERE ?11 = 0",
            values,
        )?;
        event.id = db.last_insert_rowid();
        Ok(event)
    }

    /// Removes an event, or only the one time of it that begins then.
    pub fn remove_event(&self, id: i64, only: Option<i64>) -> Result<Option<Entry>> {
        if let Some(start) = only.and_then(Local::of) {
            let Some(mut event) = self.event(id)? else {
                return Ok(None);
            };
            if event.repeat != Repeat::Never {
                event.skip.push(start.stamp());
                return self.save_event(event).map(Some);
            }
        }
        let gone = self.db().query_row(
            "DELETE FROM events WHERE id = ?1
             RETURNING id, title, place, notes, start, last, all_day, repeat, until, remind, skip",
            [id],
            entry,
        );
        Ok(gone.optional()?)
    }

    /// Brings back an event from a backup, unless it is already there.
    pub fn restore_event(&self, event: &Entry) -> Result<bool> {
        let same = |e: &Entry| {
            (&e.title, &e.start, &e.end, e.repeat)
                == (&event.title, &event.start, &event.end, event.repeat)
        };
        if self.events()?.iter().any(same) {
            return Ok(false);
        }
        let new = Entry {
            id: 0,
            ..event.clone()
        };
        Ok(self.save_event(new).is_ok())
    }

    /// The whole calendar as a file that other calendars can read.
    pub fn calendar_file(&self) -> Result<String> {
        let events: Vec<_> = self.events()?.iter().map(Entry::as_ical).collect();
        let start =
            "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Eden//Eden//EN\r\nX-WR-CALNAME:Eden";
        let mut all = vec![start.to_owned()];
        all.extend(events);
        all.push("END:VCALENDAR\r\n".into());
        Ok(all.join("\r\n"))
    }

    /// What takes place between these moments.
    pub fn events_between(&self, from: i64, to: i64) -> Vec<Event> {
        let calendar = self.calendar_file().ok().and_then(|f| Calendar::read(&f));
        calendar.map_or_else(Vec::new, |c| c.between(from, to))
    }

    /// Turns what begins soon into reminders, each of them once. Returns how
    /// many there were.
    pub fn remind_of(&self, soon: &[Soon]) -> usize {
        let now = clock::now();
        let new = soon.iter().filter(|s| {
            let noted = self.db().execute(
                "INSERT OR IGNORE INTO told (event, at) VALUES (?1, ?2)",
                params![s.key, now],
            );
            noted.is_ok_and(|n| n > 0)
        });
        let texts: Vec<String> = new.map(|s| s.text.chars().take(300).collect()).collect();
        let _ = self
            .db()
            .execute("DELETE FROM told WHERE at < ?1", [now - 30 * DAY]);
        let set = texts
            .iter()
            .filter(|text| self.add_reminder(text, now, Repeat::Never).is_ok());
        set.count()
    }
}

fn entry(row: &Row) -> rusqlite::Result<Entry> {
    let skip: String = row.get(10)?;
    Ok(Entry {
        id: row.get(0)?,
        title: row.get(1)?,
        place: row.get(2)?,
        notes: row.get(3)?,
        start: row.get(4)?,
        end: row.get(5)?,
        all_day: row.get(6)?,
        repeat: Repeat::parse(&row.get::<_, String>(7)?).unwrap_or(Repeat::Never),
        until: row.get(8)?,
        remind: row.get(9)?,
        skip: skip
            .split(',')
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect(),
    })
}

/// The number of the user's own event, from its name in the calendar file.
pub fn number(uid: &str) -> Option<i64> {
    uid.strip_prefix(UID)?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moment(text: &str) -> i64 {
        read(text).unwrap().moment().unwrap()
    }

    fn event(title: &str, start: &str, end: &str) -> Entry {
        Entry {
            title: title.into(),
            start: start.into(),
            end: end.into(),
            ..Default::default()
        }
    }

    fn starts(book: &Notebook, from: &str, to: &str) -> Vec<String> {
        let all = book.events_between(moment(from), moment(to));
        all.iter().map(|e| clock::full(e.start)).collect()
    }

    #[test]
    fn an_event_can_be_added_changed_and_removed() {
        let book = Notebook::in_memory();
        let set = book
            .save_event(event(" Dentist,  Dr; Who ", "2026-12-31T14:00", ""))
            .unwrap();
        assert_eq!(
            (set.end.as_str(), set.title.as_str()),
            ("2026-12-31 15:00", "Dentist, Dr; Who")
        );
        let day = book.events_between(moment("2026-12-31"), moment("2027-01-01"));
        assert_eq!(
            (day[0].own, day[0].title.as_str()),
            (Some(set.id), "Dentist, Dr; Who")
        );
        assert_eq!(day[0].start, moment("2026-12-31 14:00"));
        let moved = Entry {
            start: "2027-01-02 09:00".into(),
            end: "2027-01-02 09:30".into(),
            ..set
        };
        book.save_event(moved.clone()).unwrap();
        assert!(starts(&book, "2026-12-31", "2027-01-01").is_empty());
        assert_eq!(book.event(moved.id).unwrap(), Some(moved.clone()));
        assert_eq!(
            book.remove_event(moved.id, None).unwrap(),
            Some(moved.clone())
        );
        assert!(book.save_event(moved).is_err(), "it is gone");
        for (title, start, end) in [
            ("", "2026-12-31", ""),
            ("x", "2026-02-30", ""),
            ("x", "2026-12-31 14:00", "2026-12-31 13:00"),
            ("x", "tomorrow", ""),
        ] {
            assert!(book.save_event(event(title, start, end)).is_err());
        }
    }

    #[test]
    fn events_repeat_and_can_be_left_out_once() {
        let book = Notebook::in_memory();
        let yoga = Entry {
            repeat: Repeat::Weekly,
            until: "2027-01-28".into(),
            ..event("Yoga", "2026-12-31 18:00", "2026-12-31 19:30")
        };
        let yoga = book.save_event(yoga).unwrap();
        let january = || starts(&book, "2027-01-01", "2027-02-20");
        assert_eq!(january().len(), 4);
        book.remove_event(yoga.id, Some(moment("2027-01-14 18:00")))
            .unwrap();
        assert_eq!(
            january(),
            [
                "Thursday, 2027-01-07, 18:00",
                "Thursday, 2027-01-21, 18:00",
                "Thursday, 2027-01-28, 18:00"
            ]
        );
        let trip = Entry {
            all_day: true,
            repeat: Repeat::Yearly,
            ..event("Trip", "2026-07-01 10:00", "2026-07-03")
        };
        book.save_event(trip).unwrap();
        let trip = &book.events_between(moment("2027-07-03"), moment("2027-07-04"))[0];
        assert!(trip.all_day);
        assert_eq!(
            (trip.start, trip.end),
            (moment("2027-07-01"), moment("2027-07-04"))
        );
    }

    #[test]
    fn reminds_once_before_something_begins() {
        let book = Notebook::in_memory();
        let call = Entry {
            place: "https://meet.example/x".into(),
            ..event("Call", "2026-12-31 14:00", "")
        };
        let quiet = Entry {
            remind: Some(NO_REMINDER),
            ..event("Nap", "2026-12-31 14:00", "")
        };
        let flight = Entry {
            remind: Some(24 * 60),
            place: "Airport".into(),
            ..event("Flight", "2027-01-01 12:00", "")
        };
        let birthday = Entry {
            all_day: true,
            remind: Some(-9 * 60),
            ..event("Ada's birthday", "2026-12-31", "")
        };
        for e in [call, quiet, flight, birthday] {
            book.save_event(e).unwrap();
        }
        let own = book.events().unwrap();
        let at = |time: &str| {
            let now = moment(&format!("2026-12-31 {time}"));
            let events = book.events_between(now - DAY, now + 2 * DAY);
            let all = soon(&events, &own, 10, now);
            all.into_iter().map(|s| s.text).collect::<Vec<_>>()
        };
        assert!(at("08:59").is_empty());
        assert_eq!(at("09:00"), ["Today: Ada's birthday"]);
        let near = at("13:50");
        assert!(
            near.contains(&"Call in 10 minutes, at 14:00".into()),
            "{near:?}"
        );
        assert!(near.contains(&"Flight tomorrow at 12:00, Airport".into()));
        assert_eq!(near.len(), 3);
        assert!(at("14:00").contains(&"Call begins now".into()));
        assert!(at("14:20").contains(&"Call began at 14:00".into()));
        assert!(!at("14:30").iter().any(|t| t.starts_with("Call")));
        let one = [Soon {
            key: "1".into(),
            text: "Call begins now".into(),
        }];
        assert_eq!((book.remind_of(&one), book.remind_of(&one)), (1, 0));
        assert_eq!(book.reminders().unwrap()[0].text, "Call begins now");
    }
}
