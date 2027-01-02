//! Turns a page into a PDF, with the browser that is part of Windows.

use anyhow::{bail, Context, Result};
use std::cell::RefCell;
use std::num::NonZeroIsize;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;
use std::time::Duration;
use tauri::AppHandle;
use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2Environment6, ICoreWebView2_7};
use webview2_com::PrintToPdfCompletedHandler;
use windows::core::w;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_POPUP,
};
use windows_core::{Interface, HSTRING};
use wry::raw_window_handle::{
    HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle,
};
use wry::{PageLoadEvent, WebContext, WebView, WebViewBuilder, WebViewExtWindows};

const TIME: Duration = Duration::from_secs(30);

/// A window that nobody sees.
struct Hidden(HWND);

impl Hidden {
    fn new() -> Result<Self> {
        // SAFETY: "STATIC" is a class that Windows itself has.
        let window = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                w!("Eden prints"),
                WS_POPUP,
                0,
                0,
                800,
                1100,
                None,
                None,
                None,
                None,
            )?
        };
        Ok(Self(window))
    }
}

impl Drop for Hidden {
    fn drop(&mut self) {
        // SAFETY: this is called once, on the thread that created it.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

impl HasWindowHandle for Hidden {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let window = NonZeroIsize::new(self.0 .0 as isize).ok_or(HandleError::Unavailable)?;
        let window = RawWindowHandle::Win32(Win32WindowHandle::new(window));
        // SAFETY: the window lives as long as `self`.
        Ok(unsafe { WindowHandle::borrow_raw(window) })
    }
}

thread_local! {
    /// The page that is being printed. The view goes before its window.
    static PAGE: RefCell<Option<(WebView, Hidden)>> = const { RefCell::new(None) };
}

/// Waits until the PDF is there. Not for the main thread.
pub fn to_pdf(app: &AppHandle, page: &str) -> Result<Vec<u8>> {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _turn = ONE_AT_A_TIME.lock();
    let file = std::env::temp_dir().join(format!("eden-{}.pdf", std::process::id()));
    let _ = std::fs::remove_file(&file);
    let (done, printed) = channel();
    let (page, to) = (page.to_owned(), file.clone());
    app.run_on_main_thread(move || {
        if let Err(error) = begin(page, to, done.clone()) {
            let _ = done.send(Err(error));
        }
    })?;
    let result = printed.recv_timeout(TIME);
    let _ = app.run_on_main_thread(|| drop(PAGE.take()));
    let bytes = result
        .context("printing took too long")
        .and_then(|result| result)
        .and_then(|()| Ok(std::fs::read(&file)?));
    let _ = std::fs::remove_file(&file);
    bytes
}

fn begin(page: String, file: PathBuf, done: Sender<Result<()>>) -> Result<()> {
    let window = Hidden::new()?;
    let mut context = WebContext::new(Some(crate::settings::data_dir()?.join("print")));
    let view = WebViewBuilder::new_with_web_context(&mut context)
        .with_html(page)
        .with_javascript_disabled()
        .with_incognito(true)
        .with_visible(false)
        .with_on_page_load_handler(move |event, _| {
            if matches!(event, PageLoadEvent::Finished) {
                let printing = PAGE.with_borrow(|page| match page {
                    Some((view, _)) => print(view, &file, done.clone()),
                    None => bail!("the page is gone"),
                });
                if let Err(error) = printing {
                    let _ = done.send(Err(error));
                }
            }
        })
        .build(&window)?;
    PAGE.set(Some((view, window)));
    Ok(())
}

fn print(view: &WebView, file: &Path, done: Sender<Result<()>>) -> Result<()> {
    let ready = PrintToPdfCompletedHandler::create(Box::new(move |error, printed| {
        let result = match error {
            Ok(()) if printed => Ok(()),
            Ok(()) => Err(anyhow::anyhow!("Windows did not print it")),
            Err(error) => Err(error.into()),
        };
        let _ = done.send(result);
        Ok(())
    }));
    // SAFETY: everything that is passed on outlives the call.
    unsafe {
        let settings = view
            .environment()
            .cast::<ICoreWebView2Environment6>()?
            .CreatePrintSettings()?;
        // A4, in inches.
        settings.SetPageWidth(8.27)?;
        settings.SetPageHeight(11.69)?;
        settings.SetShouldPrintBackgrounds(true)?;
        settings.SetShouldPrintHeaderAndFooter(false)?;
        view.webview().cast::<ICoreWebView2_7>()?.PrintToPdf(
            &HSTRING::from(file),
            &settings,
            &ready,
        )?;
    }
    Ok(())
}
