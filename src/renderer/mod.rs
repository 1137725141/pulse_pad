pub mod gauge;
pub mod notes_font;
pub mod sparkline;

use slint::{Color, Rgba8Pixel};

pub const WIDTH: usize = 80;
pub const HEIGHT: usize = 42;

// Keep a logical 80 × 42 slot on every display; at most 160 × 84 physical pixels.
pub fn raster_scale(window_scale: f32) -> usize {
    if window_scale > 1.0 {
        2
    } else {
        1
    }
}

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
