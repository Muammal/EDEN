//! How many of the free requests are left today. Groq says so itself with every
//! answer; for others Eden counts its own.

use crate::clock::{self, DAY};
use eden_brain::Use;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Used {
    /// The provider, such as "Groq".
    pub name: String,
    /// The date these were counted on.
    day: String,
    /// Requests by Eden on that day.
    pub used: u32,
    pub limit: Option<u32>,
    pub left: Option<u32>,
    /// When all of them are there again.
    full_at: Option<i64>,
    /// They come back one by one, not all at once.
    trickles: bool,
}

pub struct Usage {
    path: PathBuf,
    all: Mutex<Vec<Used>>,
}

fn date(now: i64) -> String {
    let full = clock::full(now);
    full.split(", ").nth(1).unwrap_or_default().to_owned()
}

impl Used {
    /// How many should be left by now, if they come back one by one.
    fn trickled(&self, now: i64) -> Option<u32> {
        let (limit, full_at) = (i64::from(self.limit?), self.full_at?);
        let missing = ((full_at - now).max(0) * limit + DAY - 1) / DAY;
        u32::try_from((limit - missing).max(0)).ok()
    }

    fn count(&mut self, new: &Use, now: i64) {
        if self.day != date(now) {
            (self.day, self.used) = (date(now), 0);
        }
        self.used += 1;
        if new.limit.is_some() && new.left.is_some() {
            (self.limit, self.left) = (new.limit, new.left);
            self.full_at = new.full_in.map(|wait| now + wait.as_secs() as i64);
            let guess = self.trickled(now).zip(self.left);
            self.trickles = guess.is_some_and(|(guess, left)| guess.abs_diff(left) <= 1);
        }
    }

    /// The same as it is by now.
    fn at(mut self, now: i64) -> Self {
        if self.day != date(now) {
            self.used = 0;
        }
        if self.full_at.is_some_and(|at| at <= now) {
            self.left = self.limit;
        } else if self.trickles {
            self.left = self.left.max(self.trickled(now));
        }
        self
    }
}

impl Usage {
    pub fn open(path: PathBuf) -> Self {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        Self {
            path,
            all: Mutex::new(serde_json::from_str(&text).unwrap_or_default()),
        }
    }

    pub fn count(&self, new: &Use) {
        let mut all = self.all.lock().unwrap();
        let known = all.iter().position(|u| u.name == new.provider);
        let at = known.unwrap_or_else(|| {
            all.push(Used {
                name: new.provider.clone(),
                ..Default::default()
            });
            all.len() - 1
        });
        all[at].count(new, clock::now());
        // It is only a number to look at, so losing it does no harm.
        if let Ok(text) = serde_json::to_string(&*all) {
            let _ = std::fs::write(&self.path, text);
        }
    }

    pub fn today(&self) -> Vec<Used> {
        let now = clock::now();
        let all = self.all.lock().unwrap().clone();
        all.into_iter().map(|used| used.at(now)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn knows_what_is_left_later() {
        let now = 1_798_650_000;
        let answer = |left, full_in| Use {
            provider: "Groq".into(),
            limit: Some(100),
            left: Some(left),
            full_in: Some(Duration::from_secs(full_in)),
        };
        // One comes back every 864 seconds.
        let mut used = Used::default();
        used.count(&answer(90, 8640), now);
        assert!(used.trickles);
        assert_eq!(used.clone().at(now + 10).left, Some(90));
        assert_eq!(used.clone().at(now + 4320).left, Some(95));
        assert_eq!(used.clone().at(now + 9000).left, Some(100));
        assert_eq!((used.used, used.clone().at(now + 2 * DAY).used), (1, 0));
        // All of them come back at once.
        used.count(&answer(5, 7200), now);
        assert!(!used.trickles);
        assert_eq!(used.clone().at(now + 7000).left, Some(5));
        assert_eq!(used.clone().at(now + 7200).left, Some(100));
        // A provider that says nothing is only counted.
        let mut quiet = Used::default();
        quiet.count(
            &Use {
                provider: "Gemini".into(),
                limit: None,
                left: None,
                full_in: None,
            },
            now,
        );
        assert_eq!((quiet.used, quiet.left), (1, None));
    }
}
