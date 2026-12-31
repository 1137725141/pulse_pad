//! Local history. Disk baselines are private, process snapshots never leave memory.
use crate::i18n::tr;
use crate::{
    collectors::{native::Processes, traffic},
    config,
    desktop_state::Alarm,
    memo, App, Session, SnapshotInfo,
};
use serde::{Deserialize, Serialize};
use slint::ComponentHandle;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

#[derive(Default, Serialize, Deserialize)]
pub struct Disk {
    #[serde(skip)]
    path: Option<PathBuf>,
    #[serde(skip)]
    minute: Option<u64>,
    days: BTreeMap<u32, f64>,
    dirs: BTreeMap<String, f64>,
}
fn delta(current: f64, base: f64) -> String {
    let mib = (current - base) / 1048576.;
    if mib.abs() >= 1024. {
        format!("{:+.2} GiB", mib / 1024.)
    } else {
        format!("{mib:+.0} MiB")
    }
}
impl Disk {
    pub fn open(dir: &Path) -> Self {
        let path = dir.join("disk-history.json");
        let state = config::read(&path, |s| {
            serde_json::from_str::<Self>(s).map_err(config::invalid)
        });
        match state {
            Ok(mut d) => {
                d.path = Some(path);
                d
            }
            Err(_) => Self::default(),
        }
    }
    fn save(&self) {
        if let (Some(p), Ok(bytes)) = (&self.path, serde_json::to_vec(self)) {
            let _ = config::atomic_write(p, &bytes);
        }
    }
    pub fn observe(&mut self, now: u64, free: f64) {
        if self.minute.replace(now / 60) == Some(now / 60) {
            return;
        }
        if let Some(day) = traffic::date(now) {
            if self.days.contains_key(&day) {
                return;
            }
            self.days.insert(day, free);
            while self.days.len() > 8 {
                self.days.pop_first();
            }
            self.save();
        }
    }
    pub fn label(&self, now: u64, free: f64) -> String {
        let Some(mut t) = memo::local_date(now * 1000) else {
            return String::new();
        };
        t.tm_mday -= 7;
        t.tm_isdst = -1;
        let prior = unsafe { crate::memo::mktime(&mut t) };
        let change = |at| {
            traffic::date(at)
                .and_then(|d| self.days.get(&d))
                .map_or_else(|| "—".into(), |v| delta(free, *v))
        };
        msg!(
            "disk.deltas",
            today = change(now),
            week = change(prior as u64)
        )
    }
    pub fn compare(&mut self, rows: &mut [(String, f64)]) {
        let previous = std::mem::replace(&mut self.dirs, rows.iter().cloned().collect());
        for (name, value) in rows {
            if let Some(old) = previous.get(name) {
                *name = format!("{}   {}", name, delta(*value, *old));
            }
        }
        self.save();
    }
}
#[derive(Default)]
pub struct Snapshots {
    trigger: Alarm,
    pressure: Alarm,
    samples: std::collections::VecDeque<(Instant, Option<u64>, Option<f64>)>,
    swap_since: Option<Instant>,
    disk_since: Option<Instant>,
    pending: Option<Arc<AtomicBool>>,
    last: Option<Instant>,
    pub items: Vec<SnapshotInfo>,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Detail {
    Cpu,
    Memory,
    Summary,
}
fn at(ms: u64) -> String {
    memo::local_date(ms).map_or_else(String::new, |t| {
        format!("{:02}:{:02}:{:02}", t.tm_hour, t.tm_min, t.tm_sec)
    })
}
impl Snapshots {
    pub fn display(&self, ui: &App) {
        let rows = self
            .items
            .iter()
            .map(|item| {
                let reason = match item.reason.as_str() {
                    "snapshot.cpu" => msg!("snapshot.cpu", cpu = item.value),
                    "snapshot.swap" => msg!("snapshot.swap", delta = item.value),
                    "snapshot.space" => msg!("snapshot.space", delta = item.value),
                    _ => tr("snapshot.ram").to_owned(),
                };
                let details = if item.sample_time.is_empty() {
                    let summary = msg!(
                        "snapshot.metrics",
                        cpu = item.cpu,
                        memory = item.memory,
                        disk = item.disk
                    );
                    format!("{summary}\n{}", tr("snapshot.summary"))
                } else {
                    let metric = if item.by_cpu { "CPU" } else { tr("metric.ram") };
                    let title = msg!("snapshot.ranking", metric = metric);
                    let rows = if item.rows.is_empty() {
                        tr("common.unavailable")
                    } else {
                        item.rows.as_str()
                    };
                    format!("{}   {title}\n{rows}", item.sample_time)
                };
                format!("{}   {reason}\n{details}", item.stamp).into()
            })
            .collect();
        ui.set_snapshots(crate::model(rows));
    }

    fn detect(
        &mut self,
        now: Instant,
        sample: &crate::collectors::summary::Summary,
    ) -> Vec<(Detail, &'static str, String)> {
        if self
            .last
            .is_some_and(|old| now.duration_since(old) > Duration::from_secs(6))
        {
            self.cancel();
        }
        self.last = Some(now);
        let mut items = Vec::new();
        let cpu = sample.cpu.unwrap_or_default();
        if self.trigger.sample(cpu > 90., cpu < 80., 10, now) {
            items.push((Detail::Cpu, "snapshot.cpu", format!("{cpu:.0}")));
        }
        let critical = sample
            .memory
            .is_some_and(|m| m.pressure == crate::collectors::memory::Pressure::Critical);
        if self.pressure.sample(critical, !critical, 10, now) {
            items.push((Detail::Memory, "snapshot.ram", String::new()));
        }
        let swap = sample
            .memory
            .filter(|m| m.swap_total.is_some())
            .map(|m| m.swap_used);
        let disk = sample.storage.map(|d| d.available);
        while self.samples.len() >= 64
            || self
                .samples
                .front()
                .is_some_and(|(t, _, _)| now.duration_since(*t).as_secs() > 60)
        {
            self.samples.pop_front();
        }
        let cooled =
            |last: Option<Instant>| last.is_none_or(|at| now.duration_since(at).as_secs() >= 600);
        if let Some(delta) = swap
            .zip(self.samples.iter().filter_map(|v| v.1).min())
            .map(|(v, base)| v.saturating_sub(base))
        {
            if delta >= 256 * 1024 * 1024 && cooled(self.swap_since) {
                self.swap_since = Some(now);
                items.push((
                    Detail::Summary,
                    "snapshot.swap",
                    (delta / 1048576).to_string(),
                ));
            }
        }
        if let Some(change) = disk
            .zip(self.samples.iter().filter_map(|v| v.2).reduce(f64::max))
            .map(|(v, base)| v - base)
        {
            if change <= -crate::collectors::memory::GIB && cooled(self.disk_since) {
                self.disk_since = Some(now);
                items.push((Detail::Summary, "snapshot.space", delta(change, 0.)));
            }
        }
        self.samples.push_back((now, swap, disk));
        items
    }

    pub fn cancel(&mut self) {
        self.trigger.interrupt();
        self.pressure.interrupt();
        self.samples.clear();
        self.last = None;
        if let Some(cancel) = self.pending.take() {
            cancel.store(true, Ordering::Release);
        }
    }
}
impl Drop for Snapshots {
    fn drop(&mut self) {
        self.cancel();
    }
}
impl Session {
    pub fn observe_insights(&self, ui: &App, now: Instant, hidden: bool) {
        let monitor = self.monitor.borrow();
        let sample = &monitor.latest;
        if let Some(storage) = sample.storage {
            let mut disk = self.disk.borrow_mut();
            disk.observe(sample.sampled_at, storage.available);
            if !hidden && ui.get_drawer_key() == "storage" && self.selected.get() == 0 {
                ui.set_disk_change(disk.label(sample.sampled_at, storage.available).into());
            }
        }
        let mut snapshots = self.snapshots.borrow_mut();
        if !self.cfg.borrow().snapshots || ui.get_masked() || hidden {
            snapshots.cancel();
            return;
        }
        let events = snapshots.detect(now, sample);
        if events.is_empty() {
            return;
        }
        let percent = |v: Option<f64>| v.map_or_else(|| "—".into(), |v| format!("{v:.0}%"));
        let cpu = percent(sample.cpu);
        let memory = percent(sample.memory.map(|m| m.percent()));
        let disk = percent(sample.storage.map(|d| d.used_percent));
        let stamp = at(sample.sampled_at.saturating_mul(1000));
        drop(monitor);
        drop(snapshots);
        for (kind, reason, value) in events {
            let incident = SnapshotInfo {
                stamp: stamp.as_str().into(),
                reason: reason.into(),
                value: value.into(),
                cpu: cpu.as_str().into(),
                memory: memory.as_str().into(),
                disk: disk.as_str().into(),
                by_cpu: kind == Detail::Cpu,
                ..Default::default()
            };
            let mut snapshots = self.snapshots.borrow_mut();
            // Never overlap two optional process walks. For simultaneous
            // incidents keep the other readings as summary-only entries.
            if kind == Detail::Summary
                || snapshots
                    .pending
                    .as_ref()
                    .is_some_and(|p| !p.load(Ordering::Acquire))
            {
                drop(snapshots);
                ui.invoke_snapshot_ready(incident);
                continue;
            }
            let cancel = Arc::new(AtomicBool::new(false));
            snapshots.pending = Some(cancel.clone());
            drop(snapshots);
            let weak = ui.as_weak();
            let failed = incident.clone();
            let completion = cancel.clone();
            if std::thread::Builder::new()
                .name("pulse-snapshot".into())
                .stack_size(384 * 1024)
                .spawn(move || {
                    let mut proc = Processes::default();
                    let cancelled = || cancel.load(Ordering::Acquire);
                    let cpu = kind == Detail::Cpu;
                    if cpu {
                        let _ = proc.sample(true, true, cancelled);
                        if cancelled() {
                            return;
                        }
                        std::thread::sleep(Duration::from_secs(1));
                    }
                    if cancelled() {
                        return;
                    }
                    let rows = proc.sample(cpu, true, cancelled).unwrap_or_default();
                    let mut text = Vec::with_capacity(3);
                    for (name, usage) in rows.into_iter().take(3) {
                        let value = if cpu {
                            format!("{usage:.1}%")
                        } else {
                            format!("{:.0} MiB", usage / 1048576.)
                        };
                        text.push(format!(
                            "{}    {value}",
                            name.chars().take(23).collect::<String>()
                        ));
                    }
                    let _ = weak.upgrade_in_event_loop(move |ui| {
                        if !cancel.swap(true, Ordering::AcqRel) {
                            ui.invoke_snapshot_ready(SnapshotInfo {
                                sample_time: at(memo::now()).into(),
                                rows: text.join("\n").into(),
                                ..incident
                            });
                        }
                    });
                })
                .is_err()
            {
                completion.store(true, Ordering::Release);
                ui.invoke_snapshot_ready(failed);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pressure_sustained_swap_spike_and_drop_have_separate_cooldowns_and_ignore_gaps() {
        use crate::collectors::{
            memory::{Memory, Pressure, GIB},
            storage::Capacity,
            summary::Summary,
        };
        let mut d = Snapshots::default();
        let t = Instant::now();
        let sample = |high: bool| Summary {
            cpu: Some(94.),
            memory: Some(Memory {
                used: 1,
                total: 2,
                pressure: Pressure::Critical,
                swap_total: Some(1 << 30),
                swap_used: if high { 1 << 29 } else { 0 },
                psi: None,
            }),
            storage: Some(Capacity {
                available: if high { GIB } else { 3. * GIB },
                free_percent: 42.,
                used_percent: 58.,
            }),
            ..Default::default()
        };
        assert!(d.detect(t, &sample(false)).is_empty());
        assert_eq!(d.detect(t + Duration::from_secs(5), &sample(true)).len(), 2);
        let events = d.detect(t + Duration::from_secs(10), &sample(true));
        assert_eq!(
            events.iter().map(|e| e.0).collect::<Vec<_>>(),
            [Detail::Cpu, Detail::Memory]
        );
        assert!(d
            .detect(t + Duration::from_secs(12), &sample(true))
            .is_empty());
        assert!(d
            .detect(t + Duration::from_secs(900), &sample(false))
            .is_empty());
        assert!(d
            .detect(t + Duration::from_secs(930), &sample(true))
            .is_empty());
    }

    #[test]
    fn disk_only_compares_matching_directories_and_exact_days() {
        let d = tempfile::tempdir().unwrap();
        let mut history = Disk::open(d.path());
        let t = 1800000000;
        history.observe(t, 1048576.);
        history.compare(&mut [("a".into(), 0.)]);
        let mut h = Disk::open(d.path());
        let mut rows = [("a".into(), 1048576.), ("b".into(), 0.)];
        h.compare(&mut rows);
        assert!(rows[0].0.contains("+1 MiB"));
        assert_eq!(rows[1].0, "b");
        assert!(h.label(t + 7 * 86400, 0.).contains("7d -1 MiB"));
    }
}
