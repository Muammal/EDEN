//! Reads calendar files (iCalendar, RFC 5545): the appointments, how they
//! repeat, and the time zones they are in.

use crate::clock::{Local, DAY};
use crate::events;
use serde::Serialize;
use std::collections::HashMap;

const TEXT_CHARS: usize = 120;
/// No appointment repeats for longer than this many days.
const LONGEST: i64 = 60_000;

/// One appointment on one day.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Event {
    /// Seconds since 1970.
    pub start: i64,
    pub end: i64,
    /// It has no time of day.
    pub all_day: bool,
    pub title: String,
    pub place: String,
    /// Its number in the user's own calendar.
    pub own: Option<i64>,
    /// The connected calendar it is from, or empty.
    pub calendar: String,
}

/// A calendar as it was read, small enough to be kept in memory.
#[derive(Debug, Default)]
pub struct Calendar {
    /// What it is called, or empty.
    pub name: String,
    entries: Vec<Entry>,
    zones: Vec<Zone>,
}

#[derive(Debug, Default)]
struct Entry {
    uid: String,
    start: Time,
    /// In seconds.
    length: i64,
    title: String,
    place: String,
    rule: Option<Rule>,
    /// These times of a repeated appointment do not take place.
    except: Vec<Time>,
    /// Stands in for this time of the appointment with the same `uid`.
    replaces: Option<Time>,
    cancelled: bool,
}

/// A date and time on the clock of some place.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Time {
    /// Days since 1970.
    day: i64,
    second: i64,
    place: Place,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Place {
    AllDay,
    /// Wherever the user is.
    #[default]
    Here,
    World,
    /// Number in `Calendar::zones`.
    Zone(usize),
}

#[derive(Debug, Default)]
struct Zone {
    name: String,
    shifts: Vec<Shift>,
}

/// When the clocks change, and what they then differ from world time.
#[derive(Debug, Default)]
struct Shift {
    start: Time,
    rule: Option<Rule>,
    more: Vec<Time>,
    to: i64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Every {
    Day,
    Week,
    Month,
    Year,
}

#[derive(Debug)]
struct Rule {
    every: Every,
    interval: i64,
    count: Option<i64>,
    until: Option<Time>,
    /// Weekdays from 0 for Sunday. The first number picks the nth one in the
    /// month or year, from its end if it is negative; 0 means all of them.
    days: Vec<(i64, i64)>,
    month_days: Vec<i64>,
    months: Vec<i64>,
    /// Which of the days that fit count.
    positions: Vec<i64>,
    week_start: i64,
}

impl Calendar {
    /// `None` if this is not a calendar.
    pub fn read(text: &str) -> Option<Self> {
        let text = text.trim_start_matches('\u{feff}');
        if !text.trim_start().starts_with("BEGIN:VCALENDAR") {
            return None;
        }
        let lines = unfolded(text);
        let mut calendar = Self::default();
        // Appointments name their time zone, which can come after them.
        for line in lines.iter().filter_map(|line| Line::read(line)) {
            if line.name == "TZID" {
                calendar.zones.push(Zone {
                    name: line.value.trim().to_owned(),
                    shifts: Vec::new(),
                });
            }
        }
        let mut inside: Vec<&str> = Vec::new();
        let mut entry = Entry::default();
        let mut end = None;
        let mut shift = Shift::default();
        let mut zone = 0;
        for line in lines.iter().filter_map(|line| Line::read(line)) {
            let part = *inside.last().unwrap_or(&"");
            match (part, line.name.as_str()) {
                (_, "BEGIN") => {
                    inside.push(line.value);
                    match line.value {
                        "VEVENT" => (entry, end) = (Entry::default(), None),
                        "STANDARD" | "DAYLIGHT" => shift = Shift::default(),
                        _ => {}
                    }
                }
                (_, "END") => {
                    inside.pop();
                    match line.value {
                        "VEVENT" => {
                            let mut done = std::mem::take(&mut entry);
                            if let Some(end) = end.take() {
                                done.length = calendar.moment(end) - calendar.moment(done.start);
                            } else if done.length == 0 && done.start.place == Place::AllDay {
                                done.length = DAY;
                            }
                            done.length = done.length.clamp(0, 400 * DAY);
                            if done.start != Time::default() {
                                calendar.entries.push(done);
                            }
                        }
                        "STANDARD" | "DAYLIGHT" => {
                            if let Some(zone) = calendar.zones.get_mut(zone) {
                                zone.shifts.push(std::mem::take(&mut shift));
                            }
                        }
                        "VTIMEZONE" => zone += 1,
                        _ => {}
                    }
                }
                ("VCALENDAR", "X-WR-CALNAME") => calendar.name = plain(line.value),
                ("STANDARD" | "DAYLIGHT", name) => match name {
                    "DTSTART" => shift.start = calendar.time(&line).unwrap_or_default(),
                    "RRULE" => shift.rule = calendar.rule(line.value),
                    "RDATE" => shift.more.extend(calendar.times(&line)),
                    "TZOFFSETTO" => shift.to = offset(line.value).unwrap_or_default(),
                    _ => {}
                },
                ("VEVENT", name) => match name {
                    "UID" => entry.uid = line.value.to_owned(),
                    "SUMMARY" => entry.title = plain(line.value),
                    "LOCATION" => entry.place = plain(line.value),
                    "DTSTART" => entry.start = calendar.time(&line).unwrap_or_default(),
                    "DTEND" => end = calendar.time(&line),
                    "DURATION" => entry.length = duration(line.value).unwrap_or_default(),
                    "RRULE" => entry.rule = calendar.rule(line.value),
                    "EXDATE" => entry.except.extend(calendar.times(&line)),
                    "RECURRENCE-ID" => entry.replaces = calendar.time(&line),
                    "STATUS" => entry.cancelled = line.value == "CANCELLED",
                    _ => {}
                },
                _ => {}
            }
        }
        Some(calendar)
    }

    /// Forgets what was over before this moment, except what repeats.
    pub fn forget_before(&mut self, moment: i64) {
        let mut all = std::mem::take(&mut self.entries);
        all.retain(|e| {
            e.rule.is_some() || e.replaces.is_some() || self.moment(e.start) + e.length >= moment
        });
        all.shrink_to_fit();
        self.entries = all;
    }

    /// What takes place between these moments, also if it has already begun.
    pub fn between(&self, from: i64, to: i64) -> Vec<Event> {
        let mut replaced: HashMap<&str, Vec<i64>> = HashMap::new();
        for e in &self.entries {
            if let Some(time) = e.replaces {
                replaced.entry(&e.uid).or_default().push(self.moment(time));
            }
        }
        let mut found = Vec::new();
        for e in self.entries.iter().filter(|e| !e.cancelled) {
            let mut not: Vec<i64> = e.except.iter().map(|t| self.moment(*t)).collect();
            if e.replaces.is_none() {
                not.extend(replaced.get(e.uid.as_str()).into_iter().flatten());
            }
            for start in self.starts(e, from, to) {
                let end = start + e.length;
                // Something without a length counts at its moment.
                let on = start < to && (end > from || start >= from);
                if on && !not.contains(&start) {
                    found.push(Event {
                        start,
                        end,
                        all_day: e.start.place == Place::AllDay,
                        title: e.title.clone(),
                        place: e.place.clone(),
                        own: events::number(&e.uid),
                        calendar: String::new(),
                    });
                }
            }
        }
        found
    }

    fn starts(&self, e: &Entry, from: i64, to: i64) -> Vec<i64> {
        let first = self.moment(e.start);
        let Some(rule) = &e.rule else {
            return vec![first];
        };
        // A day more on both sides, for places where it is another day.
        let earliest = (from - e.length).div_euclid(DAY) - 2;
        let last = (to.div_euclid(DAY) + 2).min(e.start.day + LONGEST);
        // Only what is counted has to be followed from the beginning.
        let begin = match rule.count {
            Some(_) => e.start.day,
            None => earliest.max(e.start.day),
        };
        let mut found = Vec::new();
        let mut count = 0;
        for day in begin..=last {
            if day != e.start.day && !rule.falls_on(e.start.day, day) {
                continue;
            }
            count += 1;
            if rule.count.is_some_and(|most| count > most) {
                break;
            }
            if day < earliest {
                continue;
            }
            let time = Time { day, ..e.start };
            let start = self.moment(time);
            if let Some(until) = rule.until {
                let over = match until.place {
                    Place::AllDay => day > until.day,
                    _ => start > self.moment(until),
                };
                if over {
                    break;
                }
            }
            found.push(start);
        }
        found
    }

    fn moment(&self, time: Time) -> i64 {
        let there = time.day * DAY + time.second;
        match time.place {
            Place::World => there,
            Place::Zone(n) if !self.zones[n].shifts.is_empty() => {
                there - self.zones[n].offset(time)
            }
            _ => Local::on(time.day, time.second).moment().unwrap_or(there),
        }
    }

    fn time(&self, line: &Line) -> Option<Time> {
        self.read_time(line.value, line.zone)
    }

    fn times<'a>(&'a self, line: &'a Line) -> impl Iterator<Item = Time> + 'a {
        let all = line.value.split(',');
        all.filter_map(|text| self.read_time(text, line.zone))
    }

    /// Reads "20261231" or "20261231T140000", with a "Z" for world time.
    fn read_time(&self, text: &str, zone: Option<&str>) -> Option<Time> {
        let text = text.trim();
        let number = |from: usize, to: usize| text.get(from..to)?.parse::<i64>().ok();
        let (month, day) = (number(4, 6)?, number(6, 8)?);
        if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
            return None;
        }
        let day = day_of(number(0, 4)?, month, day);
        if text.len() < 13 {
            return Some(Time {
                day,
                second: 0,
                place: Place::AllDay,
            });
        }
        let known = zone.and_then(|name| self.zones.iter().position(|z| z.name == name));
        Some(Time {
            day,
            second: number(9, 11)? * 3600
                + number(11, 13)? * 60
                + number(13, 15).unwrap_or_default(),
            place: match known {
                _ if text.ends_with('Z') => Place::World,
                Some(n) => Place::Zone(n),
                None if matches!(zone, Some("UTC" | "Etc/UTC" | "GMT")) => Place::World,
                None => Place::Here,
            },
        })
    }

    fn rule(&self, text: &str) -> Option<Rule> {
        let parts: HashMap<&str, &str> =
            text.split(';').filter_map(|p| p.split_once('=')).collect();
        let numbers = |name: &str| -> Vec<i64> {
            let all = parts.get(name).map_or("", |v| v).split(',');
            all.filter_map(|n| n.trim_start_matches('+').parse().ok())
                .collect()
        };
        Some(Rule {
            every: match *parts.get("FREQ")? {
                "DAILY" => Every::Day,
                "WEEKLY" => Every::Week,
                "MONTHLY" => Every::Month,
                "YEARLY" => Every::Year,
                _ => return None,
            },
            interval: numbers("INTERVAL").first().copied().unwrap_or(1).max(1),
            count: numbers("COUNT").first().copied(),
            until: parts.get("UNTIL").and_then(|t| self.read_time(t, None)),
            days: parts
                .get("BYDAY")
                .map_or("", |v| v)
                .split(',')
                .filter_map(|text| {
                    let name = text.get(text.len().checked_sub(2)?..)?;
                    let nth = text[..text.len() - 2].trim_start_matches('+');
                    Some((nth.parse().unwrap_or(0), weekday_named(name)?))
                })
                .collect(),
            month_days: numbers("BYMONTHDAY"),
            months: numbers("BYMONTH"),
            positions: numbers("BYSETPOS"),
            week_start: parts
                .get("WKST")
                .and_then(|d| weekday_named(d))
                .unwrap_or(1),
        })
    }
}

impl Zone {
    /// What the clocks there differ from world time then, in seconds.
    fn offset(&self, time: Time) -> i64 {
        let at = |t: Time| t.day * DAY + t.second;
        let last = |shift: &Shift| {
            let begun = |t: &Time| at(*t) <= at(time);
            let single = shift.more.iter().chain([&shift.start]).copied();
            let repeated = shift.rule.iter().filter_map(|rule| {
                let days = (shift.start.day.max(time.day - 400)..=time.day).rev();
                days.map(|day| Time { day, ..shift.start }).find(|t| {
                    let over = rule.until.is_some_and(|until| at(until) < at(*t));
                    begun(t) && !over && rule.falls_on(shift.start.day, t.day)
                })
            });
            single.filter(begun).chain(repeated).map(at).max()
        };
        let now = self.shifts.iter().filter_map(|s| Some((last(s)?, s.to)));
        now.max_by_key(|(since, _)| *since)
            .map_or_else(|| self.shifts[0].to, |(_, to)| to)
    }
}

impl Rule {
    /// Does something that first took place on the day `first` repeat on `day`?
    fn falls_on(&self, first: i64, day: i64) -> bool {
        let ((year, month, _), (first_year, first_month, _)) = (date_of(day), date_of(first));
        if day < first || !(self.months.is_empty() || self.months.contains(&month)) {
            return false;
        }
        let week = |day: i64| (day - self.week_start + 4).div_euclid(7);
        let apart = match self.every {
            Every::Day => day - first,
            Every::Week => week(day) - week(first),
            Every::Month => (year - first_year) * 12 + month - first_month,
            Every::Year => year - first_year,
        };
        if apart % self.interval != 0 || !self.fits(first, day) {
            return false;
        }
        if self.positions.is_empty() {
            return true;
        }
        let period = match self.every {
            Every::Day => day..day + 1,
            Every::Week => {
                let start = week(day) * 7 + self.week_start - 4;
                start..start + 7
            }
            Every::Month => month_of(year, month),
            Every::Year => day_of(year, 1, 1)..day_of(year + 1, 1, 1),
        };
        let all: Vec<i64> = period.filter(|day| self.fits(first, *day)).collect();
        self.positions.iter().any(|p| {
            let at = if *p > 0 { p - 1 } else { all.len() as i64 + p };
            usize::try_from(at).is_ok_and(|at| all.get(at) == Some(&day))
        })
    }

    fn fits(&self, first: i64, day: i64) -> bool {
        let (year, month, in_month) = date_of(day);
        let (_, first_month, first_in_month) = date_of(first);
        let days = month_of(year, month);
        if self.days.is_empty() && self.month_days.is_empty() {
            return match self.every {
                Every::Day => true,
                Every::Week => weekday(day) == weekday(first),
                Every::Month => in_month == first_in_month,
                Every::Year => {
                    let month_fits = !self.months.is_empty() || month == first_month;
                    in_month == first_in_month && month_fits
                }
            };
        }
        let in_all = match self.every {
            Every::Year if self.months.is_empty() => day_of(year, 1, 1)..day_of(year + 1, 1, 1),
            _ => days.clone(),
        };
        let by_day = self.days.is_empty()
            || self.days.iter().any(|(nth, name)| {
                *name == weekday(day)
                    && match nth {
                        0 => true,
                        n if *n > 0 => (day - in_all.start) / 7 + 1 == *n,
                        n => (in_all.end - 1 - day) / 7 + 1 == -n,
                    }
            });
        let by_date = self.month_days.is_empty()
            || self
                .month_days
                .iter()
                .any(|n| *n == in_month || *n == day - days.end);
        by_day && by_date
    }
}

/// One line of the file, such as `DTSTART;TZID=Europe/Berlin:20261231T140000`.
struct Line<'a> {
    name: String,
    zone: Option<&'a str>,
    value: &'a str,
}

impl<'a> Line<'a> {
    fn read(line: &'a str) -> Option<Self> {
        let mut quoted = false;
        let end = line.find(|c| {
            quoted ^= c == '"';
            c == ':' && !quoted
        })?;
        let (head, value) = (&line[..end], &line[end + 1..]);
        let mut parts = head.split(';');
        Some(Self {
            name: parts.next()?.to_uppercase(),
            zone: parts
                .find_map(|p| p.strip_prefix("TZID="))
                .map(|zone| zone.trim_matches('"')),
            value: value.trim_end(),
        })
    }
}

/// Long lines go on in the next one, after a space.
fn unfolded(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines() {
        match (line.strip_prefix([' ', '\t']), lines.last_mut()) {
            (Some(more), Some(last)) => last.push_str(more),
            _ => lines.push(line.to_owned()),
        }
    }
    lines
}

/// The text without its marks, on one line of sensible length.
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('n' | 'N') => out.push(' '),
                Some(c) => out.push(c),
                None => {}
            },
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    out.chars().take(TEXT_CHARS).collect()
}

/// "+0130" in seconds.
fn offset(text: &str) -> Option<i64> {
    let text = text.trim();
    let digits = text.trim_start_matches(['+', '-']);
    let hours: i64 = digits.get(..2)?.parse().ok()?;
    let minutes: i64 = digits.get(2..4)?.parse().ok()?;
    let all = hours * 3600 + minutes * 60;
    Some(if text.starts_with('-') { -all } else { all })
}

/// "P1DT2H30M" in seconds.
fn duration(text: &str) -> Option<i64> {
    let mut seconds = 0;
    let mut number = String::new();
    for c in text.trim_start_matches(['+', 'P']).chars() {
        let unit = match c {
            '0'..='9' => {
                number.push(c);
                continue;
            }
            'T' => continue,
            'W' => 7 * DAY,
            'D' => DAY,
            'H' => 3600,
            'M' => 60,
            'S' => 1,
            _ => return None,
        };
        seconds += std::mem::take(&mut number).parse::<i64>().ok()? * unit;
    }
    Some(seconds)
}

fn weekday_named(name: &str) -> Option<i64> {
    let all = ["SU", "MO", "TU", "WE", "TH", "FR", "SA"];
    all.iter().position(|d| *d == name).map(|n| n as i64)
}

/// 0 for Sunday. Day 0 was a Thursday.
fn weekday(day: i64) -> i64 {
    (day + 4).rem_euclid(7)
}

fn month_of(year: i64, month: i64) -> std::ops::Range<i64> {
    let next = match month {
        12 => day_of(year + 1, 1, 1),
        _ => day_of(year, month + 1, 1),
    };
    day_of(year, month, 1)..next
}

/// Days since 1970. Years begin in March here, so that a leap day comes last.
fn day_of(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let in_era = year.rem_euclid(400);
    let in_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    era * 146_097 + in_era * 365 + in_era / 4 - in_era / 100 + in_year - 719_468
}

/// The other way round: year, month and day.
fn date_of(day: i64) -> (i64, i64, i64) {
    let day = day + 719_468;
    let era = day.div_euclid(146_097);
    let in_era = day.rem_euclid(146_097);
    let year = (in_era - in_era / 1460 + in_era / 36_524 - in_era / 146_096) / 365;
    let in_year = in_era - (365 * year + year / 4 - year / 100);
    let month = (5 * in_year + 2) / 153;
    let date = in_year - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    let year = year + era * 400 + i64::from(month <= 2);
    (year, month, date)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The starts of all appointments between two dates, in world time.
    fn starts(event: &str, from: &str, to: &str) -> Vec<String> {
        let text = format!("BEGIN:VCALENDAR\r\n{BERLIN}{event}END:VCALENDAR\r\n");
        let calendar = Calendar::read(&text).unwrap();
        let day = |text: &str| calendar.read_time(text, None).unwrap().day * DAY;
        let mut found = calendar.between(day(from), day(to));
        found.sort_by_key(|e| e.start);
        found
            .iter()
            .map(|e| {
                let (y, m, d) = date_of(e.start.div_euclid(DAY));
                let minute = e.start.rem_euclid(DAY) / 60;
                format!("{y}-{m:02}-{d:02} {:02}:{:02}", minute / 60, minute % 60)
            })
            .collect()
    }

    const BERLIN: &str = "BEGIN:VTIMEZONE\r\nTZID:Europe/Berlin\r\nBEGIN:DAYLIGHT\r\n\
TZOFFSETFROM:+0100\r\nTZOFFSETTO:+0200\r\nDTSTART:19700329T020000\r\n\
RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=-1SU\r\nEND:DAYLIGHT\r\nBEGIN:STANDARD\r\n\
TZOFFSETFROM:+0200\r\nTZOFFSETTO:+0100\r\nDTSTART:19701025T030000\r\n\
RRULE:FREQ=YEARLY;BYMONTH=10;BYDAY=-1SU\r\nEND:STANDARD\r\nEND:VTIMEZONE\r\n";

    fn event(lines: &str) -> String {
        let lines = lines.trim().replace('\n', "\r\n");
        format!("BEGIN:VEVENT\r\nUID:a\r\n{lines}\r\nEND:VEVENT\r\n")
    }

    #[test]
    fn dates_match_the_calendar() {
        for (date, day) in [
            ((1970, 1, 1), 0),
            ((2000, 2, 29), 11_016),
            ((2026, 12, 31), 20_818),
        ] {
            assert_eq!(day_of(date.0, date.1, date.2), day);
        }
        for day in -200_000..200_000 {
            let (y, m, d) = date_of(day);
            assert_eq!(day_of(y, m, d), day);
        }
        assert_eq!(weekday(20_818), 4);
    }

    #[test]
    fn keeps_the_time_of_day_when_the_clocks_change() {
        // Every Friday at 9 in Berlin, over the change on 25 October 2026.
        let weekly = event(
            "DTSTART;TZID=Europe/Berlin:20260904T090000
DTEND;TZID=Europe/Berlin:20260904T100000
RRULE:FREQ=WEEKLY;BYDAY=FR",
        );
        assert_eq!(
            starts(&weekly, "20261016", "20261107"),
            [
                "2026-10-16 07:00",
                "2026-10-23 07:00",
                "2026-10-30 08:00",
                "2026-11-06 08:00"
            ]
        );
        // The same in summer again.
        assert_eq!(
            starts(&weekly, "20270402", "20270403"),
            ["2027-04-02 07:00"]
        );
    }

    #[test]
    fn repeats_as_the_rule_says() {
        for (start, rule, from, to, expected) in [
            (
                "20260105T100000Z",
                "FREQ=DAILY;COUNT=3",
                "20260101",
                "20260201",
                vec!["2026-01-05 10:00", "2026-01-06 10:00", "2026-01-07 10:00"],
            ),
            (
                "20260105T100000Z",
                "FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,WE;UNTIL=20260121T100000Z",
                "20260101",
                "20260301",
                vec![
                    "2026-01-05 10:00",
                    "2026-01-07 10:00",
                    "2026-01-19 10:00",
                    "2026-01-21 10:00",
                ],
            ),
            // The second Tuesday, written in both ways that calendars use.
            (
                "20260113T100000Z",
                "FREQ=MONTHLY;BYDAY=2TU",
                "20260201",
                "20260401",
                vec!["2026-02-10 10:00", "2026-03-10 10:00"],
            ),
            (
                "20260113T100000Z",
                "FREQ=MONTHLY;BYDAY=TU;BYSETPOS=2",
                "20260201",
                "20260401",
                vec!["2026-02-10 10:00", "2026-03-10 10:00"],
            ),
            // The last working day.
            (
                "20260130T100000Z",
                "FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1",
                "20260501",
                "20260701",
                vec!["2026-05-29 10:00", "2026-06-30 10:00"],
            ),
            // Months without a 31st are left out.
            (
                "20260131T100000Z",
                "FREQ=MONTHLY",
                "20260201",
                "20260601",
                vec!["2026-03-31 10:00", "2026-05-31 10:00"],
            ),
            (
                "20260131T100000Z",
                "FREQ=MONTHLY;BYMONTHDAY=-1",
                "20260201",
                "20260401",
                vec!["2026-02-28 10:00", "2026-03-31 10:00"],
            ),
            (
                "20240229T100000Z",
                "FREQ=YEARLY",
                "20250101",
                "20290101",
                vec!["2028-02-29 10:00"],
            ),
            (
                "20201126T100000Z",
                "FREQ=YEARLY;BYMONTH=11;BYDAY=4TH",
                "20260101",
                "20270101",
                vec!["2026-11-26 10:00"],
            ),
        ] {
            let text = event(&format!("DTSTART:{start}\nRRULE:{rule}"));
            assert_eq!(starts(&text, from, to), expected, "{rule}");
        }
    }

    #[test]
    fn leaves_out_and_moves_single_times() {
        let mut text = event(
            "DTSTART;TZID=Europe/Berlin:20260202T090000
RRULE:FREQ=DAILY;COUNT=5
EXDATE;TZID=Europe/Berlin:20260203T090000",
        );
        text += &event(
            "RECURRENCE-ID;TZID=Europe/Berlin:20260204T090000
DTSTART;TZID=Europe/Berlin:20260204T150000",
        );
        text += &event(
            "RECURRENCE-ID;TZID=Europe/Berlin:20260205T090000
DTSTART;TZID=Europe/Berlin:20260205T090000
STATUS:CANCELLED",
        );
        assert_eq!(
            starts(&text, "20260201", "20260301"),
            ["2026-02-02 08:00", "2026-02-04 14:00", "2026-02-06 08:00"]
        );
    }

    #[test]
    fn reads_what_an_appointment_says() {
        let text = format!(
            "BEGIN:VCALENDAR\r\nX-WR-CALNAME:Home\r\n{}{}END:VCALENDAR",
            event(
                "SUMMARY:Dinner\\, with a very
  long name\\nand a second line
LOCATION;LANGUAGE=\"x:y\":Main St 4
DTSTART:20260202T180000Z
DURATION:PT1H30M
BEGIN:VALARM
TRIGGER:-PT15M
DURATION:PT5M
SUMMARY:Alarm
END:VALARM"
            ),
            event("SUMMARY:Holiday\nDTSTART;VALUE=DATE:20260210\nDTEND;VALUE=DATE:20260212"),
        );
        let mut calendar = Calendar::read(&text).unwrap();
        assert_eq!(calendar.name, "Home");
        let day = |y, m, d| Local::on(day_of(y, m, d), 0).moment().unwrap();
        let all = calendar.between(day(2026, 2, 1), day(2026, 3, 1));
        assert_eq!(
            all[0].title,
            "Dinner, with a very long name and a second line"
        );
        assert_eq!(all[0].place, "Main St 4");
        assert_eq!(all[0].end - all[0].start, 5400);
        assert!(all[1].all_day && all[1].start == day(2026, 2, 10));
        assert_eq!(all[1].end, day(2026, 2, 12));
        // Still going on the second day, over on the third.
        assert_eq!(
            calendar.between(day(2026, 2, 11), day(2026, 2, 12)).len(),
            1
        );
        assert_eq!(
            calendar.between(day(2026, 2, 12), day(2026, 2, 13)).len(),
            0
        );
        calendar.forget_before(day(2026, 2, 5));
        assert_eq!(calendar.entries.len(), 1);
        assert!(Calendar::read("<html>").is_none());
        // Nonsense is left out, not fatal.
        for bad in [
            "DTSTART:2026",
            "DTSTART:20269999T990000Z",
            "RRULE:FREQ=X",
            "é:",
            ":",
        ] {
            Calendar::read(&format!("BEGIN:VCALENDAR\n{}", event(bad))).unwrap();
        }
    }
}
