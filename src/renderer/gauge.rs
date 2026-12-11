use super::{over, HEIGHT, WIDTH};
use slint::{Color, Image, Rgba8Pixel, SharedPixelBuffer};
use std::f32::consts::TAU;

fn raster(percent: f32, accent: Color, scale: usize) -> SharedPixelBuffer<Rgba8Pixel> {
    let width = WIDTH * scale;
    let mut image = SharedPixelBuffer::new(width as u32, (HEIGHT * scale) as u32);
    let factor = scale as f32;
    let edge = 1.9 * factor + 0.5;
    let radius = 17.8 * factor;
    let end = TAU * percent.clamp(0., 100.) / 100.;
    let cap = (radius * end.sin(), -radius * end.cos());
    let track = Color::from_argb_u8(29, 255, 255, 255);
    for (i, px) in image.make_mut_slice().iter_mut().enumerate() {
        let x = (i % width) as f32 + 0.5 - width as f32 / 2.;
        let y = (i / width) as f32 + 0.5 - HEIGHT as f32 * factor / 2.;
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
            let lit = Color::from_rgb_u8(255, 255, 255).mix(&accent, 0.28 * t);
            over(px, lit, edge - distance);
        }
    }
    image
}

pub fn image(percent: f32, accent: Color, scale: usize) -> Image {
    Image::from_rgba8_premultiplied(raster(percent, accent, scale))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arc_starts_at_noon_and_fills_clockwise() {
        let color = Color::from_rgb_u8(45, 200, 128);
        let alpha = |percent: f32, x: usize, y: usize| {
            raster(percent, color, 1).as_slice()[y * WIDTH + x].a
        };
        assert!(alpha(25., 57, 20) > 200);
        assert_eq!(alpha(25., 22, 20), alpha(0., 22, 20));
        assert!(alpha(100., 22, 20) > 200);
        assert_eq!(alpha(100., 40, 21), 0);
        let retina = raster(25., color, 2);
        assert_eq!((retina.width(), retina.height()), (160, 84));
        let row = &retina.as_slice()[41 * 160..42 * 160];
        assert!(row[115].a > 230 && row[80].a == 0);
        assert!(row[117..121].iter().any(|p| p.a > 0 && p.a < 220));
    }
}
