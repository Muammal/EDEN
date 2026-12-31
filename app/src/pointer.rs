//! Shows where something is: the sun leaves its place at the top of the screen,
//! flies to a control and draws a golden line around it. It never clicks.

use crate::canvas::Canvas;
use crate::island::{animations, ease, home, GOLD, NIGHT};
use crate::sun::Sun;
use crate::tray::Look;
use anyhow::{anyhow, Result};
use eden_hands::front;
use eden_hands::spot::{self, Rect, Spot};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{POINT, RECT, SIZE};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

const FRAME: Duration = Duration::from_millis(15);
/// Looking for a control takes at most about this long.
const SEARCH: Duration = Duration::from_secs(12);
const FLIGHT: f32 = 0.7;
const STAY: f32 = 6.0;
/// The control may move, for example when the user scrolls.
const FOLLOW: Duration = Duration::from_millis(250);

// Sizes at 100 % scaling.
const DISC: f32 = 26.0;
const SUN: f32 = 32.0;
const GAP: f32 = 6.0;
const LINE: f32 = 3.0;
const EDGE: f32 = 1.5;
const ROUND: f32 = 10.0;

static LAST: AtomicU32 = AtomicU32::new(0);
/// The pointer that is on the screen, or 0.
static SHOWN: AtomicU32 = AtomicU32::new(0);

/// There is only ever one moving sun, so the island hides meanwhile.
pub fn busy() -> bool {
    SHOWN.load(Ordering::SeqCst) != 0
}

pub fn hide() {
    SHOWN.store(0, Ordering::SeqCst);
}

/// Points at the control in the window in front that fits one of the names, and
/// returns that name.
pub fn show(names: &[String]) -> Result<Option<String>> {
    let (tell, told) = channel();
    // An older pointer would seem to be the answer.
    hide();
    let wanted = names.to_vec();
    // The control can only be followed on the thread that has found it.
    std::thread::spawn(move || {
        let found = front::window().and_then(|window| spot::find(&window, &wanted));
        let spot = match found {
            Ok(Some(spot)) => spot,
            other => return drop(tell.send(other.map(|_| None))),
        };
        let _ = tell.send(Ok(Some(spot.name)));
        let id = LAST.fetch_add(1, Ordering::SeqCst) + 1;
        SHOWN.store(id, Ordering::SeqCst);
        if let Err(error) = point(&spot, id) {
            crate::log(&format!("problem: the sun could not point: {error}"));
        }
        let _ = SHOWN.compare_exchange(id, 0, Ordering::SeqCst, Ordering::SeqCst);
    });
    let found = told
        .recv_timeout(SEARCH)
        .map_err(|_| anyhow!("the window does not answer"))??;
    Ok(found.map(|i| names[i].clone()))
}

fn point(spot: &Spot, id: u32) -> windows::core::Result<()> {
    let Some(mut place) = spot.now() else {
        return Ok(());
    };
    let screen = Screen::around(&place);
    let scale = screen.scale;
    let lively = animations();
    // SAFETY: only asks.
    let front = unsafe { GetForegroundWindow() };

    let side = (2.0 * DISC * scale).ceil() as i32 + 2;
    let size = SIZE { cx: side, cy: side };
    let start = home();
    let mut goal = screen.beside(&place);
    let corner = |(x, y): (f32, f32)| POINT {
        x: (x - side as f32 / 2.0).round() as i32,
        y: (y - side as f32 / 2.0).round() as i32,
    };
    let mut canvas = Canvas::new(w!("EdenPointer"), corner(start), size)?;
    let mut frame: Option<Canvas> = None;
    let mut sun = Sun::still(Look::Speaking);
    let since = Instant::now();
    let (mut before, mut looked) = (0.0, Instant::now());
    let flight = if lively { FLIGHT } else { 0.0 };
    loop {
        let now = since.elapsed().as_secs_f32();
        // SAFETY: only asks.
        let (elsewhere, clicked) = unsafe {
            (
                GetForegroundWindow() != front,
                GetAsyncKeyState(i32::from(VK_LBUTTON.0)) < 0,
            )
        };
        let over = now > flight + STAY;
        if over || elsewhere || clicked || SHOWN.load(Ordering::SeqCst) != id {
            return Ok(());
        }
        if looked.elapsed() > FOLLOW {
            looked = Instant::now();
            let Some(new) = spot.now() else { return Ok(()) };
            if new != place {
                place = new;
                goal = screen.beside(&place);
                frame = None;
            }
        }
        let way = if now < flight {
            ease(now / flight)
        } else {
            1.0
        };
        let at = |from: f32, to: f32| from + (to - from) * way;
        if lively {
            sun.turn(Look::Speaking, now, 0.0, now - before);
        }
        before = now;
        canvas.draw(
            corner((at(start.0, goal.0), at(start.1, goal.1))),
            |x, y| {
                let middle = side as f32 / 2.0;
                disc(
                    &sun,
                    (x - middle) / scale,
                    (y - middle) / scale,
                    1.0 / scale,
                )
            },
        )?;
        if now >= flight && frame.is_none() {
            frame = Some(draw_frame(&place, scale)?);
        }
        std::thread::sleep(FRAME);
    }
}

/// The sun on its dark disc, like the island when it is alone.
fn disc(sun: &Sun, x: f32, y: f32, pixel: f32) -> [f32; 4] {
    let inside = ((DISC - x.hypot(y)) / pixel + 0.5).clamp(0.0, 1.0);
    if inside == 0.0 {
        return [0.0; 4];
    }
    let unit = 208.0 / SUN;
    let gold = sun.at(x * unit, y * unit, pixel * unit);
    let [r, g, b] = std::array::from_fn(|i| NIGHT[i] + (GOLD[i] - NIGHT[i]) * gold);
    [r, g, b, inside]
}

fn draw_frame(place: &Rect, scale: f32) -> windows::core::Result<Canvas> {
    let margin = ((GAP + LINE + EDGE) * scale).ceil();
    let size = SIZE {
        cx: place.right - place.left + 2 * margin as i32,
        cy: place.bottom - place.top + 2 * margin as i32,
    };
    let at = POINT {
        x: place.left - margin as i32,
        y: place.top - margin as i32,
    };
    let mut canvas = Canvas::new(w!("EdenFrame"), at, size)?;
    let half = (size.cx as f32 / 2.0 / scale, size.cy as f32 / 2.0 / scale);
    canvas.draw(at, |x, y| {
        outline(x / scale - half.0, y / scale - half.1, half, 1.0 / scale)
    })?;
    Ok(canvas)
}

/// A golden line with rounded corners between two thin dark ones, so that it
/// stands out on any background. The middle is at 0.
fn outline(x: f32, y: f32, half: (f32, f32), pixel: f32) -> [f32; 4] {
    let round = (ROUND + GAP).min(half.0).min(half.1);
    let (dx, dy) = (x.abs() - (half.0 - round), y.abs() - (half.1 - round));
    // How far this is from the outer edge, towards the middle.
    let depth = round - dx.max(0.0).hypot(dy.max(0.0)) - dx.max(dy).min(0.0);
    let cover = |inside: f32| (inside / pixel + 0.5).clamp(0.0, 1.0);
    let band = |from: f32, to: f32| cover(depth - from) * cover(to - depth);
    let gold = band(EDGE, EDGE + LINE);
    let [r, g, b] = std::array::from_fn(|i| NIGHT[i] + (GOLD[i] - NIGHT[i]) * gold);
    [r, g, b, band(0.0, 2.0 * EDGE + LINE)]
}

struct Screen {
    area: RECT,
    scale: f32,
}

impl Screen {
    fn around(place: &Rect) -> Self {
        let middle = POINT {
            x: (place.left + place.right) / 2,
            y: (place.top + place.bottom) / 2,
        };
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let (mut dpi, mut same) = (96, 96);
        // SAFETY: everything that is written to outlives the calls.
        unsafe {
            let monitor = MonitorFromPoint(middle, MONITOR_DEFAULTTONEAREST);
            let _ = GetMonitorInfoW(monitor, &mut info);
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
        }
        Self {
            area: info.rcWork,
            scale: dpi as f32 / 96.0,
        }
    }

    /// Where the middle of the sun goes: below the control or, without room
    /// there, above it, and never over it unless it fills the screen.
    fn beside(&self, place: &Rect) -> (f32, f32) {
        let away = (GAP + LINE + 2.0 * EDGE + 4.0 + DISC) * self.scale;
        let reach = DISC * self.scale;
        let (left, right) = (
            self.area.left as f32 + reach,
            self.area.right as f32 - reach,
        );
        let x = ((place.left + place.right) as f32 / 2.0).clamp(left, right.max(left));
        let below = place.bottom as f32 + away;
        let above = place.top as f32 - away;
        let y = if below + reach <= self.area.bottom as f32 {
            below
        } else if above - reach >= self.area.top as f32 {
            above
        } else {
            (place.top + place.bottom) as f32 / 2.0
        };
        (x, y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sun_stays_on_the_screen_and_off_the_control() {
        let screen = Screen {
            area: RECT {
                left: 0,
                top: 0,
                right: 1000,
                bottom: 800,
            },
            scale: 1.0,
        };
        let at = |left, top, right, bottom| {
            screen.beside(&Rect {
                left,
                top,
                right,
                bottom,
            })
        };
        let (x, y) = at(400, 100, 500, 130);
        assert!(x == 450.0 && y - DISC > 130.0, "below");
        assert!(at(400, 760, 500, 790).1 + DISC < 760.0, "above");
        assert_eq!(at(980, 0, 1000, 20).0, 1000.0 - DISC, "at the edge");
        assert_eq!(at(0, 0, 1000, 800).1, 400.0, "everywhere");
    }

    #[test]
    fn the_line_is_gold_between_dark_and_empty_inside() {
        let half = (60.0, 30.0);
        let at = |x: f32| outline(x, 0.0, half, 0.1);
        assert_eq!(at(0.0)[3], 0.0, "the control stays free");
        assert_eq!(at(60.0 - 0.7), [NIGHT[0], NIGHT[1], NIGHT[2], 1.0]);
        assert_eq!(at(60.0 - 3.0), [GOLD[0], GOLD[1], GOLD[2], 1.0]);
        assert_eq!(outline(59.8, 29.8, half, 0.1)[3], 0.0, "round corners");
    }
}
