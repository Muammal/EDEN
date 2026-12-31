//! A small window that Eden draws on by hand, pixel by pixel. It lies above all
//! others, and clicks go through it unless it asks for them.

use std::cell::Cell;
use windows::core::{Result, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, SelectObject,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, DIB_RGB_COLORS,
    HBITMAP, HDC, HGDIOBJ,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, LoadCursorW, PeekMessageW,
    RegisterClassW, SetCursor, SetWindowLongPtrW, ShowWindow, UpdateLayeredWindow, GWL_EXSTYLE,
    IDC_HAND, MA_NOACTIVATE, MSG, PM_REMOVE, SW_SHOWNOACTIVATE, ULW_ALPHA, WINDOW_EX_STYLE,
    WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_SETCURSOR, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

/// Pixels that Windows can also draw on, such as with text.
pub struct Bitmap {
    pub dc: HDC,
    bitmap: HBITMAP,
    before: HGDIOBJ,
    pixels: *mut u32,
    count: usize,
}

impl Bitmap {
    pub fn new(size: SIZE) -> Result<Self> {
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
        // SAFETY: plain creation; everything is released in `drop`.
        unsafe {
            let dc = CreateCompatibleDC(None);
            let made = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut pixels, None, 0);
            let bitmap = made.inspect_err(|_| {
                let _ = DeleteDC(dc);
            })?;
            Ok(Self {
                dc,
                bitmap,
                before: SelectObject(dc, bitmap.into()),
                pixels: pixels.cast(),
                count: size.cx as usize * size.cy as usize,
            })
        }
    }

    /// Row by row, each as 0xAARRGGBB.
    pub fn pixels(&mut self) -> &mut [u32] {
        // SAFETY: the bitmap holds exactly this many 32-bit pixels and lives as
        // long as `self`. Windows has finished drawing after the flush.
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(self.pixels, self.count)
        }
    }
}

impl Drop for Bitmap {
    fn drop(&mut self) {
        // SAFETY: releases what `new` created, in reverse order.
        unsafe {
            SelectObject(self.dc, self.before);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

pub struct Canvas {
    window: HWND,
    bitmap: Bitmap,
    size: SIZE,
}

const STYLE: WINDOW_EX_STYLE =
    WINDOW_EX_STYLE(WS_EX_LAYERED.0 | WS_EX_TOPMOST.0 | WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0);

thread_local! {
    /// Where one of this thread's windows was clicked.
    static CLICK: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
}

impl Canvas {
    /// `class` is the name by which other programs can find the window.
    pub fn new(class: PCWSTR, at: POINT, size: SIZE) -> Result<Self> {
        let bitmap = Bitmap::new(size)?;
        // SAFETY: plain window creation; it is destroyed in `drop`.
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
                STYLE | WS_EX_TRANSPARENT,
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
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            Ok(Self {
                window,
                bitmap,
                size,
            })
        }
    }

    /// From now on, what is painted can be clicked. Clicks beside it still go
    /// through.
    pub fn take_clicks(&self) {
        CLICK.take();
        // SAFETY: changes a style of our own window.
        unsafe { SetWindowLongPtrW(self.window, GWL_EXSTYLE, STYLE.0 as isize) };
    }

    /// The pixel that was clicked since the last call.
    pub fn clicked(&self) -> Option<(i32, i32)> {
        CLICK.take()
    }

    pub fn draw(&mut self, at: POINT, paint: impl Fn(f32, f32) -> [f32; 4]) -> Result<()> {
        self.draw_rows(at, self.size.cy as usize, paint)
    }

    /// Asks `paint` for the red, green, blue and opacity of every pixel, by the
    /// position of its middle, and shows the result with the window's corner at
    /// `at`. Only the first `rows` are painted, and the others stay as they are.
    pub fn draw_rows(
        &mut self,
        at: POINT,
        rows: usize,
        paint: impl Fn(f32, f32) -> [f32; 4],
    ) -> Result<()> {
        let wide = self.size.cx as usize;
        for (i, out) in self
            .bitmap
            .pixels()
            .iter_mut()
            .take(wide * rows)
            .enumerate()
        {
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
                Some(self.bitmap.dc),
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
        // SAFETY: the window was made in `new`, on this thread.
        let _ = unsafe { DestroyWindow(self.window) };
    }
}

extern "system" fn on_message(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_LBUTTONUP => {
            let part = |shift: u32| (l.0 >> shift) as i16 as i32;
            CLICK.set(Some((part(0), part(16))));
            LRESULT(0)
        }
        // The user goes on working in the window in front.
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        // SAFETY: the hand belongs to Windows.
        WM_SETCURSOR => unsafe {
            SetCursor(LoadCursorW(None, IDC_HAND).ok());
            LRESULT(1)
        },
        // SAFETY: passes the arguments on unchanged.
        _ => unsafe { DefWindowProcW(window, message, w, l) },
    }
}
