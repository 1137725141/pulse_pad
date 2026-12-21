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
pub struct History {
    // A break belongs to the first point *after* an interruption.
    samples: VecDeque<(Instant, f64, bool)>,
    interrupted: bool,
}

impl History {
    pub fn interrupt(&mut self) {
        self.interrupted = true;
    }
    pub fn peak(&self) -> Option<f64> {
        self.samples.iter().map(|v| v.1).reduce(f64::max)
    }
    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }
    pub fn prune(&mut self, now: Instant) {
        while self
            .samples
            .front()
            .is_some_and(|v| now.duration_since(v.0) > WINDOW)
        {
            self.samples.pop_front();
        }
    }
    pub fn push(&mut self, now: Instant, value: f64) {
        self.prune(now);
        // Rapid remote replies can fall in the same sampling slot.
        let mut gap = std::mem::take(&mut self.interrupted);
        if self
            .samples
            .back()
            .is_some_and(|p| now.duration_since(p.0) < Duration::from_millis(500))
        {
            gap |= self.samples.pop_back().unwrap().2;
        }
        // Only interrupted series need gap handling. Regular five-second
        // samples from a hidden window are continuous measurements.
        gap &= self
            .samples
            .back()
            .is_some_and(|p| now.duration_since(p.0) > Duration::from_secs(4));
        self.samples.push_back((now, value.max(0.), gap));
    }

    #[cfg(test)]
    pub(crate) fn samples(&self) -> Vec<f64> {
        self.samples.iter().map(|v| v.1).collect()
    }

    // A lone sample before a break has no slope. Keep the live point only:
    // old isolated dots must not squash the useful part of a warming plot.
    fn visible(&self) -> impl Iterator<Item = &(Instant, f64, bool)> {
        self.samples.iter().enumerate().filter_map(|(i, p)| {
            let isolated = (i == 0 || p.2) && self.samples.get(i + 1).is_some_and(|next| next.2);
            (!isolated).then_some(p)
        })
    }

    fn span(&self, now: Instant) -> f32 {
        self.visible()
            .next()
            .map_or(WINDOW, |v| now.saturating_duration_since(v.0))
            .min(WINDOW)
            .as_secs_f32()
            .max(1.)
    }

    // The hover cursor and rasterizer share the same warm-up span. Never
    // interpolate invented samples, particularly across sleep or an outage.
    pub fn nearest(&self, now: Instant, x: f32) -> Option<Instant> {
        let span = self.span(now);
        let x = x.clamp(LEFT, RIGHT);
        let mut previous = None;
        let mut best = None;
        let mut distance = f32::MAX;
        for &(t, _, gap) in self.visible() {
            let px = RIGHT - now.saturating_duration_since(t).as_secs_f32() / span * (RIGHT - LEFT);
            if previous.is_none() && x < px - 1.5 {
                return None;
            }
            if gap && previous.is_some_and(|last| x > last + 1.5) && x < px - 1.5 {
                return None;
            }
            let d = (px - x).abs();
            if d <= distance {
                best = Some(t);
                distance = d;
            }
            previous = Some(px);
        }
        if previous.is_some_and(|last| x > last + 1.5) {
            return None;
        }
        best
    }

    pub fn read(&self, now: Instant, at: Instant) -> Option<(f32, f64)> {
        let value = self.visible().find(|v| v.0 == at)?.1;
        let x = RIGHT
            - now.saturating_duration_since(at).as_secs_f32() / self.span(now) * (RIGHT - LEFT);
        Some((x, value))
    }

    // Fixed subpixel coordinates keep timer jitter below a visible pixel from
    // invalidating a flat trace. Collinear horizontal runs need two endpoints.
    fn write_trace(&self, now: Instant, ceiling: f64, color: Color, out: &mut Trace) {
        out.color = color;
        let points = &mut out.points;
        let breaks = &mut out.breaks;
        points.clear();
        breaks.clear();
        // Use the history already available during warm-up; timestamps retain
        // their relative spacing and the full window never exceeds 60 seconds.
        let span = self.span(now);
        for &(t, sample, gap) in self.visible() {
            if gap && !points.is_empty() {
                breaks.push(points.len());
            }
            let age = now.duration_since(t).as_secs_f32() / span;
            let x = RIGHT - age * (RIGHT - LEFT);
            let y = BOTTOM - (sample / ceiling).clamp(0., 1.) as f32 * (BOTTOM - TOP);
            let point = ((x * 8.).round() as i16, (y * 8.).round() as i16);
            match &mut points[breaks.last().copied().unwrap_or(0)..] {
                [.., (_, a), last] if *a == point.1 && last.1 == point.1 => *last = point,
                _ => points.push(point),
            }
        }
    }

    #[cfg(test)]
    fn trace(&self, now: Instant, ceiling: f64, color: Color) -> Trace {
        let mut trace = Trace::default();
        self.write_trace(now, ceiling, color, &mut trace);
        trace
    }
}

#[derive(Default, PartialEq)]
struct Trace {
    points: Vec<(i16, i16)>,
    breaks: Vec<usize>,
    color: Color,
}

impl Trace {
    fn draw(&self, pixels: &mut [Rgba8Pixel], top_row: usize, scale: usize, mask: &mut [u8]) {
        self.draw_in(pixels, top_row, scale, mask, WIDTH, BOTTOM);
    }

    fn draw_in(
        &self,
        pixels: &mut [Rgba8Pixel],
        top_row: usize,
        scale: usize,
        mask: &mut [u8],
        logical_width: usize,
        bottom: f32,
    ) {
        let width = logical_width * scale;
        let height = pixels.len() / width;
        let factor = scale as f32;
        let bottom_edge = (bottom - top_row as f32) * factor;
        let stroke = 0.75 * factor + 0.5;

        let color = self.color;
        let mut points = self.points.iter().map(|&(x, y)| {
            (
                f32::from(x) * factor / 8.,
                (f32::from(y) / 8. - top_row as f32) * factor,
            )
        });
        let Some(mut last) = points.next() else {
            return;
        };
        mask.fill(0);
        let mut breaks = self.breaks.iter().copied().peekable();
        for (i, next) in points.enumerate() {
            if breaks.peek() == Some(&(i + 1)) {
                breaks.next();
                last = next;
                continue;
            }
            let (dx, dy) = (next.0 - last.0, next.1 - last.1);
            let length_squared = (dx * dx + dy * dy).max(f32::EPSILON);
            for x in (last.0 - stroke).floor().max(0.) as usize
                ..((next.0 + stroke).ceil() as usize).min(width)
            {
                let px = x as f32 + 0.5;
                if last.0 <= px && px < next.0 {
                    let edge = last.1 + dy * (px - last.0) / dx;
                    for y in edge.ceil() as usize..height {
                        let fade = ((bottom_edge + 1. - y as f32) / (bottom_edge + 1. - edge))
                            .clamp(0., 1.);
                        over(&mut pixels[y * width + x], color, 0.24 * fade * fade);
                    }
                }
                let top = (last.1.min(next.1) - stroke).floor().max(0.) as usize;
                let bottom = ((last.1.max(next.1) + stroke).ceil() as usize).min(height);
                for y in top..bottom {
                    let (qx, qy) = (px - last.0, y as f32 + 0.5 - last.1);
                    let t = ((qx * dx + qy * dy) / length_squared).clamp(0., 1.);
                    let (ex, ey) = (qx - t * dx, qy - t * dy);
                    let coverage =
                        ((stroke - (ex * ex + ey * ey).sqrt()).clamp(0., 1.) * 255.).round() as u8;
                    let cell = &mut mask[y * width + x];
                    *cell = (*cell).max(coverage);
                }
            }
            last = next;
        }
        for (dst, &coverage) in pixels.iter_mut().zip(mask.iter()) {
            if coverage > 0 {
                over(dst, color, f32::from(coverage) / 255.);
            }
        }
        self.tip(pixels, scale, last, width);
    }
    fn tip(&self, pixels: &mut [Rgba8Pixel], scale: usize, last: (f32, f32), width: usize) {
        let height = pixels.len() / width;
        let tip_radius = 1.75 * scale as f32 + 0.5;
        let color = self.color;
        let tip = super::highlight(color).mix(&color, 0.36);
        for y in (last.1 - tip_radius).max(0.) as usize
            ..((last.1 + tip_radius).ceil() as usize).min(height)
        {
            for x in (last.0 - tip_radius).max(0.) as usize
                ..((last.0 + tip_radius).ceil() as usize).min(width)
            {
                let (dx, dy) = (x as f32 + 0.5 - last.0, y as f32 + 0.5 - last.1);
                let d = (dx * dx + dy * dy).sqrt();
                over(
                    &mut pixels[y * width + x],
                    tip,
                    (tip_radius - d).clamp(0., 1.),
                );
            }
        }
    }
}

// Remember geometry before allocating or touching a single output pixel. Two
// network traces share a cache so a change to either repaints both together.
#[derive(Default)]
pub struct Plot {
    last: Vec<Trace>,
    // Alternate two small sets of coordinates. On unchanged samples, keep
    // both the bitmap and the scratch allocations for the next tick.
    next: Vec<Trace>,
    coverage: Vec<u8>,
}

impl Plot {
    fn publish<const N: usize>(
        &mut self,
        image: &mut Image,
        inputs: [(&History, Color); N],
        now: Instant,
        ceiling: f64,
        scale: usize,
    ) {
        self.next.resize_with(N, Trace::default);
        for ((history, color), trace) in inputs.into_iter().zip(&mut self.next) {
            history.write_trace(now, ceiling, color, trace);
        }
        let width = (WIDTH * scale) as u32;
        if image.size().width == width && self.next == self.last {
            return;
        }
        // Omit fully transparent scanlines from the Slint item bounds. This
        // also avoids repainting the glass behind empty parts of an idle graph.
        let min_y = self
            .next
            .iter()
            .flat_map(|t| t.points.iter().map(|&(_, y)| y))
            .min()
            .unwrap_or(0);
        let top = ((min_y / 8 - 3).max(0) as usize / 4) * 4;
        let mut buffer = SharedPixelBuffer::new(width, ((HEIGHT - top) * scale) as u32);
        self.coverage.resize(buffer.as_slice().len(), 0);
        for trace in &self.next {
            trace.draw(buffer.make_mut_slice(), top, scale, &mut self.coverage);
        }
        std::mem::swap(&mut self.next, &mut self.last);
        if !image
            .to_rgba8_premultiplied()
            .is_some_and(|old| old.width() == width && old.as_bytes() == buffer.as_bytes())
        {
            *image = Image::from_rgba8_premultiplied(buffer);
        }
    }

    pub fn percent(
        &mut self,
        series: &History,
        image: &mut Image,
        now: Instant,
        color: Color,
        scale: usize,
    ) {
        self.publish(image, [(series, color)], now, 100., scale);
    }

    pub fn relative(
        &mut self,
        series: &History,
        image: &mut Image,
        now: Instant,
        color: Color,
        scale: usize,
    ) {
        let ceiling = series.peak().unwrap_or_default().max(1.) * 1.08;
        self.publish(image, [(series, color)], now, ceiling, scale);
    }

    pub fn network(
        &mut self,
        series: &[History; 2],
        image: &mut Image,
        now: Instant,
        upload: Color,
        download: Color,
        scale: usize,
    ) {
        let ceiling = series
            .iter()
            .flat_map(|h| h.visible().map(|v| v.1))
            .fold(1024., f64::max)
            * 1.1;
        self.publish(
            image,
            [(&series[0], upload), (&series[1], download)],
            now,
            ceiling,
            scale,
        );
    }
}

// A single on-demand wide plot. X and Y are normalized; breaks, failures and
// path changes are discrete events, never interpolated across an outage.
pub struct LinkPoint {
    pub x: f32,
    pub y: Option<f32>,
    pub gap: bool,
    pub switch: bool,
}

pub fn link_image(
    points: impl Iterator<Item = LinkPoint>,
    scale: usize,
    color: Color,
    amber: Color,
    red: Color,
) -> Image {
    const W: usize = 238;
    const H: usize = 48;
    let width = W * scale;
    let mut buffer = SharedPixelBuffer::new(width as u32, (H * scale) as u32);
    let pixels = buffer.make_mut_slice();
    let mut mask = vec![0; pixels.len()];
    let mut segment = Trace {
        points: Vec::new(),
        breaks: Vec::new(),
        color,
    };
    let mut marks = Vec::new();
    let mut interrupted = false;
    for p in points {
        let x = 3. + (W as f32 - 6.) * p.x.clamp(0., 1.);
        interrupted |= p.gap || p.switch || p.y.is_none();
        if p.switch || p.y.is_none() {
            marks.push((x, p.switch));
        }
        if let Some(y) = p.y {
            if interrupted && !segment.points.is_empty() {
                segment.breaks.push(segment.points.len());
            }
            interrupted = false;
            let y = 45. - 42. * y.clamp(0., 1.);
            segment
                .points
                .push(((x * 8.).round() as i16, (y * 8.).round() as i16));
        }
    }
    // Rasterize once even for a day of intermittent samples. Keep the dot
    // at the end of each run, including runs consisting of a single sample.
    segment.draw_in(pixels, 0, scale, &mut mask, W, 45.);
    for &i in &segment.breaks {
        let (x, y) = segment.points[i - 1];
        let k = scale as f32 / 8.;
        segment.tip(pixels, scale, (x as f32 * k, y as f32 * k), width);
    }
    for (x, switch) in marks {
        let left = (x * scale as f32).round() as usize;
        for row in 0..H * scale {
            if switch && row / scale % 5 < 3 || !switch && row >= 42 * scale {
                for px in &mut pixels[row * width + left..row * width + left + scale] {
                    over(px, if switch { amber } else { red }, 0.85);
                }
            }
        }
    }
    Image::from_rgba8_premultiplied(buffer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unchanged_series_keep_their_scratch_space_and_isolated_runs_keep_their_dots() {
        let color = Color::from_rgb_u8(70, 160, 255);
        let mut series = History::default();
        let mut plot = Plot::default();
        let mut image = Image::default();
        let now = Instant::now();
        for i in 0..=60 {
            series.push(now + Duration::from_secs(i), (i % 10) as f64);
        }
        for _ in 0..2 {
            plot.percent(&series, &mut image, now + WINDOW, color, 2);
        }
        let scratch = plot.next[0].points.as_ptr();
        let first = image.clone();
        plot.percent(&series, &mut image, now + WINDOW, color, 2);
        assert_eq!(scratch, plot.next[0].points.as_ptr());
        assert_eq!(first, image);
        for scale in [1, 2] {
            let plot = link_image(
                [0., 0.5, 1.].into_iter().map(|x| LinkPoint {
                    x,
                    y: Some(0.5),
                    gap: true,
                    switch: false,
                }),
                scale,
                color,
                color,
                color,
            );
            let buffer = plot.to_rgba8_premultiplied().unwrap();
            let column = |x: usize| {
                buffer
                    .as_slice()
                    .chunks_exact(238 * scale)
                    .any(|row| row[x * scale].a > 0)
            };
            assert!(column(3) && column(119) && column(235));
            assert!(!column(55) && !column(172));
        }
    }

    #[test]
    fn cursor_snaps_to_real_samples_and_never_bridges_a_gap() {
        let mut h = History::default();
        let t = Instant::now();
        let time = |n| t + Duration::from_secs(n);
        h.push(t, 10.);
        assert_eq!(h.nearest(t, 10.), None);
        h.push(time(2), 12.);
        h.interrupt();
        h.push(time(9), 45.);
        h.push(time(10), 60.);
        let now = time(10);
        assert_eq!(h.nearest(now, LEFT), Some(t));
        assert_eq!(h.nearest(now, 40.), None);
        assert_eq!(h.nearest(now, RIGHT), Some(now));
        let (x, value) = h.read(now, time(2)).unwrap();
        assert_eq!(value, 12.);
        assert_eq!(h.nearest(now, x), Some(time(2)));
        assert!(h.read(now, time(5)).is_none());
    }

    #[test]
    fn gaps_break_flat_lines_and_shading_at_both_scales() {
        let t = Instant::now();
        let mut h = History::default();
        for i in [0, 1, 2, 20, 21, 22] {
            if i == 20 {
                h.interrupt();
            }
            h.push(t + Duration::from_secs(i), 50.);
        }
        for scale in [1, 2] {
            let mut pixels = vec![Rgba8Pixel::default(); WIDTH * HEIGHT * scale * scale];
            let trace = h.trace(
                t + Duration::from_secs(22),
                100.,
                Color::from_rgb_u8(255, 255, 255),
            );
            let mut mask = vec![0; pixels.len()];
            trace.draw(&mut pixels, 0, scale, &mut mask);
            for x in [5, WIDTH - 5] {
                assert!(pixels
                    .chunks_exact(WIDTH * scale)
                    .any(|row| row[x * scale].a > 0));
            }
            assert!(pixels
                .chunks_exact(WIDTH * scale)
                .all(|row| row[40 * scale].a == 0));
        }
        h.prune(t + Duration::from_secs(63));
        assert_eq!(h.samples().len(), 3);
    }

    #[test]
    fn quick_resume_joins_real_samples_and_old_singletons_do_not_squeeze_the_plot() {
        let start = Instant::now();
        let mut h = History::default();
        for i in [0, 11, 23, 26, 27] {
            h.interrupt();
            h.push(start + Duration::from_secs(i), 50.);
        }
        let trace = h.trace(
            start + Duration::from_secs(27),
            100.,
            Color::from_rgb_u8(255, 255, 255),
        );
        assert!(trace.breaks.is_empty());
        assert_eq!(trace.points.len(), 2);
        for scale in [1, 2] {
            let mut pixels = vec![Rgba8Pixel::default(); WIDTH * HEIGHT * scale * scale];
            let mut mask = vec![0; pixels.len()];
            trace.draw(&mut pixels, 0, scale, &mut mask);
            for x in 4 * scale..(WIDTH - 4) * scale {
                assert!(pixels.chunks_exact(WIDTH * scale).any(|row| row[x].a > 0));
            }
        }
        assert_eq!(h.samples().len(), 5);
    }

    #[test]
    fn history_is_seconds_not_samples() {
        let t = Instant::now();
        let mut h = History::default();
        for i in 0..=31 {
            h.push(t + Duration::from_secs(i * 2), i as f64);
        }
        assert_eq!(h.samples.len(), 31);
        assert_eq!(h.samples.front().unwrap().1, 1.);
    }

    #[test]
    fn constant_full_window_reuses_the_image_and_preserves_coverage() {
        let start = Instant::now();
        let mut h = History::default();
        let color = Color::from_rgb_u8(45, 212, 191);
        let mut plot = Plot::default();
        let mut image = Image::default();
        for i in 0..=60 {
            h.push(start + Duration::from_secs(i), 50.);
        }
        plot.percent(&h, &mut image, start + WINDOW, color, 1);
        let first = image.clone();
        let mut full = vec![Rgba8Pixel::default(); WIDTH * HEIGHT];
        plot.last[0].draw(&mut full, 0, 1, &mut vec![0; WIDTH * HEIGHT]);
        let offset = WIDTH * (HEIGHT - image.size().height as usize);
        assert!(offset > 0 && full[..offset].iter().all(|p| p.a == 0));
        assert_eq!(
            &full[offset..],
            image.to_rgba8_premultiplied().unwrap().as_slice()
        );
        assert_eq!(plot.last[0].points.len(), 2);
        h.push(start + WINDOW + Duration::from_secs(1), 50.);
        plot.percent(
            &h,
            &mut image,
            start + WINDOW + Duration::from_secs(1),
            color,
            1,
        );
        assert_eq!(image, first);
        h.push(start + WINDOW + Duration::from_secs(2), 80.);
        plot.percent(
            &h,
            &mut image,
            start + WINDOW + Duration::from_secs(2),
            color,
            1,
        );
        assert_ne!(image, first);
    }

    #[test]
    fn retina_draws_native_pixels_and_reuses_unchanged_geometry_at_each_scale() {
        let start = Instant::now();
        let now = start + Duration::from_secs(2);
        let mut h = History::default();
        h.push(start, 25.);
        h.push(now, 75.);
        let color = Color::from_rgb_u8(80, 145, 220);
        let mut image = Image::default();
        let mut plot = Plot::default();
        for scale in [1, 2, 1] {
            plot.percent(&h, &mut image, now, color, scale);
            let buf = image.to_rgba8_premultiplied().unwrap();
            assert_eq!(buf.width(), (WIDTH * scale) as u32);
            assert!(buf.height() <= (HEIGHT * scale) as u32);
            // A short history spans both edges without adding invented samples.
            for x in [4 * scale, (WIDTH - 4) * scale] {
                assert!(buf
                    .as_slice()
                    .chunks_exact(WIDTH * scale)
                    .any(|row| row[x].a > 100));
            }
            let cached = image.clone();
            plot.percent(&h, &mut image, now, color, scale);
            assert_eq!(cached, image);
        }
        assert_eq!(crate::renderer::raster_scale(3.), 2);
    }

    #[test]
    fn link_graph_has_gaps_event_markers_and_bounded_retina_pixels() {
        let mut points = [
            (0., Some(0.3), false),
            (0.2, Some(0.4), false),
            (0.3, None, false),
            (0.5, Some(1.), false),
            (0.7, Some(0.9), true),
            (1., Some(0.4), false),
        ];
        for failed in [false, true] {
            if failed {
                points.iter_mut().for_each(|p| *p = (p.0, None, false));
            }
            for z in [1, 2] {
                let image = link_image(
                    points.iter().map(|&(x, y, switch)| LinkPoint {
                        x,
                        y,
                        gap: x == 0.5,
                        switch,
                    }),
                    z,
                    Color::from_rgb_u8(0, 0, 255),
                    Color::from_rgb_u8(255, 170, 0),
                    Color::from_rgb_u8(255, 0, 0),
                );
                let rgba = image.to_rgba8_premultiplied().unwrap();
                assert_eq!(
                    (rgba.width(), rgba.height()),
                    ((238 * z) as u32, (48 * z) as u32)
                );
                let mut columns = rgba.as_slice().chunks_exact(238 * z);
                assert!(columns.all(|row| row[94 * z].a == 0));
                let pixels = rgba.as_slice();
                assert!(pixels.iter().any(|p| p.r > 150 && p.g == 0 && p.b == 0));
                assert_eq!(pixels.iter().any(|p| p.b > 150), !failed);
                assert_eq!(pixels.iter().any(|p| p.g > 90 && p.b == 0), !failed);
            }
        }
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
            h.trace(now, 100., color)
                .draw(&mut pixels, 0, 1, &mut vec![0; WIDTH * HEIGHT]);
        }
        let column = |y: usize| pixels[y * WIDTH + 36];
        assert!(column(12).g > 180);
        assert!(column(29).b > 180);
        assert!(column(17).a > column(25).a);
        assert_eq!(column(41).a, 0);
        assert_eq!(pixels[0].a, 0);
    }
}
