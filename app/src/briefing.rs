//! What the day brings, in a few spoken sentences: appointments, reminders and
//! the weather. Eden puts it together by itself, so it needs no language model.

use crate::calendar::{self, Calendars};
use crate::clock::{self, Local};
use crate::ical::Event;
use crate::notebook::Notebook;
use crate::settings::Choices;
use eden_web::Web;

/// More than this many are only counted.
const SPOKEN: usize = 6;

pub struct Day<'a> {
    pub now: i64,
    pub who: &'a Choices,
    /// `None` if the user keeps no appointments.
    pub events: Option<Vec<Event>>,
    /// A calendar could not be read.
    pub incomplete: bool,
    /// When they are due, and what they say.
    pub reminders: Vec<(i64, String)>,
    pub weather: Option<String>,
    /// The user has asked for it, and gets to know what is missing.
    pub asked: bool,
}

/// Looks everything up, which takes a few seconds. Returns whether that worked
/// for all of it.
pub fn today(
    who: &Choices,
    calendars: &Calendars,
    notebook: &Notebook,
    web: &Web,
    asked: bool,
) -> (String, bool) {
    let now = clock::now();
    let tomorrow = Local::of(now).and_then(|day| day.at(0, 1).moment());
    let tomorrow = tomorrow.unwrap_or(now + clock::DAY);
    let (events, problem) = match who.on("calendar") && calendars.used(notebook) {
        true => {
            let (events, problem) = calendars.between(web, notebook, now, tomorrow);
            (Some(events), problem)
        }
        false => (None, None),
    };
    let reminders = notebook.reminders().unwrap_or_default().into_iter();
    let reminders = reminders
        .filter(|_| who.on("reminders"))
        .filter_map(|r| Some((r.due?, r.text)))
        .filter(|(due, _)| (now..tomorrow).contains(due));
    let wanted = !who.home.is_empty() && who.on("weather");
    let weather = wanted.then(|| web.today(&who.home).ok());
    let whole = problem.is_none() && weather != Some(None);
    let text = text(&Day {
        now,
        who,
        events,
        incomplete: problem.is_some(),
        reminders: reminders.collect(),
        weather: weather.flatten(),
        asked,
    });
    (text, whole)
}

fn text(day: &Day) -> String {
    let Some(local) = Local::of(day.now) else {
        return String::new();
    };
    let hello = match local.minute / 60 {
        4..12 => "Good morning",
        12..18 => "Good afternoon",
        _ => "Good evening",
    };
    let name = match day.who.name.as_str() {
        "" => String::new(),
        name => format!(", {name}"),
    };
    let mut parts = vec![format!("{hello}{name}. It is {}.", local.spoken_date())];
    if let Some(events) = &day.events {
        parts.push(appointments(events, day.now));
    } else if day.asked && day.who.on("calendar") {
        parts.push(
            "Your calendar is still empty. You can fill or connect it on the page Calendar.".into(),
        );
    }
    if day.incomplete {
        parts.push("I could not reach your calendar just now, so something may be missing.".into());
    }
    if !day.reminders.is_empty() {
        let all: Vec<_> = day
            .reminders
            .iter()
            .take(SPOKEN)
            .map(|(due, text)| format!("{}, {}", at(*due), text.trim_end_matches(['.', '!'])))
            .collect();
        let start = match day.reminders.len() {
            1 => "One reminder is set: ".to_owned(),
            n => format!("{n} reminders are set: "),
        };
        parts.push(format!("{start}{}.", all.join("; ")));
    } else if day.asked && day.events.is_none() && day.who.on("reminders") {
        parts.push("No reminders are set for today.".into());
    }
    if let Some(weather) = &day.weather {
        let town = day.who.home.split(',').next().unwrap_or_default();
        parts.push(format!("In {town} it is {weather}."));
    }
    parts.join(" ")
}

fn appointments(events: &[Event], now: i64) -> String {
    let (whole, timed): (Vec<&Event>, Vec<_>) = events.iter().partition(|e| e.all_day);
    let mut text = match timed.len() {
        0 if whole.is_empty() => return "There is nothing in your calendar for today.".into(),
        0 => "You have no appointments today.".to_owned(),
        1 => "You have one appointment: ".into(),
        n => format!("You have {n} appointments: "),
    };
    let all: Vec<_> = timed
        .iter()
        .take(SPOKEN)
        .map(|e| {
            let start = match e.start <= now {
                true => format!("until {}", &at(e.end)[3..]),
                false => at(e.start),
            };
            let place = match e.place.as_str() {
                // The address of a video call is nothing to read out.
                place if place.is_empty() || place.contains("://") => String::new(),
                place => format!(" in {}", place.split(',').next().unwrap_or_default()),
            };
            format!("{start}, {}{place}", calendar::title(e))
        })
        .collect();
    text += &all.join("; ");
    if timed.len() > SPOKEN {
        text += &format!("; and {} more", timed.len() - SPOKEN);
    }
    if !timed.is_empty() {
        text.push('.');
    }
    if !whole.is_empty() {
        let names: Vec<_> = whole.iter().map(|e| calendar::title(e)).collect();
        text += &format!(" All day: {}.", names.join(", "));
    }
    text
}

/// "at 14:00"
fn at(moment: i64) -> String {
    Local::of(moment).map_or_else(String::new, |t| format!("at {}", t.time()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moment(time: &str) -> i64 {
        let day = Local::parse(&format!("2026-12-31 {time}")).unwrap();
        day.moment().unwrap()
    }

    fn event(start: &str, end: &str, title: &str, place: &str) -> Event {
        Event {
            start: moment(start),
            end: moment(end),
            all_day: start == "00:00",
            title: title.into(),
            place: place.into(),
            own: None,
            calendar: String::new(),
        }
    }

    #[test]
    fn tells_what_the_day_brings() {
        let mut who = crate::settings::parse("").unwrap().choices();
        who.name = "Ada".into();
        who.home = "Berlin, Germany".into();
        let day = Day {
            now: moment("08:15"),
            who: &who,
            events: Some(vec![
                event("00:00", "23:59", "New Year's Eve", ""),
                event("08:00", "09:00", "Breakfast", ""),
                event("10:00", "11:00", "Dentist", "Main St 4, Berlin"),
                event("15:00", "15:30", "Call", "https://meet.example/abc"),
            ]),
            incomplete: false,
            reminders: vec![(moment("18:00"), "Call mum.".into())],
            weather: Some("overcast and 3 degrees".into()),
            asked: false,
        };
        assert_eq!(
            text(&day),
            "Good morning, Ada. It is Thursday, 31 December. You have 3 appointments: until 09:00, \
Breakfast; at 10:00, Dentist in Main St 4; at 15:00, Call. All day: New Year's Eve. One reminder \
is set: at 18:00, Call mum. In Berlin it is overcast and 3 degrees."
        );
        who = crate::settings::parse("").unwrap().choices();
        let empty = |events, asked| {
            text(&Day {
                now: moment("20:00"),
                who: &who,
                events,
                incomplete: false,
                reminders: vec![],
                weather: None,
                asked,
            })
        };
        assert_eq!(
            empty(Some(vec![]), false),
            "Good evening. It is Thursday, 31 December. There is nothing in your calendar for today."
        );
        assert_eq!(
            empty(None, false),
            "Good evening. It is Thursday, 31 December."
        );
        assert!(
            empty(None, true).contains("still empty") && empty(None, true).contains("No reminders")
        );
    }
}
