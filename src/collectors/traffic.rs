//! Day/month totals use interface byte counters, never integrated rates or
//! the UI's current interface. Keep names and checkpoints local to the machine.
use super::network::Rate;
use crate::{config, memo};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Bytes {
    pub up: u64,
    pub down: u64,
}

impl Bytes {
    fn add_since(&mut self, change: Self, previous: u64, start: u64, now: u64) {
        // Interpolate only the sample straddling midnight. Local midnights
        // are computed by mktime, so DST days need not have 86400 seconds.
        let share = |n: u64| {
            if previous >= start || now <= previous {
                n
            } else {
                (n as u128 * now.saturating_sub(start) as u128 / (now - previous) as u128) as u64
            }
        };
        self.up = self.up.saturating_add(share(change.up));
        self.down = self.down.saturating_add(share(change.down));
    }

    pub fn label(self) -> String {
        fn amount(n: u64) -> String {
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
        format!("↑ {}   ↓ {}", amount(self.up), amount(self.down))
    }
}

#[derive(Default, Clone, Copy, Serialize, Deserialize)]
pub struct Totals {
    pub today: Bytes,
    pub month: Bytes,
    pub persistent: bool,
}

pub fn uptime_label(seconds: u64) -> String {
    if seconds >= 86400 {
        format!("{}天 {}小时", seconds / 86400, seconds / 3600 % 24)
    } else {
        format!("{}小时 {}分", seconds / 3600, seconds / 60 % 60)
    }
}

fn physical(name: &str) -> bool {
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
}

fn periods(timestamp: u64) -> Option<(u64, u64)> {
    let mut local = memo::local_date(timestamp.checked_mul(1000)?)?;
    local.tm_hour = 0;
    local.tm_min = 0;
    local.tm_sec = 0;
    local.tm_isdst = -1;
    // localtime_r provided a valid, initialized local calendar.
    let day = u64::try_from(unsafe { libc::mktime(&mut local) }).ok()?;
    local.tm_mday = 1;
    local.tm_isdst = -1;
    let month = u64::try_from(unsafe { libc::mktime(&mut local) }).ok()?;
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
    fn observe(&mut self, now: u64, boot: u64, (day, month): (u64, u64), rates: &[Rate]) {
        if self.day != day {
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
                self.today.add_since(change, since, day, now);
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
        }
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
        self.dirty = true;
        if rollover || self.attempted.is_none_or(|at| now.abs_diff(at) >= 60) {
            self.save(now);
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
}
