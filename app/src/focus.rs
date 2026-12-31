//! A timer for work in rounds with breaks. It is a row of reminders, so it goes
//! on when Eden is started again.

use crate::clock;
use crate::notebook::{Notebook, Repeat};
use anyhow::{ensure, Result};
use serde::Serialize;

/// Where the notebook keeps the numbers of the reminders.
const MARK: &str = "focus";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    pub minutes: i64,
    pub pause: i64,
    pub rounds: i64,
}

impl Default for Plan {
    fn default() -> Self {
        Self {
            minutes: 25,
            pause: 5,
            rounds: 4,
        }
    }
}

/// What the timer is doing.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Running {
    /// When this part ends.
    until: i64,
    /// What Eden will say then.
    next: String,
}

/// Starts the timer, and returns what to say about it.
pub fn start(notebook: &Notebook, plan: Plan) -> Result<String> {
    let Plan {
        minutes,
        pause,
        rounds,
    } = plan;
    ensure!(
        (1..=180).contains(&minutes) && (1..=60).contains(&pause) && (1..=12).contains(&rounds),
        "a round has up to 180 minutes, a break up to 60, and there are up to 12 rounds"
    );
    stop(notebook)?;
    let mut at = clock::now();
    let mut numbers = Vec::new();
    let mut set = |text: &str, at: i64| -> Result<()> {
        let reminder = notebook.add_reminder(text, at, Repeat::Never)?;
        numbers.push(reminder.id.to_string());
        Ok(())
    };
    for round in 1..=rounds {
        at += minutes * 60;
        if round == rounds {
            let all = match rounds {
                1 => "Your focus time is over. Well done.".to_owned(),
                n => format!("That was the last of {n} rounds. Well done."),
            };
            set(&all, at)?;
        } else {
            let length = clock::length(pause * 60);
            set(
                &format!("Round {round} is over. Take a break of {length}."),
                at,
            )?;
            at += pause * 60;
            set(
                &format!("Back to work. Round {} of {rounds}.", round + 1),
                at,
            )?;
        }
    }
    notebook.first_time(MARK, &numbers.join(","));
    let length = clock::length(minutes * 60);
    Ok(match rounds {
        1 => format!("Focus for {length}. I will tell you when it is over."),
        n => format!(
            "{n} rounds of {length}, with breaks of {}. I will tell you when.",
            clock::length(pause * 60)
        ),
    })
}

/// Returns whether the timer was running.
pub fn stop(notebook: &Notebook) -> Result<bool> {
    let running = running(notebook).is_some();
    for number in notebook.mark(MARK).split(',') {
        if let Ok(number) = number.parse() {
            notebook.cancel(number)?;
        }
    }
    notebook.first_time(MARK, "");
    Ok(running)
}

pub fn running(notebook: &Notebook) -> Option<Running> {
    let mark = notebook.mark(MARK);
    let ours: Vec<i64> = mark.split(',').filter_map(|n| n.parse().ok()).collect();
    let all = notebook.reminders().ok()?.into_iter();
    let mut coming = all.filter(|r| ours.contains(&r.id) && r.due.is_some());
    let next = coming.next()?;
    Some(Running {
        until: next.due?,
        next: next.text,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounds_and_breaks_follow_each_other() {
        let book = Notebook::in_memory();
        book.add_reminder("Tea", clock::now() + 60, Repeat::Never)
            .unwrap();
        let plan = Plan {
            rounds: 2,
            ..Default::default()
        };
        start(&book, plan).unwrap();
        start(&book, plan).unwrap();
        let due: Vec<_> = book
            .reminders()
            .unwrap()
            .into_iter()
            .map(|r| r.text)
            .collect();
        assert_eq!(
            due,
            [
                "Tea",
                "Round 1 is over. Take a break of 5 minutes.",
                "Back to work. Round 2 of 2.",
                "That was the last of 2 rounds. Well done."
            ],
            "the first start is replaced"
        );
        assert_eq!(running(&book).unwrap().next, due[1]);
        assert!(stop(&book).unwrap() && !stop(&book).unwrap());
        assert_eq!(book.reminders().unwrap().len(), 1);
        assert!(start(&book, Plan { minutes: 0, ..plan }).is_err());
    }
}
