//! Resource history is independent of network quality. An authenticated but
//! stale response proves connectivity, not resource use at the time of receipt.
use crate::i18n::tr;
use crate::{
    collectors::summary::Summary,
    renderer::sparkline::{link_image, LinkPoint},
    ResourceChart, ResourceCursor,
};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

const MAX: usize = 24 * 60;

// Each metric has its own count. A machine without a disk reading must not
// contribute a zero to the disk mean. Values are tenths of one percentage point.
#[derive(Default, Serialize, Deserialize)]
struct Metric(u32, u16, u16, u16, u16); // sum, count, peak, first, last
impl Metric {
    fn add(&mut self, value: f64) {
        if !(0.0..=100.).contains(&value) || self.1 >= 60 {
            return;
        }
        let value = (value * 10.).round() as u16;
        self.0 += u32::from(value);
        if self.1 == 0 {
            self.3 = value;
        }
        self.1 += 1;
        self.2 = self.2.max(value);
        self.4 = value;
    }
}
#[derive(Serialize, Deserialize)]
struct Minute(u64, [Metric; 3]); // last Unix second and CPU, memory, disk aggregates

#[derive(Default, Serialize, Deserialize)]
#[serde(try_from = "VecDeque<Minute>")]
pub(super) struct Resources(VecDeque<Minute>);

impl TryFrom<VecDeque<Minute>> for Resources {
    type Error = &'static str;
    fn try_from(minutes: VecDeque<Minute>) -> Result<Self, Self::Error> {
        let mut prev = None;
        for Minute(t, metrics) in &minutes {
            if minutes.len() > MAX
                || prev.is_some_and(|p| p >= t / 60)
                || metrics.iter().any(|&Metric(sum, n, peak, first, last)| {
                    n > 60
                        || peak > 1000
                        || first > peak
                        || last > peak
                        || sum > u32::from(peak) * u32::from(n)
                        || sum < u32::from(peak)
                })
            {
                // Preserve an incompatible journal, just as for malformed JSON.
                return Err("invalid resource history");
            }
            prev = Some(t / 60);
        }
        Ok(Self(minutes))
    }
}

impl Resources {
    pub(super) fn empty(&self) -> bool {
        self.0.is_empty()
    }
    pub(super) fn expiry(&self) -> Option<u64> {
        self.0
            .front()
            .map(|m| (m.0 / 60 + MAX as u64).saturating_mul(60))
    }
    pub(super) fn prune(&mut self, now: u64) -> bool {
        let len = self.0.len();
        let current = now / 60;
        self.0.retain(|v| {
            v.0 <= now.saturating_add(30) && current.saturating_sub(v.0 / 60) < MAX as u64
        });
        self.0.truncate(MAX);
        self.0.len() != len
    }
    pub(super) fn record(&mut self, summary: &Summary, now: u64) -> bool {
        let at = summary.sampled_at;
        // The agent samples every second. Exclude stale replays and a clock
        // too far ahead, keeping the host's original time on healthy replies.
        if !fresh(at, now) {
            return false;
        }
        if self
            .0
            .back()
            .is_some_and(|last| last.0 > now.saturating_add(30))
        {
            self.prune(now);
        }
        if self.0.back().is_some_and(|last| last.0 >= at) {
            return false;
        }
        let values = [
            summary.cpu,
            summary.memory.filter(|m| m.total > 0).map(|m| m.percent()),
            summary.storage.map(|s| s.used_percent),
        ];
        if !values.iter().flatten().any(|v| (0.0..=100.).contains(v)) {
            return false;
        }
        if self.0.back().is_none_or(|m| m.0 / 60 != at / 60) {
            while self
                .0
                .front()
                .is_some_and(|m| (now / 60).saturating_sub(m.0 / 60) >= MAX as u64)
                || self.0.len() >= MAX
            {
                self.0.pop_front();
            }
            self.0.push_back(Minute(at, Default::default()));
        }
        let minute = self.0.back_mut().unwrap();
        minute.0 = at;
        for (metric, value) in minute.1.iter_mut().zip(values) {
            if let Some(value) = value {
                metric.add(value);
            }
        }
        true
    }
    fn window(&self, now: u64, index: usize, hours: u64) -> Window {
        let mut view = Window::default();
        let end = now / 60;
        let minutes = hours * 60;
        let mut prior = None;
        for Minute(t, metrics) in &self.0 {
            let at = t / 60;
            let m = &metrics[index];
            if at > end || end - at >= minutes || m.1 == 0 {
                continue;
            }
            view.samples += u64::from(m.1);
            view.total += u64::from(m.0);
            if view.first.is_none() || m.2 > view.peak {
                view.peak = m.2;
                view.peak_at = at * 60;
            }
            view.first.get_or_insert(m.3);
            view.last = m.4;
            view.points.push(LinkPoint {
                x: 1. - (end - at) as f32 / (minutes - 1) as f32,
                y: Some(m.0 as f32 / f32::from(m.1) / 1000.),
                gap: prior.is_some_and(|v| at != v + 1),
                switch: false,
            });
            prior = Some(at);
        }
        view
    }
    pub(super) fn chart(&self, now: u64, key: &ChartKey) -> ResourceChart {
        let window = self.window(now, key.index, key.hours);
        if window.samples == 0 {
            return ResourceChart::default();
        }
        let mean = window.total as f64 / window.samples as f64 / 10.;
        let peak = f64::from(window.peak) / 10.;
        let change =
            (f64::from(window.last) - f64::from(window.first.unwrap_or(window.last))) / 10.;
        let stamp = crate::memo::timestamp(window.peak_at.saturating_mul(1000), false);
        let change = if window.samples > 1 {
            msg!("stats.delta", change = format_args!("{change:+.1}"))
        } else {
            tr("stats.single").to_owned()
        };
        let stats = msg!(
            "stats.summary",
            mean = format_args!("{mean:.1}"),
            peak = format_args!("{peak:.1}"),
            change = change
        );
        let stamp = if crate::collectors::traffic::date(window.peak_at)
            != crate::collectors::traffic::date(now)
        {
            msg!("time.last_day", time = stamp)
        } else {
            stamp
        };
        let note = msg!("stats.note", stamp = stamp, minutes = window.points.len());
        // A single fixed axis (0..100%) for all windows and all resources.
        // link_image only uses secondary colours for network event marks.
        let plot = link_image(
            window.points.into_iter(),
            key.scale,
            key.color,
            key.color,
            key.color,
        );
        ResourceChart {
            plot,
            stats: stats.into(),
            note: note.into(),
        }
    }

    // A 24h graph has more minutes than physical pixels. Show the *range*
    // that maps to a column, not a single, arbitrarily chosen sample in it.
    pub(super) fn inspect(&self, key: &ChartKey, x: f32) -> ResourceCursor {
        let span = key.hours * 60 - 1;
        let width = 232 * key.scale as u64;
        let column = ((x.clamp(3., 235.) - 3.) * key.scale as f32).round() as u64;
        let at = (column * span + width / 2) / width;
        let offset = |left: u64| (left * span).div_ceil(2 * width);
        let first = offset((column * 2).saturating_sub(1)).min(at);
        let last = offset(column * 2 + 1).saturating_sub(1).max(at).min(span);
        let from = key.minute.saturating_sub(span - first);
        let to = key.minute.saturating_sub(span - last);
        let lower = self.0.partition_point(|m| m.0 / 60 < from);
        let (mut sum, mut count, mut peak) = (0u64, 0u64, 0u16);
        for Minute(t, metrics) in self.0.range(lower..) {
            if t / 60 > to {
                break;
            }
            let data = &metrics[key.index];
            sum += u64::from(data.0);
            count += u64::from(data.1);
            peak = peak.max(data.2);
        }
        let time = |m: u64| crate::memo::timestamp(m.saturating_mul(60_000), false);
        let mut note = if crate::collectors::traffic::date(from * 60)
            != crate::collectors::traffic::date(key.minute * 60)
        {
            msg!("time.last_day", time = time(from))
        } else {
            time(from)
        };
        if to > from {
            note.push_str(&format!(" – {}", time(to)));
        }
        let stats = if count == 0 {
            tr("stats.empty").to_string()
        } else {
            note.push_str("   ·   ");
            note.push_str(&crate::i18n::plural("stats.samples", count as usize));
            msg!(
                "stats.cursor",
                mean = format_args!("{:.1}", sum as f64 / count as f64 / 10.),
                peak = format_args!("{:.1}", peak as f64 / 10.)
            )
        };
        ResourceCursor {
            x: 3. + 232. * at as f32 / span as f32,
            note: note.into(),
            stats: stats.into(),
        }
    }
}
pub(super) fn fresh(at: u64, now: u64) -> bool {
    at > 0 && at.abs_diff(now) <= 30
}

#[derive(Default)]
struct Window {
    points: Vec<LinkPoint>,
    samples: u64,
    total: u64,
    peak: u16,
    peak_at: u64,
    first: Option<u16>,
    last: u16,
}

#[derive(PartialEq)]
pub(super) struct ChartKey {
    pub index: usize,
    pub hours: u64,
    pub minute: u64,
    pub sampled: u64,
    pub scale: usize,
    pub color: slint::Color,
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cpu(stamp: u64, value: f64) -> Summary {
        Summary {
            sampled_at: stamp,
            cpu: Some(value),
            ..Default::default()
        }
    }
    #[test]
    fn cursor_reads_one_minute_or_the_physical_column_and_respects_missing_samples() {
        let mut r = Resources::default();
        let now = 150_000;
        for (t, load) in [(now - 180, 15.), (now - 120, 30.), (now, 90.)] {
            assert!(r.record(&cpu(t, load), t));
        }
        let mut key = ChartKey {
            index: 0,
            hours: 1,
            minute: now / 60,
            sampled: now,
            scale: 1,
            color: slint::Color::default(),
        };
        assert!(r.inspect(&key, 235.).stats.contains("90.0%"));
        assert!(r.inspect(&key, 231.).stats.contains("No samples"));
        key.hours = 24;
        let column = r.inspect(&key, 235.);
        assert!(column.note.contains("3 samples"));
        assert!(column.stats.contains("45.0%") && column.stats.contains("90.0%"));
        key.scale = 2;
        assert!(r.inspect(&key, 235.).note.contains("1 sample"));
        assert!(r.inspect(&key, 3.).stats.contains("No samples"));
    }

    #[test]
    fn duplicate_stale_and_missing_metrics_are_not_zero_samples() {
        let mut r = Resources::default();
        let t = 120_000;
        assert!(r.record(&cpu(t, 12.), t));
        assert!(!r.record(&cpu(t, 55.), t + 1));
        assert!(!r.record(&cpu(t + 10, 75.), t + 50));
        assert!(!r.record(&cpu(t + 80, 60.), t + 11));
        assert!(r.record(&cpu(t + 15, 24.), t + 15));
        assert!(r.record(&cpu(t + 120, 60.), t + 120));
        let view = r.window(t + 120, 0, 1);
        assert_eq!((view.samples, view.peak, view.total), (3, 600, 960));
        assert_eq!(view.points.len(), 2);
        assert!(view.points[1].gap);
        assert_eq!(view.points[0].y, Some(0.18));
        assert_eq!(r.window(t + 120, 1, 1).samples, 0);
        assert_eq!(r.window(t + 120, 2, 1).samples, 0);
    }
    #[test]
    fn clock_skew_does_not_count_a_replay_twice_and_invalid_records_fail_closed() {
        let mut r = Resources::default();
        let t = 120_000;
        assert!(r.record(&cpu(t + 10, 20.), t));
        assert!(!r.record(&cpu(t + 10, 90.), t + 5));
        assert!(!r.record(&cpu(t + 20, 101.), t + 20));
        assert_eq!(r.window(t + 20, 0, 1).total, 200);
        assert!(serde_json::from_str::<Resources>(
            "[[1,[[99999,1,999,1,2],[0,0,0,0,0],[0,0,0,0,0]]]]"
        )
        .is_err());
    }

    #[test]
    fn sliding_minute_history_is_bounded_persistent_and_survives_clock_rollback() {
        let mut r = Resources::default();
        for n in 1..=1600 {
            assert!(r.record(&cpu(n * 60, 23.), n * 60));
        }
        let json = serde_json::to_vec(&r).unwrap();
        assert!(json.len() < 160_000);
        let mut r: Resources = serde_json::from_slice(&json).unwrap();
        for h in [1, 6, 24] {
            assert_eq!(r.window(1600 * 60, 0, h).samples, h * 60);
        }
        assert_eq!(r.0.len(), MAX);
        assert!(r.record(&cpu(1500 * 60 + 1, 44.), 1500 * 60 + 1));
        assert_eq!(r.0.back().unwrap().0, 1500 * 60 + 1);
        assert!(r.prune(3100 * 60));
        assert!(r.empty());
    }
}
