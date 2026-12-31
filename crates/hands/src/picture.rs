//! What a window looks like, as a JPEG that is small enough to send, and what
//! to do with pictures from elsewhere.

use crate::windows_open::Window;
use crate::Com;
use anyhow::{bail, ensure, Result};
use std::ffi::c_void;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, SelectObject,
    BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatJpeg, GUID_WICPixelFormat24bppBGR,
    GUID_WICPixelFormat32bppBGR, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapEncoderNoCache, WICBitmapInterpolationModeFant,
    WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand, WICRect,
};
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::System::Com::{
    CoCreateInstance, CLSCTX_INPROC_SERVER, STATFLAG_NONAME, STREAM_SEEK_SET,
};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;

/// Longest side in pixels. Letters are still readable, and models shrink
/// anything larger.
const LARGEST: u32 = 1600;
/// Pictures from the web with a side below this are only decoration, and larger
/// ones than this would take too much memory.
const SMALLEST: u32 = 64;
const HUGE: u32 = 9000;
/// Also draws what the graphics card shows, as browsers need.
const WHOLE_CONTENT: PRINT_WINDOW_FLAGS = PRINT_WINDOW_FLAGS(2);

/// Only this window, even if others cover it.
pub fn of_window(window: &Window) -> Result<Vec<u8>> {
    ensure!(!window.off_limits(), "I never look at {}", window.spoken());
    ensure!(!window.minimized, "the window is minimized");
    let (pixels, width, height) = pixels(window)?;
    ensure!(
        pixels
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[..3] != pixels[..3]),
        "the window does not let me see it"
    );
    jpeg(&pixels, width, height)
}

/// A picture from the web, made small, or an error if it is not one. Nothing of
/// the file itself is kept.
pub fn shrink(file: &[u8], longest: u32) -> Result<Vec<u8>> {
    let mut large = false;
    let (pixels, width, height) = open(file, |width, height| {
        large = width.min(height) >= SMALLEST;
        let side = width.max(height);
        let fit = |s: u32| (s * longest.min(side) / side).max(1);
        ((fit(width), fit(height)), None)
    })?;
    ensure!(large, "the picture is very small");
    jpeg(&pixels, width, height)
}

/// The middle of a picture, so that it fills `wide` times `high` pixels of blue,
/// green, red and one unused byte each.
pub fn fill(file: &[u8], wide: u32, high: u32) -> Result<Vec<u8>> {
    let (pixels, ..) = open(file, |width, height| {
        let scale = (wide as f32 / width as f32).max(high as f32 / height as f32);
        let size = |s: u32, least: u32| ((s as f32 * scale).round() as u32).max(least);
        let (w, h) = (size(width, wide), size(height, high));
        let middle = WICRect {
            X: (w - wide) as i32 / 2,
            Y: (h - high) as i32 / 2,
            Width: wide as i32,
            Height: high as i32,
        };
        ((w, h), Some(middle))
    })?;
    Ok(pixels)
}

/// Decodes a picture on white. `fit` decides by its size how large it will be,
/// and which part of that is wanted.
fn open(
    file: &[u8],
    fit: impl FnOnce(u32, u32) -> ((u32, u32), Option<WICRect>),
) -> Result<(Vec<u8>, u32, u32)> {
    let known = file.starts_with(&[0xff, 0xd8, 0xff])
        || file.starts_with(b"\x89PNG")
        || file.starts_with(b"GIF8")
        || (file.starts_with(b"RIFF") && file.get(8..12) == Some(b"WEBP"));
    ensure!(known, "that is not a picture");
    let _com = Com::start();
    // SAFETY: `file` outlives the stream, and `pixels` is exactly as large as
    // the part that is copied into it.
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = factory.CreateStream()?;
        stream.InitializeFromMemory(file)?;
        let decoder = factory.CreateDecoderFromStream(
            &stream,
            std::ptr::null(),
            WICDecodeMetadataCacheOnDemand,
        )?;
        let frame = decoder.GetFrame(0)?;
        let (mut width, mut height) = (0, 0);
        frame.GetSize(&mut width, &mut height)?;
        ensure!(
            width.min(height) > 0 && width.max(height) <= HUGE,
            "the picture has an unusual size"
        );
        let ((wide, high), part) = fit(width, height);
        let plain = factory.CreateFormatConverter()?;
        plain.Initialize(
            &frame,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let small = factory.CreateBitmapScaler()?;
        small.Initialize(&plain, wide, high, WICBitmapInterpolationModeFant)?;
        let (wide, high) = part.map_or((wide, high), |p| (p.Width as u32, p.Height as u32));
        let mut pixels = vec![0u8; wide as usize * high as usize * 4];
        let part = part.as_ref().map_or(std::ptr::null(), std::ptr::from_ref);
        small.CopyPixels(part, wide * 4, &mut pixels)?;
        for p in pixels.as_chunks_mut::<4>().0 {
            let white = 255 - p[3];
            for c in &mut p[..3] {
                *c = c.saturating_add(white);
            }
        }
        Ok((pixels, wide, high))
    }
}

fn pixels(window: &Window) -> Result<(Vec<u8>, u32, u32)> {
    let mut area = RECT::default();
    // SAFETY: every handle that is made here is given back, and the bitmap's
    // memory is copied before that.
    unsafe {
        GetWindowRect(window.hwnd(), &mut area)?;
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        ensure!(
            (8..16_000).contains(&width) && (8..16_000).contains(&height),
            "the window has no size"
        );
        let about = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let canvas = CreateCompatibleDC(None);
        let mut memory: *mut c_void = std::ptr::null_mut();
        let bitmap = CreateDIBSection(None, &about, DIB_RGB_COLORS, &mut memory, None, 0);
        let Ok(bitmap) = bitmap else {
            let _ = DeleteDC(canvas);
            bail!("there is no memory for the picture");
        };
        let before = SelectObject(canvas, bitmap.into());
        let drawn = PrintWindow(window.hwnd(), canvas, WHOLE_CONTENT).as_bool();
        let _ = GdiFlush();
        let size = width as usize * height as usize * 4;
        let all = std::slice::from_raw_parts(memory.cast::<u8>(), size).to_vec();
        SelectObject(canvas, before);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(canvas);
        ensure!(drawn, "the window does not let me see it");

        // Windows adds an invisible edge for resizing, which would be black.
        let mut seen = RECT::default();
        let place = (&raw mut seen).cast::<c_void>();
        let known = DwmGetWindowAttribute(window.hwnd(), DWMWA_EXTENDED_FRAME_BOUNDS, place, 16);
        if known.is_err() {
            seen = area;
        }
        let left = (seen.left - area.left).clamp(0, width - 1) as usize;
        let top = (seen.top - area.top).clamp(0, height - 1) as usize;
        let right = (seen.right - area.left).clamp(left as i32 + 1, width) as usize;
        let bottom = (seen.bottom - area.top).clamp(top as i32 + 1, height) as usize;
        let mut cut = Vec::with_capacity((right - left) * (bottom - top) * 4);
        for row in all.chunks_exact(width as usize * 4).take(bottom).skip(top) {
            cut.extend_from_slice(&row[left * 4..right * 4]);
        }
        Ok((cut, (right - left) as u32, (bottom - top) as u32))
    }
}

/// `pixels` are blue, green, red and one unused byte each, row by row.
fn jpeg(pixels: &[u8], width: u32, height: u32) -> Result<Vec<u8>> {
    let _com = Com::start();
    let longest = width.max(height);
    let fit = |side: u32| (side * LARGEST.min(longest) / longest).max(1);
    let (wide, high) = (fit(width), fit(height));
    // SAFETY: `pixels` outlives the bitmap that is made from it, which has
    // exactly this size, and `out` is as long as the stream says.
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let picture = factory.CreateBitmapFromMemory(
            width,
            height,
            &GUID_WICPixelFormat32bppBGR,
            width * 4,
            pixels,
        )?;
        let small = factory.CreateBitmapScaler()?;
        small.Initialize(&picture, wide, high, WICBitmapInterpolationModeFant)?;
        let plain = factory.CreateFormatConverter()?;
        plain.Initialize(
            &small,
            &GUID_WICPixelFormat24bppBGR,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let Some(stream) = SHCreateMemStream(None) else {
            bail!("there is no memory for the picture");
        };
        let encoder = factory.CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let Some(frame) = frame else {
            bail!("the picture could not be made");
        };
        frame.Initialize(None)?;
        frame.SetSize(wide, high)?;
        let mut format = GUID_WICPixelFormat24bppBGR;
        frame.SetPixelFormat(&mut format)?;
        frame.WriteSource(&plain, std::ptr::null())?;
        frame.Commit()?;
        encoder.Commit()?;

        let mut about = Default::default();
        stream.Stat(&mut about, STATFLAG_NONAME)?;
        let mut out = vec![0u8; about.cbSize as usize];
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        let mut read = 0;
        stream
            .Read(out.as_mut_ptr().cast(), out.len() as u32, Some(&mut read))
            .ok()?;
        out.truncate(read as usize);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_a_small_jpeg() {
        let (width, height) = (3200, 1000);
        let mut pixels = vec![200u8; width * height * 4];
        pixels[..40_000].fill(10);
        let jpeg = jpeg(&pixels, width as u32, height as u32).unwrap();
        assert_eq!(jpeg[..3], [0xff, 0xd8, 0xff]);
        // The size is in the frame header, after the marker FF C0.
        let at = jpeg.windows(2).position(|w| w == [0xff, 0xc0]).unwrap();
        let number = |i: usize| u16::from_be_bytes([jpeg[at + i], jpeg[at + i + 1]]);
        assert_eq!((number(7), number(5)), (1600, 500));
    }

    #[test]
    fn fills_a_space_with_the_middle_of_a_picture() {
        // Dark on the left and right, and light in the middle.
        let (width, height) = (400usize, 100usize);
        let mut pixels = vec![20u8; width * height * 4];
        for (i, p) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            if (150..250).contains(&(i % width)) {
                *p = [230; 4];
            }
        }
        let file = jpeg(&pixels, width as u32, height as u32).unwrap();
        let part = fill(&file, 50, 50).unwrap();
        assert_eq!(part.len(), 50 * 50 * 4);
        let middle = part.as_chunks::<4>().0[25 * 50 + 25];
        assert!(middle[..3].iter().all(|c| *c > 220), "{middle:?}");

        let small = shrink(&file, 200).unwrap();
        assert!(small.len() < file.len());
        // Never larger than it was.
        assert_eq!(open(&small, |w, h| ((w, h), None)).unwrap().1, 200);
        assert_eq!(open(&file, |w, h| ((w, h), None)).unwrap().2, 100);
    }

    #[test]
    fn refuses_what_is_not_a_picture() {
        for file in [
            &b"<svg xmlns='http://www.w3.org/2000/svg'/>"[..],
            b"",
            b"\xff\xd8\xff",
            b"RIFF1234WEBPnothing",
        ] {
            assert!(shrink(file, 100).is_err());
            assert!(fill(file, 10, 10).is_err());
        }
    }
}
