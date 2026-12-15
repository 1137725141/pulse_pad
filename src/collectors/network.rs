use std::{collections::BTreeMap, time::Instant};

#[derive(serde::Serialize, serde::Deserialize, Clone, Default)]
pub struct Rate {
    pub name: String,
    pub received: u64,
    pub sent: u64,
    pub down: f64,
    pub baseline: bool,
    pub up: f64,
}

#[derive(Default)]
pub struct Network {
    previous: BTreeMap<String, (u64, u64)>,
    time: Option<Instant>,
}

impl Network {
    pub fn update<'a>(
        &mut self,
        counters: impl IntoIterator<Item = (&'a str, u64, u64)>,
        now: Instant,
    ) -> Vec<Rate> {
        let elapsed = self
            .time
            .replace(now)
            .map(|t| now.saturating_duration_since(t).as_secs_f64())
            .unwrap_or(0.);
        let mut current = BTreeMap::new();
        let mut rates = Vec::new();
        for (name, rx, tx) in counters {
            let mut rate = Rate {
                name: name.into(),
                received: rx,
                baseline: true,
                sent: tx,
                ..Rate::default()
            };
            if let Some(&(old_rx, old_tx)) = self.previous.get(name) {
                if elapsed > 0.0 {
                    rate.baseline = false;
                    rate.down = rx.saturating_sub(old_rx) as f64 / elapsed;
                    rate.up = tx.saturating_sub(old_tx) as f64 / elapsed;
                }
            }
            rates.push(rate);
            current.insert(name.into(), (rx, tx));
        }
        self.previous = current;
        rates.sort_by(|a, b| {
            (b.up + b.down)
                .total_cmp(&(a.up + a.down))
                .then(a.name.cmp(&b.name))
        });
        rates
    }
}

pub fn speed(bytes: f64) -> String {
    if bytes >= 1_000_000. {
        format!("{:.1} MB/s", bytes / 1_000_000.)
    } else {
        format!("{:.1} KB/s", bytes / 1000.)
    }
}

// SI bytes per second. Keep both directions readable beside the timer.
pub fn compact_speed(bytes: f64) -> String {
    for (factor, unit) in [(1e9, "G"), (1e6, "M"), (1e3, "K"), (1., "B")] {
        if bytes >= factor || factor == 1. {
            let rate = bytes / factor;
            return if rate < 10. && factor > 1. {
                format!("{rate:.1}{unit}")
            } else {
                format!("{:.0}{unit}", rate.min(999.))
            };
        }
    }
    unreachable!()
}
