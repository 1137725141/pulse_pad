use crate::{App, WinitWindowAccessor};
use slint::{ComponentHandle, PhysicalSize};

/// The layout always uses 320 design units. Only this boundary converts it to pixels.
pub fn frame_pixels(height: f32, scale: f32) -> PhysicalSize {
    PhysicalSize::new(
        (320. * scale).round() as u32,
        (height * scale).round() as u32,
    )
}

pub fn apply_scale(ui: &App, native_scale: f64) -> PhysicalSize {
    let base = std::env::var("SLINT_SCALE_FACTOR")
        .ok()
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|n| n.is_finite() && *n > 0.)
        .unwrap_or(native_scale);
    let scale = (base * f64::from(ui.get_ui_scale_percent()) / 100.) as f32;
    let window = ui.window();
    if window.scale_factor() != scale {
        window.dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged {
            scale_factor: scale,
        });
        // Winit acknowledges the physical resize asynchronously. A redraw can
        // arrive first, so express the still-current buffer in the new units.
        window.dispatch_event(slint::platform::WindowEvent::Resized {
            size: window.size().to_logical(scale),
        });
    }
    #[cfg(target_os = "macos")]
    window.with_winit_window(|native| {
        crate::platform::configure_glass(native, ui.get_frameless(), scale.into());
    });
    resize(window, ui.get_frame_height())
}

/// Update both the native hints and the drawable with the same physical size.
/// Slint's automatic preferred-size path sends a Winit LogicalSize, which the
/// OS would convert using screen DPI alone after a compact-mode page change.
pub fn resize(window: &slint::Window, height: f32) -> PhysicalSize {
    let size = frame_pixels(height, window.scale_factor());
    #[cfg(target_os = "macos")]
    if window.with_winit_window(|native| {
        crate::platform::set_content_limits(native, size);
        // AppKit can apply the new bounds synchronously. The frame-height
        // callback can also follow an explicit Mini/scale resize.
        let actual = native.inner_size();
        (actual.width, actual.height) == (size.width, size.height)
    }) == Some(true)
        && window.size() == size
    {
        return size;
    }
    #[cfg(not(target_os = "macos"))]
    window.with_winit_window(|native| {
        let pixels = crate::winit::dpi::PhysicalSize::new(size.width, size.height);
        native.set_min_inner_size(Some(pixels));
        native.set_max_inner_size(Some(pixels));
    });
    window.set_size(size);
    size
}
