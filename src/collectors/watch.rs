//! Optional measurements collected inside the existing Top 10 walk.
//! A PID is never a stable key without its OS-provided birth identifier.
use crate::desktop_state::ProcessIdentity;
use std::{collections::HashMap, time::Instant};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub name: String,
    pub process: Option<ProcessIdentity>,
}

#[derive(Debug, Default)]
pub struct Usage {
    pub cpu: Option<f64>,
    pub count: usize,
    pub age: Option<u64>,
    private: u64,
    shared: u64,
    missing: bool,
}

impl Usage {
    pub fn bytes(&self) -> Option<u64> {
        (self.count != 0 && !self.missing).then(|| self.private.saturating_add(self.shared))
    }
}

pub struct Reading {
    pub born: u64,
    pub ticks: u64,
    pub age: Option<u64>,
    pub rss: Option<u64>,
    // Apple reports physical footprint directly. Linux reports statm.
    pub app_pages: Option<(u64, u64)>,
}

#[derive(Default)]
pub struct Watch {
    reports: Vec<(Target, Usage)>,
    previous: HashMap<i32, (u64, u64, bool)>,
    time: Option<Instant>,
    factor: Option<f64>,
}
impl Watch {
    pub fn prepare(&mut self, targets: Vec<Target>) {
        self.reports = targets
            .into_iter()
            .take(4)
            .map(|t| (t, Usage::default()))
            .collect();
        if !self.enabled() && self.time.is_some() {
            *self = Self::default();
        }
    }
    pub fn enabled(&self) -> bool {
        !self.reports.is_empty()
    }
    #[cfg(target_os = "linux")]
    pub fn has_group(&self) -> bool {
        self.reports.iter().any(|(k, _)| k.process.is_none())
    }
    pub fn start(&mut self, now: Instant, seconds_per_tick: f64) {
        self.factor = self.time.replace(now).and_then(|prev| {
            let elapsed = now.saturating_duration_since(prev).as_secs_f64();
            (0.25..=7.)
                .contains(&elapsed)
                .then_some(100. * seconds_per_tick / elapsed)
        });
    }
    pub fn observe(&mut self, pid: i32, group: &str, read: impl FnOnce(bool) -> Option<Reading>) {
        let mut app = false;
        let mut individual = false;
        for (key, _) in &self.reports {
            match key.process {
                None => app |= group == key.name,
                Some(id) => individual |= id.pid == pid,
            }
        }
        if !app && !individual {
            return;
        }
        let Some(r) = read(app) else {
            return;
        };
        let cpu = self
            .previous
            .insert(pid, (r.born, r.ticks, true))
            .filter(|(born, _, _)| *born == r.born)
            .and_then(|(_, ticks, _)| {
                self.factor
                    .map(|k| k * r.ticks.saturating_sub(ticks) as f64)
            });
        for (key, total) in &mut self.reports {
            let memory = match key.process {
                Some(id) if id.pid == pid && id.born == r.born => r.rss.map(|bytes| (bytes, 0)),
                None if key.name == group => r.app_pages,
                _ => continue,
            };
            total.count += 1;
            total.age = total.age.max(r.age);
            if let Some((resident, shared)) = memory {
                total.private = total
                    .private
                    .saturating_add(resident.saturating_sub(shared));
                total.shared = total.shared.max(shared);
            } else {
                total.missing = true;
            }
            if let Some(p) = cpu {
                *total.cpu.get_or_insert(0.) += p;
            }
        }
    }
    pub fn finish(&mut self) -> Vec<(Target, Usage)> {
        self.previous.retain(|_, (_, _, seen)| std::mem::take(seen));
        std::mem::take(&mut self.reports)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn simultaneous_app_and_process_follow_identity_ignore_recycled_pid_and_drop_baselines() {
        let mut w = Watch::default();
        let now = Instant::now();
        let mut capture = |s: u64, born| {
            w.prepare(vec![
                Target {
                    name: "editor".into(),
                    process: None,
                },
                Target {
                    name: "child".into(),
                    process: Some(ProcessIdentity { pid: 7, born: 11 }),
                },
            ]);
            w.start(now + std::time::Duration::from_secs(s), 0.01);
            w.observe(10, "ignored", |_| {
                panic!("must not read an unwatched process")
            });
            for pid in [7, 8] {
                w.observe(pid, "editor", |_| {
                    Some(Reading {
                        born: if pid == 7 { born } else { 8 },
                        ticks: 50 * s,
                        age: Some(pid as u64),
                        rss: Some(10),
                        app_pages: Some((10, 4)),
                    })
                });
            }
            w.finish()
        };
        let a = capture(0, 11);
        assert_eq!(a[0].1.bytes(), Some(16));
        assert_eq!(a[0].1.age, Some(8));
        assert!(a[1].1.cpu.is_none());
        let b = capture(1, 11);
        assert_eq!(b[0].1.cpu, Some(100.));
        assert_eq!(b[1].1.cpu, Some(50.));
        assert_eq!(b[1].1.bytes(), Some(10));
        let c = capture(2, 12);
        assert_eq!(c[1].1.count, 0);
        assert_eq!(c[0].1.cpu, Some(50.));
        assert_eq!(capture(15, 11)[0].1.cpu, None);
        w.prepare(Vec::new());
        assert!(w.previous.is_empty());
    }
}
