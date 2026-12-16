//! Presentation of local application rates and machine-wide day totals.
use crate::{
    collectors::traffic::{amount, Bytes, Daily},
    model, App, AppTraffic, DayRow, DetailRow, Monitor, Session, SpeedRow, TrafficPeriod,
    WeekUsage,
};
use slint::{Model, ModelRc};

impl TrafficPeriod {
    pub(super) fn applications(self) -> bool {
        !matches!(self, Self::Closed | Self::Week)
    }

    pub(super) fn live(self) -> bool {
        matches!(self, Self::LiveDown | Self::LiveUp)
    }
}

fn reuse<T: Clone + PartialEq + 'static>(old: &ModelRc<T>, next: Vec<T>) -> ModelRc<T> {
    if old.iter().eq(next.iter().cloned()) {
        old.clone()
    } else {
        model(next)
    }
}

fn rate(bytes: u64) -> String {
    if bytes == 0 {
        "—".into()
    } else if bytes < 1000 {
        format!("{bytes} B/s")
    } else if bytes < 1_000_000_000 {
        crate::collectors::network::speed(bytes as f64)
    } else {
        format!("{}/s", amount(bytes))
    }
}

pub(super) fn week(days: &[Daily], old: &WeekUsage) -> WeekUsage {
    let days = &days[..days.len().min(7)];
    let mut sum = Bytes::default();
    let mut max = 1;
    let mut coverage = 0;
    for b in days.iter().filter_map(|d| d.bytes) {
        sum.add(b);
        max = max.max(b.up.saturating_add(b.down));
        coverage += 1;
    }
    let rows = days
        .iter()
        .enumerate()
        .map(|(i, d)| {
            let label = if i == 0 {
                "今日".into()
            } else {
                format!("{:02}/{:02}", d.date / 100 % 100, d.date % 100)
            };
            let fraction = d
                .bytes
                .map(|b| b.up.saturating_add(b.down) as f32 / max as f32)
                .unwrap_or_default();
            DayRow {
                label: label.into(),
                fraction,
                up: d
                    .bytes
                    .map(|b| amount(b.up))
                    .unwrap_or_else(|| "—".into())
                    .into(),
                down: d
                    .bytes
                    .map(|b| amount(b.down))
                    .unwrap_or_else(|| "—".into())
                    .into(),
            }
        })
        .collect();
    WeekUsage {
        days: reuse(&old.days, rows),
        coverage,
        up: amount(sum.up).into(),
        down: amount(sum.down).into(),
    }
}

impl Session {
    pub(super) fn render_traffic(&self, ui: &App, monitor: &Monitor, period: TrafficPeriod) {
        let sampler = self.sampler.borrow();
        let Some(tracker) = &sampler.traffic else {
            ui.set_app_traffic(Default::default());
            return;
        };
        let current = ui.get_app_traffic();
        let label = |i: usize, name: String| {
            if ui.get_masked() {
                format!("App {:02}", i + 1)
            } else {
                name
            }
        };
        // An unrecognized NIC can still have attributable application
        // traffic. Keep both lookups available without claiming a zero total.
        let total = |n: Option<u64>| n.map(amount).unwrap_or_else(|| "—".into()).into();
        let totals = monitor.latest.traffic;
        let mut info = AppTraffic {
            period,
            saved: tracker.persistent(),
            today_up: total(totals.map(|t| t.today.up)),
            today_down: total(totals.map(|t| t.today.down)),
            month_up: total(totals.map(|t| t.month.up)),
            month_down: total(totals.map(|t| t.month.down)),
            ..Default::default()
        };
        if period == TrafficPeriod::Week {
            info.week = week(&tracker.daily(7), &current.week);
        } else if period.live() {
            let upload = period == TrafficPeriod::LiveUp;
            if let Some(rates) = tracker.rates(upload) {
                let order = |b: Bytes| if upload { b.up } else { b.down };
                let max = rates.first().map(|(_, b)| order(*b)).unwrap_or(0).max(1);
                let rows = rates
                    .into_iter()
                    .enumerate()
                    .map(|(i, (name, b))| {
                        let (today, month) = tracker
                            .usage(&name)
                            .filter(|_| !ui.get_masked())
                            .map(|(d, m)| (d.label(), m.label()))
                            .unwrap_or_default();
                        SpeedRow {
                            label: label(i, name).into(),
                            up: rate(b.up).into(),
                            down: rate(b.down).into(),
                            fraction: order(b) as f32 / max as f32,
                            today: today.into(),
                            month: month.into(),
                        }
                    })
                    .collect();
                info.speeds = reuse(&current.speeds, rows);
                info.caption = if cfg!(target_os = "linux") {
                    "TCP 采样"
                } else {
                    "TCP/UDP 采样"
                }
                .into();
            } else {
                info.caption = "采样不可用".into();
            }
        } else if period.applications() {
            let ranks = tracker.rankings(period == TrafficPeriod::Month);
            let rows = |entries: Vec<(String, u64)>, old: &ModelRc<DetailRow>| {
                let next: Vec<_> = entries
                    .into_iter()
                    .enumerate()
                    .map(|(i, (name, bytes))| DetailRow {
                        label: label(i, name).into(),
                        value: if bytes < 1000 {
                            format!("{bytes} B")
                        } else {
                            amount(bytes)
                        }
                        .into(),
                    })
                    .collect();
                // Preserve Slint delegates for unchanged rankings, even if
                // the opposite direction or the interface counters changed.
                reuse(old, next)
            };
            info.uploads = rows(ranks.up, &current.uploads);
            info.downloads = rows(ranks.down, &current.downloads);
            info.caption = ranks.caption.into();
        }
        if info != current {
            ui.set_app_traffic(info);
        }
    }
}
