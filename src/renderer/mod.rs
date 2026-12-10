pub mod gauge;
pub mod notes_font;
pub mod sparkline;

use slint::winit_030::winit::{
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};
use slint::{Color, Rgba8Pixel};
use x11rb::{connection::Connection, protocol::xproto::ConnectionExt};

/// Winit's X11 surface carries ARGB pixels when the screen has a compositor.
/// The pinned softbuffer Wayland backend requests an opaque XRGB shm buffer.
pub fn supports_alpha(window: &Window) -> bool {
    let Ok(handle) = window.window_handle() else {
        return false;
    };
    let id = match handle.as_raw() {
        RawWindowHandle::Xlib(h) => h.window as u32,
        RawWindowHandle::Xcb(h) => h.window.get(),
        _ => return false,
    };
    x11_has_compositor(id).unwrap_or(false)
}

fn x11_has_compositor(window: u32) -> Option<bool> {
    let (connection, _) = x11rb::connect(None).ok()?;
    let geometry = connection.get_geometry(window).ok()?.reply().ok()?;
    let screen = connection
        .setup()
        .roots
        .iter()
        .position(|s| s.root == geometry.root)?;
    let selection = format!("_NET_WM_CM_S{screen}");
    let atom = connection
        .intern_atom(true, selection.as_bytes())
        .ok()?
        .reply()
        .ok()?
        .atom;
    if geometry.depth != 32 || atom == x11rb::NONE {
        return Some(false);
    }
    let owner = connection
        .get_selection_owner(atom)
        .ok()?
        .reply()
        .ok()?
        .owner;
    Some(owner != x11rb::NONE)
}

pub const WIDTH: usize = 80;
pub const HEIGHT: usize = 42;

/// Source-over onto a premultiplied linear array of RGBA8 pixels.
fn over(dst: &mut Rgba8Pixel, color: Color, coverage: f32) {
    let alpha = (coverage.clamp(0., 1.) * f32::from(color.alpha())).round() as u16;
    let blend = |src: u8, old: u8| {
        ((u16::from(src) * alpha + u16::from(old) * (255 - alpha) + 127) / 255) as u8
    };
    *dst = Rgba8Pixel {
        r: blend(color.red(), dst.r),
        g: blend(color.green(), dst.g),
        b: blend(color.blue(), dst.b),
        a: blend(255, dst.a),
    };
}
