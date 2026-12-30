//! The island: a dark capsule at the top of the screen while Eden listens,
//! thinks, asks or speaks in a voice conversation. The sun in it shows which.
//! It is drawn by hand, so talking to Eden never has to load the chat window.
//! Clicks go through it.

use crate::sun::Sun;
use crate::tray::Look;
use eden_listen::Level;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use windows::core::{w, Result, BOOL};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, AC_SRC_ALPHA,
    AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC,
    HGDIOBJ,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetForegroundWindow,
    GetWindowThreadProcessId, PeekMessageW, RegisterClassW, ShowWindow, SystemParametersInfoW,
    UpdateLayeredWindow, MSG, PM_REMOVE, SPI_GETCLIENTAREAANIMATION, SPI_GETWORKAREA,
    SW_SHOWNOACTIVATE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, ULW_ALPHA, WNDCLASSW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

const FRAME: Duration = Duration::from_millis(33);
/// While the capsule changes its shape.
const FAST: Duration = Duration::from_millis(15);
const MORPH: f32 = 0.46;

// Sizes at 100 % scaling.
const WIDTH: f32 = 260.0;
const HEIGHT: f32 = 52.0;
const TOP: f32 = 12.0;
const SUN: f32 = 32.0;
const BARS: [f32; 9] = [0.4, 0.75, 1.0, 0.55, 0.9, 0.65, 1.0, 0.45, 0.7];

const NIGHT: [f32; 3] = [18.0, 17.0, 10.0];
const GOLD: [f32; 3] = [249.0, 193.0, 6.0];

#[derive(Clone)]
pub struct Island(Sender<Option<Look>>);

impl Island {
    pub fn start() -> (Self, impl FnOnce(Level)) {
        let (tx, rx) = channel();
        let run = move |level: Level| {
            std::thread::spawn(move || run(rx, level));
        };
        (Self(tx), run)
    }

    /// Shows the island while a voice conversation is going on.
    pub fn show(&self, look: Look, voice: bool) {
        let busy = matches!(
            look,
            Look::Listening | Look::Thinking | Look::Asking | Look::Speaking
        );
        let _ = self.0.send((voice && busy).then_some(look));
    }
}

fn run(rx: Receiver<Option<Look>>, level: Level) {
    while let Ok(look) = rx.recv() {
        let Some(look) = look else { continue };
        if let Err(error) = appear(&rx, look, &level) {
            crate::log(&format!("problem: the island was not shown: {error}"));
        }
    }
}

/// How far a movement has come, by the identity's curve (.2, .9, .25, 1.06).
fn ease(t: f32) -> f32 {
    if t >= 1.0 {
        return 1.0;
    }
    let curve = |a: f32, b: f32, s: f32| {
        let r = 1.0 - s;
        3.0 * r * r * s * a + 3.0 * r * s * s * b + s * s * s
    };
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..12 {
        let s = (low + high) / 2.0;
        if curve(0.2, 0.25, s) < t {
            low = s;
        } else {
            high = s;
        }
    }
    curve(0.9, 1.06, low)
}

/// A number on its way to another one.
struct Morph {
    from: f32,
    to: f32,
    since: f32,
}

impl Morph {
    fn at(&self, now: f32) -> f32 {
        self.from + (self.to - self.from) * ease((now - self.since) / MORPH)
    }

    fn aim(&mut self, to: f32, now: f32) {
        if to != self.to {
            *self = Self {
                from: self.at(now),
                to,
                since: now,
            };
        }
    }

    fn moving(&self, now: f32) -> bool {
        self.from != self.to && now - self.since < MORPH
    }
}

/// Is the user looking at Eden's own window? It has a sun of its own, and there
/// is only ever one.
fn at_home() -> bool {
    let mut process = 0;
    // SAFETY: only asks; a missing window gives process 0.
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut process)) };
    process == std::process::id()
}

/// Has the user left animations on in Windows?
fn animations() -> bool {
    let mut on = BOOL(1);
    // SAFETY: the setting is written into `on`.
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut on).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    on.as_bool()
}

/// Animates until Eden is idle again. The window exists only during this call.
fn appear(rx: &Receiver<Option<Look>>, mut look: Look, level: &Level) -> Result<()> {
    let mut window = Window::new()?;
    let lively = animations();
    let start = Instant::now();
    let mut sun = Sun::still(Look::Waiting);
    // It comes down from the edge of the screen, and widens for the voice.
    let still = |to: f32| Morph {
        from: to,
        to,
        since: -MORPH,
    };
    let (mut down, mut wide) = (still(0.0), still(0.0));
    let mut loudness = 0.0;
    let mut leaving = false;
    let mut before = 0.0;
    loop {
        let now = start.elapsed().as_secs_f32();
        let moving = down.moving(now) || wide.moving(now);
        match rx.recv_timeout(if moving { FAST } else { FRAME }) {
            Ok(Some(next)) => (look, leaving) = (next, false),
            Ok(None) => leaving = true,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        }
        let now = start.elapsed().as_secs_f32();
        let away = leaving || at_home();
        down.aim(if away { 0.0 } else { 1.0 }, now);
        wide.aim(if look == Look::Listening { 1.0 } else { 0.0 }, now);
        if !lively {
            (down.since, wide.since) = (-MORPH, -MORPH);
        }
        if leaving && !down.moving(now) {
            return Ok(());
        }
        let step = now - before;
        before = now;
        loudness += (level.get() - loudness) * (1.0 - (-step / 0.08).exp());
        if lively {
            sun.turn(look, now, loudness, step);
        } else {
            sun = Sun::still(look);
        }
        let time = if lively { now } else { 0.0 };
        window.draw(&Picture {
            sun: &sun,
            down: down.at(now),
            wide: wide.at(now),
            time,
            loudness,
        })?;
    }
}

/// One frame of the capsule, with its centre line at x = 0.
struct Picture<'a> {
    sun: &'a Sun,
    /// 0 is above the edge of the screen, 1 is in place.
    down: f32,
    /// 0 has only the sun, 1 also the wave of the voice.
    wide: f32,
    time: f32,
    loudness: f32,
}

impl Picture<'_> {
    /// Red, green, blue and opacity of a pixel that is `pixel` wide.
    fn at(&self, x: f32, y: f32, pixel: f32) -> [f32; 4] {
        let cover = |inside: f32| (inside / pixel + 0.5).clamp(0.0, 1.0);
        let half = HEIGHT / 2.0;
        let y = y - (-half + (TOP + HEIGHT) * self.down);
        let reach = 50.0 + 67.5 * self.wide - half;
        let capsule = cover(half - (x - x.clamp(-reach, reach)).hypot(y));
        if capsule == 0.0 {
            return [0.0; 4];
        }
        let unit = 208.0 / SUN;
        let left = -85.5 * self.wide;
        let mut gold = self.sun.at((x - left) * unit, y * unit, pixel * unit);
        let bar = (x - 8.5) / 10.0;
        if self.wide > 0.0 && (0.0..BARS.len() as f32).contains(&bar) {
            let i = bar as usize;
            let beat = 0.75 + 0.25 * (self.time * 9.0 + i as f32 * 1.7).sin();
            let tall = SUN / 2.0 * BARS[i] * (0.2 + 0.8 * self.loudness * beat);
            let across = x - (11.0 + 10.0 * i as f32);
            let along = (y.abs() - (tall - 2.5).max(0.0)).max(0.0);
            gold = gold.max(cover(2.5 - across.hypot(along)) * self.wide.min(1.0));
        }
        let [r, g, b] = std::array::from_fn(|i| NIGHT[i] + (GOLD[i] - NIGHT[i]) * gold);
        [r, g, b, capsule]
    }
}

struct Window {
    window: HWND,
    dc: HDC,
    bitmap: HBITMAP,
    before: HGDIOBJ,
    pixels: *mut u32,
    size: SIZE,
    scale: f32,
    at: POINT,
}

impl Window {
    fn new() -> Result<Self> {
        // SAFETY: plain window and bitmap creation; everything is released in `drop`.
        unsafe {
            let instance = GetModuleHandleW(None)?;
            let class = w!("EdenIsland");
            // Fails harmlessly from the second time on, when the class exists.
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(on_message),
                hInstance: instance.into(),
                lpszClassName: class,
                ..Default::default()
            });
            let scale = GetDpiForSystem() as f32 / 96.0;
            let size = SIZE {
                cx: (WIDTH * scale) as i32,
                // The curve goes a little too far before it settles.
                cy: ((TOP + HEIGHT + 6.0) * scale) as i32,
            };
            let mut area = RECT::default();
            SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                Some((&raw mut area).cast()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )?;
            let at = POINT {
                x: (area.left + area.right - size.cx) / 2,
                y: area.top,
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
                size.cx,
                size.cy,
                None,
                None,
                Some(instance.into()),
                None,
            )?;
            let dc = CreateCompatibleDC(None);
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: size.cx,
                    biHeight: -size.cy,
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
                scale,
                at,
            })
        }
    }

    fn draw(&mut self, picture: &Picture) -> Result<()> {
        let (wide, high) = (self.size.cx as usize, self.size.cy as usize);
        // SAFETY: the bitmap holds exactly this many 32-bit pixels and lives as
        // long as `self`.
        let pixels = unsafe { std::slice::from_raw_parts_mut(self.pixels, wide * high) };
        let pixel = 1.0 / self.scale;
        for (i, out) in pixels.iter_mut().enumerate() {
            let x = ((i % wide) as f32 + 0.5 - wide as f32 / 2.0) * pixel;
            let y = ((i / wide) as f32 + 0.5) * pixel;
            let [r, g, b, a] = picture.at(x, y, pixel);
            // Windows wants colours that are already multiplied by the opacity.
            let part = |c: f32| (c * a).clamp(0.0, 255.0) as u32;
            *out = (part(255.0) << 24) | (part(r) << 16) | (part(g) << 8) | part(b);
        }
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
            ..Default::default()
        };
        // SAFETY: all handles belong to `self`, and the message loop runs on the
        // thread that created the window.
        unsafe {
            UpdateLayeredWindow(
                self.window,
                None,
                Some(&self.at),
                Some(&self.size),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curve_starts_and_ends_where_it_should() {
        assert!(ease(0.0).abs() < 0.01);
        assert_eq!(ease(1.0), 1.0);
        // Most of the way is done early, and it goes a little too far.
        assert!(ease(0.3) > 0.7);
        assert!((0..100).any(|i| ease(i as f32 / 100.0) > 1.0));
        assert!((0..100).all(|i| ease(i as f32 / 100.0) < 1.04));
    }

    #[test]
    fn a_morph_turns_round_without_a_jump() {
        let mut morph = Morph {
            from: 0.0,
            to: 1.0,
            since: 0.0,
        };
        let half_way = morph.at(0.1);
        morph.aim(0.0, 0.1);
        assert!((morph.at(0.1) - half_way).abs() < 0.01);
        assert_eq!(morph.at(0.1 + MORPH), 0.0);
    }

    #[test]
    fn only_night_and_gold_are_painted() {
        let sun = Sun::still(Look::Listening);
        let picture = Picture {
            sun: &sun,
            down: 1.0,
            wide: 1.0,
            time: 0.0,
            loudness: 1.0,
        };
        let middle = TOP + HEIGHT / 2.0;
        let gold = [GOLD[0], GOLD[1], GOLD[2], 1.0];
        let night = [NIGHT[0], NIGHT[1], NIGHT[2], 1.0];
        assert_eq!(picture.at(-85.5, middle, 0.5), gold, "the sun");
        assert_eq!(picture.at(31.0, middle, 0.5), gold, "a bar");
        assert_eq!(picture.at(0.0, middle, 0.5), night, "between them");
        assert_eq!(picture.at(125.0, middle, 0.5)[3], 0.0, "outside");
        assert_eq!(picture.at(0.0, TOP - 2.0, 0.5)[3], 0.0, "above");
    }
}
