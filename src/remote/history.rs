//! A small rolling desktop journal. Keep typed state transitions, never
//! addresses, labels, credentials, raw status replies or application data.
use super::{
    endpoint,
    quota::{Quota, Usage},
    routes::Route,
    HostConfig, LIMIT,
};
use crate::i18n::tr;
use crate::{
    collectors::traffic::{amount, date},
    config, memo, HostEvent,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, VecDeque},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const WINDOW: u64 = 24 * 3600;
const MAX_ENTRIES: usize = 256;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(super) enum Event {
    Offline,
    Auth,
    Service,
    Restored(u64),
    Cpu,
    CpuOk,
    Disk,
    DiskOk,
    Route {
        direct: Option<bool>,
        before: u64,
        after: u64,
    },
    Forecast {
        projected: u64,
        limit: u32,
    },
    Budget {
        tier: u8,
        used: u64,
        limit: u32,
    },
}

pub(super) fn duration(seconds: u64) -> String {
    if seconds < 60 {
        msg!("time.seconds", seconds = seconds)
    } else {
        msg!(
            "time.min_sec",
            minutes = seconds / 60,
            seconds = seconds % 60
        )
    }
}

impl Event {
    pub(super) fn route(from: &Route, to: &Route, before: u64, after: u64) -> Self {
        let direct = if matches!(to, Route::Direct) {
            Some(true)
        } else if matches!(from, Route::Direct) {
            Some(false)
        } else {
            None
        };
        Self::Route {
            direct,
            before,
            after,
        }
    }

    pub(super) fn notice(self) -> Option<String> {
        Some(match self {
            Self::Cpu => tr("event.cpu").into(),
            Self::Disk => tr("event.disk").into(),
            Self::Forecast { projected, limit } => {
                msg!("event.forecast", used = amount(projected), limit = limit)
            }
            Self::Budget { tier, used, limit } => {
                msg!(
                    "event.quota",
                    tier = tier,
                    used = amount(used),
                    limit = limit
                )
            }
            _ => return None,
        })
    }

    fn row(self, at: u64, today: Option<u32>) -> HostEvent {
        let budget_title;
        let (title, detail, level) = match self {
            Self::Auth => (tr("event.auth"), tr("event.token").into(), 1),
            Self::Service => (tr("diagnosis.service"), tr("event.agent").into(), 1),
            Self::Offline => (tr("event.down"), tr("event.three").into(), 2),
            Self::Restored(s) => (
                tr("event.up"),
                msg!("event.duration", elapsed = duration(s)),
                0,
            ),
            Self::Cpu => (tr("event.high_cpu"), tr("event.minute").into(), 1),
            Self::CpuOk => (tr("event.low_cpu"), tr("event.cpu_below").into(), 0),
            Self::Disk => (tr("event.low_disk"), tr("event.root_high").into(), 1),
            Self::DiskOk => (tr("event.disk_normal"), tr("event.root_low").into(), 0),
            Self::Route {
                direct,
                before,
                after,
            } => (
                match direct {
                    Some(true) => tr("event.direct"),
                    Some(false) => tr("event.relay"),
                    None => tr("event.route"),
                },
                msg!("event.ping", before = before, after = after),
                3,
            ),
            Self::Forecast { projected, limit } => (
                tr("event.may_exceed"),
                msg!("event.estimate", used = amount(projected), limit = limit),
                1,
            ),
            Self::Budget { tier, used, limit } => (
                {
                    budget_title = msg!("event.percent", tier = tier);
                    budget_title.as_str()
                },
                msg!("event.used", used = amount(used), limit = limit),
                if tier >= 95 { 2 } else { 1 },
            ),
        };
        let stamp = memo::timestamp(at.saturating_mul(1000), false);
        let stamp = if today == date(at) {
            stamp
        } else {
            msg!("time.last_day", time = stamp)
        };
        HostEvent {
            stamp: stamp.into(),
            title: title.into(),
            detail: detail.into(),
            level,
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Record {
    #[serde(default, skip_serializing_if = "super::resources::Resources::empty")]
    resources: super::resources::Resources,
    #[serde(default)]
    quality: VecDeque<Hour>,
    #[serde(default)]
    comparison: VecDeque<Hour>,
    #[serde(default)]
    public_key: Option<String>,
    entries: VecDeque<(u64, Event)>,
    // Thresholds outlive the 24-hour visual history.
    budget: Option<(Quota, u32, u8)>,
    #[serde(default)]
    warned: Option<(Quota, u32)>,
}
type Records = BTreeMap<String, Record>;
fn public_key(address: &str) -> String {
    format!("{:x}", Sha256::digest(address.to_ascii_lowercase()))
}

pub(crate) struct Journal {
    records: Records,
    file: Option<PathBuf>,
    dirty: bool,
    quality_dirty: bool,
    // Only periodic statistics use the background writer. Event and quota
    // transitions must reach disk before their notices are delivered.
    saving: Option<std::thread::JoinHandle<std::io::Result<()>>>,
    next_expiry: Option<u64>,
    displayed: Option<(String, Option<u32>)>,
}

#[derive(Default, Serialize, Deserialize)]
struct Hour {
    hour: u64,
    #[serde(default)]
    covered_ms: u64,
    requests: u32,
    successes: u32,
    timings: u32,
    sum: u64,
    // 5 ms bins; the upper bound keeps memory independent of request rate.
    bins: BTreeMap<u16, u32>,
    outages: u32,
    longest: u64,
}
// Continuity belongs to the running client. A period with no observation
// (sleep, hidden comparison, paused host, local link loss) is never uptime.
#[derive(Default)]
pub(super) struct Line {
    prev: Option<(Instant, Duration)>,
    failed: Option<(Instant, u8)>,
}
#[derive(Default)]
pub(super) struct Observation {
    pub ms: Option<u64>,
    elapsed_ms: u64,
    outage: bool,
    longest: u64,
}
impl Line {
    pub fn sample(&mut self, t: Instant, interval: Duration, ms: Option<u64>) -> Observation {
        let elapsed = self.prev.replace((t, interval)).and_then(|(prev, prior)| {
            let dt = t.saturating_duration_since(prev);
            let step = prior.max(interval);
            (dt <= step + step / 2 + Duration::from_secs(4)).then_some(dt)
        });
        if elapsed.is_none() {
            self.failed = None;
        }
        let mut observation = Observation {
            ms,
            elapsed_ms: elapsed.unwrap_or_default().as_millis() as u64,
            ..Default::default()
        };
        if ms.is_none() {
            let (_, n) = self.failed.get_or_insert((t, 0));
            *n = n.saturating_add(1);
            observation.outage = *n == 3;
        }
        if let Some((start, 3..)) = self.failed {
            observation.longest = t.saturating_duration_since(start).as_secs();
        }
        if ms.is_some() {
            self.failed = None;
        }
        observation
    }
}
impl Drop for Journal {
    fn drop(&mut self) {
        self.save()
    }
}
impl Journal {
    pub(super) fn resource_sample(
        &mut self,
        key: &str,
        now: u64,
        summary: &crate::collectors::summary::Summary,
    ) {
        let record = self.records.entry(key.to_owned()).or_default();
        if record.resources.record(summary, now) {
            // Share the quality journal's periodic writes and final flush.
            self.quality_dirty = true;
            if let Some(at) = record.resources.expiry() {
                self.next_expiry = Some(self.next_expiry.map_or(at, |old| old.min(at)));
            }
        }
    }
    pub(super) fn resource_chart(
        &self,
        key: &str,
        now: u64,
        chart: &super::resources::ChartKey,
    ) -> crate::ResourceChart {
        self.records
            .get(key)
            .map_or_else(Default::default, |r| r.resources.chart(now, chart))
    }
    pub(super) fn resource_cursor(
        &self,
        key: &str,
        chart: &super::resources::ChartKey,
        x: f32,
    ) -> crate::ResourceCursor {
        self.records
            .get(key)
            .map_or_else(Default::default, |r| r.resources.inspect(chart, x))
    }
    pub(super) fn measure(
        &mut self,
        key: &str,
        now: u64,
        public: Option<&str>,
        sample: Observation,
    ) {
        let record = self.records.entry(key.into()).or_default();
        let bins = if let Some(address) = public {
            let hash = public_key(address);
            if record.public_key.as_deref() != Some(&hash) {
                record.public_key = Some(hash);
                record.comparison.clear();
            }
            &mut record.comparison
        } else {
            &mut record.quality
        };
        let hour = now / 3600;
        let rollover = bins.front().is_none_or(|h| h.hour != hour);
        if rollover {
            bins.retain(|h| h.hour < hour && hour - h.hour < 24);
            bins.push_front(Hour {
                hour,
                ..Default::default()
            });
        }
        // Split coverage at clock-hour boundaries. Do not bridge a missing
        // hour, a wall-clock adjustment, or data from an earlier launch.
        let in_hour = (now % 3600) * 1000;
        let spill = sample.elapsed_ms.saturating_sub(in_hour);
        if spill > 0 {
            if let Some(prior) = bins.get_mut(1).filter(|row| row.hour + 1 == hour) {
                prior.covered_ms = (prior.covered_ms + spill).min(3_600_000);
            }
        }
        let current = &mut bins[0];
        current.covered_ms = (current.covered_ms + sample.elapsed_ms.min(in_hour)).min(3_600_000);
        current.requests += 1;
        if let Some(ms) = sample.ms {
            current.successes += 1;
            current.timings += 1;
            current.sum += ms;
            *current
                .bins
                .entry(ms.div_ceil(5).min(1600) as u16)
                .or_default() += 1;
        }
        current.outages += u32::from(sample.outage);
        current.longest = current.longest.max(sample.longest);
        self.quality_dirty = true;
        if rollover || current.requests % 60 == 0 {
            self.save_stats();
        }
    }
    pub(super) fn quality(&self, key: &str, now: u64, public: bool) -> String {
        let mut totals = Hour::default();
        for h in self
            .records
            .get(key)
            .into_iter()
            .flat_map(|r| if public { &r.comparison } else { &r.quality })
            .filter(|h| h.hour <= now / 3600 && now / 3600 - h.hour < 24)
        {
            totals.covered_ms += h.covered_ms;
            totals.requests += h.requests;
            totals.successes += h.successes;
            totals.sum += h.sum;
            totals.timings += h.timings;
            totals.outages += h.outages;
            totals.longest = totals.longest.max(h.longest);
            for (bin, count) in &h.bins {
                *totals.bins.entry(*bin).or_default() += count;
            }
        }
        if totals.requests == 0 {
            return tr("diagnosis.wait").into();
        }
        let rate = 100. * totals.successes as f64 / totals.requests as f64;
        let mut rank = (totals.timings * 95).div_ceil(100);
        let mut latency = tr("quality.none").to_string();
        for (bin, count) in totals.bins {
            if rank > 0 && rank <= count {
                latency = msg!(
                    "quality.latency",
                    mean = totals.sum / totals.timings as u64,
                    p95 = bin * 5
                );
                break;
            }
            rank = rank.saturating_sub(count);
        }
        let seconds = totals.covered_ms / 1000;
        let span = if seconds < 60 {
            format!("{seconds}s")
        } else {
            format!("{}h{:02}m", seconds / 3600, seconds / 60 % 60)
        };
        let longest = totals.longest.min(WINDOW);
        let longest = if longest < 60 {
            format!("{longest}s")
        } else if longest < 3600 {
            format!("{}m{}s", longest / 60, longest % 60)
        } else {
            format!("{}h{:02}m", longest / 3600, longest / 60 % 60)
        };
        msg!(
            "quality.stats",
            rate = format_args!("{rate:.1}"),
            count = totals.requests,
            latency = latency,
            drops = totals.outages,
            longest = longest,
            span = span
        )
    }

    pub(crate) fn open(dir: &Path, hosts: &[HostConfig]) -> Self {
        let path = dir.join("vps-history.json");
        let state = config::read(&path, |s| serde_json::from_str(s).map_err(config::invalid)).ok();
        let mut journal = Self {
            file: state.as_ref().map(|_| path),
            records: state.unwrap_or_default(),
            dirty: false,
            quality_dirty: false,
            saving: None,
            next_expiry: None,
            displayed: None,
        };
        journal.reconcile(hosts);
        journal
    }

    pub(super) fn key(conf: &HostConfig) -> String {
        let canonical = endpoint(&conf.url)
            .map(|(url, _)| url)
            .unwrap_or_else(|_| conf.url.clone());
        format!(
            "{:x}",
            Sha256::digest(format!("{}:{canonical}", conf.metrics()))
        )
    }

    pub(crate) fn reconcile(&mut self, hosts: &[HostConfig]) {
        let keep: BTreeMap<_, _> = hosts
            .iter()
            .take(LIMIT)
            .map(|c| {
                (
                    Self::key(c),
                    (
                        c.quota(),
                        c.public_endpoint().ok().flatten().map(|a| public_key(&a)),
                    ),
                )
            })
            .collect();
        self.records.retain(|key, record| {
            let Some((quota, public)) = keep.get(key) else {
                self.dirty = true;
                return false;
            };
            if &record.public_key != public {
                record.comparison.clear();
                record.public_key = public.clone();
                self.dirty = true;
            }
            if record.warned.is_some_and(|(q, _)| Some(q) != *quota) {
                record.warned = None;
                self.dirty = true;
            }
            if record.budget.is_some_and(|(q, _, _)| Some(q) != *quota) {
                record.budget = None;
                self.dirty = true;
            }
            true
        });
        self.prune(memo::now() / 1000);
    }

    // The calendar can advance while all hosts are intentionally paused.
    pub(super) fn expire(&mut self, now: u64) {
        if self.next_expiry.is_some_and(|at| now >= at) {
            self.prune(now);
        }
    }

    fn prune(&mut self, now: u64) {
        self.displayed = None;
        self.next_expiry = None;
        for r in self.records.values_mut() {
            self.quality_dirty |= r.resources.prune(now);
            if let Some(at) = r.resources.expiry() {
                self.next_expiry = Some(self.next_expiry.map_or(at, |old| old.min(at)));
            }
            let len = r.entries.len();
            r.entries.retain(|(at, _)| *at <= now && now - at < WINDOW);
            r.entries.truncate(MAX_ENTRIES);
            if let Some((at, _)) = r.entries.back() {
                let deadline = at.saturating_add(WINDOW);
                self.next_expiry = Some(self.next_expiry.map_or(deadline, |old| old.min(deadline)));
            }
            self.dirty |= len != r.entries.len();
        }
        if self.dirty {
            self.save();
        } else if self.quality_dirty {
            self.save_stats();
        }
    }

    fn finish_stats(&mut self) {
        if let Some(worker) = self.saving.take() {
            if !matches!(worker.join(), Ok(Ok(()))) {
                self.quality_dirty = true;
            }
        }
    }

    fn save_stats(&mut self) {
        // Never enqueue an unbounded series of snapshots if the disk is slow.
        if self.saving.as_ref().is_some_and(|w| !w.is_finished()) {
            return;
        }
        self.finish_stats();
        let Some(path) = self.file.clone() else {
            return;
        };
        let Ok(raw) = serde_json::to_vec(&self.records) else {
            return;
        };
        if let Ok(worker) = std::thread::Builder::new()
            .name("pulse-history".into())
            .spawn(move || config::atomic_write(&path, &raw))
        {
            self.saving = Some(worker);
            self.quality_dirty = false;
        }
    }

    fn save(&mut self) {
        self.finish_stats();
        if !self.dirty && !self.quality_dirty {
            return;
        }
        let Some(file) = self.file.as_ref() else {
            return;
        };
        if serde_json::to_vec(&self.records)
            .map_err(config::invalid)
            .and_then(|raw| config::atomic_write(file, &raw))
            .is_ok()
        {
            self.dirty = false;
            self.quality_dirty = false;
        }
    }

    pub(super) fn observe(
        &mut self,
        key: &str,
        now: u64,
        events: &mut Vec<Event>,
        budget: Option<(Quota, Usage)>,
    ) {
        if let Some((q, u)) = budget {
            let record = self.records.entry(key.into()).or_default();
            let previous = record
                .budget
                .filter(|(prior, start, _)| *prior == q && *start == u.start)
                .map_or(0, |(_, _, tier)| tier);
            if let Some(projected) = u
                .projected
                .filter(|&n| n > q.limit() && previous == 0 && u.tier == 0)
            {
                if record.warned != Some((q, u.start)) {
                    record.warned = Some((q, u.start));
                    events.push(Event::Forecast {
                        projected,
                        limit: q.gb(),
                    });
                }
            }
            if u.tier > previous {
                events.push(Event::Budget {
                    tier: u.tier,
                    used: u.used,
                    limit: q.gb(),
                });
                record.budget = Some((q, u.start, u.tier));
            }
        }
        if !events.is_empty() {
            let record = self.records.entry(key.into()).or_default();
            for e in events.iter() {
                record.entries.push_front((now, *e));
            }
            self.dirty = true;
            self.prune(now);
        } else {
            self.expire(now);
        }
    }

    // Age labels change at midnight. Avoid reformatting hundreds of
    // timestamped rows at the refresh rate of the CPU graph.
    pub(super) fn publish(&mut self, ui: &crate::App, key: &str, now: u64) {
        use slint::Model;
        let day = date(now);
        ui.set_history_saved(self.persistent());
        if ui.get_host_events().row_count() > 0
            && self
                .displayed
                .as_ref()
                .is_some_and(|(k, d)| k == key && *d == day)
        {
            return;
        }
        let rows = self.rows(key, now);
        if !rows.is_empty() || ui.get_host_events().row_count() > 0 {
            self.displayed = Some((key.to_owned(), day));
            ui.set_host_events(crate::model(rows));
        }
    }

    fn rows(&self, key: &str, now: u64) -> Vec<HostEvent> {
        let today = date(now);
        self.records
            .get(key)
            .into_iter()
            .flat_map(|r| r.entries.iter())
            .filter(|(at, _)| *at <= now && now - at < WINDOW)
            .map(|(at, e)| e.row(*at, today))
            .collect()
    }

    pub(super) fn persistent(&self) -> bool {
        self.file.is_some() && !self.dirty
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collectors::traffic::{Bytes, Daily, Totals};
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;

    fn config() -> HostConfig {
        let mut cfg: HostConfig = toml::from_str(
            "name = 'Example'\nurl = '127.0.0.1:1'\n[quota]\ngb = 100\nfuture_field = 'private'",
        )
        .unwrap();
        cfg.inline_key = Some(format!("fixture-{}", std::process::id()));
        cfg
    }

    fn reading(q: Quota, gb: u64, date: u32) -> Option<(Quota, Usage)> {
        let bytes = Bytes {
            up: gb * 1_000_000_000,
            down: 0,
        };
        let totals = Totals {
            month: bytes,
            ..Default::default()
        };
        q.usage(
            Some(totals),
            &[Daily {
                date,
                bytes: Some(bytes),
            }],
            0,
        )
        .map(|u| (q, u))
    }

    #[test]
    fn resources_are_private_flushed_in_order_and_expire_while_paused() {
        use crate::collectors::summary::Summary;
        let dir = tempfile::tempdir().unwrap();
        let conf = config();
        let key = Journal::key(&conf);
        let file = dir.path().join("vps-history.json");
        let now = memo::now() / 1000;
        let make = || Journal::open(dir.path(), std::slice::from_ref(&conf));
        let mut journal = make();
        let mut sample = Summary {
            sampled_at: now.saturating_sub(1),
            cpu: Some(97.),
            ..Default::default()
        };
        journal.resource_sample(&key, now, &sample);
        journal.measure(&key, now, None, Observation::default());
        sample.sampled_at = now;
        journal.resource_sample(&key, now, &sample);
        journal.observe(&key, now, &mut vec![Event::Cpu], None);
        drop(journal);
        let raw = std::fs::read_to_string(&file).unwrap();
        assert!(!raw.contains(&conf.url) && !raw.contains(&conf.name));
        assert!(!raw.contains(conf.inline_key.as_deref().unwrap()));
        assert!(!raw.contains("network") && !raw.contains("addresses"));
        #[cfg(unix)]
        assert_eq!(
            std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let mut journal = make();
        assert!(!journal.records[&key].resources.empty());
        assert_eq!(journal.rows(&key, now).len(), 1);
        journal.expire(now + WINDOW);
        assert!(journal.records[&key].resources.empty());
        drop(journal);
        let raw = std::fs::read_to_string(&file).unwrap();
        assert!(!raw.contains("resources"));
        let mut journal = make();
        journal.resource_sample(&key, now, &sample);
        journal.expire(now + WINDOW);
        assert!(journal.records[&key].resources.empty());
    }

    #[test]
    fn quality_rolls_over_and_survives_restart() {
        let d = tempfile::tempdir().unwrap();
        let c = config();
        let key = Journal::key(&c);
        let mut j = Journal::open(d.path(), std::slice::from_ref(&c));
        for i in 1..=20 {
            j.measure(
                &key,
                100,
                None,
                Observation {
                    ms: Some(i * 5),
                    ..Default::default()
                },
            );
        }
        j.measure(
            &key,
            101,
            None,
            Observation {
                outage: true,
                longest: 90,
                ..Default::default()
            },
        );
        drop(j);
        let j = Journal::open(d.path(), &[c]);
        let q = j.quality(&key, 102, false);
        assert!(q.contains("95.2%") && q.contains("95 ms") && q.contains("Drops 1"));
        assert_eq!(j.quality(&key, 86400, false), "Waiting for data");
    }
    #[test]
    fn comparison_has_independent_observed_time_and_resets_on_target_change() {
        let d = tempfile::tempdir().unwrap();
        let mut c = config();
        c.public_address = Some("localhost:42".into());
        let key = Journal::key(&c);
        let mut j = Journal::open(d.path(), std::slice::from_ref(&c));
        let mut line = Line::default();
        let t = Instant::now();
        let step = Duration::from_secs(5);
        for (offset, ms) in [
            (0, Some(9)),
            (5, None),
            (10, None),
            (15, None),
            (20, Some(11)),
            (200, Some(10)),
        ] {
            j.measure(
                &key,
                500 + offset,
                Some("localhost:42"),
                line.sample(t + Duration::from_secs(offset), step, ms),
            );
        }
        j.measure(
            &key,
            700,
            None,
            Observation {
                ms: Some(35),
                ..Default::default()
            },
        );
        let q = j.quality(&key, 700, true);
        assert!(
            q.contains("50.0%") && q.contains("Span 20s") && q.contains("Drops 1 · Max 15s"),
            "{q}"
        );
        drop(j);
        let mut j = Journal::open(d.path(), std::slice::from_ref(&c));
        assert_eq!(q, j.quality(&key, 700, true));
        c.public_address = Some("localhost:43".into());
        j.reconcile(&[c]);
        assert_eq!(j.quality(&key, 701, true), "Waiting for data");
        assert!(j.quality(&key, 701, false).contains("35 ms"));
        let text = std::fs::read_to_string(d.path().join("vps-history.json")).unwrap();
        assert!(!text.contains("localhost"));
    }

    #[test]
    fn projection_is_deduplicated_across_restarts_and_does_not_mask_thresholds() {
        let d = tempfile::tempdir().unwrap();
        let c = config();
        let key = Journal::key(&c);
        let q = c.quota().unwrap();
        let t = memo::now() / 1000;
        for (i, (date, gb, expected)) in [
            (20260405, 20, true),
            (20260405, 20, false),
            (20260406, 82, true),
            (20260505, 30, true),
        ]
        .into_iter()
        .enumerate()
        {
            let mut j = Journal::open(d.path(), std::slice::from_ref(&c));
            let mut u = reading(q, gb, date).unwrap().1;
            u.projected = Some(q.limit() * 2);
            let mut events = vec![];
            j.observe(&key, t, &mut events, Some((q, u)));
            assert_eq!(!events.is_empty(), expected);
            if i == 2 {
                assert!(matches!(events[0], Event::Budget { tier: 80, .. }));
            }
        }
    }

    #[test]
    fn budget_alerts_are_once_per_tier_even_after_restart_and_journal_expiry() {
        let dir = tempfile::tempdir().unwrap();
        let conf = config();
        let key = Journal::key(&conf);
        let q = conf.quota().unwrap();
        let file = dir.path().join("vps-history.json");
        let now = memo::now() / 1000;
        let mut log = Journal::open(dir.path(), std::slice::from_ref(&conf));
        let mut events = Vec::new();
        log.observe(
            &key,
            now - 2 * WINDOW,
            &mut events,
            reading(q, 80, 20260402),
        );
        assert!(matches!(
            events.as_slice(),
            [Event::Budget { tier: 80, .. }]
        ));
        let raw = std::fs::read_to_string(&file).unwrap();
        for secret in [&conf.name, &conf.url, conf.inline_key.as_ref().unwrap()] {
            assert!(!raw.contains(secret));
        }
        assert!(!raw.contains("future_field") && !raw.contains("private"));
        #[cfg(unix)]
        assert_eq!(
            std::fs::metadata(&file).unwrap().permissions().mode() & 0o077,
            0
        );
        let mut log = Journal::open(dir.path(), std::slice::from_ref(&conf));
        assert!(log.rows(&key, now).is_empty());
        for (date, gb, tier) in [
            (20260404, 81, 0),
            (20260404, 95, 95),
            (20260404, 70, 0),
            (20260404, 97, 0),
            (20260502, 101, 95),
            (20260503, 84, 0),
        ] {
            events.clear();
            log.observe(&key, now, &mut events, reading(q, gb, date));
            assert_eq!(
                events
                    .first()
                    .map(|e| match e {
                        Event::Budget { tier, .. } => *tier,
                        _ => panic!(),
                    })
                    .unwrap_or(0),
                tier
            );
        }
        assert_eq!(log.rows(&key, now).len(), 2);
        log.reconcile(&[]);
        assert!(!std::fs::read_to_string(file).unwrap().contains(&key));
    }

    #[test]
    fn journal_is_newest_first_bounded_by_host_and_window_and_preserves_corruption() {
        let dir = tempfile::tempdir().unwrap();
        let conf = config();
        let key = Journal::key(&conf);
        let mut log = Journal::open(dir.path(), std::slice::from_ref(&conf));
        let now = memo::now() / 1000;
        log.observe(&key, now - WINDOW, &mut vec![Event::Offline], None);
        log.observe(&key, now - 5, &mut vec![Event::Restored(80)], None);
        log.observe(&key, now, &mut vec![Event::Cpu, Event::CpuOk], None);
        let rows = log.rows(&key, now);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].title, tr("event.low_cpu"));
        assert_eq!(rows[2].detail, "Offline for 1m 20s");
        assert!(log.rows("unrelated", now).is_empty());
        assert!(log.rows(&key, now + WINDOW).is_empty());
        log.observe(&key, now, &mut vec![Event::Disk; 300], None);
        assert_eq!(log.rows(&key, now).len(), MAX_ENTRIES);
        log.expire(now + WINDOW - 1);
        assert_eq!(log.records[&key].entries.len(), MAX_ENTRIES);
        log.expire(now + WINDOW);
        assert!(log.records[&key].entries.is_empty());
        let file = dir.path().join("vps-history.json");
        std::fs::write(&file, "invalid").unwrap();
        let mut log = Journal::open(dir.path(), &[conf]);
        log.observe(&key, now, &mut vec![Event::DiskOk], None);
        assert!(!log.persistent());
        assert_eq!(log.rows(&key, now).len(), 1);
        assert_eq!(std::fs::read_to_string(file).unwrap(), "invalid");
    }
}
