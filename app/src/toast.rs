//! Reminders as Windows notifications. They cost no memory, and Windows keeps
//! the ones that were missed.

use crate::startup::{set_text, APP_ID};
use anyhow::{ensure, Result};
use std::sync::Mutex;
use windows::core::{IInspectable, Interface, HSTRING};
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::UI::Notifications::{
    NotificationSetting, ToastActivatedEventArgs, ToastNotification, ToastNotificationManager,
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Click {
    Open,
    Snooze,
    Done,
}

/// A click only arrives while the notification object exists.
static SHOWN: Mutex<Vec<ToastNotification>> = Mutex::new(Vec::new());

/// Shows a reminder that stays on the screen until it is answered.
pub fn show(title: &str, detail: &str, clicked: impl Fn(Click) + Send + 'static) -> Result<()> {
    send(content(title, detail), clicked)
}

/// Shows something that goes away by itself.
pub fn tell(title: &str, detail: &str, clicked: impl Fn() + Send + 'static) -> Result<()> {
    send(short_content(title, detail), move |_| clicked())
}

fn send(content: String, clicked: impl Fn(Click) + Send + 'static) -> Result<()> {
    // Windows shows notifications only for apps whose name it knows.
    set_text(
        &format!(r"Software\Classes\AppUserModelId\{APP_ID}"),
        "DisplayName",
        "Eden",
    )?;
    let document = XmlDocument::new()?;
    document.LoadXml(&HSTRING::from(content))?;
    let toast = ToastNotification::CreateToastNotification(&document)?;
    toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(
        move |_, event| {
            let arguments = event
                .as_ref()
                .and_then(|e| e.cast::<ToastActivatedEventArgs>().ok())
                .and_then(|e| e.Arguments().ok())
                .unwrap_or_default();
            clicked(match arguments.to_string().as_str() {
                "snooze" => Click::Snooze,
                "done" => Click::Done,
                _ => Click::Open,
            });
            Ok(())
        },
    ))?;
    let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))?;
    // Before the first notification Windows may not know the answer yet.
    ensure!(
        notifier
            .Setting()
            .is_ok_and(|s| s == NotificationSetting::Enabled)
            || notifier.Setting().is_err(),
        "notifications from Eden are turned off"
    );
    notifier.Show(&toast)?;
    let mut shown = SHOWN.lock().unwrap();
    if shown.len() >= 20 {
        shown.remove(0);
    }
    shown.push(toast);
    Ok(())
}

fn content(title: &str, detail: &str) -> String {
    format!(
        r#"<toast scenario="reminder" launch="open"><visual><binding template="ToastGeneric"><text>{}</text><text>{}</text></binding></visual><audio silent="true"/><actions><action content="Again in 10 minutes" arguments="snooze"/><action content="Done" arguments="done"/></actions></toast>"#,
        escape(title),
        escape(detail)
    )
}

fn short_content(title: &str, detail: &str) -> String {
    format!(
        r#"<toast launch="open"><visual><binding template="ToastGeneric"><text>{}</text><text>{}</text></binding></visual><audio silent="true"/></toast>"#,
        escape(title),
        escape(detail)
    )
}

fn escape(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .map(|c| match c {
            '&' => "&amp;".into(),
            '<' => "&lt;".into(),
            '>' => "&gt;".into(),
            '"' => "&quot;".into(),
            c => c.to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_text_makes_a_valid_notification() {
        let document = XmlDocument::new().unwrap();
        let text = content("Buy <milk> & \"eggs\" \u{0}", "Reminder, 14:00");
        document.LoadXml(&HSTRING::from(text)).unwrap();
        let text = short_content("Good <morning>", "Ada & \"Bob\"");
        document.LoadXml(&HSTRING::from(text)).unwrap();
    }
}
