//! Local history. Disk baselines are private, process snapshots never leave memory.
use crate::{
    collectors::{native::Processes, traffic},
    config,
    desktop_state::Alarm,
    memo, App, Session,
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
        let prior = unsafe { libc::mktime(&mut t) };
        let change = |at| {
            traffic::date(at)
                .and_then(|d| self.days.get(&d))
                .map_or_else(|| "—".into(), |v| delta(free, *v))
        };
        format!(
            "可用   今日 {}    7 天 {}",
            change(now),
            change(prior as u64)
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
    pending: Option<Arc<AtomicBool>>,
    last: Option<Instant>,
    pub items: Vec<String>,
}
impl Snapshots {
    pub fn cancel(&mut self) {
        self.trigger.interrupt();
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
        if snapshots
            .last
            .replace(now)
            .is_some_and(|old| now.duration_since(old) > Duration::from_secs(6))
        {
            snapshots.trigger.interrupt();
        }
        let cpu = sample.cpu.unwrap_or_default();
        if !snapshots.trigger.sample(cpu > 90., cpu < 80., 10, now) {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        snapshots.pending = Some(cancel.clone());
        let stamp = memo::timestamp(memo::now(), false);
        let weak = ui.as_weak();
        let _ = std::thread::Builder::new()
            .name("pulse-snapshot".into())
            .stack_size(384 * 1024)
            .spawn(move || {
                let mut proc = Processes::default();
                let cancelled = || cancel.load(Ordering::Acquire);
                if proc.sample(true, true, cancelled).is_none() {
                    return;
                }
                std::thread::sleep(Duration::from_secs(1));
                let Some(rows) = proc.sample(true, true, cancelled) else {
                    return;
                };
                let mut text = format!("{stamp}    CPU {cpu:.0}%");
                for (name, usage) in rows.into_iter().take(3) {
                    text.push_str(&format!(
                        "\n{}    {usage:.1}%",
                        name.chars().take(24).collect::<String>()
                    ));
                }
                let _ = weak.upgrade_in_event_loop(move |ui| {
                    if !cancel.load(Ordering::Acquire) {
                        ui.invoke_snapshot_ready(text.into());
                    }
                });
            });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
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
        assert!(h.label(t + 7 * 86400, 0.).contains("7 天 -1 MiB"));
    }
}
