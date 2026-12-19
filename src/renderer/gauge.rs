use super::{over, HEIGHT, WIDTH};
use slint::{Color, Image, Rgba8Pixel, SharedPixelBuffer};
use std::f32::consts::TAU;

fn raster(
    percent: f32,
    accent: Color,
    track: Color,
    scale: usize,
) -> SharedPixelBuffer<Rgba8Pixel> {
    ring(
        percent,
        accent,
        track,
        (WIDTH * scale, HEIGHT * scale),
        17.8 * scale as f32,
        1.9 * scale as f32,
    )
}

pub fn countdown(fraction: f32, scale: f32) -> Image {
    // The pill tints the alpha mask according to the timer state.
    let white = Color::from_rgb_u8(255, 255, 255);
    let side = (18. * scale).round().clamp(1., 36.) as usize;
    let factor = side as f32 / 18.;
    Image::from_rgba8_premultiplied(ring(
        fraction * 100.,
        white,
        Color::from_argb_u8(29, 255, 255, 255),
        (side, side),
        7.5 * factor,
        0.8 * factor,
    ))
}

fn ring(
    percent: f32,
    accent: Color,
    track: Color,
    (width, height): (usize, usize),
    radius: f32,
    half_stroke: f32,
) -> SharedPixelBuffer<Rgba8Pixel> {
    let mut image = SharedPixelBuffer::new(width as u32, height as u32);
    let highlight = super::highlight(accent);
    let edge = half_stroke + 0.5;
    let end = TAU * percent.clamp(0., 100.) / 100.;
    let cap = (radius * end.sin(), -radius * end.cos());
    for (i, px) in image.make_mut_slice().iter_mut().enumerate() {
        let x = (i % width) as f32 + 0.5 - width as f32 / 2.;
        let y = (i / width) as f32 + 0.5 - height as f32 / 2.;
        let radial = (x.hypot(y) - radius).abs();
        if radial > edge {
            continue;
        }
        over(px, track, edge - radial);
        if end > 0. {
            let angle = x.atan2(-y).rem_euclid(TAU);
            let distance = if angle <= end {
                radial
            } else {
                x.hypot(y + radius).min((x - cap.0).hypot(y - cap.1))
            };
            let t = ((x - y) / (3. * radius) + 0.5).clamp(0., 1.);
            let lit = highlight.mix(&accent, 0.28 * t);
            over(px, lit, edge - distance);
        }
    }
    image
}

pub fn image(percent: f32, accent: Color, track: Color, scale: usize) -> Image {
    Image::from_rgba8_premultiplied(raster(percent, accent, track, scale))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn focus_ring_matches_compact_pixels_and_caps_at_retina() {
        for (scale, side) in [(0.85, 15), (1., 18), (1.7, 31), (2., 36), (3., 36)] {
            let size = countdown(0.5, scale).size();
            assert_eq!((size.width, size.height), (side, side));
        }
    }

    #[test]
    fn arc_starts_at_noon_and_fills_clockwise() {
        let color = Color::from_rgb_u8(45, 200, 128);
        let track = Color::from_argb_u8(29, 255, 255, 255);
        let alpha = |percent: f32, x: usize, y: usize| {
            raster(percent, color, track, 1).as_slice()[y * WIDTH + x].a
        };
        assert!(alpha(25., 57, 20) > 200);
        assert_eq!(alpha(25., 22, 20), alpha(0., 22, 20));
        assert!(alpha(100., 22, 20) > 200);
        assert_eq!(alpha(100., 40, 21), 0);
        let retina = raster(25., color, track, 2);
        assert_eq!((retina.width(), retina.height()), (160, 84));
        let row = &retina.as_slice()[41 * 160..42 * 160];
        assert!(row[115].a > 230 && row[80].a == 0);
        assert!(row[117..121].iter().any(|p| p.a > 0 && p.a < 220));
    }
}
