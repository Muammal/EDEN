//! The island: a dark capsule at the top of the screen while Eden listens,
//! thinks, asks or speaks in a voice conversation. The sun in it shows which.
//! It is drawn by hand, so talking to Eden never has to load the chat window.
//! When Eden finds something on the web, it opens to show that. A click on a
//! result opens it, and a click beside them closes the island again. Otherwise
//! clicks go through it.

use crate::canvas::Canvas;
use crate::found::Found;
use crate::pointer;
use crate::sheet::{mix, rounded, Sheet};
use crate::sun::Sun;
use crate::tray::Look;
use eden_listen::Level;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use windows::core::{w, Result, BOOL};
use windows::Win32::Foundation::{POINT, RECT, SIZE};
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId, SystemParametersInfoW,
    SPI_GETCLIENTAREAANIMATION, SPI_GETWORKAREA, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};

const FRAME: Duration = Duration::from_millis(33);
/// While the capsule changes its shape.
const FAST: Duration = Duration::from_millis(15);
const MORPH: f32 = 0.46;

// Sizes at 100 % scaling.
const WIDTH: f32 = 260.0;
pub const HEIGHT: f32 = 52.0;
const TOP: f32 = 12.0;
const SUN: f32 = 32.0;
/// From the middle of the sun to the edge of the open island.
const SUN_LEFT: f32 = 32.0;
const CORNER: f32 = 28.0;
/// What was found can be looked at for at least this long, even if the
/// conversation is over sooner, and a little longer than the mouse is on it.
const STAY: f32 = 10.0;
const LINGER: f32 = 2.0;
const BARS: [f32; 9] = [0.4, 0.75, 1.0, 0.55, 0.9, 0.65, 1.0, 0.45, 0.7];

pub const NIGHT: [f32; 3] = [18.0, 17.0, 10.0];
pub const GOLD: [f32; 3] = [249.0, 193.0, 6.0];

#[derive(Clone)]
pub struct Island(Sender<Signal>);

enum Signal {
    /// `None` when there is nothing to show any more.
    Look(Option<Look>),
    /// The flag is false if only a picture was added.
    Found(Option<Found>, bool),
}

impl Island {
    /// `open` gets the address of a result that was clicked.
    pub fn start(open: impl Fn(&str) + Send + 'static) -> (Self, impl FnOnce(Level)) {
        let (tx, rx) = channel();
        let run = move |level: Level| {
            std::thread::spawn(move || run(rx, level, &open));
        };
        (Self(tx), run)
    }

    /// Shows the island while a voice conversation is going on.
    pub fn show(&self, look: Look, voice: bool) {
        let busy = matches!(
            look,
            Look::Listening | Look::Thinking | Look::Asking | Look::Speaking
        );
        let _ = self.0.send(Signal::Look((voice && busy).then_some(look)));
    }

    /// Opens the island for this, or closes it.
    pub fn found(&self, found: Option<Found>, fresh: bool) {
        let _ = self.0.send(Signal::Found(found, fresh));
    }
}

fn run(rx: Receiver<Signal>, level: Level, open: &dyn Fn(&str)) {
    while let Ok(signal) = rx.recv() {
        let Signal::Look(Some(look)) = signal else {
            continue;
        };
        if let Err(error) = appear(&rx, look, &level, open) {
            crate::log(&format!("problem: the island was not shown: {error}"));
        }
    }
}

/// How far a movement has come, by the identity's curve (.2, .9, .25, 1.06).
pub fn ease(t: f32) -> f32 {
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
pub fn animations() -> bool {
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

/// What was found, for as long as the island is open.
struct Open {
    found: Found,
    sheet: Sheet,
    /// It stays at least until then.
    until: f32,
    /// The user has seen enough of it, or there is something new.
    over: bool,
}

/// Animates until Eden is idle again. The window exists only during this call.
fn appear(
    rx: &Receiver<Signal>,
    mut look: Look,
    level: &Level,
    visit: &dyn Fn(&str),
) -> Result<()> {
    let mut place = Layout::new(None);
    let mut window = Canvas::new(w!("EdenIsland"), place.at, place.size)?;
    let lively = animations();
    let start = Instant::now();
    let mut sun = Sun::still(Look::Waiting);
    // It comes down from the edge of the screen, widens for the voice, and
    // opens for what was found.
    let still = |to: f32| Morph {
        from: to,
        to,
        since: -MORPH,
    };
    let (mut down, mut wide, mut open) = (still(0.0), still(0.0), still(0.0));
    let mut shown: Option<Open> = None;
    let mut loudness = 0.0;
    let mut leaving = false;
    let mut before = 0.0;
    loop {
        let now = start.elapsed().as_secs_f32();
        let moving = down.moving(now) || wide.moving(now) || open.moving(now);
        let signal = rx.recv_timeout(if moving { FAST } else { FRAME });
        let now = start.elapsed().as_secs_f32();
        let mut all = moving || signal.is_ok();
        match signal {
            Ok(Signal::Look(Some(next))) => (look, leaving) = (next, false),
            Ok(Signal::Look(None)) => leaving = true,
            Ok(Signal::Found(Some(found), true)) => {
                let sheet = Sheet::new(&found, place.scale)?;
                place = Layout::new(Some(&sheet));
                // The old window goes once the new one has been drawn.
                let old = std::mem::replace(
                    &mut window,
                    Canvas::new(w!("EdenIsland"), place.at, place.size)?,
                );
                window.take_clicks();
                shown = Some(Open {
                    found,
                    sheet,
                    until: now + STAY,
                    over: false,
                });
                let picture = Picture {
                    sun: &sun,
                    down: down.at(now),
                    wide: wide.at(now),
                    open: open.at(now),
                    sheet: shown.as_ref().map(|o| &o.sheet),
                    time: if lively { now } else { 0.0 },
                    loudness,
                };
                picture.draw(&mut window, &place, true)?;
                drop(old);
            }
            Ok(Signal::Found(Some(found), false)) => {
                if let Some(o) = &mut shown {
                    o.sheet = Sheet::new(&found, place.scale)?;
                    o.found = found;
                }
            }
            Ok(Signal::Found(None, _)) => {
                if let Some(o) = &mut shown {
                    o.over = true;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        }
        let hidden = at_home() || pointer::busy();
        if let Some(o) = &mut shown {
            let at = |(x, y): (i32, i32)| place.inside(&o.sheet, x, y);
            if let Some((x, y)) = window.clicked().map(at) {
                o.over = true;
                if let Some(card) = o.sheet.hit(x, y).and_then(|i| o.found.cards.get(i)) {
                    visit(&card.url);
                }
            } else if mouse(&place).map(at).is_some_and(|(x, y)| {
                (0.0..o.sheet.wide).contains(&x) && (0.0..o.sheet.high).contains(&y)
            }) {
                o.until = o.until.max(now + LINGER);
            }
            let stays = !o.over && (!leaving || (now < o.until && !hidden));
            open.aim(if stays { 1.0 } else { 0.0 }, now);
        }
        // First it closes, and then it goes.
        let closed = open.to == 0.0 && !open.moving(now);
        down.aim(
            if hidden || (leaving && closed) {
                0.0
            } else {
                1.0
            },
            now,
        );
        wide.aim(if look == Look::Listening { 1.0 } else { 0.0 }, now);
        if !lively {
            for m in [&mut down, &mut wide, &mut open] {
                m.since = -MORPH;
            }
        }
        if leaving && closed && !down.moving(now) {
            return Ok(());
        }
        if closed && shown.take().is_some() {
            place = Layout::new(None);
            window = Canvas::new(w!("EdenIsland"), place.at, place.size)?;
            all = true;
        }
        let step = now - before;
        before = now;
        loudness += (level.get() - loudness) * (1.0 - (-step / 0.08).exp());
        // Nothing goes on any more while the user is still reading.
        let look = if leaving { Look::Waiting } else { look };
        if lively {
            sun.turn(look, now, loudness, step);
        } else {
            sun = Sun::still(look);
        }
        let picture = Picture {
            sun: &sun,
            down: down.at(now),
            wide: wide.at(now),
            open: open.at(now),
            sheet: shown.as_ref().map(|o| &o.sheet),
            time: if lively { now } else { 0.0 },
            loudness,
        };
        picture.draw(&mut window, &place, all)?;
    }
}

/// Where the mouse is, in pixels from the corner of the window.
fn mouse(place: &Layout) -> Option<(i32, i32)> {
    let mut at = POINT::default();
    // SAFETY: only asks; the place is written into `at`.
    unsafe { GetCursorPos(&mut at) }.ok()?;
    Some((at.x - place.at.x, at.y - place.at.y))
}

/// One frame of the island, with its centre line at x = 0.
struct Picture<'a> {
    sun: &'a Sun,
    /// 0 is above the edge of the screen, 1 is in place.
    down: f32,
    /// 0 has only the sun, 1 also the wave of the voice.
    wide: f32,
    /// 0 is a capsule, 1 has all of the sheet.
    open: f32,
    sheet: Option<&'a Sheet>,
    time: f32,
    loudness: f32,
}

impl Picture<'_> {
    /// Paints everything, or only the row with the sun if the rest is as before.
    fn draw(&self, window: &mut Canvas, place: &Layout, all: bool) -> Result<()> {
        let (pixel, middle) = (1.0 / place.scale, place.size.cx as f32 / 2.0);
        let high = match all {
            true => place.size.cy as f32,
            false => (TOP + HEIGHT + 1.0) * place.scale,
        };
        window.draw_rows(place.at, high as usize, |x, y| {
            self.at((x - middle) * pixel, y * pixel, pixel)
        })
    }

    /// Red, green, blue and opacity of a pixel that is `pixel` wide.
    fn at(&self, x: f32, y: f32, pixel: f32) -> [f32; 4] {
        let cover = |inside: f32| (inside / pixel + 0.5).clamp(0.0, 1.0);
        let grown = |from: f32, to: f32| from + (to - from) * self.open;
        let (all_wide, all_high) = self.sheet.map_or((WIDTH, HEIGHT), |s| (s.wide, s.high));
        let (across, high) = (
            grown(100.0 + 135.0 * self.wide, all_wide),
            grown(HEIGHT, all_high),
        );
        let top = -high + (TOP + high) * self.down;
        let radius = grown(HEIGHT / 2.0, CORNER).min(high / 2.0);
        let from_middle = (y - top - high / 2.0).abs();
        let shape = cover(rounded(x.abs(), from_middle, across, high, radius));
        if shape == 0.0 {
            return [0.0; 4];
        }
        // The sun stays in the row at the top.
        let y = y - top;
        let left = grown(-85.5 * self.wide, SUN_LEFT - all_wide / 2.0);
        let mut colour = NIGHT;
        if let Some(sheet) = self.sheet {
            // The words beside the sun make room for the wave.
            let row = if y < HEIGHT { 1.0 - self.wide } else { 1.0 };
            let clear = ((self.open - 0.4) / 0.6).clamp(0.0, 1.0) * row.clamp(0.0, 1.0);
            // They also move with it.
            let across = match y < HEIGHT {
                true => x - left + SUN_LEFT,
                false => x + all_wide / 2.0,
            };
            if clear > 0.0 {
                colour = mix(NIGHT, sheet.at(across, y), clear);
            }
        }
        let y = y - HEIGHT / 2.0;
        let mut gold = 0.0;
        if y.abs() < HEIGHT / 2.0 {
            let unit = 208.0 / SUN;
            if (x - left).abs() < SUN {
                gold = self.sun.at((x - left) * unit, y * unit, pixel * unit);
            }
            let bar = (x - left - 94.0) / 10.0;
            if self.wide > 0.0 && (0.0..BARS.len() as f32).contains(&bar) {
                let i = bar as usize;
                let beat = 0.75 + 0.25 * (self.time * 9.0 + i as f32 * 1.7).sin();
                let tall = SUN / 2.0 * BARS[i] * (0.2 + 0.8 * self.loudness * beat);
                let across = x - left - (96.5 + 10.0 * i as f32);
                let along = (y.abs() - (tall - 2.5).max(0.0)).max(0.0);
                gold = gold.max(cover(2.5 - across.hypot(along)) * self.wide.min(1.0));
            }
        }
        let [r, g, b] = mix(colour, GOLD, gold);
        [r, g, b, shape]
    }
}

/// The size of the window and its place, and how large everything is drawn.
struct Layout {
    at: POINT,
    size: SIZE,
    scale: f32,
}

impl Layout {
    fn new(sheet: Option<&Sheet>) -> Self {
        // SAFETY: only asks; the area is written into `area`.
        let (scale, area) = unsafe {
            let mut area = RECT::default();
            let _ = SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                Some((&raw mut area).cast()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            );
            (GetDpiForSystem() as f32 / 96.0, area)
        };
        // The curve goes a little too far before it settles.
        let (wide, high) = sheet.map_or((WIDTH, HEIGHT + 6.0), |s| (s.wide + 20.0, s.high + 16.0));
        let size = SIZE {
            cx: (wide * scale) as i32,
            cy: ((TOP + high) * scale) as i32,
        };
        let at = POINT {
            x: (area.left + area.right - size.cx) / 2,
            y: area.top,
        };
        Self { at, size, scale }
    }

    /// Where a pixel of the window is on the sheet.
    fn inside(&self, sheet: &Sheet, x: i32, y: i32) -> (f32, f32) {
        (
            (x as f32 - self.size.cx as f32 / 2.0) / self.scale + sheet.wide / 2.0,
            y as f32 / self.scale - TOP,
        )
    }
}

/// The middle of the sun when it is alone in the island.
pub fn home() -> (f32, f32) {
    let Layout { at, size, scale } = Layout::new(None);
    (
        at.x as f32 + size.cx as f32 / 2.0,
        at.y as f32 + (TOP + HEIGHT / 2.0) * scale,
    )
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
            open: 0.0,
            sheet: None,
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
    fn example(pictures: bool) -> Found {
        let source = |title: &str, url: &str| eden_web::Source {
            title: title.into(),
            url: url.into(),
            text: String::new(),
            ..Default::default()
        };
        let mut found = Found::results(
            if pictures {
                "eiffel Tower at night"
            } else {
                "best city bikes 2027"
            },
            &[
                source(
                    "The 7 best city bikes we have ridden this year, tested",
                    "https://www.bikes.example/best",
                ),
                source("أفضل دراجات المدينة لعام 2027", "https://arabic.example/a"),
                source("Город и велосипед", "https://velo.example/a"),
            ],
        );
        found.pictures = pictures;
        // A picture of our own, so that this needs no internet.
        let file = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/icons/icon.png")).unwrap();
        let jpeg = std::sync::Arc::new(eden_hands::picture::shrink(&file, 640).unwrap());
        for card in found.cards.iter_mut().take(if pictures { 3 } else { 1 }) {
            card.picture = Some(jpeg.clone());
        }
        found
    }

    #[test]
    fn it_opens_from_the_capsule_into_the_sheet() {
        let sheet = Sheet::new(&example(false), 1.0).unwrap();
        let sun = Sun::still(Look::Waiting);
        let at = |open: f32, x: f32, y: f32| {
            let picture = Picture {
                sun: &sun,
                down: 1.0,
                wide: 0.0,
                open,
                sheet: Some(&sheet),
                time: 0.0,
                loudness: 0.0,
            };
            picture.at(x, y, 1.0)
        };
        let gold = [GOLD[0], GOLD[1], GOLD[2], 1.0];
        let middle = TOP + HEIGHT / 2.0;
        // Closed, it is the same capsule as ever.
        assert_eq!(at(0.0, 0.0, middle), gold);
        assert_eq!(at(0.0, 60.0, middle)[3], 0.0);
        assert_eq!(at(0.0, 0.0, TOP + HEIGHT + 2.0)[3], 0.0);
        // Open, the sun has moved to the left, and there is only one.
        let left = SUN_LEFT - sheet.wide / 2.0;
        assert_eq!(at(1.0, left, middle), gold);
        assert_ne!(at(1.0, 0.0, middle), gold);
        assert_eq!(at(1.0, 0.0, TOP + sheet.high - 4.0)[3], 1.0);
        assert_eq!(at(1.0, 0.0, TOP + sheet.high + 2.0)[3], 0.0);
    }

    /// Paints both kinds and the way there without a window, as bitmap files in
    /// the folder `EDEN_PAINT`.
    #[test]
    #[ignore]
    fn paint() {
        let folder = std::env::var("EDEN_PAINT").expect("set EDEN_PAINT");
        for (name, pictures, open, wide) in [
            ("results", false, 1.0, 0.0),
            ("half", false, 0.5, 0.0),
            ("listening", false, 1.0, 1.0),
            ("pictures", true, 1.0, 0.0),
        ] {
            let scale = 1.5;
            let sheet = Sheet::new(&example(pictures), scale).unwrap();
            let sun = Sun::still(Look::Speaking);
            let picture = Picture {
                sun: &sun,
                down: 1.0,
                wide,
                open,
                sheet: Some(&sheet),
                time: 0.0,
                loudness: 0.7,
            };
            let (w, h) = (
                ((sheet.wide + 20.0) * scale) as u32,
                ((sheet.high + 28.0) * scale) as u32,
            );
            let mut file = b"BM".to_vec();
            for n in [
                54 + w * h * 4,
                0,
                54,
                40,
                w,
                h.wrapping_neg(),
                1 | 32 << 16,
                0,
                0,
                0,
                0,
                0,
                0,
            ] {
                file.extend(n.to_le_bytes());
            }
            let started = Instant::now();
            for i in 0..w * h {
                let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
                let [r, g, b, a] = picture.at((x - w as f32 / 2.0) / scale, y / scale, 1.0 / scale);
                let [r, g, b] = mix([120.0, 140.0, 160.0], [r, g, b], a).map(|c| c as u8);
                file.extend([b, g, r, 255]);
            }
            println!("{name}: {w} x {h}, {:?}", started.elapsed());
            std::fs::write(format!("{folder}/{name}.bmp"), file).unwrap();
        }
    }

    /// Opens the real island for a moment: `EDEN_SECONDS=8 cargo test island::tests::on_the_screen`.
    #[test]
    #[ignore]
    fn on_the_screen() {
        let (island, start) = Island::start(|url| println!("clicked {url}"));
        start(Level::default());
        let wait = |ms| std::thread::sleep(Duration::from_millis(ms));
        island.show(Look::Thinking, true);
        wait(900);
        let mut found = example(false);
        let picture = found.cards[0].picture.take().unwrap();
        island.found(Some(found.clone()), true);
        wait(900);
        found.add(&found.cards[1].url.clone(), &picture);
        island.found(Some(found), false);
        island.show(Look::Speaking, true);
        let seconds = std::env::var("EDEN_SECONDS").ok();
        wait(seconds.and_then(|s| s.parse().ok()).unwrap_or(4) * 1000);
        island.show(Look::Waiting, true);
        wait(1000);
        // It is still there for reading, and goes when something new begins.
        island.found(None, true);
        wait(1500);
    }
}
