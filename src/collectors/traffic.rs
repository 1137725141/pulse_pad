//! Day/month totals use interface byte counters, never integrated rates or
//! the UI's current interface. Keep names and checkpoints local to the machine.
use super::{
    app_traffic::{Applications, Rankings, Worker},
    network::Rate,
};
use crate::{config, memo};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Bytes {
    pub up: u64,
    pub down: u64,
}

impl Bytes {
    pub(crate) fn add(&mut self, other: Self) {
        self.up = self.up.saturating_add(other.up);
        self.down = self.down.saturating_add(other.down);
    }

    pub(super) fn add_since(&mut self, change: Self, previous: u64, start: u64, now: u64) {
        // Interpolate only the sample straddling midnight. Local midnights
        // are computed by mktime, so DST days need not have 86400 seconds.
        let share = |n: u64| {
            if previous >= start || now <= previous {
                n
            } else {
                (n as u128 * now.saturating_sub(start) as u128 / (now - previous) as u128) as u64
            }
        };
        self.add(Self {
            up: share(change.up),
            down: share(change.down),
        });
    }

    pub fn label(self) -> String {
        format!("↑ {}   ↓ {}", amount(self.up), amount(self.down))
    }
}

pub fn amount(n: u64) -> String {
    let n = n as f64;
    if n >= 1e12 {
        format!("{:.1} TB", n / 1e12)
    } else if n >= 1e9 {
        format!("{:.1} GB", n / 1e9)
    } else if n >= 1e6 {
        format!("{:.1} MB", n / 1e6)
    } else {
        format!("{:.0} KB", n / 1e3)
    }
}

#[derive(Default, Clone, Copy, Serialize, Deserialize)]
pub struct Totals {
    pub today: Bytes,
    pub month: Bytes,
    pub persistent: bool,
}

// Calendar dates travel with the totals. A server's midnight may be on
// a different date than the desktop's, especially near a billing boundary.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct Daily {
    pub date: u32, // YYYYMMDD in the machine's local calendar
    pub bytes: Option<Bytes>,
}

pub(crate) fn date(seconds: u64) -> Option<u32> {
    let t = memo::local_date(seconds.checked_mul(1000)?)?;
    if !(70..=8099).contains(&t.tm_year) {
        return None;
    }
    ((t.tm_year + 1900) * 10000 + (t.tm_mon + 1) * 100 + t.tm_mday)
        .try_into()
        .ok()
}

const DAYS: usize = 31;

pub fn uptime_label(seconds: u64) -> String {
    if seconds >= 86400 {
        msg!(
            "time.days_hours",
            days = seconds / 86400,
            hours = seconds / 3600 % 24
        )
    } else {
        msg!(
            "time.hours_minutes",
            hours = seconds / 3600,
            minutes = seconds / 60 % 60
        )
    }
}

fn physical(name: &str) -> bool {
    #[cfg(windows)]
    if [
        "Ethernet",
        "Wi-Fi",
        "WLAN",
        "Cellular",
        "以太网",
        "无线网络连接",
    ]
    .iter()
    .any(|prefix| name.starts_with(prefix))
    {
        return true;
    }
    // Count common Ethernet (including cloud virtual NICs), Wi-Fi and cellular
    // adapters. Do not count the same bytes again on VPNs, bridges or containers.
    ["en", "eth", "wl", "ww", "usb", "rmnet", "em", "venet"]
        .iter()
        .any(|prefix| name.starts_with(prefix))
        && !name.contains(['.', ':'])
}

#[derive(Default, Serialize, Deserialize)]
struct Ledger {
    boot: u64,
    day: u64,
    month: u64,
    today: Bytes,
    monthly: Bytes,
    last: BTreeMap<String, (u64, Bytes)>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    history: BTreeMap<u64, Bytes>,
    #[serde(default, skip_serializing_if = "Applications::empty")]
    apps: Applications,
}

pub(crate) fn periods(timestamp: u64) -> Option<(u64, u64)> {
    let mut local = memo::local_date(timestamp.checked_mul(1000)?)?;
    local.tm_hour = 0;
    local.tm_min = 0;
    local.tm_sec = 0;
    local.tm_isdst = -1;
    // localtime_r provided a valid, initialized local calendar.
    let day = u64::try_from(unsafe { crate::memo::mktime(&mut local) }).ok()?;
    local.tm_mday = 1;
    local.tm_isdst = -1;
    let month = u64::try_from(unsafe { crate::memo::mktime(&mut local) }).ok()?;
    Some((day, month))
}

// AF_LINK on Darwin exposes 32-bit counters. Active GUI samples may have
// already extended them over multiple wraps, while an idle checkpoint or a
// restarted process has only the low word. Compare the same width either way.
// A small backwards step is treated as a NIC reset, never a near-4-GiB jump.
fn byte_delta(new: u64, old: u64, short_counter: bool) -> u64 {
    if !short_counter {
        return new.checked_sub(old).unwrap_or(new);
    }
    let (n, o) = (new as u32, old as u32);
    if n < o && o - n <= i32::MAX as u32 {
        u64::from(n)
    } else {
        u64::from(n.wrapping_sub(o))
    }
}

impl Ledger {
    fn daily(&self, count: usize) -> Vec<Daily> {
        let mut start = self.day;
        let mut out = Vec::new();
        for i in 0..count.min(DAYS) {
            let Some(date) = date(start) else { break };
            let bytes = if i == 0 {
                (!self.last.is_empty()).then_some(self.today)
            } else {
                self.history.get(&start).copied()
            };
            out.push(Daily { date, bytes });
            let Some((prior, _)) = start.checked_sub(1).and_then(periods) else {
                break;
            };
            start = prior;
        }
        out
    }

    // Preserve both halves of a counter change spanning midnight. Use the
    // same interpolation as today's total, including on 23/25 hour days.
    fn split_change(&mut self, change: Bytes, since: u64, now: u64) {
        let mut after = Bytes::default();
        after.add_since(change, since, self.day, now);
        self.today.add(after);
        let mut end = self.day;
        for _ in 1..DAYS {
            if end <= since {
                break;
            }
            let Some((start, _)) = periods(end - 1) else {
                break;
            };
            let mut combined = Bytes::default();
            combined.add_since(change, since, start, now);
            self.history.entry(start).or_default().add(Bytes {
                up: combined.up.saturating_sub(after.up),
                down: combined.down.saturating_sub(after.down),
            });
            end = start;
            after = combined;
        }
    }

    fn observe(&mut self, now: u64, boot: u64, (day, month): (u64, u64), rates: &[Rate]) {
        if self.day != day || self.month != month {
            self.apps.rollover(self.month != month);
        }
        if self.day != day {
            if self.day < day && !self.last.is_empty() {
                self.history.insert(self.day, self.today);
            }
            self.history
                .retain(|&start, _| start < day && day - start <= 31 * 86400);
            self.day = day;
            self.today = Bytes::default();
        }
        if self.month != month {
            self.month = month;
            self.monthly = Bytes::default();
        }
        if self.boot != boot {
            self.last.clear();
            self.boot = boot;
        }
        for link in rates.iter().filter(|r| physical(&r.name)) {
            let current = Bytes {
                up: link.sent,
                down: link.received,
            };
            let previous = self.last.get(&link.name).copied();
            if previous.is_none() && self.last.len() >= 64 {
                continue;
            }
            let (since, before) = previous.unwrap_or((boot, Bytes::default()));
            let short = cfg!(target_os = "macos");
            let change = Bytes {
                up: byte_delta(current.up, before.up, short),
                down: byte_delta(current.down, before.down, short),
            };
            // On first observation we only know the current boot's total.
            // Never charge bytes from before the reporting period to it.
            if previous.is_some() || boot >= day {
                self.split_change(change, since, now);
            }
            if previous.is_some() || boot >= month {
                self.monthly.add_since(change, since, month, now);
            }
            if let Some(entry) = self.last.get_mut(&link.name) {
                *entry = (now, current);
            } else {
                self.last.insert(link.name.clone(), (now, current));
            }
        }
        while self.history.len() >= DAYS {
            self.history.pop_first();
        }
    }
}

pub struct Tracker {
    path: Option<PathBuf>,
    ledger: Ledger,
    boot: u64,
    attempted: Option<u64>,
    persistent: bool,
    dirty: bool,
    cached_periods: Option<(u64, u64, u64)>,
    desktop: Option<Worker>,
    checkpoint: Option<std::sync::mpsc::Receiver<bool>>,
    checkpoint_secs: u64,
}

impl Tracker {
    pub fn open(path: Option<PathBuf>) -> Self {
        let state = path.as_deref().and_then(|file| {
            config::read(file, |s| serde_json::from_str(s).map_err(config::invalid)).ok()
        });
        let boot = super::native::boot_time().unwrap_or_else(|| {
            (memo::now() / 1000).saturating_sub(super::summary::uptime().unwrap_or_default())
        });
        Self {
            // No data directory or a corrupt checkpoint means memory only.
            path: path.filter(|_| state.is_some()),
            ledger: state.unwrap_or_default(),
            boot,
            attempted: None,
            persistent: false,
            dirty: false,
            cached_periods: None,
            desktop: None,
            checkpoint: None,
            checkpoint_secs: 60,
        }
    }

    // Opt in from the desktop session only. Never add application data to
    // Totals, which is also serialized into the headless service's summary.
    pub fn start_desktop(&mut self) {
        self.desktop.get_or_insert_with(Worker::start);
    }

    pub fn set_app_cadence(&mut self, mini: bool, hidden: bool) {
        self.checkpoint_secs = if hidden {
            180
        } else if mini {
            120
        } else {
            60
        };
        if let Some(worker) = &mut self.desktop {
            worker.set_cadence(mini, hidden);
        }
    }

    pub fn expand_apps(&mut self, visible: bool, live: bool) {
        if let Some(worker) = &mut self.desktop {
            worker.expand(visible, live);
        }
    }

    pub fn persistent(&self) -> bool {
        self.persistent
    }

    pub fn daily(&self, count: usize) -> Vec<Daily> {
        self.ledger.daily(count)
    }

    pub fn rates(&self, upload: bool) -> Option<Vec<(String, Bytes)>> {
        self.desktop
            .as_ref()
            .filter(|w| w.available())
            .map(|w| w.rates(upload))
    }

    pub fn usage(&self, name: &str) -> Option<(Bytes, Bytes)> {
        self.ledger.apps.usage(name)
    }

    pub fn rankings(&self, monthly: bool) -> Rankings {
        self.ledger.apps.rankings(
            monthly,
            self.ledger.day,
            self.desktop.as_ref().is_some_and(Worker::available),
        )
    }

    pub fn update(&mut self, now: u64, links: &[Rate]) -> Option<Totals> {
        let (day, month) = match self.cached_periods {
            Some((minute, day, month)) if minute == now / 60 => (day, month),
            _ => {
                let (day, month) = periods(now)?;
                self.cached_periods = Some((now / 60, day, month));
                (day, month)
            }
        };
        let rollover = self.ledger.day != day;
        self.ledger.observe(now, self.boot, (day, month), links);
        if let Some(worker) = &mut self.desktop {
            worker.collect(&mut self.ledger.apps, now, day, month);
        }
        self.dirty = true;
        if let Some(reply) = &self.checkpoint {
            match reply.try_recv() {
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                result => {
                    self.persistent = result.unwrap_or(false);
                    self.checkpoint = None;
                }
            }
        }
        if (rollover
            || self
                .attempted
                .is_none_or(|at| now.abs_diff(at) >= self.checkpoint_secs))
            && self.checkpoint.is_none()
        {
            // Reuse the desktop accounting worker for fsync. A busy queue
            // defers a checkpoint to the next sample without blocking input.
            if let (Some(worker), Some(path)) = (&self.desktop, &self.path) {
                if let Ok(bytes) = serde_json::to_vec(&self.ledger) {
                    self.checkpoint = worker.checkpoint(path, bytes);
                    if self.checkpoint.is_some() {
                        self.attempted = Some(now);
                    }
                }
            } else {
                self.save(now);
            }
        }
        (!self.ledger.last.is_empty()).then_some(Totals {
            today: self.ledger.today,
            month: self.ledger.monthly,
            persistent: self.persistent,
        })
    }

    fn save(&mut self, now: u64) {
        let Some(path) = self.path.as_ref() else {
            return;
        };
        if !self.dirty {
            return;
        }
        self.attempted = Some(now);
        if serde_json::to_vec(&self.ledger)
            .map_err(config::invalid)
            .and_then(|bytes| config::atomic_write(path, &bytes))
            .is_ok()
        {
            self.persistent = true;
            self.dirty = false;
        } else {
            self.persistent = false;
        }
    }
}

impl Drop for Tracker {
    fn drop(&mut self) {
        if let Some(worker) = &mut self.desktop {
            worker.finish();
            let ledger = &mut self.ledger;
            worker.collect(
                &mut ledger.apps,
                memo::now() / 1000,
                ledger.day,
                ledger.month,
            );
            self.dirty = !ledger.apps.empty() || self.dirty;
        }
        self.save(memo::now() / 1000);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rate(name: &str, counter: u64) -> Rate {
        Rate {
            name: name.into(),
            sent: counter,
            received: counter * 2,
            ..Default::default()
        }
    }
    #[test]
    fn idle_and_extended_samples_use_the_same_darwin_counter_width() {
        let wrap = 1u64 << 32;
        let counters = [wrap - 4, wrap + 3, 8, wrap + 12, 15];
        let total: u64 = counters
            .windows(2)
            .map(|pair| byte_delta(pair[1], pair[0], true))
            .sum();
        assert_eq!(total, 19);
        assert_eq!(byte_delta(3, wrap - 4, true), 7);
        assert_eq!(byte_delta(7, wrap + 20, true), 7);
        assert_eq!(byte_delta(2 * wrap + 60, 45, false), 2 * wrap + 15);
        assert_eq!(byte_delta(10, 3 * wrap, false), 10);
    }

    #[test]
    fn desktop_checkpoint_finishes_before_last_exit_save() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("traffic.json");
        let t = 1800000000;
        {
            let mut tracker = Tracker::open(Some(file.clone()));
            tracker.start_desktop();
            tracker.set_app_cadence(true, true);
            tracker.update(t, &[rate("eth0", 100)]);
            assert!(tracker.checkpoint.is_some());
            tracker.update(t + 1, &[rate("eth0", 240)]);
            tracker.update(t + 2, &[rate("eth0", 520)]);
            assert!(tracker.attempted.is_some());
        }
        let check: Ledger = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        assert_eq!(check.last["eth0"].0, t + 2);
    }

    #[test]
    fn multiple_interfaces_resets_boot_and_midnight_do_not_double_count() {
        let mut l = Ledger::default();
        l.observe(
            100,
            10,
            (5, 1),
            &[rate("eth0", 40), rate("utun5", 400), rate("veth0", 500)],
        );
        l.observe(110, 10, (5, 1), &[rate("en0", 10)]);
        l.observe(120, 10, (5, 1), &[rate("en0", 20), rate("eth0", 50)]);
        assert_eq!(l.today, Bytes { up: 70, down: 140 });
        l.observe(130, 10, (5, 1), &[rate("en0", 2)]);
        assert_eq!(l.today.up, 72);
        l.observe(140, 135, (5, 1), &[rate("en0", 5)]);
        assert_eq!(l.today.up, 77);
        l.observe(150, 135, (145, 1), &[rate("en0", 25)]);
        assert_eq!((l.today.up, l.monthly.up), (10, 97));
        l.observe(160, 135, (155, 155), &[rate("en0", 45)]);
        assert_eq!((l.today.up, l.monthly.up), (10, 10));
    }
    #[test]
    fn without_a_writable_directory_usage_is_still_visible_as_temporary() {
        let mut tracker = Tracker::open(None);
        tracker.boot = 1;
        let t = 1_800_000_000;
        let first = tracker.update(t, &[rate("eth0", 100)]).unwrap();
        let next = tracker.update(t + 1, &[rate("eth0", 125)]).unwrap();
        assert!(!first.persistent && !next.persistent);
        assert_eq!(next.today, Bytes { up: 25, down: 50 });
        assert_eq!(next.month, next.today);
    }
    #[test]
    fn legacy_ledger_accepts_desktop_rankings_and_keeps_them_private_on_restart() {
        #[cfg(unix)]
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("traffic.json");
        let t = 1_800_000_000;
        let (day, month) = periods(t).unwrap();
        let mut checkpoint = serde_json::json!({
            "boot": 1, "day": day, "month": month,
            "today": {"up": 40, "down": 21},
            "monthly": {"up": 81, "down": 120},
            "last": {"eth0": [t, {"up": 100, "down": 200}]}
        });
        std::fs::write(&path, checkpoint.to_string()).unwrap();
        let mut tracker = Tracker::open(Some(path.clone()));
        tracker.boot = 1;
        assert!(tracker.rankings(false).up.is_empty());
        assert_eq!(
            tracker
                .update(t + 1, &[rate("eth0", 125)])
                .unwrap()
                .month
                .up,
            106
        );
        drop(tracker);
        checkpoint = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert!(checkpoint.get("apps").is_none());
        checkpoint["apps"] = serde_json::json!({
            "started": t, "by_name": {"Files": {
                "today": {"up": 15, "down": 17}, "month": {"up": 50, "down": 70}
            }}
        });
        std::fs::write(&path, checkpoint.to_string()).unwrap();
        let mut tracker = Tracker::open(Some(path.clone()));
        tracker.boot = 1;
        let totals = tracker.update(t + 2, &[rate("eth0", 128)]).unwrap();
        assert_eq!(totals.today.up, 68);
        assert!(!serde_json::to_string(&totals).unwrap().contains("Files"));
        drop(tracker);
        let reopened = Tracker::open(Some(path.clone()));
        assert_eq!(reopened.rankings(false).up, [("Files".into(), 15)]);
        assert_eq!(reopened.rankings(true).down, [("Files".into(), 70)]);
        #[cfg(unix)]
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o077,
            0
        );
    }

    #[test]
    fn checkpoint_survives_restart_and_does_not_charge_unknown_previous_days() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("totals.json");
        let t = 1_800_000_000;
        {
            let mut tracker = Tracker::open(Some(path.clone()));
            tracker.boot = 1;
            let first = tracker.update(t, &[rate("eth0", 1000)]).unwrap();
            assert_eq!(first.today.up, 0);
            assert!(first.persistent);
            tracker.update(t + 1, &[rate("eth0", 1020)]);
        }
        let mut tracker = Tracker::open(Some(path.clone()));
        tracker.boot = 1;
        let next = tracker.update(t + 2, &[rate("eth0", 1050)]).unwrap();
        assert_eq!(next.month, Bytes { up: 50, down: 100 });
        drop(tracker);
        std::fs::write(&path, "broken").unwrap();
        assert!(
            !Tracker::open(Some(path.clone()))
                .update(t, &[rate("eth0", 1)])
                .unwrap()
                .persistent
        );
        assert_eq!(std::fs::read_to_string(path).unwrap(), "broken");
    }

    #[test]
    fn daily_history_preserves_both_halves_of_midnight_and_unknown_dates() {
        let midnight = periods(1_800_000_000).unwrap().0;
        let mut ledger = Ledger::default();
        let boot = midnight - 120;
        ledger.observe(
            midnight - 3,
            boot,
            periods(midnight - 3).unwrap(),
            &[rate("en0", 200)],
        );
        ledger.observe(
            midnight + 2,
            boot,
            periods(midnight + 2).unwrap(),
            &[rate("en0", 301)],
        );
        let days = ledger.daily(7);
        assert_eq!(days.len(), 7);
        assert_eq!(days[0].bytes, Some(Bytes { up: 40, down: 80 }));
        assert_eq!(days[1].bytes, Some(Bytes { up: 261, down: 522 }));
        assert!(days[2..].iter().all(|d| d.bytes.is_none()));
        assert!(days.windows(2).all(|pair| pair[0].date > pair[1].date));
        let saved = serde_json::to_vec(&ledger).unwrap();
        let mut restored: Ledger = serde_json::from_slice(&saved).unwrap();
        let t = midnight + 600;
        restored.observe(t, t - 10, periods(t).unwrap(), &[rate("en0", 50)]);
        assert_eq!(restored.daily(7)[0].bytes.unwrap().up, 90);
        assert_eq!(restored.daily(7)[1], days[1]);
    }

    #[test]
    fn daily_history_is_bounded_and_reconciles_with_interface_totals() {
        let mut ledger = Ledger::default();
        let t = 1_800_000_000;
        let since = periods(t).unwrap().0 + 10 * 3600;
        for n in 0..50 {
            let at = since + 86400 * n;
            ledger.observe(
                at,
                since - 1,
                periods(at).unwrap(),
                &[rate("eth0", n * 86400), rate("utun0", 100 * n)],
            );
        }
        let days = ledger.daily(90);
        assert_eq!(days.len(), 31);
        assert_eq!(ledger.history.len(), 30);
        assert!(days.iter().all(|d| d.bytes.is_some()));
        assert_eq!(days[1].bytes.unwrap().up, 86400);
        let (last, _) = periods(since + 86400 * 49).unwrap();
        let (first, _) = periods(since + 86400 * 43).unwrap();
        let measured: u64 = days.iter().take(7).map(|d| d.bytes.unwrap().up).sum();
        assert_eq!(measured - days[0].bytes.unwrap().up, last - first);
    }
}
