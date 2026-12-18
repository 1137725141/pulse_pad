//! Run alone on a private Xvfb display so no application or compositor
//! allocations can hide a growing per-frame list in the renderer.
use slint::winit_030::winit::raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle, XcbDisplayHandle,
    XcbWindowHandle,
};
use softbuffer::{Context, Rect, Surface};
use std::{num::NonZeroU32, ptr::NonNull};
use x11rb::{
    connection::Connection,
    protocol::xproto::{ConnectionExt, CreateWindowAux, ImageFormat, WindowClass},
    xcb_ffi::XCBConnection,
};

struct TestWindow {
    conn: XCBConnection,
    screen: i32,
    id: NonZeroU32,
}

impl HasDisplayHandle for TestWindow {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        let conn = NonNull::new(self.conn.get_raw_xcb_connection());
        // SAFETY: self owns the display for the lifetime of this borrow.
        Ok(unsafe { DisplayHandle::borrow_raw(XcbDisplayHandle::new(conn, self.screen).into()) })
    }
}

impl HasWindowHandle for TestWindow {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        // SAFETY: the window is destroyed only when the connection closes.
        Ok(unsafe { WindowHandle::borrow_raw(XcbWindowHandle::new(self.id).into()) })
    }
}

fn allocated() -> usize {
    // SAFETY: read-only allocator counters. Include large mapped allocations.
    let info = unsafe { libc::mallinfo2() };
    info.uordblks + info.hblkhd
}

fn rect(x: u32, y: u32, w: u32, h: u32) -> Rect {
    Rect {
        x,
        y,
        width: w.try_into().unwrap(),
        height: h.try_into().unwrap(),
    }
}

#[test]
#[ignore = "requires an isolated Xvfb display with MIT-SHM"]
fn checked_frames_reuse_pixels_without_retaining_replies() {
    let (conn, screen) = XCBConnection::connect(None).unwrap();
    let root = &conn.setup().roots[screen];
    let id = conn.generate_id().unwrap();
    conn.create_window(
        root.root_depth,
        id,
        root.root,
        0,
        0,
        640,
        620,
        0,
        WindowClass::INPUT_OUTPUT,
        root.root_visual,
        &CreateWindowAux::default(),
    )
    .unwrap()
    .check()
    .unwrap();
    conn.map_window(id).unwrap().check().unwrap();
    let win = TestWindow {
        conn,
        screen: screen as i32,
        id: id.try_into().unwrap(),
    };
    let ctx = Context::new(&win).unwrap();
    let mut surface = Surface::new(&ctx, &win).unwrap();
    for (w, h) in [(320, 310), (272, 264), (640, 620), (544, 528)] {
        let full = rect(0, 0, w, h);
        surface.resize(full.width, full.height).unwrap();
        let mut buf = surface.buffer_mut().unwrap();
        assert_eq!(buf.age(), 0);
        assert_eq!(buf.len(), (w * h) as usize);
        buf.fill(0x203040);
        buf.present_with_damage(&[full]).unwrap();
        surface.resize(full.width, full.height).unwrap();
        let mut buf = surface.buffer_mut().unwrap();
        assert_eq!(buf.age(), 1);
        let last = buf.len() - 1;
        buf[last] = 0x55ccaa;
        buf.present_with_damage(&[rect(w - 1, h - 1, 1, 1)])
            .unwrap();
        let image = win
            .conn
            .get_image(
                ImageFormat::Z_PIXMAP,
                id,
                0,
                0,
                w as u16,
                h as u16,
                u32::MAX,
            )
            .unwrap()
            .reply()
            .unwrap();
        assert_eq!(image.data.len(), (w * h * 4) as usize);
        for (i, p) in image.data.chunks_exact(4).enumerate() {
            let expected = if i == last { 0x55ccaa } else { 0x203040 };
            assert_eq!(
                u32::from_ne_bytes(p.try_into().unwrap()) & 0xffffff,
                expected
            );
        }
    }
    let mappings = || {
        std::fs::read_to_string("/proc/self/maps")
            .unwrap()
            .lines()
            .filter(|s| s.contains("memfd:pulsepad-frame"))
            .count()
    };
    assert_eq!(mappings(), 1, "must exercise shared memory");
    let mut paint = |frames: u32| {
        for n in 0..frames {
            let mut buf = surface.buffer_mut().unwrap();
            buf[0] = n;
            buf.present_with_damage(&[rect(0, 0, 1, 1)]).unwrap();
        }
    };
    paint(512);
    let before = allocated();
    paint(32_768);
    let growth = allocated() as i64 - before as i64;
    println!("X11 checked 32768 frames, retained heap delta {growth} bytes");
    // The old per-frame sequence heap would retain at least 256 KiB here.
    assert!(
        growth < 64 * 1024,
        "frame synchronization grew by {growth} bytes"
    );
    drop(surface);
    assert_eq!(mappings(), 0);
}
