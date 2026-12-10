use super::{over, HEIGHT, WIDTH};
use slint::{Color, Image, Rgba8Pixel, SharedPixelBuffer};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

const WINDOW: Duration = Duration::from_secs(60);
const LEFT: f32 = 3.5;
const RIGHT: f32 = WIDTH as f32 - 3.5;
const TOP: f32 = 3.5;
const BOTTOM: f32 = HEIGHT as f32 - 3.5;

#[derive(Default)]
pub struct History(VecDeque<(Instant, f64)>);

impl History {
    pub fn push(&mut self, now: Instant, value: f64) {
        if self.0.len() == 60 {
            self.0.pop_front();
        }
        while self
            .0
            .front()
            .is_some_and(|&(t, _)| now.duration_since(t) > WINDOW)
        {
            self.0.pop_front();
        }
        self.0.push_back((now, value.max(0.)));
    }

    #[cfg(test)]
    pub(crate) fn samples(&self) -> Vec<f64> {
        self.0.iter().map(|v| v.1).collect()
    }

    fn draw(&self, pixels: &mut [Rgba8Pixel], now: Instant, ceiling: f64, color: Color) {
        let mut points = self.0.iter().map(|&(t, sample)| {
            let age = now.duration_since(t).as_secs_f32() / WINDOW.as_secs_f32();
            let value = (sample / ceiling).clamp(0., 1.) as f32;
            (
                RIGHT - age * (RIGHT - LEFT),
                BOTTOM - value * (BOTTOM - TOP),
            )
        });
        let Some(mut last) = points.next() else {
            return;
        };
        let mut mask = [0f32; WIDTH * HEIGHT];
        for next in points {
            let (dx, dy) = (next.0 - last.0, next.1 - last.1);
            let length_squared = (dx * dx + dy * dy).max(f32::EPSILON);
            for x in
                (last.0 - 1.).floor().max(0.) as usize..((next.0 + 2.).ceil() as usize).min(WIDTH)
            {
                let px = x as f32 + 0.5;
                if last.0 <= px && px < next.0 {
                    let edge = last.1 + dy * (px - last.0) / dx;
                    for y in edge.ceil() as usize..HEIGHT {
                        let fade = ((BOTTOM + 1. - y as f32) / (BOTTOM + 1. - edge)).clamp(0., 1.);
                        over(&mut pixels[y * WIDTH + x], color, 0.24 * fade * fade);
                    }
                }
                let top = (last.1.min(next.1) - 1.5).floor().max(0.) as usize;
                let bottom = ((last.1.max(next.1) + 1.5).ceil() as usize).min(HEIGHT);
                for y in top..bottom {
                    let (qx, qy) = (px - last.0, y as f32 + 0.5 - last.1);
                    let t = ((qx * dx + qy * dy) / length_squared).clamp(0., 1.);
                    let (ex, ey) = (qx - t * dx, qy - t * dy);
                    let coverage = (1.25 - (ex * ex + ey * ey).sqrt()).clamp(0., 1.);
                    let cell = &mut mask[y * WIDTH + x];
                    *cell = cell.max(coverage);
                }
            }
            last = next;
        }
        for (dst, coverage) in pixels.iter_mut().zip(mask) {
            if coverage > 0. {
                over(dst, color, coverage);
            }
        }
        let tip = Color::from_rgb_u8(255, 255, 255).mix(&color, 0.42);
        for y in (last.1 - 3.).max(0.) as usize..((last.1 + 3.).ceil() as usize).min(HEIGHT) {
            for x in (last.0 - 3.).max(0.) as usize..((last.0 + 3.).ceil() as usize).min(WIDTH) {
                let (dx, dy) = (x as f32 + 0.5 - last.0, y as f32 + 0.5 - last.1);
                let d = (dx * dx + dy * dy).sqrt();
                over(&mut pixels[y * WIDTH + x], tip, (2.25 - d).clamp(0., 1.));
            }
        }
    }

    pub fn percent(&self, image: &mut Image, now: Instant, color: Color) {
        let mut buffer = SharedPixelBuffer::new(WIDTH as u32, HEIGHT as u32);
        self.draw(buffer.make_mut_slice(), now, 100., color);
        publish(image, buffer);
    }

    pub fn network(
        series: &[History; 2],
        image: &mut Image,
        now: Instant,
        upload: Color,
        download: Color,
    ) {
        let ceiling = series
            .iter()
            .flat_map(|h| h.0.iter().map(|v| v.1))
            .fold(1024., f64::max)
            * 1.1;
        let mut buffer = SharedPixelBuffer::new(WIDTH as u32, HEIGHT as u32);
        for (history, color) in series.iter().zip([upload, download]) {
            history.draw(buffer.make_mut_slice(), now, ceiling, color);
        }
        publish(image, buffer);
    }
}

// Idle links and nearly flat memory usage often rasterize to exactly the
// previous pixels. Preserve image identity to avoid dirtying the window.
fn publish(image: &mut Image, buffer: SharedPixelBuffer<Rgba8Pixel>) {
    if image
        .to_rgba8_premultiplied()
        .is_some_and(|old| old.as_bytes() == buffer.as_bytes())
    {
        return;
    }
    *image = Image::from_rgba8_premultiplied(buffer);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_is_seconds_not_samples() {
        let t = Instant::now();
        let mut h = History::default();
        for i in 0..=31 {
            h.push(t + Duration::from_secs(i * 2), i as f64);
        }
        assert_eq!(h.0.len(), 31);
        assert_eq!(h.0.front().unwrap().1, 1.);
    }

    #[test]
    fn traces_preserve_both_colors_and_fade_to_transparent() {
        let start = Instant::now();
        let now = start + WINDOW;
        let mut pixels = vec![Rgba8Pixel::default(); WIDTH * HEIGHT];
        for (value, color) in [
            (75., Color::from_rgb_u8(0, 255, 0)),
            (25., Color::from_rgb_u8(0, 0, 255)),
        ] {
            let mut h = History::default();
            h.push(start, value);
            h.push(now, value);
            h.draw(&mut pixels, now, 100., color);
        }
        let column = |y: usize| pixels[y * WIDTH + 36];
        assert!(column(12).g > 180);
        assert!(column(29).b > 180);
        assert!(column(17).a > column(25).a);
        assert_eq!(column(41).a, 0);
        assert_eq!(pixels[0].a, 0);
    }
}
