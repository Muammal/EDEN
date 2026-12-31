//! A small window that Eden draws on by hand, pixel by pixel. It lies above all
//! others, and clicks go through it.

use windows::core::{Result, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, AC_SRC_ALPHA,
    AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC,
    HGDIOBJ,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, PeekMessageW, RegisterClassW,
    ShowWindow, UpdateLayeredWindow, MSG, PM_REMOVE, SW_SHOWNOACTIVATE, ULW_ALPHA, WNDCLASSW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

pub struct Canvas {
    window: HWND,
    dc: HDC,
    bitmap: HBITMAP,
    before: HGDIOBJ,
    pixels: *mut u32,
    size: SIZE,
}

impl Canvas {
    /// `class` is the name by which other programs can find the window.
    pub fn new(class: PCWSTR, at: POINT, size: SIZE) -> Result<Self> {
        // SAFETY: plain window and bitmap creation; everything is released in `drop`.
        unsafe {
            let instance = GetModuleHandleW(None)?;
            // Fails harmlessly from the second time on, when the class exists.
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(on_message),
                hInstance: instance.into(),
                lpszClassName: class,
                ..Default::default()
            });
            let window = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TOPMOST
                    | WS_EX_TRANSPARENT
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOOLWINDOW,
                class,
                windows::core::w!("Eden"),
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
            })
        }
    }

    /// Asks `paint` for the red, green, blue and opacity of every pixel, by the
    /// position of its middle, and shows the result with the window's corner at
    /// `at`.
    pub fn draw(&mut self, at: POINT, paint: impl Fn(f32, f32) -> [f32; 4]) -> Result<()> {
        let (wide, high) = (self.size.cx as usize, self.size.cy as usize);
        // SAFETY: the bitmap holds exactly this many 32-bit pixels and lives as
        // long as `self`.
        let pixels = unsafe { std::slice::from_raw_parts_mut(self.pixels, wide * high) };
        for (i, out) in pixels.iter_mut().enumerate() {
            let [r, g, b, a] = paint((i % wide) as f32 + 0.5, (i / wide) as f32 + 0.5);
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
                Some(&at),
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

impl Drop for Canvas {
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
