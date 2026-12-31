//! Five minutes of raw connection measurements, independent of the median
//! shown on the card. All plotting is lazy and confined to the open drawer.
use super::{history::Event, routes::Route};
use crate::i18n::tr;
use crate::{
    model,
    probes::Sample,
    renderer::sparkline::{self, LinkPoint},
    App, LinkChart, LinkTiming, Theme,
};
use slint::ComponentHandle;
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

const WINDOW: Duration = Duration::from_secs(300);

struct Point {
    at: Instant,
    ms: Option<u64>,
    gap: bool,
    change: Option<String>,
}

#[derive(Default)]
pub(super) struct Trend {
    points: VecDeque<Point>,
    route: Option<Route>,
    mode: Option<LinkTiming>,
    interrupted: bool,
    drawn: Option<(Instant, usize)>,
}

fn route_name(route: &Route) -> String {
    match route {
        Route::Direct => tr("route.direct").into(),
        Route::PeerRelay => tr("route.peer").into(),
        Route::Relay(code) if code == "relay" => tr("route.relay").into(),
        Route::Relay(code) => msg!("vps.region", value = code),
    }
}

impl Trend {
    pub fn pause(&mut self) {
        self.interrupted = true;
        self.route = None;
    }

    fn prune(&mut self, t: Instant) {
        while self
            .points
            .front()
            .is_some_and(|p| t.duration_since(p.at) > WINDOW)
        {
            self.points.pop_front();
        }
    }

    pub fn push(
        &mut self,
        t: Instant,
        interval: Duration,
        sample: Option<Sample>,
        route: Option<&Route>,
    ) -> Option<Event> {
        self.prune(t);
        if let Some(new) = sample {
            // TCP connect and first-byte times have different units of work.
            if self
                .mode
                .replace(new.timing)
                .is_some_and(|old| old != new.timing)
            {
                self.points.clear();
            }
        }
        let ms = sample.and_then(|s| s.ms);
        let gap = std::mem::take(&mut self.interrupted)
            || self.points.back().is_none_or(|last| {
                last.ms.is_none()
                    || t.duration_since(last.at) > interval + interval / 2 + Duration::from_secs(2)
            });
        let mut event = None;
        let change = match (
            self.route.as_ref(),
            route,
            self.points.back().and_then(|p| p.ms),
            ms,
        ) {
            (Some(before), Some(after), Some(prev), Some(current)) if before != after && !gap => {
                event = Some(Event::route(before, after, prev, current));
                let stamp = crate::memo::timestamp(crate::memo::now(), false);
                Some(format!(
                    "{stamp}   {} → {}",
                    route_name(before),
                    route_name(after)
                ))
            }
            _ => None,
        };
        self.route = route.cloned();
        self.points.push_back(Point {
            at: t,
            ms,
            gap,
            change,
        });
        if self.points.len() > 360 {
            self.points.pop_front();
        }
        self.drawn = None;
        event
    }

    fn stats(&self) -> (String, u64) {
        let (mut n, mut sum, mut high, mut diffs, mut pairs) = (0, 0, 0, 0, 0);
        let mut prev = None;
        for point in &self.points {
            if let Some(ms) = point.ms {
                n += 1;
                sum += ms;
                high = high.max(ms);
                if let Some(last) = prev.filter(|_| !point.gap && point.change.is_none()) {
                    diffs += ms.abs_diff(last);
                    pairs += 1;
                }
            }
            prev = point.ms;
        }
        let mean = |total: u64, count: u64, duration: bool| {
            if count == 0 {
                "—".into()
            } else if duration && total < count {
                "<1 ms".into()
            } else {
                format!("{} ms", (total + count / 2) / count)
            }
        };
        let failed = self.points.len() - n as usize;
        let stats = msg!(
            "trend.summary",
            mean = mean(sum, n, true),
            jitter = mean(diffs, pairs, false),
            fails = failed
        );
        let step = if high > 400 {
            100
        } else if high > 100 {
            50
        } else {
            10
        };
        (stats, high.max(1).div_ceil(step) * step)
    }

    // Don't compress an entire new host's history into the rightmost pixel.
    // Once the buffer is full the time scale stays at five minutes.
    fn span(&self, t: Instant) -> u64 {
        let age = self
            .points
            .front()
            .map_or(Duration::ZERO, |p| t.duration_since(p.at));
        [15, 30, 60, 120, 180, 240]
            .into_iter()
            .find(|secs| age <= Duration::from_secs(*secs))
            .unwrap_or(WINDOW.as_secs())
    }

    pub fn render(&mut self, ui: &App, t: Instant, force: bool) {
        let scale = crate::renderer::raster_scale(ui.window().scale_factor());
        if !force
            && self.drawn.is_some_and(|(last, z)| {
                scale == z && t.duration_since(last) < Duration::from_secs(5)
            })
        {
            return;
        }
        self.prune(t);
        self.drawn = Some((t, scale));
        let theme = ui.global::<Theme>();
        let (stats, top) = self.stats();
        let span = self.span(t);
        let points = self.points.iter().map(|p| LinkPoint {
            x: 1. - t.duration_since(p.at).as_secs_f32() / span as f32,
            y: p.ms.map(|ms| ms as f32 / top as f32),
            gap: p.gap,
            switch: p.change.is_some(),
        });
        let changes = self
            .points
            .iter()
            .rev()
            .filter(|_| !ui.get_masked())
            .filter_map(|p| p.change.as_deref().map(Into::into))
            .collect();
        let caption = match self.mode {
            Some(LinkTiming::Proxy | LinkTiming::Tunnel) => tr("trend.first_byte"),
            _ => "TCP",
        };
        ui.set_link_chart(LinkChart {
            plot: sparkline::link_image(
                points,
                scale,
                theme.get_cpu(),
                theme.get_amber(),
                theme.get_red(),
            ),
            top: top.to_string().into(),
            stats: stats.into(),
            count: self.points.len() as i32,
            span: span as i32,
            changes: model(changes),
            caption: caption.into(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn journal_only_sees_confirmed_contiguous_route_switches() {
        let mut trend = Trend::default();
        let start = Instant::now();
        let direct = Route::Direct;
        let relay = Route::Relay("relay".into());
        let mut observe = |s, ms, route| {
            trend.push(
                start + Duration::from_secs(s),
                Duration::from_secs(5),
                Some(Sample::tcp(ms, None)),
                route,
            )
        };
        assert!(observe(0, 30, Some(&direct)).is_none());
        assert_eq!(
            observe(5, 155, Some(&relay)),
            Some(Event::Route {
                direct: Some(false),
                before: 30,
                after: 155
            })
        );
        assert_eq!(
            observe(10, 41, Some(&direct)),
            Some(Event::Route {
                direct: Some(true),
                before: 155,
                after: 41
            })
        );
        assert!(observe(30, 154, Some(&relay)).is_none());
        assert!(observe(35, 155, None).is_none());
        assert!(observe(40, 31, Some(&direct)).is_none());
    }

    #[test]
    fn rolling_window_expires_old_failures_and_path_changes_per_link() {
        let mut private = Trend::default();
        let mut public = Trend::default();
        let start = Instant::now();
        let direct = Route::Direct;
        let relay = Route::Relay("SIN".into());
        let tick = Duration::from_secs(1);
        for sec in 0..=620 {
            let t = start + Duration::from_secs(sec);
            let route = if sec < 40 { &direct } else { &relay };
            private.push(
                t,
                tick,
                (sec != 60).then(|| Sample::tcp(if sec < 40 { 50 } else { 320 }, None)),
                Some(route),
            );
            public.push(t, tick, Some(Sample::tcp(70, None)), None);
            assert!(private.points.len() <= 301 && public.points.len() <= 301);
            if sec == 300 {
                assert!(private.points.iter().any(|p| p.change.is_some()));
                assert!(private.stats().0.ends_with("Failed 1"));
            }
        }
        assert_eq!(private.points.len(), 301);
        assert!(private.points.iter().all(|p| p.change.is_none()));
        assert_eq!(private.stats().0, "Avg 320 ms · Jitter 0 ms · Failed 0");
        // A public proxy can change the timing method without invalidating
        // the private route's samples.
        let mut response = Sample::tcp(170, None);
        response.timing = LinkTiming::Proxy;
        public.push(start + Duration::from_secs(621), tick, Some(response), None);
        assert_eq!(public.points.len(), 1);
        assert_eq!(public.stats().0, "Avg 170 ms · Jitter — · Failed 0");
        assert_eq!(private.points.len(), 301);
        private.prune(start + Duration::from_secs(921));
        assert!(private.points.is_empty());
    }

    #[test]
    fn five_minute_stats_are_raw_and_skip_outages_and_route_transitions() {
        let mut h = Trend::default();
        let start = Instant::now();
        let direct = Route::Direct;
        let relay = Route::Relay("SIN".into());
        let mut push = |sec, ms: Option<u64>, route| {
            h.push(
                start + Duration::from_secs(sec),
                Duration::from_secs(5),
                ms.map(|n| Sample::tcp(n, None)),
                route,
            )
        };
        push(0, Some(40), Some(&direct));
        push(5, Some(60), Some(&direct));
        push(10, Some(300), Some(&relay));
        push(15, None, None);
        push(20, Some(400), Some(&direct));
        assert_eq!(h.span(start + Duration::from_secs(20)), 30);
        assert_eq!(h.span(start + Duration::from_secs(300)), 300);
        assert_eq!(h.stats().0, "Avg 200 ms · Jitter 20 ms · Failed 1");
        assert!(h.points[2]
            .change
            .as_ref()
            .unwrap()
            .contains("Direct → SIN relay"));
        assert!(h.points[4].gap && h.points[4].change.is_none());
        h.prune(start + Duration::from_secs(300));
        assert_eq!(h.points.len(), 5);
        h.prune(start + Duration::from_secs(306));
        assert_eq!(h.points.len(), 3);
        h.pause();
        h.push(
            start + Duration::from_secs(310),
            Duration::from_secs(5),
            Some(Sample::tcp(50, None)),
            Some(&relay),
        );
        assert!(h.points.back().unwrap().gap);
    }
}
