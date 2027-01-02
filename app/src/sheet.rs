//! What the open island shows under the sun: results with their pictures, or
//! only pictures. It is painted once and then copied into every frame.

use crate::canvas::Bitmap;
use crate::found::{Card, Found};
use crate::island::{GOLD, HEIGHT, NIGHT};
use std::sync::Once;
use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::{COLORREF, RECT, SIZE};
use windows::Win32::Graphics::Gdi::{
    AddFontMemResourceEx, CreateFontW, DeleteObject, DrawTextW, GetGlyphIndicesW, SelectObject,
    SetBkMode, SetTextColor, ANTIALIASED_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET,
    DRAW_TEXT_FORMAT, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_RTLREADING,
    DT_SINGLELINE, DT_VCENTER, GGI_MARK_NONEXISTING_GLYPHS, HDC, OUT_DEFAULT_PRECIS, TRANSPARENT,
};

const LIGHT: [f32; 3] = [255.0, 255.0, 255.0];
const YELLOW: [f32; 3] = [255.0, 224.0, 74.0];
const CHARCOAL: [f32; 3] = [47.0, 43.0, 28.0];

// Sizes at 100 % scaling.
const WIDE: f32 = 460.0;
const EDGE: f32 = 16.0;
const TEXT: f32 = 16.0;
/// Where the words beside the sun begin.
const BESIDE_SUN: f32 = 58.0;
const THUMB: f32 = 48.0;
const GAP: f32 = 12.0;
/// Between pictures.
const SEAM: f32 = 8.0;
const CORNER: f32 = 12.0;

/// Left, top, width and height.
type Place = [f32; 4];

pub struct Sheet {
    pub wide: f32,
    pub high: f32,
    scale: f32,
    columns: usize,
    pixels: Vec<u32>,
    places: Vec<Place>,
}

impl Sheet {
    pub fn new(found: &Found, scale: f32) -> Result<Self> {
        let places = match found.pictures {
            true => side_by_side(found.cards.len()),
            false => rows(found.cards.len()),
        };
        let end = places.iter().map(|p| p[1] + p[3]).fold(HEIGHT, f32::max);
        let high = end + EDGE;
        let size = SIZE {
            cx: (WIDE * scale).round() as i32,
            cy: (high * scale).round() as i32,
        };
        let mut brush = Brush {
            bitmap: Bitmap::new(size)?,
            size,
            scale,
        };
        brush.bitmap.pixels().fill(packed(NIGHT));
        let title = [BESIDE_SUN, 0.0, WIDE - BESIDE_SUN - EDGE - 4.0, HEIGHT];
        brush.write(
            &capital(&found.about),
            title,
            LIGHT,
            true,
            side(&found.about),
        );
        for (card, place) in found.cards.iter().zip(&places) {
            match found.pictures {
                true => brush.picture(card, *place),
                false => brush.result(card, *place),
            }
        }
        Ok(Self {
            wide: WIDE,
            high,
            scale,
            columns: size.cx as usize,
            pixels: brush.bitmap.pixels().to_vec(),
            places,
        })
    }

    /// The colour at a point, counted from the corner at the top left.
    pub fn at(&self, x: f32, y: f32) -> [f32; 3] {
        let (column, row) = (x * self.scale, y * self.scale);
        if column < 0.0 || row < 0.0 || column >= self.columns as f32 {
            return NIGHT;
        }
        let i = row as usize * self.columns + column as usize;
        self.pixels.get(i).map_or(NIGHT, |p| unpacked(*p))
    }

    /// Which result or picture is at this point.
    pub fn hit(&self, x: f32, y: f32) -> Option<usize> {
        self.places.iter().position(|[left, top, wide, high]| {
            (0.0..*wide).contains(&(x - left)) && (0.0..*high).contains(&(y - top))
        })
    }
}

fn rows(count: usize) -> Vec<Place> {
    (0..count)
        .map(|i| {
            let top = HEIGHT + 4.0 + i as f32 * (THUMB + GAP);
            [EDGE, top, WIDE - 2.0 * EDGE, THUMB]
        })
        .collect()
}

/// One picture fills the width, and the first of three is the largest.
fn side_by_side(count: usize) -> Vec<Place> {
    let (top, all) = (HEIGHT + 4.0, WIDE - 2.0 * EDGE);
    match count {
        0 => vec![],
        1 => vec![[EDGE, top, all, 240.0]],
        2 => {
            let half = (all - SEAM) / 2.0;
            vec![
                [EDGE, top, half, 190.0],
                [EDGE + half + SEAM, top, half, 190.0],
            ]
        }
        _ => {
            let (large, small) = (276.0, all - SEAM - 276.0);
            let (left, half) = (EDGE + large + SEAM, (208.0 - SEAM) / 2.0);
            vec![
                [EDGE, top, large, 208.0],
                [left, top, small, half],
                [left, top + half + SEAM, small, half],
            ]
        }
    }
}

struct Brush {
    bitmap: Bitmap,
    size: SIZE,
    scale: f32,
}

impl Brush {
    fn result(&mut self, card: &Card, [left, top, wide, high]: Place) {
        let site = eden_web::site(&card.url);
        let thumb = [left, top, THUMB, THUMB];
        if card.picture.is_none() {
            self.fill(thumb, |_, _| CHARCOAL);
            let letter = site.chars().find(|c| c.is_alphanumeric());
            let letter = capital(&letter.map(String::from).unwrap_or_default());
            self.write(&letter, thumb, GOLD, true, DT_CENTER);
        }
        self.picture(card, thumb);
        let (text, half) = (left + THUMB + 14.0, high / 2.0);
        let wide = wide - THUMB - 14.0;
        self.write(
            &card.title,
            [text, top, wide, half],
            LIGHT,
            true,
            side(&card.title),
        );
        let place = [text, top + half, wide, half];
        self.write(site, place, YELLOW, false, side(&card.title));
    }

    fn picture(&mut self, card: &Card, place: Place) {
        let Some(jpeg) = &card.picture else { return };
        let size = |s: f32| (s * self.scale).round().max(1.0) as u32;
        let (wide, high) = (size(place[2]), size(place[3]));
        // Something that cannot be shown leaves its place as it was.
        if let Ok(pixels) = eden_hands::picture::fill(jpeg, wide, high) {
            let pixels = pixels.as_chunks::<4>().0;
            self.fill(place, |x, y| {
                let (x, y) = (x.min(wide - 1), y.min(high - 1));
                let [b, g, r, _] = pixels[(y * wide + x) as usize];
                [r, g, b].map(f32::from)
            });
        }
    }

    /// Fills a place with round corners. `colour` gets pixels from its corner.
    fn fill(&mut self, place: Place, colour: impl Fn(u32, u32) -> [f32; 3]) {
        let [left, top, wide, high] = place.map(|p| (p * self.scale).round());
        let radius = CORNER * self.scale;
        let columns = self.size.cx as usize;
        let pixels = self.bitmap.pixels();
        for y in 0..high as usize {
            for x in 0..wide as usize {
                let from_middle = |at: usize, side: f32| (at as f32 + 0.5 - side / 2.0).abs();
                let inside = rounded(
                    from_middle(x, wide),
                    from_middle(y, high),
                    wide,
                    high,
                    radius,
                );
                let at = (top as usize + y) * columns + left as usize + x;
                if let Some(pixel) = pixels.get_mut(at) {
                    let cover = (inside + 0.5).clamp(0.0, 1.0);
                    *pixel = packed(mix(unpacked(*pixel), colour(x as u32, y as u32), cover));
                }
            }
        }
    }

    /// One line, cut with dots where the place ends.
    fn write(
        &mut self,
        text: &str,
        place: Place,
        colour: [f32; 3],
        bold: bool,
        side: DRAW_TEXT_FORMAT,
    ) {
        let mut letters: Vec<u16> = text.encode_utf16().take(300).collect();
        if letters.is_empty() {
            return;
        }
        let [left, top, wide, high] = place.map(|p| (p * self.scale).round() as i32);
        let mut area = RECT {
            left,
            top,
            right: left + wide,
            bottom: top + high,
        };
        let how = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS | side;
        let larger = if side == DT_CENTER { 1.4 } else { 1.0 };
        let size = larger * TEXT * self.scale;
        let dc = self.bitmap.dc;
        load_fonts();
        // SAFETY: the font is released after it was taken out of the bitmap again.
        unsafe {
            let font = |name: PCWSTR| {
                CreateFontW(
                    -size.round() as i32,
                    0,
                    0,
                    0,
                    if bold { 700 } else { 400 },
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET,
                    OUT_DEFAULT_PRECIS,
                    CLIP_DEFAULT_PRECIS,
                    ANTIALIASED_QUALITY,
                    0,
                    name,
                )
            };
            let mut chosen = font(w!("Eden"));
            let before = SelectObject(dc, chosen.into());
            if !has_all(dc, &letters) {
                // Windows knows where to find the letters that this one lacks.
                let other = font(w!("Segoe UI"));
                SelectObject(dc, other.into());
                let _ = DeleteObject(chosen.into());
                chosen = other;
            }
            SetBkMode(dc, TRANSPARENT);
            let [r, g, b] = colour.map(|c| c as u32);
            SetTextColor(dc, COLORREF(b << 16 | g << 8 | r));
            DrawTextW(dc, &mut letters, &mut area, how);
            SelectObject(dc, before);
            let _ = DeleteObject(chosen.into());
        }
    }
}

/// How far a point is inside a rectangle with round corners, by its distance
/// from the middle lines. Outside, this is negative.
pub fn rounded(x: f32, y: f32, wide: f32, high: f32, radius: f32) -> f32 {
    let (x, y) = (x - wide / 2.0 + radius, y - high / 2.0 + radius);
    radius - x.max(0.0).hypot(y.max(0.0)) - x.max(y).min(0.0)
}

pub fn mix(from: [f32; 3], to: [f32; 3], share: f32) -> [f32; 3] {
    std::array::from_fn(|i| from[i] + (to[i] - from[i]) * share)
}

fn packed(colour: [f32; 3]) -> u32 {
    let [r, g, b] = colour.map(|c| c.round() as u32);
    r << 16 | g << 8 | b
}

fn unpacked(pixel: u32) -> [f32; 3] {
    [16, 8, 0].map(|shift| (pixel >> shift & 0xff) as f32)
}

fn capital(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().map(|c| c.to_uppercase().to_string());
    first.unwrap_or_default() + letters.as_str()
}

/// Hebrew and Arabic begin on the right.
fn side(text: &str) -> DRAW_TEXT_FORMAT {
    let first = text.chars().find(|c| c.is_alphabetic());
    match first {
        Some('\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fefc}') => DT_RIGHT | DT_RTLREADING,
        _ => DT_LEFT,
    }
}

/// Makes Eden's own typeface known to this process.
fn load_fonts() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        for font in [
            &include_bytes!("../../installer/fonts/Eden-Regular.ttf")[..],
            include_bytes!("../../installer/fonts/Eden-Bold.ttf"),
        ] {
            let count = 0;
            // SAFETY: Windows copies the font. If it does not like it, the text
            // is written in another one.
            unsafe { AddFontMemResourceEx(font.as_ptr().cast(), font.len() as u32, None, &count) };
        }
    });
}

fn has_all(dc: HDC, letters: &[u16]) -> bool {
    let mut found = vec![0u16; letters.len()];
    // SAFETY: there is room for one number per letter.
    unsafe {
        GetGlyphIndicesW(
            dc,
            PCWSTR(letters.as_ptr()),
            letters.len() as i32,
            found.as_mut_ptr(),
            GGI_MARK_NONEXISTING_GLYPHS,
        );
    }
    !found.contains(&0xffff)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_has_its_own_place_inside() {
        for places in (1..=3).flat_map(|n| [rows(n), side_by_side(n)]) {
            for (i, [left, top, wide, _]) in places.iter().enumerate() {
                assert!(*left >= EDGE && left + wide <= WIDE - EDGE + 0.01);
                assert!(*top >= HEIGHT);
                for [l, t, w, h] in &places[..i] {
                    let beside = l + w < *left || t + h < *top || left + wide < *l;
                    assert!(beside, "{places:?}");
                }
            }
        }
    }

    #[test]
    fn a_click_finds_its_result() {
        let source = |url: &str| eden_web::Source {
            title: "Ein längerer Titel über Fahrräder, دراجة".into(),
            url: url.into(),
            text: String::new(),
            ..Default::default()
        };
        let found = Found::results("bikes", &[source("https://a.example"), source("b")]);
        let sheet = Sheet::new(&found, 1.25).unwrap();
        assert_eq!(sheet.hit(200.0, 20.0), None, "beside the sun");
        assert_eq!(sheet.hit(200.0, HEIGHT + 10.0), Some(0));
        assert_eq!(sheet.hit(200.0, HEIGHT + 10.0 + THUMB + GAP), Some(1));
        // The title is there, and nothing outside.
        let row = |y: f32| (0..400).map(move |x| (90.0 + x as f32, y));
        let bright = |(x, y)| sheet.at(x, y)[2] > 200.0;
        assert!((60..75).any(|y| row(y as f32).any(bright)));
        assert_eq!(sheet.at(-1.0, 5.0), NIGHT);
        assert_eq!(sheet.at(5.0, 5000.0), NIGHT);
    }

    #[test]
    fn corners_are_round() {
        let inside = |x: f32, y: f32| rounded(x, y, 100.0, 60.0, 20.0);
        assert_eq!(inside(0.0, 30.0), 0.0);
        assert_eq!(inside(50.0, 0.0), 0.0);
        assert!(inside(49.0, 29.0) < 0.0);
        assert!(inside(30.0, 10.0) > 0.0);
    }
}
