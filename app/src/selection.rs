//! Help with text that the user has selected in another app: it is read when they
//! press a hotkey, and replaced when they click on "Put back".

use crate::conversation::{Input, Selected};
use eden_hands::selected;
use eden_hands::windows_open::Window;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Mutex;

/// With more than this, a request does not fit into what a free plan allows in a
/// minute.
const LONGEST: usize = 8000;

/// Where the selected text is.
static FROM: Mutex<Option<Window>> = Mutex::new(None);
static BUSY: AtomicBool = AtomicBool::new(false);

pub fn read(conversation: &Sender<Input>) {
    // Holding the keys down must not start this again.
    if BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    let to = conversation.clone();
    std::thread::spawn(move || {
        let _ = to.send(match selected::copy() {
            Ok((_, text)) if text.trim().is_empty() => Input::NothingSelected(
                "I can't see any selected text. Select some, and press the keys again.".into(),
            ),
            Ok((_, text)) if text.chars().count() > LONGEST => Input::NothingSelected(format!(
                "That is too much text for me at once. Select less than {LONGEST} characters."
            )),
            Ok((window, text)) => {
                let app = window.spoken();
                *FROM.lock().unwrap() = Some(window);
                Input::Selected(Some(Selected { app, text }))
            }
            Err(error) => {
                Input::NothingSelected(format!("I can't read the selected text: {error}."))
            }
        });
        BUSY.store(false, Ordering::SeqCst);
    });
}

/// Replaces the selected text, and returns the name of the app.
pub fn put_back(text: &str) -> Result<String, String> {
    let from = FROM.lock().unwrap().clone();
    let window = from.ok_or("Eden no longer knows where the text was")?;
    selected::replace(&window, text).map_err(|e| e.to_string())?;
    Ok(window.spoken())
}
