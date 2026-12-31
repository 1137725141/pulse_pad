//! Only completed primary requests affect host availability. A failed public
//! comparison, a cancelled request or an intentional pause is not an outage.
use super::history::Event;
use crate::{collectors::summary::Summary, desktop_state::Alarm};
use std::time::{Duration, Instant};

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy)]
#[serde(default)]
pub struct Policy {
    pub minutes: u64,
    pub recovery: bool,
    pub quiet: bool,
    pub resources: bool,
    pub traffic: bool,
}
impl Default for Policy {
    fn default() -> Self {
        Self {
            minutes: 30,
            recovery: true,
            quiet: false,
            resources: true,
            traffic: true,
        }
    }
}
impl Policy {
    pub fn enabled(self, hour: i32) -> bool {
        !self.quiet || (7..22).contains(&hour)
    }
    pub(super) fn allows(self, event: &Event) -> bool {
        match event {
            Event::Cpu | Event::Disk => self.resources,
            Event::Budget { .. } | Event::Forecast { .. } => self.traffic,
            _ => false,
        }
    }
    pub fn delay(self) -> u64 {
        match self.minutes {
            0 | 5 | 15 | 30 | 60 => self.minutes,
            _ => 30,
        }
    }
}
const RECOVERY_DELAY: Duration = Duration::from_secs(60);

// The journal records short outages too. Only pair a recovery notification
// with an outage we actually reported, even across several brief reconnects.
#[derive(Default)]
struct ConnectionNotices {
    down_since: Option<Instant>,
    reported_since: Option<Instant>,
    up_since: Option<Instant>,
}

impl ConnectionNotices {
    fn reset(&mut self) {
        self.down_since = None;
        self.up_since = None;
        self.reported_since = None;
    }

    fn sample(&mut self, t: Instant, failed: u8, policy: Policy, audible: bool) -> Option<String> {
        if failed > 0 {
            self.up_since = None;
            let start = *self.down_since.get_or_insert(t);
            if !audible
                || failed < 3
                || t.duration_since(start) < Duration::from_secs(policy.delay() * 60)
                || self.reported_since.is_some()
            {
                return None;
            }
            self.reported_since = Some(start);
            return Some(msg!("alert.unreachable", minutes = policy.delay()));
        }
        self.down_since = None;
        let start = self.reported_since?;
        let restored = *self.up_since.get_or_insert(t);
        if t.duration_since(restored) < RECOVERY_DELAY {
            return None;
        }
        self.reset();
        let elapsed = super::history::duration(restored.duration_since(start).as_secs());
        (audible && policy.recovery).then(|| msg!("alert.recovered", elapsed = elapsed))
    }
}

#[derive(Default)]
pub(super) struct Watch {
    notices: ConnectionNotices,
    missed: u8,
    since: Option<Instant>,
    last: Option<(Instant, Duration)>,
    cpu: Alarm,
    disk: Alarm,
}

impl Watch {
    pub fn connection_notice(
        &mut self,
        t: Instant,
        enabled: bool,
        policy: Policy,
        hour: i32,
    ) -> Option<String> {
        if !enabled || policy.delay() == 0 {
            self.notices.reset();
            return None;
        }
        // Quiet hours silence delivery, not elapsed time. If the link is
        // back by morning, there is no stale outage alert to deliver.
        self.notices
            .sample(t, self.missed, policy, policy.enabled(hour))
    }

    pub fn resource_alert(&self) -> bool {
        self.cpu.active() || self.disk.active()
    }

    pub fn cpu_alert(&self) -> bool {
        self.cpu.active()
    }

    pub fn pause(&mut self) {
        // Do not count an intentional pause as downtime or sustained load.
        // Keep the already-notified resource episodes and their cooldowns.
        self.missed = 0;
        self.since = None;
        self.last = None;
        self.notices.reset();
        self.cpu.interrupt();
        self.disk.interrupt();
    }

    pub fn sample(
        &mut self,
        t: Instant,
        interval: Duration,
        online: bool,
        data: Option<&Summary>,
    ) -> Vec<Event> {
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
            self.notices.down_since = None;
            self.notices.up_since = None;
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
                    events.push(Event::Offline);
                }
            }
            return events;
        }
        if let Some(start) = self.since.take().filter(|_| self.missed >= 3) {
            let secs = t.saturating_duration_since(start).as_secs();
            events.push(Event::Restored(secs));
        }
        self.missed = 0;
        if data.is_none() {
            self.cpu.interrupt();
        }
        if let Some(s) = data {
            let cpu_alert = self.cpu.active();
            if self.cpu.sample(
                s.cpu.is_some_and(|v| v > 90.),
                s.cpu.is_some_and(|v| v < 85.),
                60,
                t,
            ) {
                events.push(Event::Cpu);
            } else if cpu_alert && !self.cpu.active() {
                events.push(Event::CpuOk);
            }
            if let Some(disk) = s.storage {
                let disk_alert = self.disk.active();
                if self
                    .disk
                    .sample(disk.used_percent > 90., disk.used_percent < 85., 0, t)
                {
                    events.push(Event::Disk);
                } else if disk_alert && !self.disk.active() {
                    events.push(Event::DiskOk);
                }
            }
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiet_window_and_per_host_delay() {
        let p = Policy {
            minutes: 5,
            recovery: false,
            quiet: true,
            ..Default::default()
        };
        assert!(!p.enabled(22) && p.enabled(7) && !p.enabled(6));
        let mut n = ConnectionNotices::default();
        let t = Instant::now();
        for (sec, miss, expected) in [
            (0, 1, false),
            (299, 3, false),
            (300, 3, true),
            (320, 0, false),
            (380, 0, false),
        ] {
            assert_eq!(
                n.sample(t + Duration::from_secs(sec), miss, p, true)
                    .is_some(),
                expected
            );
        }
    }
    #[test]
    fn quiet_hours_keep_elapsed_time_but_never_replay_resolved_outages() {
        let p = Policy {
            minutes: 5,
            quiet: true,
            ..Default::default()
        };
        let start = Instant::now();
        for still_down in [false, true] {
            let mut watch = Watch::default();
            let mut notices = 0;
            for i in 0..=20 {
                let at = start + Duration::from_secs(30 * i);
                watch.sample(at, Duration::from_secs(30), !still_down && i >= 12, None);
                let notice = watch.connection_notice(at, true, p, if i < 16 { 6 } else { 7 });
                if notice.is_some() {
                    assert_eq!(i, 16);
                    notices += 1;
                }
            }
            assert_eq!(notices, usize::from(still_down));
        }
    }

    #[test]
    fn recording_only_and_resource_policies_are_independent() {
        let p = Policy {
            minutes: 0,
            traffic: false,
            ..Policy::default()
        };
        assert!(p.allows(&Event::Cpu) && p.allows(&Event::Disk));
        assert!(!p.allows(&Event::Budget {
            tier: 80,
            used: 80,
            limit: 100
        }));
        let mut w = Watch::default();
        for _ in 0..4 {
            let t = Instant::now();
            w.sample(t, Duration::from_secs(1), false, None);
            assert!(w.connection_notice(t, true, p, 12).is_none());
        }
    }

    #[test]
    fn short_outages_stay_in_history_and_flaps_share_one_notification_pair() {
        let start = Instant::now();
        let mut watch = Watch::default();
        let mut history = Vec::new();
        let mut notices = Vec::new();
        for sec in (0..=4020).step_by(30) {
            let t = start + Duration::from_secs(sec);
            let online = matches!(sec, 90 | 1950 | 2010..=2070 | 4020);
            history.extend(watch.sample(t, Duration::from_secs(30), online, None));
            if let Some(text) = watch.connection_notice(t, true, Policy::default(), 12) {
                notices.push((sec, text));
            }
        }
        assert_eq!(history[0..2], [Event::Offline, Event::Restored(90)]);
        assert!(history
            .iter()
            .copied()
            .all(|event| event.notice().is_none()));
        assert_eq!(
            notices.iter().map(|n| n.0).collect::<Vec<_>>(),
            [1920, 2070, 3900]
        );
        assert!(notices[1].1.contains("31m 30s"));
    }

    #[test]
    fn sleep_pause_and_disabled_alerts_do_not_produce_spurious_notices() {
        let start = Instant::now();
        let mut watch = Watch::default();
        for sec in (0..=5700).step_by(30) {
            if (1800..1920).contains(&sec) {
                continue;
            }
            let t = start + Duration::from_secs(sec);
            if sec == 3690 {
                watch.pause();
            }
            watch.sample(t, Duration::from_secs(30), sec >= 5550, None);
            assert!(watch
                .connection_notice(t, sec != 5460, Policy::default(), 12)
                .is_none());
        }
    }

    #[test]
    fn brief_disconnects_never_accumulate_toward_thirty_minutes() {
        let start = Instant::now();
        let mut watch = Watch::default();
        for sec in (0..=7200).step_by(6) {
            let t = start + Duration::from_secs(sec);
            let online = sec == 24 || sec % 1800 == 1794;
            watch.sample(t, Duration::from_secs(6), online, None);
            assert!(watch
                .connection_notice(t, true, Policy::default(), 12)
                .is_none());
        }
    }

    fn check(times: &[(u64, bool)]) -> Vec<Event> {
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
            [Event::Offline, Event::Restored(120)]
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
        assert_eq!(tick(&mut watch, 0, true, 95.), [Event::Disk]);
        assert!(watch.resource_alert());
        assert!(tick(&mut watch, 30, true, 95.).is_empty());
        watch.pause();
        assert!(tick(&mut watch, 60, true, 95.).is_empty());
        assert_eq!(tick(&mut watch, 90, true, 80.), [Event::DiskOk]);
        assert!(!watch.resource_alert());
        watch.pause();
        assert!(tick(&mut watch, 120, true, 95.).is_empty());
        assert!(tick(&mut watch, 150, false, 95.).is_empty());
        assert!(tick(&mut watch, 180, false, 95.).is_empty());
        watch.pause();
        assert!(tick(&mut watch, 210, false, 95.).is_empty());
        assert!(tick(&mut watch, 240, true, 95.).is_empty());
        assert_eq!(tick(&mut watch, 610, true, 95.), [Event::Disk]);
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
        assert_eq!(sample(0, Some(90.)), [Event::Disk]);
        for (sec, value) in [
            (30, Some(91.)),
            (60, None),
            (90, Some(98.)),
            (120, Some(92.)),
        ] {
            assert!(sample(sec, value).is_empty());
        }
        assert_eq!(sample(150, Some(91.)), [Event::Cpu]);
        assert!(sample(180, Some(98.)).is_empty());
    }
}
