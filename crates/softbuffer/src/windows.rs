//! Slint already produces premultiplied BGRA. Render directly into one retained
//! top-down DIB, and let USER32 composite its per-pixel alpha without a GPU backend.
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    marker::PhantomData,
    mem::size_of,
    num::NonZeroU32,
    ops::{Deref, DerefMut},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT, SIZE},
    Graphics::Gdi::*,
    UI::WindowsAndMessaging::*,
};
type Result<T> = std::io::Result<T>;

pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: NonZeroU32,
    pub height: NonZeroU32,
}
pub struct Context<D>(D);
impl<D> Context<D> {
    pub fn new(display: D) -> Result<Self> {
        Ok(Self(display))
    }
}
struct Frame {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    pixels: *mut u32,
    len: usize,
    size: SIZE,
    valid: bool,
}
impl Frame {
    fn new(width: u32, height: u32) -> Result<Self> {
        let invalid = || std::io::Error::other("invalid canvas size");
        let len = width
            .checked_mul(height)
            .filter(|n| *n <= i32::MAX as u32 / 4)
            .ok_or_else(invalid)? as usize;
        let size = SIZE {
            cx: width as i32,
            cy: height as i32,
        };
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size.cx,
                biHeight: -size.cy,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bitmap.is_null() {
                let e = std::io::Error::last_os_error();
                DeleteDC(dc);
                return Err(e);
            }
            let previous = SelectObject(dc, bitmap);
            if previous.is_null() || bits.is_null() {
                let e = std::io::Error::last_os_error();
                DeleteDC(dc);
                DeleteObject(bitmap);
                return Err(e);
            }
            bits.cast::<u32>().write_bytes(0, len);
            Ok(Self {
                dc,
                bitmap,
                previous,
                pixels: bits.cast(),
                len,
                size,
                valid: false,
            })
        }
    }
    fn data(&mut self) -> &mut [u32] {
        // The frame exclusively owns this DIB. No GDI writer shares the pixels.
        unsafe { std::slice::from_raw_parts_mut(self.pixels, self.len) }
    }
}
impl Drop for Frame {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

pub struct Surface<D, W> {
    display: PhantomData<D>,
    window: W,
    hwnd: HWND,
    frame: Option<Frame>,
}
impl<D, W: HasWindowHandle> Surface<D, W> {
    pub fn new(_: &Context<D>, window: W) -> Result<Self> {
        let RawWindowHandle::Win32(handle) = window
            .window_handle()
            .map_err(std::io::Error::other)?
            .as_raw()
        else {
            return Err(std::io::Error::other("expected Win32 window"));
        };
        Ok(Self {
            display: PhantomData,
            window,
            hwnd: handle.hwnd.get() as HWND,
            frame: None,
        })
    }
    pub fn window(&self) -> &W {
        &self.window
    }
    pub fn resize(&mut self, width: NonZeroU32, height: NonZeroU32) -> Result<()> {
        if !self
            .frame
            .as_ref()
            .is_some_and(|f| f.size.cx as u32 == width.get() && f.size.cy as u32 == height.get())
        {
            self.frame = Some(Frame::new(width.get(), height.get())?);
        }
        Ok(())
    }
    pub fn buffer_mut(&mut self) -> Result<Buffer<'_>> {
        let frame = self
            .frame
            .as_mut()
            .ok_or_else(|| std::io::Error::other("canvas not sized"))?;
        Ok(Buffer {
            frame,
            hwnd: self.hwnd,
        })
    }
}
pub struct Buffer<'a> {
    frame: &'a mut Frame,
    hwnd: HWND,
}
impl Deref for Buffer<'_> {
    type Target = [u32];
    fn deref(&self) -> &[u32] {
        unsafe { std::slice::from_raw_parts(self.frame.pixels, self.frame.len) }
    }
}
impl DerefMut for Buffer<'_> {
    fn deref_mut(&mut self) -> &mut [u32] {
        self.frame.data()
    }
}
impl Buffer<'_> {
    pub fn age(&self) -> u8 {
        self.frame.valid as u8
    }
    pub fn present_with_damage(self, _damage: &[Rect]) -> Result<()> {
        let f = self.frame;
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as _,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as _,
        };
        unsafe {
            // UpdateLayeredWindow owns the entire outer rectangle. With a
            // native title bar, blit only the client area and leave sizing to
            // Winit. Caption flags alone cannot distinguish frameless Winit windows.
            let (mut outer, mut inner) = (RECT::default(), RECT::default());
            if GetWindowRect(self.hwnd, &mut outer) != 0
                && GetClientRect(self.hwnd, &mut inner) != 0
                && outer.bottom - outer.top > inner.bottom
                && inner.bottom == f.size.cy
            {
                let dc = GetDC(self.hwnd);
                if dc.is_null() {
                    return Err(std::io::Error::last_os_error());
                }
                let copied = BitBlt(dc, 0, 0, f.size.cx, f.size.cy, f.dc, 0, 0, SRCCOPY);
                ReleaseDC(self.hwnd, dc);
                GdiFlush();
                f.valid = copied != 0;
                return if f.valid {
                    Ok(())
                } else {
                    Err(std::io::Error::other("window blit failed"))
                };
            }
            let style = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            if style & WS_EX_LAYERED as isize == 0 {
                SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, style | WS_EX_LAYERED as isize);
            }
            if UpdateLayeredWindow(
                self.hwnd,
                null_mut(),
                null(),
                &f.size,
                f.dc,
                &POINT::default(),
                0,
                &blend,
                ULW_ALPHA,
            ) == 0
            {
                f.valid = false;
                return Err(std::io::Error::last_os_error());
            }
            GdiFlush();
        }
        f.valid = true;
        Ok(())
    }
}
