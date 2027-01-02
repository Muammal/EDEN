//! How often each plugin, skill and service was used, when, and what went wrong
//! lately. Only for the user to look at, and only on this computer.

use crate::clock;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;

/// This many of the latest problems are kept for each.
const PROBLEMS: usize = 3;
const WHY_CHARS: usize = 200;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Problem {
    at: i64,
    what: String,
    why: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Habit {
    pub count: u32,
    /// When it was used last, in seconds since 1970.
    last: i64,
    /// The newest one first.
    problems: Vec<Problem>,
}

/// By names such as "plugin:web", "skill:quiz" and "connector:gmail".
pub type All = BTreeMap<String, Habit>;

pub struct Habits {
    /// `None` if nothing should be kept.
    file: Option<PathBuf>,
    all: Mutex<All>,
}

impl Habits {
    pub fn open(file: PathBuf) -> Self {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        Self {
            file: Some(file),
            all: Mutex::new(serde_json::from_str(&text).unwrap_or_default()),
        }
    }

    pub fn in_memory() -> Self {
        Self {
            file: None,
            all: Mutex::default(),
        }
    }

    /// Counts one use. `problem` is what was tried, and why it did not work.
    pub fn note(&self, name: &str, problem: Option<(&str, &str)>) {
        let mut all = self.all.lock().unwrap_or_else(|e| e.into_inner());
        let habit = all.entry(name.to_owned()).or_default();
        habit.count += 1;
        habit.last = clock::now();
        if let Some((what, why)) = problem {
            let problem = Problem {
                at: habit.last,
                what: what.into(),
                why: why.chars().take(WHY_CHARS).collect(),
            };
            habit.problems.insert(0, problem);
            habit.problems.truncate(PROBLEMS);
        }
        self.save(&all);
    }

    /// Forgets everything about one of them, or about all.
    pub fn forget(&self, name: Option<&str>) {
        let mut all = self.all.lock().unwrap_or_else(|e| e.into_inner());
        match name {
            Some(name) => drop(all.remove(name)),
            None => all.clear(),
        }
        self.save(&all);
    }

    pub fn all(&self) -> All {
        self.all.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// They are only numbers to look at, so losing them does no harm.
    fn save(&self, all: &All) {
        let Some(file) = &self.file else { return };
        if let Ok(text) = serde_json::to_string(all) {
            let new = file.with_extension("new");
            let _ = std::fs::write(&new, text).and_then(|()| std::fs::rename(new, file));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_and_problems_are_counted_and_forgotten() {
        let file = std::env::temp_dir().join(format!("eden-habits-{}.json", std::process::id()));
        let habits = Habits::open(file.clone());
        habits.note("plugin:web", None);
        for n in 0..5 {
            habits.note("plugin:web", Some(("Read", &format!("reason {n}"))));
        }
        habits.note("skill:quiz", None);
        let all = Habits::open(file.clone()).all();
        let web = &all["plugin:web"];
        assert_eq!((web.count, web.problems.len()), (6, PROBLEMS));
        assert_eq!(web.problems[0].why, "reason 4");
        assert!(web.last > 1_700_000_000);
        habits.forget(Some("plugin:web"));
        assert_eq!(Habits::open(file.clone()).all().len(), 1);
        habits.forget(None);
        assert!(Habits::open(file.clone()).all().is_empty());
        std::fs::remove_file(file).unwrap();
    }
}
