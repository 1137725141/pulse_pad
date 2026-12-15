//! Only completed primary requests affect host availability. A failed public
//! comparison, a cancelled request or an intentional pause is not an outage.
use crate::{collectors::summary::Summary, desktop_state::Alarm};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Watch {
    missed: u8,
    since: Option<Instant>,
    last: Option<(Instant, Duration)>,
    cpu: Alarm,
    disk: Alarm,
}

impl Watch {
    pub fn resource_alert(&self) -> bool {
        self.cpu.active() || self.disk.active()
    }

    pub fn pause(&mut self) {
        // Do not count an intentional pause as downtime or sustained load.
        // Keep the already-notified resource episodes and their cooldowns.
        self.missed = 0;
        self.since = None;
        self.last = None;
        self.cpu.interrupt();
        self.disk.interrupt();
    }

    pub fn sample(
        &mut self,
        t: Instant,
        interval: Duration,
        online: bool,
        data: Option<&Summary>,
    ) -> Vec<String> {
        let mut events = Vec::new();
        if self
            .last
            .replace((t, interval))
            .is_some_and(|(prev, prior)| {
                let expected = interval.max(prior);
                t.duration_since(prev) > expected + expected / 2 + Duration::from_secs(4)
            })
        {
            // Sleep is not evidence of continuous load or consecutive failures.
            self.cpu.interrupt();
            if self.missed < 3 {
                self.missed = 0;
                self.since = None;
            }
        }
        if !online {
            self.cpu.interrupt();
            self.since.get_or_insert(t);
            if self.missed < 3 {
                self.missed += 1;
                if self.missed == 3 {
                    events.push("连续 3 次连接失败".into());
                }
            }
            return events;
        }
        if let Some(start) = self.since.take().filter(|_| self.missed >= 3) {
            let secs = t.saturating_duration_since(start).as_secs();
            let age = if secs < 60 {
                format!("{secs} 秒")
            } else {
                format!("{} 分 {} 秒", secs / 60, secs % 60)
            };
            events.push(format!("已恢复，中断 {age}"));
        }
        self.missed = 0;
        if let Some(s) = data {
            if self.cpu.sample(
                s.cpu.is_some_and(|v| v > 90.),
                s.cpu.is_some_and(|v| v < 85.),
                60,
                t,
            ) {
                events.push("CPU 持续 1 分钟超过 90%".into());
            }
            if let Some(disk) = s.storage {
                if self
                    .disk
                    .sample(disk.used_percent > 90., disk.used_percent < 85., 0, t)
                {
                    events.push("磁盘使用超过 90%".into());
                }
            }
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn check(times: &[(u64, bool)]) -> Vec<String> {
        let start = Instant::now();
        let mut watch = Watch::default();
        times
            .iter()
            .flat_map(|&(sec, ok)| {
                watch.sample(
                    start + Duration::from_secs(sec),
                    Duration::from_secs(30),
                    ok,
                    None,
                )
            })
            .collect()
    }
    #[test]
    fn outages_require_three_failures_and_have_one_recovery() {
        assert_eq!(
            check(&[
                (0, false),
                (30, false),
                (60, false),
                (90, false),
                (120, true),
                (150, true)
            ]),
            ["连续 3 次连接失败", "已恢复，中断 2 分 0 秒"]
        );
        assert!(check(&[
            (0, false),
            (30, false),
            (60, true),
            (90, false),
            (120, false),
            (500, false)
        ])
        .is_empty());
    }
    #[test]
    fn a_sleep_gap_cannot_count_as_sustained_load() {
        let start = Instant::now();
        let mut watch = Watch::default();
        let s = Summary {
            cpu: Some(99.),
            ..Default::default()
        };
        for sec in [0, 5, 65, 70] {
            assert!(watch
                .sample(
                    start + Duration::from_secs(sec),
                    Duration::from_secs(5),
                    true,
                    Some(&s)
                )
                .is_empty());
        }
    }

    #[test]
    fn pausing_discards_partial_intervals_but_preserves_an_alert_and_its_cooldown() {
        let start = Instant::now();
        let mut watch = Watch::default();
        let mut s = Summary {
            cpu: Some(96.),
            storage: Some(crate::collectors::storage::Capacity {
                used_percent: 95.,
                available: 1.,
                free_percent: 5.,
            }),
            ..Default::default()
        };
        let mut tick = |watch: &mut Watch, sec, online, disk| {
            s.storage.as_mut().unwrap().used_percent = disk;
            watch.sample(
                start + Duration::from_secs(sec),
                Duration::from_secs(30),
                online,
                online.then_some(&s),
            )
        };
        assert_eq!(tick(&mut watch, 0, true, 95.), ["磁盘使用超过 90%"]);
        assert!(watch.resource_alert());
        assert!(tick(&mut watch, 30, true, 95.).is_empty());
        watch.pause();
        assert!(tick(&mut watch, 60, true, 95.).is_empty());
        assert!(tick(&mut watch, 90, true, 80.).is_empty());
        assert!(!watch.resource_alert());
        watch.pause();
        assert!(tick(&mut watch, 120, true, 95.).is_empty());
        assert!(tick(&mut watch, 150, false, 95.).is_empty());
        assert!(tick(&mut watch, 180, false, 95.).is_empty());
        watch.pause();
        assert!(tick(&mut watch, 210, false, 95.).is_empty());
        assert!(tick(&mut watch, 240, true, 95.).is_empty());
        assert_eq!(tick(&mut watch, 610, true, 95.), ["磁盘使用超过 90%"]);
    }

    #[test]
    fn high_cpu_needs_continuity_and_disk_only_alarms_once() {
        let start = Instant::now();
        let mut watch = Watch::default();
        let mut s = Summary {
            cpu: Some(93.),
            storage: Some(crate::collectors::storage::Capacity {
                used_percent: 91.,
                available: 1.,
                free_percent: 9.,
            }),
            ..Default::default()
        };
        let mut sample = |sec, cpu| {
            s.cpu = cpu;
            watch.sample(
                start + Duration::from_secs(sec),
                Duration::from_secs(30),
                true,
                Some(&s),
            )
        };
        assert_eq!(sample(0, Some(90.)), ["磁盘使用超过 90%"]);
        for (sec, value) in [
            (30, Some(91.)),
            (60, None),
            (90, Some(98.)),
            (120, Some(92.)),
        ] {
            assert!(sample(sec, value).is_empty());
        }
        assert_eq!(sample(150, Some(91.)), ["CPU 持续 1 分钟超过 90%"]);
        assert!(sample(180, Some(98.)).is_empty());
    }
}
