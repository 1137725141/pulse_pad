//! Bounded, platform-independent desktop interaction state.
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct ClipboardHistory(pub VecDeque<(String, u64)>);
impl ClipboardHistory {
    pub fn record(&mut self, text: &str) -> bool {
        if text.len() > 8192 || text.trim().is_empty() {
            return false;
        }
        let now = crate::memo::now();
        if let Some((_, stamp)) = self.0.front_mut().filter(|(s, _)| s == text) {
            *stamp = now;
            return false;
        }
        self.0.retain(|(s, _)| s != text);
        self.0.push_front((text.into(), now));
        self.0.truncate(25);
        true
    }
    pub fn expire(&mut self, now: u64, minutes: u64) -> bool {
        if !matches!(minutes, 10 | 60) {
            return false;
        }
        let old = self.0.len();
        self.0
            .retain(|(_, t)| now.saturating_sub(*t) < minutes * 60_000);
        old != self.0.len()
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct ProcessIdentity {
    pub pid: i32,
    pub born: u64,
}
impl ProcessIdentity {
    pub fn allowed(self) -> bool {
        self.pid > 1 && self.pid != std::process::id() as i32 && self.born != 0
    }
}
#[derive(Default)]
pub struct Confirmation(Option<(ProcessIdentity, Instant)>);
impl Confirmation {
    pub fn clear(&mut self) {
        self.0 = None;
    }
    pub fn click(&mut self, who: ProcessIdentity, now: Instant) -> bool {
        if !who.allowed() {
            self.clear();
            return false;
        }
        if self.0.is_some_and(|(old, until)| old == who && now < until) {
            self.clear();
            return true;
        }
        self.0 = Some((who, now + Duration::from_secs(3)));
        false
    }
}

pub fn clamp_position(
    pos: [i32; 2],
    origin: [i32; 2],
    screen: [u32; 2],
    size: [u32; 2],
) -> [i32; 2] {
    std::array::from_fn(|i| {
        pos[i].clamp(
            origin[i],
            origin[i].saturating_add(screen[i].saturating_sub(size[i]) as i32),
        )
    })
}

#[derive(Default)]
pub(crate) struct Alarm {
    since: Option<Instant>,
    last: Option<Instant>,
    active: bool,
}
impl Alarm {
    pub(crate) fn active(&self) -> bool {
        self.active
    }

    pub(crate) fn interrupt(&mut self) {
        self.since = None;
    }
    pub(crate) fn sample(&mut self, high: bool, recovered: bool, dwell: u64, now: Instant) -> bool {
        if recovered {
            self.since = None;
            self.active = false;
        }
        if !high {
            self.since = None;
            return false;
        }
        let since = *self.since.get_or_insert(now);
        if !self.active
            && now.duration_since(since).as_secs() >= dwell
            && self
                .last
                .is_none_or(|last| now.duration_since(last).as_secs() >= 600)
        {
            self.active = true;
            self.last = Some(now);
            return true;
        }
        false
    }
}
#[derive(Default)]
pub struct Alerts([Alarm; 3]);
impl Alerts {
    pub fn sample(
        &mut self,
        temp: Option<f64>,
        memory: Option<f64>,
        free: Option<f64>,
        now: Instant,
    ) -> Vec<&'static str> {
        let conditions = [
            (temp, 88., 82., 10, "CPU 温度持续过高"),
            (memory, 90., 85., 10, "内存使用持续超过 90%"),
            (
                free.map(|f| 100. - f),
                90.,
                85.,
                0,
                "根分区可用空间不足 10%",
            ),
        ];
        conditions
            .into_iter()
            .enumerate()
            .filter_map(|(i, (value, high, low, dwell, label))| {
                let value = value?;
                self.0[i]
                    .sample(value > high, value < low, dwell, now)
                    .then_some(label)
            })
            .collect()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clipboard_limits_dedup_and_memory_bound() {
        let mut c = ClipboardHistory::default();
        assert!(!c.record(" \n"));
        assert!(!c.record(&"x".repeat(8193)));
        for i in 0..30 {
            c.record(&i.to_string());
        }
        assert_eq!(c.0.len(), 25);
        c.record("20");
        assert_eq!(c.0[0].0, "20");
        assert!(!c.record("20"));
        assert!(!c.expire(u64::MAX, 0));
        assert!(c.expire(u64::MAX, 10));
        assert!(c.0.iter().map(|(s, _)| s.len()).sum::<usize>() < 1_000_000);
    }
    #[test]
    fn confirmation_identity_timeout_and_protection() {
        let now = Instant::now();
        let mut c = Confirmation::default();
        for pid in [0, 1, std::process::id() as i32] {
            assert!(!c.click(ProcessIdentity { pid, born: 2 }, now));
        }
        let a = ProcessIdentity {
            pid: 999999,
            born: 1,
        };
        assert!(!c.click(a, now));
        assert!(c.click(a, now + Duration::from_secs(1)));
        assert!(!c.click(a, now));
        assert!(!c.click(a, now + Duration::from_secs(4)));
        c.clear();
        assert!(!c.click(a, now));
    }
    #[test]
    fn geometry_handles_negative_monitors_and_removed_displays() {
        assert_eq!(
            clamp_position([2000, -500], [0, 0], [1470, 956], [320, 310]),
            [1150, 0]
        );
        assert_eq!(
            clamp_position([-2000, 900], [-1920, 0], [1920, 1080], [320, 36]),
            [-1920, 900]
        );
    }
    #[test]
    fn alarms_require_dwell_recovery_and_independent_cooldowns() {
        let t = Instant::now();
        let mut a = Alerts::default();
        assert!(a.sample(Some(90.), Some(95.), Some(80.), t).is_empty());
        assert_eq!(
            a.sample(Some(90.), Some(95.), Some(80.), t + Duration::from_secs(10))
                .len(),
            2
        );
        assert!(a
            .sample(
                Some(90.),
                Some(95.),
                Some(80.),
                t + Duration::from_secs(100)
            )
            .is_empty());
        a.sample(
            Some(70.),
            Some(70.),
            Some(80.),
            t + Duration::from_secs(110),
        );
        assert_eq!(
            a.sample(None, None, Some(9.), t + Duration::from_secs(111))
                .len(),
            1
        );
        assert!(a
            .sample(Some(90.), None, None, t + Duration::from_secs(120))
            .is_empty());
        assert!(a
            .sample(Some(90.), None, None, t + Duration::from_secs(140))
            .is_empty());
        assert_eq!(
            a.sample(Some(90.), None, None, t + Duration::from_secs(720))
                .len(),
            1
        );
    }
}
