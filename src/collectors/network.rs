use std::{collections::BTreeMap, time::Instant};

#[derive(Clone, Default)]
pub struct Rate {
    pub name: String,
    pub received: u64,
    pub sent: u64,
    pub down: f64,
    pub up: f64,
}

#[derive(Default)]
pub struct Network {
    previous: BTreeMap<String, (u64, u64)>,
    time: Option<Instant>,
}

impl Network {
    pub fn update(&mut self, text: &str, now: Instant) -> Vec<Rate> {
        let elapsed = self
            .time
            .replace(now)
            .map(|t| now.saturating_duration_since(t).as_secs_f64())
            .unwrap_or(0.);
        let mut current = BTreeMap::new();
        let mut rates = Vec::new();
        for line in text.lines() {
            let Some((name, values)) = line.rsplit_once(':') else {
                continue;
            };
            let name = name.trim();
            let mut fields = values.split_whitespace();
            let (Some(rx), Some(tx)) = (
                fields.next().and_then(|s| s.parse::<u64>().ok()),
                fields.nth(7).and_then(|s| s.parse::<u64>().ok()),
            ) else {
                continue;
            };
            let mut rate = Rate {
                name: name.into(),
                received: rx,
                sent: tx,
                ..Rate::default()
            };
            if let Some(&(old_rx, old_tx)) = self.previous.get(name) {
                if elapsed > 0.0 {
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn actual_elapsed_time_and_counter_reset() {
        let mut n = Network::default();
        let start = Instant::now();
        n.update(" eth0: 100 0 0 0 0 0 0 0 300", start);
        let r = n.update(
            " eth0: 2100 0 0 0 0 0 0 0 5",
            start + std::time::Duration::from_secs(2),
        );
        assert_eq!((r[0].down, r[0].up), (1000., 0.));
    }
}
