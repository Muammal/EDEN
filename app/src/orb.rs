//! The voice orb: a small gold disc above the taskbar while Eden listens,
//! thinks or speaks. It is drawn by hand, so talking to Eden never has to load
//! the chat window. Clicks go through it.

use crate::tray::Look;
use eden_listen::Level;
use std::f32::consts::TAU;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use windows::core::{w, Result};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, AC_SRC_ALPHA,
    AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC,
    HGDIOBJ,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, PeekMessageW, RegisterClassW,
    ShowWindow, SystemParametersInfoW, UpdateLayeredWindow, MSG, PM_REMOVE, SPI_GETWORKAREA,
    SW_SHOWNOACTIVATE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, ULW_ALPHA, WNDCLASSW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

const FRAME: Duration = Duration::from_millis(33);
const FADE: f32 = 0.18;

#[derive(Clone)]
pub struct Orb(Sender<Option<Look>>);

impl Orb {
    pub fn start() -> (Self, impl FnOnce(Level)) {
        let (tx, rx) = channel();
        let run = move |level: Level| {
            std::thread::spawn(move || run(rx, level));
        };
        (Self(tx), run)
    }

    /// Shows the orb while a voice conversation is going on.
    pub fn show(&self, look: Look, voice: bool) {
        let busy = matches!(look, Look::Listening | Look::Thinking | Look::Speaking);
        let _ = self.0.send((voice && busy).then_some(look));
    }
}

fn run(rx: Receiver<Option<Look>>, level: Level) {
    while let Ok(look) = rx.recv() {
        let Some(look) = look else { continue };
        if let Err(error) = appear(&rx, look, &level) {
            crate::log(&format!("problem: the orb was not shown: {error}"));
        }
    }
}

/// Animates until Eden is idle again. The window exists only during this call.
fn appear(rx: &Receiver<Option<Look>>, mut look: Look, level: &Level) -> Result<()> {
    let mut window = Window::new()?;
    let start = Instant::now();
    let mut opacity: f32 = 0.0;
    let mut loudness = 0.0;
    let mut leaving = false;
    loop {
        match rx.recv_timeout(FRAME) {
            Ok(Some(next)) => (look, leaving) = (next, false),
            Ok(None) => leaving = true,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        }
        let step = FRAME.as_secs_f32() / FADE;
        opacity = (opacity + if leaving { -step } else { step }).clamp(0.0, 1.0);
        if leaving && opacity == 0.0 {
            return Ok(());
        }
        loudness += (level.get() - loudness) * 0.35;
        let time = start.elapsed().as_secs_f32();
        window.draw(|x, y| paint(look, x, y, time, loudness), opacity)?;
    }
}

/// The colour at a point, with the centre at 0 and the edge of the window at 1.
/// Red, green, blue and opacity.
fn paint(look: Look, x: f32, y: f32, time: f32, loudness: f32) -> [f32; 4] {
    const LIGHT: [f32; 3] = [255.0, 226.0, 140.0];
    const GOLD: [f32; 3] = [222.0, 170.0, 56.0];
    const DEEP: [f32; 3] = [138.0, 90.0, 12.0];
    let r = (x * x + y * y).sqrt();
    let turn = y.atan2(x) / TAU;
    let (disc, glow, shine) = match look {
        // The disc grows with the user's voice.
        Look::Listening => (0.40 + 0.20 * loudness, 0.35 + 0.5 * loudness, 0.0),
        // A highlight runs around the edge.
        Look::Thinking => {
            let behind = (time * 0.9 - turn).rem_euclid(1.0);
            (0.44, 0.25, (1.0 - behind * 2.2).max(0.0))
        }
        // An uneven pulse, like speech.
        _ => {
            let beat = (time * 7.1).sin() * 0.5 + (time * 11.3).sin() * 0.3;
            (0.47 + 0.05 * beat, 0.45 + 0.2 * beat, 0.0)
        }
    };
    let mix = |a: [f32; 3], b: [f32; 3], t: f32| -> [f32; 3] {
        std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t.clamp(0.0, 1.0))
    };
    let edge = 0.03;
    let inside = ((disc - r) / edge).clamp(0.0, 1.0);
    // Lit from the upper left.
    let lit = 0.5 - (x + y * 1.3) / disc * 0.45;
    let mut colour = if lit > 0.5 {
        mix(GOLD, LIGHT, (lit - 0.5) * 1.6)
    } else {
        mix(DEEP, GOLD, 0.35 + lit * 1.3)
    };
    let rim = (1.0 - ((r - disc + 0.07) / 0.06).abs()).clamp(0.0, 1.0);
    colour = mix(colour, [255.0, 250.0, 232.0], rim * shine);
    let halo = ((1.0 - r) / (1.0 - disc)).clamp(0.0, 1.0).powi(3) * glow;
    let colour = mix(GOLD, colour, inside);
    [
        colour[0],
        colour[1],
        colour[2],
        inside + (1.0 - inside) * halo,
    ]
}

struct Window {
    window: HWND,
    dc: HDC,
    bitmap: HBITMAP,
    before: HGDIOBJ,
    pixels: *mut u32,
    size: i32,
    at: POINT,
}

impl Window {
    fn new() -> Result<Self> {
        // SAFETY: plain window and bitmap creation; everything is released in `drop`.
        unsafe {
            let instance = GetModuleHandleW(None)?;
            let class = w!("EdenOrb");
            // Fails harmlessly from the second time on, when the class exists.
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(on_message),
                hInstance: instance.into(),
                lpszClassName: class,
                ..Default::default()
            });
            let size = 104 * GetDpiForSystem() as i32 / 96;
            let mut area = RECT::default();
            SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                Some((&raw mut area).cast()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )?;
            let at = POINT {
                x: (area.left + area.right - size) / 2,
                y: area.bottom - size - size / 12,
            };
            let window = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TOPMOST
                    | WS_EX_TRANSPARENT
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOOLWINDOW,
                class,
                w!("Eden"),
                WS_POPUP,
                at.x,
                at.y,
                size,
                size,
                None,
                None,
                Some(instance.into()),
                None,
            )?;
            let dc = CreateCompatibleDC(None);
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: size,
                    biHeight: -size,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut pixels = std::ptr::null_mut();
            let bitmap =
                match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut pixels, None, 0) {
                    Ok(bitmap) => bitmap,
                    Err(error) => {
                        let _ = DeleteDC(dc);
                        let _ = DestroyWindow(window);
                        return Err(error);
                    }
                };
            let before = SelectObject(dc, bitmap.into());
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            Ok(Self {
                window,
                dc,
                bitmap,
                before,
                pixels: pixels.cast(),
                size,
                at,
            })
        }
    }

    fn draw(&mut self, paint: impl Fn(f32, f32) -> [f32; 4], opacity: f32) -> Result<()> {
        let n = self.size as usize;
        // SAFETY: the bitmap holds exactly n * n 32-bit pixels and lives as long as `self`.
        let pixels = unsafe { std::slice::from_raw_parts_mut(self.pixels, n * n) };
        let scale = |i: usize| (i as f32 + 0.5) / n as f32 * 2.0 - 1.0;
        for (i, pixel) in pixels.iter_mut().enumerate() {
            let [r, g, b, a] = paint(scale(i % n), scale(i / n));
            // Windows wants colours that are already multiplied by the opacity.
            let part = |c: f32| (c * a).clamp(0.0, 255.0) as u32;
            *pixel = (part(255.0) << 24) | (part(r) << 16) | (part(g) << 8) | part(b);
        }
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            SourceConstantAlpha: (opacity * 255.0) as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
            ..Default::default()
        };
        let size = SIZE {
            cx: self.size,
            cy: self.size,
        };
        // SAFETY: all handles belong to `self`, and the message loop runs on the
        // thread that created the window.
        unsafe {
            UpdateLayeredWindow(
                self.window,
                None,
                Some(&self.at),
                Some(&size),
                Some(self.dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )?;
            let mut message = MSG::default();
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&message);
            }
        }
        Ok(())
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: releases what `new` created, in reverse order.
        unsafe {
            SelectObject(self.dc, self.before);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
            let _ = DestroyWindow(self.window);
        }
    }
}

extern "system" fn on_message(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: passes the arguments on unchanged.
    unsafe { DefWindowProcW(window, message, w, l) }
}
