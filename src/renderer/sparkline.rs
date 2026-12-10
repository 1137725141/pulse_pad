use slint::{Color, Image, Rgba8Pixel, SharedPixelBuffer};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

const W: usize = 76;
const H: usize = 42;
const WINDOW: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct History(VecDeque<(Instant, f64)>);

impl History {
    pub fn push(&mut self, now: Instant, value: f64) {
        self.0.push_back((now, value.max(0.)));
        while self
            .0
            .front()
            .is_some_and(|&(t, _)| now.duration_since(t) > WINDOW)
        {
            self.0.pop_front();
        }
    }

    pub fn image(&self, now: Instant, fixed_max: Option<f64>, color: Color) -> Image {
        let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(W as u32, H as u32);
        let pixels = buffer.make_mut_slice();
        let max =
            fixed_max.unwrap_or_else(|| self.0.iter().map(|v| v.1).fold(1024., f64::max) * 1.1);
        let points: Vec<(f64, f64)> = self
            .0
            .iter()
            .map(|&(t, v)| {
                let x = 73.5 - now.duration_since(t).as_secs_f64() * 71. / 60.;
                (x, 37.5 - 33. * (v / max).clamp(0., 1.))
            })
            .collect();
        let mut segment = 0;
        for x in 0..W {
            let px = x as f64 + 0.5;
            while segment + 1 < points.len() && points[segment + 1].0 < px {
                segment += 1;
            }
            let edge = points.get(segment).zip(points.get(segment + 1)).and_then(
                |(&(x1, y1), &(x2, y2))| {
                    (x1 <= px && px <= x2 && x2 > x1)
                        .then(|| y1 + (y2 - y1) * (px - x1) / (x2 - x1))
                },
            );
            for y in 0..H {
                let py = y as f64 + 0.5;
                let mut alpha: f64 = if (y == 11 || y == 24 || y == 37) && x % 4 == 0 {
                    0.16
                } else {
                    0.
                };
                if edge.is_some_and(|yy| py > yy && py <= 38.) {
                    alpha = alpha.max(0.04 + 0.27 * (38. - py) / 34.);
                }
                // Distance to nearby segments gives subpixel coverage even on steep slopes.
                let start = segment.saturating_sub(3);
                let end = (segment + 4).min(points.len());
                for pair in points[start..end].windows(2) {
                    let ((ax, ay), (bx, by)) = (pair[0], pair[1]);
                    let (dx, dy) = (bx - ax, by - ay);
                    let u = (((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy).max(1e-9))
                        .clamp(0., 1.);
                    alpha = alpha
                        .max((1.45 - (px - ax - u * dx).hypot(py - ay - u * dy)).clamp(0., 1.));
                }
                if let Some(&(lx, ly)) = points.last() {
                    alpha = alpha.max((2.1 - (px - lx).hypot(py - ly)).clamp(0., 1.));
                }
                pixels[y * W + x] = Rgba8Pixel {
                    r: color.red(),
                    g: color.green(),
                    b: color.blue(),
                    a: (alpha * 255.) as u8,
                };
            }
        }
        Image::from_rgba8(buffer)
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
}
