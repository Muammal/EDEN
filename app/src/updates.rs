//! Looks once a day whether there is a newer Eden on GitHub. It only tells the
//! user: nothing is downloaded or installed.

use crate::clock::{self, DAY};
use crate::{toast, window, Eden};
use eden_web::Web;
use serde::Serialize;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Manager};

const REPOSITORY: &str = "Muammal/EDEN";
const FIRST_LOOK: Duration = Duration::from_secs(120);
const NEXT_LOOK: Duration = Duration::from_secs(3600);

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct News {
    /// The newest version, or `None` if none has been published.
    version: Option<String>,
    /// It is newer than this Eden.
    newer: bool,
}

/// What was found last, and when.
#[derive(Default)]
pub struct Newest(Mutex<Option<(i64, News)>>);

pub fn look(app: &AppHandle) -> Result<News, String> {
    let version = Web::new(Vec::new()).newest_release(REPOSITORY)?;
    let news = News {
        newer: version
            .as_deref()
            .is_some_and(|v| is_newer(v, env!("CARGO_PKG_VERSION"))),
        version,
    };
    *app.state::<Newest>().0.lock().unwrap() = Some((clock::now(), news.clone()));
    Ok(news)
}

/// What is known without asking again.
pub fn known(app: &AppHandle) -> Option<News> {
    let known = app.state::<Newest>().0.lock().unwrap().clone();
    known.map(|(_, news)| news)
}

pub fn open_page() -> Result<(), String> {
    window::open_in_browser(&format!("https://github.com/{REPOSITORY}/releases/latest"))
}

/// Looks every day from now on, as long as the user wants it.
pub fn watch(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(FIRST_LOOK);
        loop {
            daily(&app);
            std::thread::sleep(NEXT_LOOK);
        }
    });
}

fn daily(app: &AppHandle) {
    let Some(eden) = app.try_state::<Eden>() else {
        return;
    };
    if !eden.choices.lock().unwrap().check_updates {
        return;
    }
    let last = app
        .state::<Newest>()
        .0
        .lock()
        .unwrap()
        .as_ref()
        .map(|(at, _)| *at);
    if last.is_some_and(|at| clock::now() - at < DAY) {
        return;
    }
    let Ok(news) = look(app) else { return };
    let Some(version) = news.version.filter(|_| news.newer) else {
        return;
    };
    // Every version is only worth one notification.
    if !eden.notebook.first_time("told about version", &version) {
        return;
    }
    let to = app.clone();
    let shown = toast::tell(
        &format!("Eden {version} is there"),
        "Click here to see what is new and to get it.",
        move || window::open(&to, "about"),
    );
    if let Err(error) = shown {
        crate::log(&format!("problem: no notification: {error}"));
    }
}

/// Compares "v1.10.0" with "1.9.2".
pub fn is_newer(version: &str, than: &str) -> bool {
    let numbers = |text: &str| -> Option<Vec<u32>> {
        let text = text.trim().trim_start_matches(['v', 'V']);
        // Trial versions, such as 2.0.0-beta, are not for everybody.
        text.split('.').map(|n| n.parse().ok()).collect()
    };
    match (numbers(version), numbers(than)) {
        (Some(mut a), Some(mut b)) => {
            let most = a.len().max(b.len());
            a.resize(most, 0);
            b.resize(most, 0);
            a > b
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions() {
        for newer in ["v1.0.1", "1.1", "v2", "1.10.0"] {
            assert!(is_newer(newer, "1.0.0"), "{newer}");
        }
        assert!(is_newer("1.10.0", "1.9.9"));
        for not in ["1.0.0", "v1.0", "0.9.9", "2.0.0-beta", "", "latest"] {
            assert!(!is_newer(not, "1.0.0"), "{not}");
        }
    }
}
