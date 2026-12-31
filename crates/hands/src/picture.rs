//! What a window looks like, as a JPEG that is small enough to send.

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
    GUID_WICPixelFormat32bppBGR, IWICImagingFactory, WICBitmapDitherTypeNone,
    WICBitmapEncoderNoCache, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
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
}
