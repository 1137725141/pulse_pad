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
struct Counters {
    rx: u64,
    tx: u64,
    seen: bool,
}

#[derive(Default)]
pub struct Network {
    previous: BTreeMap<String, Counters>,
    time: Option<Instant>,
}

fn extend(previous: u64, next: u64, wrapping: bool) -> u64 {
    if !wrapping {
        return next;
    }
    // A small backwards step signals a reset, not a multi-GiB transfer.
    let old = previous as u32;
    let next = next as u32;
    if old > next && old - next <= i32::MAX as u32 {
        u64::from(next)
    } else {
        previous.saturating_add(u64::from(next.wrapping_sub(old)))
    }
}

impl Network {
    pub fn sample(
        &mut self,
        now: Instant,
        wrapping: bool,
        scan: impl FnOnce(&mut dyn FnMut(&str, u64, u64)),
    ) -> Vec<Rate> {
        let elapsed = self
            .time
            .replace(now)
            .map(|t| now.saturating_duration_since(t).as_secs_f64())
            .unwrap_or_default();
        let mut rates = Vec::with_capacity(self.previous.len());
        scan(&mut |name, rx, tx| {
            let mut rate = Rate {
                name: name.into(),
                received: rx,
                sent: tx,
                baseline: true,
                ..Rate::default()
            };
            if let Some(old) = self.previous.get_mut(name) {
                if old.seen {
                    return;
                }
                rate.received = extend(old.rx, rx, wrapping);
                rate.sent = extend(old.tx, tx, wrapping);
                if elapsed > 0. {
                    rate.baseline = false;
                    rate.down = rate.received.saturating_sub(old.rx) as f64 / elapsed;
                    rate.up = rate.sent.saturating_sub(old.tx) as f64 / elapsed;
                }
                *old = Counters {
                    rx: rate.received,
                    tx: rate.sent,
                    seen: true,
                };
            } else {
                self.previous
                    .insert(name.into(), Counters { rx, tx, seen: true });
            }
            rates.push(rate);
        });
        self.previous.retain(|_, c| std::mem::take(&mut c.seen));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn darwin_wrap_reset_duplicate_and_disconnection_do_not_inflate_rates() {
        let mut network = Network::default();
        let now = Instant::now();
        let mut sample = |n, rx| {
            network.sample(now + std::time::Duration::from_secs(n), true, |add| {
                if let Some(value) = rx {
                    add("en0", value, 10);
                    add("en0", 10000, 30);
                }
            })
        };
        let first = sample(0, Some(u64::from(u32::MAX) - 4));
        assert!(first[0].baseline && first.len() == 1);
        let wrap = sample(1, Some(6));
        assert_eq!(wrap[0].down, 11.);
        assert_eq!(wrap[0].received, (1u64 << 32) + 6);
        let reset = sample(2, Some(1));
        assert_eq!((reset[0].down, reset[0].received), (0., 1));
        assert!(sample(3, None).is_empty());
        assert!(sample(4, Some(100))[0].baseline);
        assert_eq!(network.previous.len(), 1);
    }
}
