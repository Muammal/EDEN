//! The browser beside the chat. The user browses in it, and Eden can use it too.
//!
//! It is a view of its own, in a profile of its own, that knows nothing of Eden:
//! pages cannot call anything in Eden. Eden runs `page.js` in them.

use crate::conversation::Show;
use crate::screen::Hands;
use crate::window::{self, Line, LABEL};
use anyhow::{anyhow, bail, Context, Result};
use eden_hands::noca::{Action, Item, View};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, State};
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_4;
use webview2_com::{
    DownloadStartingEventHandler, HistoryChangedEventHandler, SourceChangedEventHandler,
};
use windows_core::Interface;
use wry::dpi::{PhysicalPosition, PhysicalSize};
use wry::{
    NewWindowResponse, PageLoadEvent, Rect, WebContext, WebView, WebViewBuilder,
    WebViewBuilderExtWindows, WebViewExtWindows,
};

const SCRIPT: &str = include_str!("page.js");
/// What wry passes on by itself, but with the protection from dangerous pages.
const ARGUMENTS: &str = "--disable-features=msWebOOUI,msPdfOOUI";
const WINDOW_TIME: Duration = Duration::from_secs(10);
const LOAD_TIME: Duration = Duration::from_secs(15);
const EMPTY_TIME: Duration = Duration::from_secs(4);
const SCRIPT_TIME: Duration = Duration::from_secs(8);
/// For how long the ring is to be seen before Eden does something.
const RING: Duration = Duration::from_millis(450);

/// What the browser shows, for the window.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Now {
    pub url: String,
    pub title: String,
    pub loading: bool,
    pub back: bool,
    pub forward: bool,
    /// Eden may use it without asking first.
    pub full: bool,
    /// Eden is using it at the moment.
    pub working: bool,
}

impl Now {
    /// Its title and its site, for the user.
    pub fn called(&self) -> String {
        let site = eden_web::site(&self.url);
        match self.title.is_empty() {
            true => site.to_owned(),
            false => format!("{} ({site})", crate::log::short(&self.title, 60)),
        }
    }
}

/// What Eden does with the browser.
pub trait Browse: Send + Sync {
    /// The page that is open, if one is.
    fn now(&self) -> Option<Now>;
    /// Opens an address and waits for the page.
    fn go(&self, url: &str) -> Result<Now>;
    fn back(&self) -> Result<()>;
    /// Runs `page.js` with these arguments.
    fn run(&self, arguments: &Value) -> Result<Value>;
    /// While Eden works, nothing is downloaded.
    fn working(&self, working: bool);
    fn set_full(&self, full: bool);
}

/// The open page, for `screen::Job`.
pub struct InPage<'a>(pub &'a dyn Browse);

#[derive(Deserialize)]
struct Thing {
    id: String,
    depth: usize,
    role: String,
    name: String,
    value: String,
    states: Vec<String>,
    actions: Vec<String>,
    protected: bool,
}

impl Hands for InPage<'_> {
    fn look(&self) -> Result<View> {
        // A page that is just forwarding to another one cannot be read, or is empty.
        let started = Instant::now();
        let (taken, mut answer) = loop {
            wait(self.0);
            let taken = Instant::now();
            let answer = self.0.run(&json!(["look"]));
            let there = answer
                .as_ref()
                .is_ok_and(|a| a["items"].as_array().is_some_and(|all| !all.is_empty()));
            if there || started.elapsed() > EMPTY_TIME {
                break (taken, answer?);
            }
            std::thread::sleep(Duration::from_millis(250));
        };
        let things: Vec<Thing> = serde_json::from_value(answer["items"].take())?;
        let items = things.into_iter().map(|t| Item {
            id: t.id,
            depth: t.depth,
            role: t.role,
            name: t.name,
            value: t.value,
            states: t.states,
            actions: t.actions,
            protected: t.protected,
        });
        Ok(View {
            state: String::new(),
            taken,
            items: items.collect(),
        })
    }

    fn act(&self, _: &View, item: &Item, action: &Action) -> Result<()> {
        let (action, text) = match action {
            Action::Press => ("press", ""),
            Action::Type(text) => ("type", text.as_str()),
            Action::Enter(text) => ("enter", text.as_str()),
            Action::Scroll("up") => ("scroll_up", ""),
            Action::Scroll(_) => ("scroll_down", ""),
        };
        self.0.run(&json!(["point", item.id]))?;
        std::thread::sleep(RING);
        self.0.run(&json!(["act", item.id, action, text]))?;
        // A page that it leads to begins to load a moment later.
        std::thread::sleep(Duration::from_millis(250));
        wait(self.0);
        Ok(())
    }

    fn back(&self) -> Result<()> {
        self.0.back()?;
        wait(self.0);
        Ok(())
    }

    fn text(&self) -> Result<String> {
        wait(self.0);
        let answer = self.0.run(&json!(["read"]))?;
        Ok(answer["text"].as_str().unwrap_or_default().to_owned())
    }

    fn title(&self) -> Option<String> {
        self.0.now().map(|now| now.called())
    }
}

/// Until the page is there, or for a while: some never finish.
fn wait(browser: &dyn Browse) {
    let started = Instant::now();
    while started.elapsed() < LOAD_TIME && browser.now().is_some_and(|now| now.loading) {
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// What the user types into the address box: an address, or words to search for.
pub fn address(typed: &str) -> String {
    let typed = typed.trim();
    if is_web(typed) {
        return typed.to_owned();
    }
    let host = typed.split(['/', '?', '#']).next().unwrap_or_default();
    let (name, port) = host.split_once(':').unwrap_or((host, ""));
    let local = name == "localhost" || name.parse::<std::net::Ipv4Addr>().is_ok();
    let ending = name.rsplit_once('.').map_or("", |(_, ending)| ending);
    let is_address = !typed.contains(char::is_whitespace)
        && port.chars().all(|c| c.is_ascii_digit())
        && !name.starts_with('.')
        && (local || (ending.len() > 1 && ending.chars().all(char::is_alphabetic)));
    if is_address {
        return format!("http{}://{typed}", if local { "" } else { "s" });
    }
    let words = tauri::Url::parse_with_params("https://duckduckgo.com/", [("q", typed)]);
    words.map_or_else(|_| "https://duckduckgo.com/".into(), Into::into)
}

/// Nothing else may open, such as files or other programs.
pub fn is_web(url: &str) -> bool {
    let scheme = url.split_once("://").map(|(scheme, _)| scheme);
    scheme.is_some_and(|s| s.eq_ignore_ascii_case("https") || s.eq_ignore_ascii_case("http"))
}

thread_local! {
    /// Lives on the main thread, like every view.
    static VIEW: RefCell<Option<WebView>> = const { RefCell::new(None) };
    static BUILDING: Cell<bool> = const { Cell::new(false) };
}

/// The real browser.
#[derive(Clone)]
pub struct Browser {
    app: AppHandle,
    now: Arc<Mutex<Now>>,
    working: Arc<AtomicBool>,
    /// Where it belongs in the window, and whether it can be seen there.
    place: Arc<Mutex<Option<(Rect, bool)>>>,
}

impl Browser {
    pub fn new(app: &AppHandle) -> Self {
        Self {
            app: app.clone(),
            now: Arc::default(),
            working: Arc::default(),
            place: Arc::default(),
        }
    }

    fn change(&self, change: impl FnOnce(&mut Now)) {
        let now = {
            let mut now = self.now.lock().unwrap();
            let before = now.clone();
            change(&mut now);
            if *now == before {
                return;
            }
            now.clone()
        };
        self.app.state::<Line>().send(Show::Browser { now });
    }

    /// Asks the view itself. Only on the main thread.
    fn refresh(&self) {
        let seen = VIEW.with_borrow(|view| {
            let view = view.as_ref()?;
            let url = view.url().ok()?;
            Some((url, view.can_go_back().ok()?, view.can_go_forward().ok()?))
        });
        if let Some((url, back, forward)) = seen {
            self.change(|now| (now.url, now.back, now.forward) = (url, back, forward));
        }
    }

    /// Does something with the view, if there is one. Waits for nothing.
    fn with(&self, what: impl FnOnce(&WebView) -> wry::Result<()> + Send + 'static) {
        let _ = self.app.run_on_main_thread(move || {
            VIEW.with_borrow(|view| {
                if let Some(Err(error)) = view.as_ref().map(what) {
                    crate::log(&format!("problem: the browser: {error}"));
                }
            });
        });
    }

    /// Begins to open an address. The window has to be there.
    fn open(&self, url: &str) -> Result<()> {
        if !is_web(url) {
            bail!("only web addresses can be opened");
        }
        let (url, browser) = (url.to_owned(), self.clone());
        self.change(|now| (now.url, now.loading) = (url.clone(), true));
        self.app.run_on_main_thread(move || {
            let there = VIEW.with_borrow(|view| view.as_ref().map(|view| view.load_url(&url)));
            let result = match there {
                Some(result) => result.map_err(Into::into),
                // Building waits, and does other work of the main thread meanwhile.
                None if BUILDING.replace(true) => Ok(()),
                None => {
                    let result = browser.build(&url);
                    BUILDING.set(false);
                    result
                }
            };
            if let Err(error) = result {
                crate::log(&format!("problem: the browser: {error:#}"));
                browser.change(|now| now.loading = false);
            }
        })?;
        Ok(())
    }

    fn build(&self, url: &str) -> Result<()> {
        let window = self.app.get_webview_window(LABEL);
        let window = window.context("Eden's window is not open")?;
        let (bounds, visible) = self.place.lock().unwrap().unwrap_or((
            Rect {
                position: PhysicalPosition::new(0, 0).into(),
                size: PhysicalSize::new(900, 700).into(),
            },
            false,
        ));
        let mut context = WebContext::new(Some(crate::settings::data_dir()?.join("browser")));
        let (loads, names) = (self.clone(), self.clone());
        let view = WebViewBuilder::new_with_web_context(&mut context)
            .with_url(url)
            .with_bounds(bounds)
            .with_visible(visible)
            .with_focused(false)
            .with_autoplay(false)
            .with_general_autofill_enabled(false)
            .with_additional_browser_args(ARGUMENTS)
            .with_navigation_handler(|url| is_web(&url) || url.starts_with("about:"))
            .with_new_window_req_handler(|url, _| {
                if is_web(&url) {
                    VIEW.with_borrow(|view| view.as_ref().map(|view| view.load_url(&url)));
                }
                NewWindowResponse::Deny
            })
            .with_on_page_load_handler(move |event, _| {
                let loading = matches!(event, PageLoadEvent::Started);
                loads.change(|now| now.loading = loading);
                loads.refresh();
            })
            .with_document_title_changed_handler(move |title| {
                names.change(|now| now.title = crate::log::short(&title, 200));
            })
            .build_as_child(&window)?;
        self.follow(&view)?;
        // It may have been closed or sent elsewhere while it was being built.
        let wanted = self.now.lock().unwrap().url.clone();
        if wanted.is_empty() {
            return Ok(());
        }
        if wanted != url {
            view.load_url(&wanted)?;
        }
        VIEW.set(Some(view));
        self.put();
        self.refresh();
        Ok(())
    }

    /// What wry does not pass on.
    fn follow(&self, view: &WebView) -> Result<()> {
        let (address, history) = (self.clone(), self.clone());
        let working = self.working.clone();
        let mut token = 0;
        // SAFETY: the handlers own everything they use and run on this thread.
        unsafe {
            let view = view.webview();
            let moved = SourceChangedEventHandler::create(Box::new(move |_, _| {
                address.refresh();
                Ok(())
            }));
            view.add_SourceChanged(&moved, &mut token)?;
            let went = HistoryChangedEventHandler::create(Box::new(move |_, _| {
                history.refresh();
                Ok(())
            }));
            view.add_HistoryChanged(&went, &mut token)?;
            // What the user downloads is up to the user and shown by the view.
            let download =
                DownloadStartingEventHandler::create(Box::new(move |_, event| match event {
                    Some(event) if working.load(Ordering::Relaxed) => event.SetCancel(true),
                    _ => Ok(()),
                }));
            let view = view.cast::<ICoreWebView2_4>()?;
            view.add_DownloadStarting(&download, &mut token)?;
        }
        Ok(())
    }

    /// Puts the view where it belongs.
    fn put(&self) {
        let Some((bounds, visible)) = *self.place.lock().unwrap() else {
            return;
        };
        self.with(move |view| {
            view.set_bounds(bounds)?;
            view.set_visible(visible)
        });
    }

    /// The page and everything it was doing ends. Sign-ins stay.
    pub fn close(&self) {
        *self.place.lock().unwrap() = None;
        self.change(|now| *now = Now::default());
        let _ = self.app.run_on_main_thread(|| drop(VIEW.take()));
    }
}

impl Browse for Browser {
    fn now(&self) -> Option<Now> {
        let now = self.now.lock().unwrap().clone();
        (!now.url.is_empty()).then_some(now)
    }

    fn go(&self, url: &str) -> Result<Now> {
        let started = Instant::now();
        window::open(&self.app, "chat");
        while self.app.get_webview_window(LABEL).is_none() {
            if started.elapsed() > WINDOW_TIME {
                bail!("Eden's window did not open");
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        self.open(url)?;
        wait(self);
        self.now().context("the browser was closed")
    }

    fn back(&self) -> Result<()> {
        if !self.now().is_some_and(|now| now.back) {
            bail!("there is no page before this one");
        }
        self.change(|now| now.loading = true);
        self.with(WebView::go_back);
        Ok(())
    }

    fn run(&self, arguments: &Value) -> Result<Value> {
        let arguments = arguments.as_array().context("no arguments")?;
        let arguments: Vec<_> = arguments.iter().map(Value::to_string).collect();
        let script = format!("({SCRIPT})({})", arguments.join(","));
        let (done, answer) = channel();
        self.app.run_on_main_thread(move || {
            let sent = VIEW.with_borrow(|view| {
                let view = view.as_ref().ok_or(anyhow!("no page is open"))?;
                let done = done.clone();
                view.evaluate_script_with_callback(&script, move |text| {
                    let _ = done.send(Ok(text));
                })?;
                anyhow::Ok(())
            });
            if let Err(error) = sent {
                let _ = done.send(Err(error));
            }
        })?;
        let text = answer
            .recv_timeout(SCRIPT_TIME)
            .context("the page does not answer. It may be showing a message")??;
        let answer: Value = serde_json::from_str(&text)?;
        match answer["error"].as_str() {
            Some(error) => bail!("{error}"),
            None if answer.is_null() => bail!("the page cannot be read"),
            None => Ok(answer),
        }
    }

    fn working(&self, working: bool) {
        self.working.store(working, Ordering::Relaxed);
        self.change(|now| now.working = working);
    }

    fn set_full(&self, full: bool) {
        self.change(|now| now.full = full);
    }
}

#[tauri::command(async)]
pub fn browse(browser: State<Browser>, typed: String) -> Result<(), String> {
    if typed.trim().is_empty() {
        return Ok(());
    }
    browser.open(&address(&typed)).map_err(|e| format!("{e:#}"))
}

/// Where the window has room for it, in pixels of the screen.
#[tauri::command(async)]
pub fn place_browser(
    browser: State<Browser>,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    visible: bool,
) {
    let bounds = Rect {
        position: PhysicalPosition::new(x, y).into(),
        size: PhysicalSize::new(width, height).into(),
    };
    *browser.place.lock().unwrap() = Some((bounds, visible));
    browser.put();
}

/// `what` is "back", "forward", "reload", "close" or "clear".
#[tauri::command(async)]
pub fn browser_do(browser: State<Browser>, what: String) {
    match what.as_str() {
        "back" => browser.with(WebView::go_back),
        "forward" => browser.with(WebView::go_forward),
        "reload" => browser.with(WebView::reload),
        "close" => browser.close(),
        "clear" => browser.with(|view| {
            view.clear_all_browsing_data()?;
            view.reload()
        }),
        _ => {}
    }
}

/// Only the user can give Eden full access.
#[tauri::command(async)]
pub fn browser_access(browser: State<Browser>, full: bool) {
    browser.set_full(full);
}

/// What is open, for a window that has just connected.
#[tauri::command(async)]
pub fn browser_now(browser: State<Browser>) -> Option<Now> {
    browser.now()
}

/// A browser for tests, which shows whatever address it is sent to.
#[cfg(test)]
#[derive(Default)]
pub struct Pretend {
    pub now: Mutex<Now>,
}

#[cfg(test)]
impl Browse for Pretend {
    fn now(&self) -> Option<Now> {
        let now = self.now.lock().unwrap().clone();
        (!now.url.is_empty()).then_some(now)
    }
    fn go(&self, url: &str) -> Result<Now> {
        let mut now = self.now.lock().unwrap();
        now.url = url.to_owned();
        now.title = "A page".into();
        Ok(now.clone())
    }
    fn back(&self) -> Result<()> {
        Ok(())
    }
    fn run(&self, _: &Value) -> Result<Value> {
        Ok(json!({ "title": "A page", "selected": "two", "text": "one two three" }))
    }
    fn working(&self, working: bool) {
        self.now.lock().unwrap().working = working;
    }
    fn set_full(&self, full: bool) {
        self.now.lock().unwrap().full = full;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_told_from_words() {
        for (typed, url) in [
            ("nasa.gov", "https://nasa.gov"),
            (" https://a.example/b?c=d e ", "https://a.example/b?c=d e"),
            ("a.example/x y", "https://duckduckgo.com/?q=a.example%2Fx+y"),
            ("localhost:8080/a", "http://localhost:8080/a"),
            ("192.168.1.1", "http://192.168.1.1"),
            (
                "what is a cell?",
                "https://duckduckgo.com/?q=what+is+a+cell%3F",
            ),
            ("cells", "https://duckduckgo.com/?q=cells"),
            ("3.5", "https://duckduckgo.com/?q=3.5"),
            (
                "javascript:alert(1)",
                "https://duckduckgo.com/?q=javascript%3Aalert%281%29",
            ),
        ] {
            assert_eq!(address(typed), url, "{typed}");
        }
        assert!(is_web("HTTPS://a.example") && !is_web("file:///C:/x") && !is_web("ms-word:x"));
    }
}
