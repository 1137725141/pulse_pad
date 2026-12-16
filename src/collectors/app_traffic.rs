//! Local desktop only. Socket identities and ownership stay inside the worker.
//! Only application labels and calendar totals reach the private checkpoint.
use super::traffic::Bytes;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    rc::Rc,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
        Arc,
    },
    thread::{self, JoinHandle},
};

#[cfg(target_os = "linux")]
#[path = "linux/app_traffic.rs"]
mod platform;
#[cfg(target_os = "macos")]
#[path = "macos/app_traffic.rs"]
mod platform;
#[cfg(any(test, target_os = "macos"))]
#[path = "macos/socket_stats.rs"]
mod socket_stats;

const MAX_FLOWS: usize = 4096;
const MAX_APPS: usize = 512;
const TOP: usize = 5;

struct Flow {
    id: u64,
    bytes: Bytes,
    app: Option<Rc<str>>,
}

#[derive(Default)]
struct Baseline {
    bytes: Bytes,
    pending: Usage,
    seen: bool,
}

#[derive(Clone, Copy)]
struct SampleTime {
    now: u64,
    day: u64,
    month: u64,
}

#[derive(Default)]
struct Differences {
    previous: HashMap<u64, Baseline>,
    last: Option<u64>,
}

#[derive(Default)]
struct Batch {
    start: u64,
    end: u64,
    changes: BTreeMap<String, Usage>,
}

fn valid_label(name: &str) -> bool {
    !name.is_empty()
        && name != "?"
        && name.len() <= 160
        && !name.contains(['/', '\\'])
        && !name.chars().any(char::is_control)
}

impl Differences {
    fn observe(&mut self, time: SampleTime, flows: &[Flow]) -> Batch {
        let SampleTime { now, day, month } = time;
        let last = self.last.replace(now);
        let mut batch = Batch {
            start: last.unwrap_or(now),
            end: now,
            ..Default::default()
        };
        for flow in flows {
            let previous = self.previous.entry(flow.id).or_insert_with(|| Baseline {
                // At startup the live socket can predate this day or month.
                // Once we have a full snapshot, a new socket starts at zero.
                bytes: if last.is_some() {
                    Bytes::default()
                } else {
                    flow.bytes
                },
                ..Default::default()
            });
            if std::mem::replace(&mut previous.seen, true) {
                continue;
            }
            let delta = Bytes {
                up: flow.bytes.up.saturating_sub(previous.bytes.up),
                down: flow.bytes.down.saturating_sub(previous.bytes.down),
            };
            previous.bytes = flow.bytes;
            // Some applications are identifiable only after the local drawer
            // opens. Keep just two counters for each still-live socket, with
            // the same midnight split as the physical interface totals.
            let pending = &mut previous.pending;
            if batch.start < day {
                pending.today = Bytes::default();
            }
            if batch.start < month {
                pending.month = Bytes::default();
            }
            if delta != Bytes::default() {
                pending.today.add_since(delta, batch.start, day, now);
                pending.month.add_since(delta, batch.start, month, now);
            }
            if pending.month == Bytes::default() {
                continue;
            }
            let Some(name) = flow.app.as_deref().filter(|n| valid_label(n)) else {
                continue;
            };
            let change = batch.changes.entry(name.into()).or_default();
            change.today.add(pending.today);
            change.month.add(pending.month);
            *pending = Usage::default();
        }
        self.previous
            .retain(|_, sample| std::mem::take(&mut sample.seen));
        batch
    }
}

#[derive(Default, Deserialize, Serialize)]
struct Usage {
    today: Bytes,
    month: Bytes,
}

#[derive(Default, Deserialize, Serialize)]
pub(super) struct Applications {
    started: u64,
    by_name: BTreeMap<String, Usage>,
}

pub struct Rankings {
    pub up: Vec<(String, u64)>,
    pub down: Vec<(String, u64)>,
    pub caption: String,
}

impl Applications {
    pub(super) fn empty(&self) -> bool {
        self.started == 0 && self.by_name.is_empty()
    }

    pub(super) fn rollover(&mut self, month_changed: bool) {
        if month_changed {
            *self = Self::default();
        } else {
            for usage in self.by_name.values_mut() {
                usage.today = Bytes::default();
            }
        }
    }

    fn apply(&mut self, batch: Batch, day: u64, month: u64) {
        if batch.end < month {
            return;
        }
        if self.started == 0 {
            self.started = batch.start.max(month);
        }
        for (name, delta) in batch.changes {
            if self.by_name.len() >= MAX_APPS && !self.by_name.contains_key(&name) {
                continue;
            }
            let usage = self.by_name.entry(name).or_default();
            if batch.end >= day {
                usage.today.add(delta.today);
            }
            usage.month.add(delta.month);
        }
    }

    fn top(&self, monthly: bool, upload: bool) -> Vec<(String, u64)> {
        let mut rows = Vec::with_capacity(TOP);
        for (name, usage) in &self.by_name {
            let bytes = if monthly { usage.month } else { usage.today };
            let n = if upload { bytes.up } else { bytes.down };
            if n == 0 {
                continue;
            }
            // Iterating the BTreeMap gives a stable label tie-breaker.
            let at = rows.partition_point(|&(_, value)| value >= n);
            if at < TOP {
                if rows.len() == TOP {
                    rows.pop();
                }
                rows.insert(at, (name.clone(), n));
            }
        }
        rows
    }

    pub(super) fn rankings(&self, monthly: bool, day: u64, available: bool) -> Rankings {
        let mut caption = if available {
            platform::COVERAGE.to_owned()
        } else {
            "采样不可用".into()
        };
        if available && self.started != 0 && (monthly || self.started >= day) {
            let stamp = crate::memo::timestamp(self.started.saturating_mul(1000), true);
            if !stamp.is_empty() {
                caption.push_str(&format!(" · {stamp} 起"));
            }
        }
        Rankings {
            up: self.top(monthly, true),
            down: self.top(monthly, false),
            caption,
        }
    }
}

// Drive one bounded native snapshot from the existing sample clock. Never
// block the UI on diagnostics, and never enqueue a backlog on a busy machine.
pub(super) struct Worker {
    send: Option<SyncSender<SampleTime>>,
    receive: Receiver<Option<Batch>>,
    expanded: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    available: bool,
}

impl Worker {
    pub(super) fn start() -> Self {
        let (send, jobs) = mpsc::sync_channel(1);
        let (results, receive) = mpsc::channel();
        let expanded = Arc::new(AtomicBool::new(false));
        let active = expanded.clone();
        let thread = thread::Builder::new()
            .name("pulse-traffic".into())
            .stack_size(384 * 1024)
            .spawn(move || {
                let mut source = platform::Source::default();
                let mut deltas = Differences::default();
                let mut flows = Vec::new();
                for time in jobs {
                    flows.clear();
                    let sample = if source.sample(&mut flows, &active).is_some() {
                        Some(deltas.observe(time, &flows))
                    } else {
                        // An incomplete dump cannot prove that a socket is new.
                        deltas = Differences::default();
                        None
                    };
                    if results.send(sample).is_err() {
                        break;
                    }
                }
            })
            .ok();
        Self {
            send: Some(send),
            receive,
            expanded,
            available: thread.is_some(),
            thread,
        }
    }

    pub(super) fn expand(&self, active: bool) {
        self.expanded.store(active, Ordering::Release);
    }

    pub(super) fn available(&self) -> bool {
        self.available
    }

    pub(super) fn collect(&mut self, apps: &mut Applications, now: u64, day: u64, month: u64) {
        for sample in self.receive.try_iter() {
            self.available = sample.is_some();
            if let Some(batch) = sample {
                apps.apply(batch, day, month);
            }
        }
        if let Some(send) = &self.send {
            let _ = send.try_send(SampleTime { now, day, month });
        }
    }

    pub(super) fn finish(&mut self) {
        self.expand(false);
        self.send.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(now: u64) -> SampleTime {
        SampleTime {
            now,
            day: 1,
            month: 1,
        }
    }

    fn flow(id: u64, app: &str, up: u64, down: u64) -> Flow {
        Flow {
            id,
            app: (!app.is_empty()).then(|| app.into()),
            bytes: Bytes { up, down },
        }
    }

    #[test]
    fn preexisting_connections_are_baselines_then_count_unique_sockets_once() {
        let mut differences = Differences::default();
        assert!(differences
            .observe(at(100), &[flow(1, "Editor", 900, 800)])
            .changes
            .is_empty());
        let batch = differences.observe(
            at(110),
            &[
                flow(1, "Editor", 925, 850),
                flow(1, "Editor", 925, 850),
                flow(2, "Editor", 100, 60),
                flow(3, "", 90, 2),
                flow(4, "?", 80, 9),
            ],
        );
        assert_eq!(batch.changes.len(), 1);
        assert_eq!(batch.changes["Editor"].today, Bytes { up: 125, down: 110 });
        let next = differences.observe(
            at(115),
            &[flow(1, "Editor", 3, 900), flow(3, "Files", 99, 4)],
        );
        assert_eq!(next.changes["Editor"].today, Bytes { up: 0, down: 50 });
        assert_eq!(next.changes["Files"].today, Bytes { up: 99, down: 4 });
        assert_eq!(differences.previous.len(), 2);
        differences.observe(at(120), &[]);
        assert!(differences.previous.is_empty());
    }

    #[test]
    fn delayed_identification_keeps_live_bytes_across_minutes_and_midnight_once() {
        let mut diff = Differences::default();
        diff.observe(at(100), &[flow(1, "", 100, 4)]);
        diff.observe(at(800), &[flow(1, "", 300, 14)]);
        let next_day = |now| SampleTime {
            day: 900,
            ..at(now)
        };
        diff.observe(next_day(1000), &[flow(1, "", 700, 54)]);
        let batch = diff.observe(next_day(1250), &[flow(1, "Editor", 700, 54)]);
        assert_eq!(batch.changes["Editor"].today, Bytes { up: 200, down: 20 });
        assert_eq!(batch.changes["Editor"].month, Bytes { up: 600, down: 50 });
        let next = diff.observe(next_day(1300), &[flow(1, "Editor", 704, 55)]);
        assert_eq!(next.changes["Editor"].month, Bytes { up: 4, down: 1 });
        diff.observe(next_day(1400), &[flow(1, "", 750, 70)]);
        let next = diff.observe(
            SampleTime {
                now: 1600,
                day: 1500,
                month: 1500,
            },
            &[flow(1, "Editor", 770, 74)],
        );
        assert_eq!(next.changes["Editor"].month, Bytes { up: 10, down: 2 });
    }

    #[test]
    fn independently_ranks_five_contributors_per_direction_and_period() {
        let mut apps = Applications::default();
        let mut diff = Differences::default();
        diff.observe(at(100), &[]);
        apps.apply(
            diff.observe(
                at(105),
                &[flow(1, "Yesterday", 500, 0), flow(2, "Previous", 0, 700)],
            ),
            1,
            1,
        );
        apps.rollover(false);
        let next_day = |now| SampleTime {
            day: 110,
            ..at(now)
        };
        diff.observe(next_day(115), &[]);
        let flows: Vec<_> = (0..=8)
            .map(|i| flow(i, &format!("App {i}"), i, 8 - i))
            .collect();
        apps.apply(diff.observe(next_day(120), &flows), 110, 1);
        let daily = apps.rankings(false, 110, true);
        let monthly = apps.rankings(true, 110, true);
        assert_eq!(daily.up.len(), 5);
        assert_eq!(daily.down.len(), 5);
        assert_eq!(daily.up[0], ("App 8".into(), 8));
        assert_eq!(daily.down[0], ("App 0".into(), 8));
        assert_eq!(daily.up[4], ("App 4".into(), 4));
        assert_eq!(daily.down[4], ("App 4".into(), 4));
        assert_eq!(monthly.up.len(), 5);
        assert_eq!(monthly.down.len(), 5);
        assert_eq!(monthly.up[0], ("Yesterday".into(), 500));
        assert_eq!(monthly.down[0], ("Previous".into(), 700));
    }

    #[test]
    fn midnight_splits_bytes_and_late_results_cannot_repopulate_expired_days() {
        let mut apps = Applications::default();
        let apply = |apps: &mut Applications, start, end, day, month| {
            let mut diff = Differences::default();
            diff.observe(at(start), &[]);
            apps.apply(
                diff.observe(
                    SampleTime {
                        now: end,
                        day: if day > end { 1 } else { day },
                        month: if month > end { 1 } else { month },
                    },
                    &[flow(1, "Files", 60, 40)],
                ),
                day,
                month,
            )
        };
        apply(&mut apps, 99, 101, 100, 1);
        assert_eq!(apps.top(false, true)[0].1, 30);
        assert_eq!(apps.top(true, true)[0].1, 60);
        apps.rollover(false);
        apply(&mut apps, 150, 160, 200, 1);
        assert!(apps.top(false, true).is_empty());
        assert_eq!(apps.top(true, true)[0].1, 120);
        apps.rollover(true);
        apply(&mut apps, 270, 280, 300, 300);
        assert!(apps.empty());
        apply(&mut apps, 297, 301, 300, 300);
        assert_eq!(apps.top(false, false), vec![("Files".into(), 10)]);
        assert_eq!(apps.top(true, true), vec![("Files".into(), 15)]);
    }

    #[test]
    fn private_checkpoint_preserves_aggregate_names_only_and_omits_zero_rows() {
        let mut apps = Applications::default();
        let mut differences = Differences::default();
        differences.observe(at(100), &[]);
        apps.apply(
            differences.observe(
                at(101),
                &[
                    flow(940777, "Write", 100, 0),
                    flow(940778, "Alpha", 100, 0),
                    flow(940779, "/path/binary", 4000, 4000),
                    flow(940780, "bad\nname", 1, 1),
                ],
            ),
            1,
            1,
        );
        let checkpoint = serde_json::to_string(&apps).unwrap();
        assert!(!checkpoint.contains("94077") && !checkpoint.contains("binary"));
        let reloaded: Applications = serde_json::from_str(&checkpoint).unwrap();
        assert!(reloaded.top(true, false).is_empty());
        assert_eq!(
            reloaded.top(false, true),
            vec![("Alpha".into(), 100), ("Write".into(), 100)]
        );
    }
}
