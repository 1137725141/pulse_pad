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
    // The software layer consumes Slint's premultiplied ARGB pixels.
    true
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
    Some(objc2::rc::autoreleasepool(|_| {
        f(unsafe { handle.ns_view.cast().as_ref() })
    }))
}

pub fn configure_glass(native: &Window, frameless: bool, render_scale: f64) {
    use objc2_app_kit::NSColor;
    use objc2_quartz_core::CATransaction;
    with_view(native, |view| {
        let Some(window) = view.window() else { return };
        if unsafe { window.isOpaque() || window.backgroundColor().alphaComponent() != 0. } {
            window.setOpaque(false);
            let clear = unsafe { NSColor::clearColor() };
            window.setBackgroundColor(Some(&clear));
        }
        if !window.hasShadow() {
            window.setHasShadow(true);
        }
        if !unsafe { view.wantsLayer() } {
            view.setWantsLayer(true);
        }
        let Some(layer) = (unsafe { view.layer() }) else {
            return;
        };
        let radius = if frameless {
            14. * render_scale / window.backingScaleFactor()
        } else {
            0.
        };
        if !layer.isOpaque() && layer.masksToBounds() == frameless && layer.cornerRadius() == radius
        {
            return;
        }
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        layer.setOpaque(false);
        layer.setCornerRadius(radius);
        layer.setMasksToBounds(frameless);
        CATransaction::commit();
        unsafe { window.invalidateShadow() };
    });
}

/// Winit's two Cocoa size-hint setters each call setContentSize as well.
pub fn set_content_limits(native: &Window, pixels: slint::PhysicalSize) {
    with_view(native, |view| {
        let Some(window) = view.window() else { return };
        let scale = window.backingScaleFactor();
        let mut points = view.bounds().size;
        points.width = f64::from(pixels.width) / scale;
        points.height = f64::from(pixels.height) / scale;
        unsafe {
            if window.contentMinSize() != points {
                window.setContentMinSize(points);
            }
            if window.contentMaxSize() != points {
                window.setContentMaxSize(points);
            }
        }
    });
}

pub const NETWORK_EXCLUDE: &[&str] = &["lo*", "awdl*", "llw*", "anpi*", "bridge*", "gif*", "stf*"];

pub fn open_folder(path: PathBuf, ui: slint::Weak<crate::App>) {
    use objc2::{
        class, msg_send, msg_send_id,
        rc::{autoreleasepool, Retained},
        runtime::AnyObject,
    };
    use std::os::unix::ffi::OsStrExt;
    // Use the native file representation so non-UTF-8 names are preserved.
    // NSWorkspace runs on the AppKit event thread and owns no retained URL.
    let ok = std::ffi::CString::new(path.as_os_str().as_bytes()).is_ok_and(|p| {
        autoreleasepool(|_| unsafe {
            let ws: Retained<AnyObject> = msg_send_id![class!(NSWorkspace), sharedWorkspace];
            let url: Option<Retained<AnyObject>> = msg_send_id![
                class!(NSURL),
                fileURLWithFileSystemRepresentation: p.as_ptr()
                isDirectory: true
                relativeToURL: std::ptr::null::<AnyObject>()
            ];
            url.is_some_and(|url| {
                let opened: bool = msg_send![&*ws, openURL: &*url];
                opened
            })
        })
    });
    if !ok {
        if let Some(ui) = ui.upgrade() {
            ui.invoke_folder_error();
        }
    }
}

pub fn open_website(link: &'static str, ui: slint::Weak<crate::App>) {
    use objc2::{
        class, msg_send, msg_send_id,
        rc::{autoreleasepool, Retained},
        runtime::AnyObject,
    };
    let ok = autoreleasepool(|_| unsafe {
        let ws: Retained<AnyObject> = msg_send_id![class!(NSWorkspace), sharedWorkspace];
        let address = objc2_foundation::NSString::from_str(link);
        let url: Option<Retained<AnyObject>> =
            msg_send_id![class!(NSURL), URLWithString: &*address];
        url.is_some_and(|url| {
            let opened: bool = msg_send![&*ws, openURL: &*url];
            opened
        })
    });
    if let Some(ui) = ui.upgrade() {
        crate::about::opened(&ui, link, ok);
    }
}
