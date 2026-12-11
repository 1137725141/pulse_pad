use slint::winit_030::winit::window::{Window, WindowAttributes};
use std::{
    io,
    path::{Path, PathBuf},
};

pub fn default_dir() -> io::Result<PathBuf> {
    Ok(super::home()?.join("Library/Application Support/pulse_pad"))
}
pub fn autostart_path() -> io::Result<PathBuf> {
    Ok(super::home()?.join("Library/LaunchAgents/com.pulsepad.app.plist"))
}
pub fn entry(exe: &Path) -> io::Result<String> {
    super::launch_agent::plist(exe)
}
pub fn window_attributes(attrs: WindowAttributes) -> WindowAttributes {
    attrs.with_transparent(true)
}
pub fn supports_alpha(_: &Window) -> bool {
    // softbuffer's CoreGraphics path uses kCGImageAlphaNoneSkipFirst.
    false
}
// All callers run on the AppKit event thread. Keep the NSView borrow scoped
// to the live Winit handle, including during a move between displays.
pub(crate) fn with_view<T>(
    native: &Window,
    f: impl FnOnce(&objc2_app_kit::NSView) -> T,
) -> Option<T> {
    use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = native.window_handle().ok()?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return None;
    };
    Some(f(unsafe { handle.ns_view.cast().as_ref() }))
}

pub fn configure_glass(native: &Window, frameless: bool, render_scale: f64) {
    use objc2_app_kit::NSColor;
    use objc2_quartz_core::CATransaction;
    with_view(native, |view| {
        let Some(window) = view.window() else { return };
        window.setOpaque(false);
        let clear = unsafe { NSColor::clearColor() };
        window.setBackgroundColor(Some(&clear));
        window.setHasShadow(true);
        view.setWantsLayer(true);
        if let Some(layer) = unsafe { view.layer() } {
            // CoreGraphics receives opaque RGB from softbuffer. Clip its child
            // layer in AppKit points and let WindowServer composite the result.
            CATransaction::begin();
            CATransaction::setDisableActions(true);
            layer.setOpaque(false);
            layer.setCornerRadius(if frameless {
                14. * render_scale / window.backingScaleFactor()
            } else {
                0.
            });
            layer.setMasksToBounds(frameless);
            CATransaction::commit();
        }
        unsafe { window.invalidateShadow() };
    });
}

pub fn window_opacity(native: &Window, alpha: f64) {
    with_view(native, |view| {
        if let Some(window) = view.window() {
            unsafe { window.setAlphaValue(alpha) };
        }
    });
}

pub const NETWORK_EXCLUDE: &[&str] = &["lo*", "awdl*", "llw*", "anpi*", "bridge*", "gif*", "stf*"];
