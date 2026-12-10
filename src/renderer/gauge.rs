use super::{over, HEIGHT, WIDTH};
use slint::{Color, Image, Rgba8Pixel, SharedPixelBuffer};
use std::f32::consts::TAU;

fn raster(percent: f32, accent: Color) -> SharedPixelBuffer<Rgba8Pixel> {
    let mut image = SharedPixelBuffer::new(WIDTH as u32, HEIGHT as u32);
    let radius = 17.8;
    let end = TAU * percent.clamp(0., 100.) / 100.;
    let cap = (radius * end.sin(), -radius * end.cos());
    let track = Color::from_argb_u8(29, 255, 255, 255);
    for (i, px) in image.make_mut_slice().iter_mut().enumerate() {
        let x = (i % WIDTH) as f32 + 0.5 - WIDTH as f32 / 2.;
        let y = (i / WIDTH) as f32 + 0.5 - HEIGHT as f32 / 2.;
        let radial = (x.hypot(y) - radius).abs();
        if radial > 2.4 {
            continue;
        }
        over(px, track, 2.4 - radial);
        if end > 0. {
            let angle = x.atan2(-y).rem_euclid(TAU);
            let distance = if angle <= end {
                radial
            } else {
                x.hypot(y + radius).min((x - cap.0).hypot(y - cap.1))
            };
            let t = ((x - y) / (3. * radius) + 0.5).clamp(0., 1.);
            let lit = Color::from_rgb_u8(255, 255, 255).mix(&accent, 0.28 * t);
            over(px, lit, 2.4 - distance);
        }
    }
    image
}

pub fn image(percent: f32, accent: Color) -> Image {
    Image::from_rgba8_premultiplied(raster(percent, accent))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arc_starts_at_noon_and_fills_clockwise() {
        let color = Color::from_rgb_u8(45, 200, 128);
        let alpha =
            |percent: f32, x: usize, y: usize| raster(percent, color).as_slice()[y * WIDTH + x].a;
        assert!(alpha(25., 57, 20) > 200);
        assert_eq!(alpha(25., 22, 20), alpha(0., 22, 20));
        assert!(alpha(100., 22, 20) > 200);
        assert_eq!(alpha(100., 40, 21), 0);
    }
}
