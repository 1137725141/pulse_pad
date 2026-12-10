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

    // Fixed subpixel coordinates keep timer jitter below a visible pixel from
    // invalidating a flat trace. Collinear horizontal runs need two endpoints.
    fn trace(&self, now: Instant, ceiling: f64, color: Color) -> Trace {
        let mut points = Vec::with_capacity(self.0.len());
        for &(t, sample) in &self.0 {
            let age = now.duration_since(t).as_secs_f32() / WINDOW.as_secs_f32();
            let x = RIGHT - age * (RIGHT - LEFT);
            let y = BOTTOM - (sample / ceiling).clamp(0., 1.) as f32 * (BOTTOM - TOP);
            let point = ((x * 8.).round() as i16, (y * 8.).round() as i16);
            match points.as_mut_slice() {
                [.., (_, a), last] if *a == point.1 && last.1 == point.1 => *last = point,
                _ => points.push(point),
            }
        }
        Trace { points, color }
    }
}

#[derive(PartialEq)]
struct Trace {
    points: Vec<(i16, i16)>,
    color: Color,
}

impl Trace {
    fn draw(&self, pixels: &mut [Rgba8Pixel], top_row: usize) {
        let height = pixels.len() / WIDTH;
        let bottom_edge = BOTTOM - top_row as f32;
        let color = self.color;
        let mut points = self
            .points
            .iter()
            .map(|&(x, y)| (f32::from(x) / 8., f32::from(y) / 8. - top_row as f32));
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
                    for y in edge.ceil() as usize..height {
                        let fade = ((bottom_edge + 1. - y as f32) / (bottom_edge + 1. - edge))
                            .clamp(0., 1.);
                        over(&mut pixels[y * WIDTH + x], color, 0.24 * fade * fade);
                    }
                }
                let top = (last.1.min(next.1) - 1.5).floor().max(0.) as usize;
                let bottom = ((last.1.max(next.1) + 1.5).ceil() as usize).min(height);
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
        for y in (last.1 - 3.).max(0.) as usize..((last.1 + 3.).ceil() as usize).min(height) {
            for x in (last.0 - 3.).max(0.) as usize..((last.0 + 3.).ceil() as usize).min(WIDTH) {
                let (dx, dy) = (x as f32 + 0.5 - last.0, y as f32 + 0.5 - last.1);
                let d = (dx * dx + dy * dy).sqrt();
                over(&mut pixels[y * WIDTH + x], tip, (2.25 - d).clamp(0., 1.));
            }
        }
    }
}

// Remember geometry before allocating or touching a single output pixel. Two
// network traces share a cache so a change to either repaints both together.
#[derive(Default)]
pub struct Plot {
    last: Vec<Trace>,
}

impl Plot {
    fn publish(&mut self, image: &mut Image, traces: Vec<Trace>) {
        if image.size().width > 0 && traces == self.last {
            return;
        }
        // Omit fully transparent scanlines from the Slint item bounds. This
        // also avoids repainting the glass behind empty parts of an idle graph.
        let min_y = traces
            .iter()
            .flat_map(|t| t.points.iter().map(|&(_, y)| y))
            .min()
            .unwrap_or(0);
        let top = ((min_y / 8 - 3).max(0) as usize / 4) * 4;
        let mut buffer = SharedPixelBuffer::new(WIDTH as u32, (HEIGHT - top) as u32);
        for trace in &traces {
            trace.draw(buffer.make_mut_slice(), top);
        }
        self.last = traces;
        if !image
            .to_rgba8_premultiplied()
            .is_some_and(|old| old.as_bytes() == buffer.as_bytes())
        {
            *image = Image::from_rgba8_premultiplied(buffer);
        }
    }

    pub fn percent(&mut self, series: &History, image: &mut Image, now: Instant, color: Color) {
        self.publish(image, vec![series.trace(now, 100., color)]);
    }

    pub fn network(
        &mut self,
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
        self.publish(
            image,
            vec![
                series[0].trace(now, ceiling, upload),
                series[1].trace(now, ceiling, download),
            ],
        );
    }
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
    fn constant_full_window_reuses_the_image_and_preserves_coverage() {
        let start = Instant::now();
        let mut h = History::default();
        let color = Color::from_rgb_u8(45, 212, 191);
        let mut plot = Plot::default();
        let mut image = Image::default();
        for i in 0..60 {
            h.push(start + Duration::from_secs(i), 50.);
        }
        plot.percent(&h, &mut image, start + Duration::from_secs(59), color);
        let first = image.clone();
        let mut full = vec![Rgba8Pixel::default(); WIDTH * HEIGHT];
        plot.last[0].draw(&mut full, 0);
        let offset = WIDTH * (HEIGHT - image.size().height as usize);
        assert!(offset > 0 && full[..offset].iter().all(|p| p.a == 0));
        assert_eq!(
            &full[offset..],
            image.to_rgba8_premultiplied().unwrap().as_slice()
        );
        assert_eq!(plot.last[0].points.len(), 2);
        h.push(start + WINDOW, 50.);
        plot.percent(&h, &mut image, start + WINDOW, color);
        assert_eq!(image, first);
        h.push(start + WINDOW + Duration::from_secs(1), 80.);
        plot.percent(
            &h,
            &mut image,
            start + WINDOW + Duration::from_secs(1),
            color,
        );
        assert_ne!(image, first);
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
            h.trace(now, 100., color).draw(&mut pixels, 0);
        }
        let column = |y: usize| pixels[y * WIDTH + 36];
        assert!(column(12).g > 180);
        assert!(column(29).b > 180);
        assert!(column(17).a > column(25).a);
        assert_eq!(column(41).a, 0);
        assert_eq!(pixels[0].a, 0);
    }
}
