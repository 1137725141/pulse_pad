//! Keep the pinned backend's window/visual checks and its Wayland and wire paths.
//! On X11 MIT-SHM, softbuffer 0.4.6 drops a GetInputFocus cookie, then recreates
//! it from its sequence number. x11rb registers the dropped cookie for later
//! error polling. Winit owns the event queue, so this private list never drains.
//! Complete the actual PutImage request once instead. No event polling, extra
//! display socket or history of sequence numbers is needed.
use as_raw_xcb_connection::AsRawXcbConnection;
use memmap2::MmapMut;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use rustix::fs::{fcntl_add_seals, ftruncate, memfd_create, MemfdFlags, SealFlags};
use std::num::NonZeroU32;
use std::ops::{Deref, DerefMut};
pub use upstream::{Context, Rect, SoftBufferError};
use x11rb::{
    connection::Connection,
    protocol::{
        shm::ConnectionExt as _,
        xproto::{ConnectionExt as _, CreateGCAux, ImageFormat},
    },
    xcb_ffi::XCBConnection,
};

pub struct Surface<D, W> {
    // Drop the borrowed XCB wrapper before its display and window.
    shm: Option<X11>,
    native: upstream::Surface<D, W>,
}

impl<D: HasDisplayHandle, W: HasWindowHandle + HasDisplayHandle> Surface<D, W> {
    pub fn new(context: &Context<D>, window: W) -> Result<Self, SoftBufferError> {
        let native = upstream::Surface::new(context, window)?;
        // SAFETY: native owns W and outlives shm. Neither handle is mutable.
        let shm = unsafe { X11::new(native.window()) };
        Ok(Self { shm, native })
    }

    pub fn window(&self) -> &W {
        self.native.window()
    }

    pub fn resize(&mut self, width: NonZeroU32, height: NonZeroU32) -> Result<(), SoftBufferError> {
        if let Some(shm) = &mut self.shm {
            if shm.resize(width.get(), height.get()).is_some() {
                return Ok(());
            }
            // Remote X servers and some sandboxes do not support sharing fds.
            // The first frame from the fallback will have age zero.
            self.shm = None;
        }
        self.native.resize(width, height)
    }

    pub fn buffer_mut(&mut self) -> Result<Buffer<'_, D, W>, SoftBufferError> {
        Ok(Buffer(match &mut self.shm {
            Some(x) => Backing::Shared(x),
            None => Backing::Native(self.native.buffer_mut()?),
        }))
    }
}

pub struct Buffer<'a, D, W>(Backing<'a, D, W>);

enum Backing<'a, D, W> {
    Shared(&'a mut X11),
    Native(upstream::Buffer<'a, D, W>),
}

impl<D: HasDisplayHandle, W: HasWindowHandle> Buffer<'_, D, W> {
    pub fn age(&self) -> u8 {
        match &self.0 {
            Backing::Shared(x) => u8::from(x.presented),
            Backing::Native(b) => b.age(),
        }
    }

    pub fn present_with_damage(self, damage: &[Rect]) -> Result<(), SoftBufferError> {
        match self.0 {
            Backing::Shared(x) => x.present(damage),
            Backing::Native(b) => b.present_with_damage(damage),
        }
    }
}

impl<D: HasDisplayHandle, W: HasWindowHandle> Deref for Buffer<'_, D, W> {
    type Target = [u32];
    fn deref(&self) -> &[u32] {
        match &self.0 {
            Backing::Shared(x) => bytemuck::cast_slice(&x.frame().map[..x.bytes]),
            Backing::Native(b) => b,
        }
    }
}

impl<D: HasDisplayHandle, W: HasWindowHandle> DerefMut for Buffer<'_, D, W> {
    fn deref_mut(&mut self) -> &mut [u32] {
        match &mut self.0 {
            Backing::Shared(x) => bytemuck::cast_slice_mut(
                &mut x.frame.as_mut().expect("resize before rendering").map[..x.bytes],
            ),
            Backing::Native(b) => b,
        }
    }
}

struct X11 {
    conn: XCBConnection,
    window: u32,
    gc: u32,
    depth: u8,
    width: u16,
    height: u16,
    bytes: usize,
    presented: bool,
    frame: Option<Frame>,
}

struct Frame {
    seg: u32,
    map: MmapMut,
}

impl X11 {
    /// The caller must keep the window and its X11 connection alive until drop.
    unsafe fn new(w: &(impl HasWindowHandle + HasDisplayHandle)) -> Option<Self> {
        let window = match w.window_handle().ok()?.as_raw() {
            RawWindowHandle::Xlib(h) => h.window.try_into().ok()?,
            RawWindowHandle::Xcb(h) => h.window.get(),
            _ => return None,
        };
        let ptr = match w.display_handle().ok()?.as_raw() {
            RawDisplayHandle::Xlib(h) => {
                // SAFETY: the live Xlib handle is borrowed. from_ptr returns ManuallyDrop.
                let display = unsafe { tiny_xlib::Display::from_ptr(h.display?.as_ptr()) };
                display.as_raw_xcb_connection().cast()
            }
            RawDisplayHandle::Xcb(h) => h.connection?.as_ptr(),
            _ => return None,
        };
        if ptr.is_null() {
            return None;
        }
        // SAFETY: W remains alive for the surface lifetime. Never disconnect
        // the borrowed display or consume events belonging to Winit.
        let conn = unsafe { XCBConnection::from_raw_xcb_connection(ptr, false) }.ok()?;
        let depth = conn.get_geometry(window).ok()?.reply().ok()?.depth;
        let gc = conn.generate_id().ok()?;
        conn.create_gc(gc, window, &CreateGCAux::new().graphics_exposures(0))
            .ok()?
            .check()
            .ok()?;
        Some(Self {
            conn,
            window,
            gc,
            depth,
            width: 0,
            height: 0,
            bytes: 0,
            presented: false,
            frame: None,
        })
    }

    fn frame(&self) -> &Frame {
        self.frame.as_ref().expect("resize before rendering")
    }

    fn resize(&mut self, width: u32, height: u32) -> Option<()> {
        let (width, height) = (u16::try_from(width).ok()?, u16::try_from(height).ok()?);
        if (width, height) == (self.width, self.height) {
            return Some(());
        }
        let bytes = (width as usize * height as usize).checked_mul(4)?;
        if self.frame.as_ref().is_none_or(|f| f.map.len() < bytes) {
            let fd = memfd_create(
                "pulsepad-frame",
                MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING,
            )
            .ok()?;
            ftruncate(&fd, bytes.checked_next_power_of_two()? as u64).ok()?;
            // SAFETY: the new anonymous file is private. Before sending it,
            // seal its size and forbid new writable mappings. The server has
            // read-only access and the checked submission fences every reuse.
            let map = unsafe { MmapMut::map_mut(&fd) }.ok()?;
            fcntl_add_seals(
                &fd,
                SealFlags::GROW | SealFlags::SHRINK | SealFlags::FUTURE_WRITE,
            )
            .ok()?;
            let seg = self.conn.generate_id().ok()?;
            self.conn.shm_attach_fd(seg, fd, true).ok()?.check().ok()?;
            if let Some(old) = self.frame.replace(Frame { seg, map }) {
                self.detach(old.seg);
            }
        }
        self.width = width;
        self.height = height;
        self.bytes = bytes;
        self.presented = false;
        Some(())
    }

    fn present(&mut self, damage: &[Rect]) -> Result<(), SoftBufferError> {
        let failure = |e: &dyn std::fmt::Display| {
            SoftBufferError::PlatformError(Some(format!("X11 shared image: {e}")), None)
        };
        for &r in damage {
            if r.x.saturating_add(r.width.get()) > u32::from(self.width)
                || r.y.saturating_add(r.height.get()) > u32::from(self.height)
                || r.x > i16::MAX as u32
                || r.y > i16::MAX as u32
            {
                return Err(SoftBufferError::DamageOutOfRange { rect: r });
            }
            // Slint submits one bounding rectangle. check() consumes the
            // cookie exactly once, before pixels can be written again.
            self.conn
                .shm_put_image(
                    self.window,
                    self.gc,
                    self.width,
                    self.height,
                    r.x as u16,
                    r.y as u16,
                    r.width.get() as u16,
                    r.height.get() as u16,
                    r.x as i16,
                    r.y as i16,
                    self.depth,
                    ImageFormat::Z_PIXMAP.into(),
                    false,
                    self.frame().seg,
                    0,
                )
                .map_err(|e| failure(&e))?
                .check()
                .map_err(|e| failure(&e))?;
            self.presented = true;
        }
        Ok(())
    }

    fn detach(&self, seg: u32) {
        if let Ok(request) = self.conn.shm_detach(seg) {
            request.ignore_error();
        }
    }
}

impl Drop for X11 {
    fn drop(&mut self) {
        if let Some(frame) = &self.frame {
            self.detach(frame.seg);
        }
        if let Ok(request) = self.conn.free_gc(self.gc) {
            request.ignore_error();
        }
        let _ = self.conn.flush();
    }
}
