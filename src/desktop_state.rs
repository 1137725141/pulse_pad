//! Bounded, platform-independent desktop interaction state.
use crate::i18n::tr;
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

// Best-effort hints only. Never log the candidate or retain a match.
pub fn sensitive(text: &str) -> bool {
    let text = text.trim();
    if text.is_empty() || text.len() > 8192 {
        return true;
    }
    let digits = text.bytes().filter(u8::is_ascii_digit).count();
    if (4..=8).contains(&digits)
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b' ' | b'-'))
    {
        return true;
    }
    let lower = text.to_ascii_lowercase();
    if lower.contains("private key-----")
        || lower.contains("验证码")
        || lower.contains("one-time code")
        || lower.contains("otpauth:")
    {
        return true;
    }
    if lower
        .split(|c: char| c.is_whitespace() || "=:,;\"'".contains(c))
        .any(|part| {
            part.len() >= 12
                && [
                    "ghp_",
                    "gho_",
                    "ghs_",
                    "ghr_",
                    "ghu_",
                    "github_pat_",
                    "sk-",
                    "aiza",
                    "akia",
                    "xoxb-",
                    "xoxp-",
                    "eyj",
                ]
                .iter()
                .any(|prefix| part.starts_with(prefix))
        })
    {
        return true;
    }
    lower.lines().any(|line| {
        if line.contains("bearer ") || line.contains("authorization:") {
            return true;
        }
        let Some((lhs, rhs)) = line.split_once(['=', ':']) else {
            return false;
        };
        !rhs.trim().is_empty()
            && [
                "password", "passwd", "secret", "token", "api_key", "apikey", "api-key", "cookie",
                "密码", "口令",
            ]
            .iter()
            .any(|key| lhs.trim_end_matches([' ', '\t', '"', '\'']).ends_with(key))
    })
}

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
    pub fn remove_sensitive(&mut self) {
        self.0.retain(|(s, _)| !sensitive(s));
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
pub struct Alerts {
    alarms: [Alarm; 3],
    last_sample: Option<Instant>,
    by_pressure: Option<bool>,
}
impl Alerts {
    pub fn sample(
        &mut self,
        temp: Option<f64>,
        memory: Option<crate::collectors::memory::Memory>,
        pressure_alerts: bool,
        free: Option<f64>,
        now: Instant,
    ) -> Vec<&'static str> {
        use crate::collectors::memory::Pressure;
        // The slowest background cadence is five seconds. Do not count
        // suspend or a missing sensor as time spent above a threshold.
        if self
            .last_sample
            .replace(now)
            .is_some_and(|t| now.duration_since(t) > Duration::from_secs(7))
        {
            for alarm in &mut self.alarms {
                alarm.interrupt();
            }
        }
        let memory = memory.map(|m| {
            // Without PSI, Linux estimates the badge from available memory.
            // Never present that estimate as an actual kernel pressure signal.
            let native = pressure_alerts && m.measured_pressure();
            if self.by_pressure.replace(native) != Some(native) {
                self.alarms[1].interrupt();
            }
            if native {
                (
                    m.pressure == Pressure::Critical,
                    m.pressure == Pressure::Normal,
                    10,
                    tr("alert.memory"),
                )
            } else {
                (m.percent() > 90., m.percent() < 85., 10, tr("alert.usage"))
            }
        });
        let conditions = [
            temp.map(|v| (v > 88., v < 82., 10, tr("alert.temperature"))),
            memory,
            free.map(|v| (v < 10., v > 15., 0, tr("alert.disk"))),
        ];
        self.alarms
            .iter_mut()
            .zip(conditions)
            .filter_map(|(alarm, condition)| {
                let Some((high, recovered, dwell, label)) = condition else {
                    alarm.interrupt();
                    return None;
                };
                alarm.sample(high, recovered, dwell, now).then_some(label)
            })
            .collect()
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn filter_is_local_and_recognizes_codes_and_labelled_values() {
        for text in [
            "123 456",
            "0000",
            "验证码 123456",
            "one-time code 012345",
            "PRIVATE KEY-----",
        ] {
            assert!(super::sensitive(text));
        }
        for lhs in ["password", "api-key", "app_token", "Cookie"] {
            assert!(super::sensitive(&format!("{lhs} = {}", 123)));
        }
        for text in [
            "查看密码管理工具",
            "do homework",
            "12345 notebooks",
            "git status",
            "cargo test",
        ] {
            assert!(!super::sensitive(text));
        }
    }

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
    use crate::collectors::memory::{Memory, Pressure};
    fn memory(used: u64, pressure: Pressure) -> Memory {
        Memory {
            total: 100,
            used,
            swap_used: 0,
            swap_total: Some(0),
            psi: Some(0.1),
            pressure,
        }
    }

    #[test]
    fn alarms_require_dwell_recovery_and_independent_cooldowns() {
        let t = Instant::now();
        let mut a = Alerts::default();
        let mut sample = |s, temp, used, free| {
            a.sample(
                Some(temp),
                Some(memory(used, Pressure::Unknown)),
                true,
                Some(free),
                t + Duration::from_secs(s),
            )
        };
        for second in [0, 5] {
            assert!(sample(second, 90., 95, 80.).is_empty());
        }
        assert_eq!(sample(10, 90., 95, 80.).len(), 2);
        assert!(sample(11, 70., 70, 80.).is_empty());
        assert_eq!(
            sample(12, 90., 95, 9.),
            vec!["Less than 10% free on the system drive"]
        );
        for second in [17, 22, 609, 614] {
            assert!(sample(second, 90., 95, 9.).is_empty());
        }
        assert_eq!(sample(619, 90., 95, 9.).len(), 2);
    }

    #[test]
    fn memory_alert_uses_pressure_before_percentage() {
        let t = Instant::now();
        let mut a = Alerts::default();
        let mut tick = |s, m| a.sample(None, m, true, None, t + Duration::from_secs(s));
        for pressure in [Pressure::Normal, Pressure::Elevated] {
            for dt in [0, 5, 10] {
                let start = if pressure == Pressure::Normal { 0 } else { 11 };
                assert!(tick(start + dt, Some(memory(98, pressure))).is_empty());
            }
        }
        let critical = Some(memory(68, Pressure::Critical));
        for second in [22, 27] {
            assert!(tick(second, critical).is_empty());
        }
        assert!(tick(30, None).is_empty());
        for second in [32, 42, 47] {
            assert!(tick(second, critical).is_empty());
        }
        assert_eq!(tick(52, critical), vec!["Memory pressure remains critical"]);
        assert!(tick(53, critical).is_empty());
    }

    #[test]
    fn memory_percentage_mode_and_missing_sensor_fallback_are_explicit() {
        let t = Instant::now();
        for (smart, pressure) in [(false, Pressure::Normal), (true, Pressure::Unknown)] {
            let mut a = Alerts::default();
            let mut tick = |s| {
                a.sample(
                    None,
                    Some(memory(94, pressure)),
                    smart,
                    None,
                    t + Duration::from_secs(s),
                )
            };
            assert!(tick(0).is_empty());
            assert!(tick(5).is_empty());
            assert_eq!(tick(10), vec!["Memory usage remains above 90%"]);
        }
    }
}
