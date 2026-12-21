use super::super::network::{Network, Rate};
use std::time::Instant;
pub fn sample(network: &mut Network, now: Instant) -> Vec<Rate> {
    let text = std::fs::read_to_string("/proc/net/dev").unwrap_or_default();
    update(network, &text, now)
}

fn update(network: &mut Network, text: &str, now: Instant) -> Vec<Rate> {
    let counters = text.lines().filter_map(|line| {
        let (name, values) = line.rsplit_once(':')?;
        let name = name.trim();
        let mut fields = values.split_whitespace();
        let (Some(rx), Some(tx)) = (
            fields.next().and_then(|s| s.parse::<u64>().ok()),
            fields.nth(7).and_then(|s| s.parse::<u64>().ok()),
        ) else {
            return None;
        };
        Some((name, rx, tx))
    });
    network.sample(now, false, |add| {
        for (name, rx, tx) in counters {
            add(name, rx, tx);
        }
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn actual_elapsed_time_and_counter_reset() {
        let mut n = Network::default();
        let start = Instant::now();
        update(&mut n, " eth0: 100 0 0 0 0 0 0 0 300", start);
        let r = update(
            &mut n,
            " eth0: 2100 0 0 0 0 0 0 0 5",
            start + std::time::Duration::from_secs(2),
        );
        assert_eq!((r[0].down, r[0].up), (1000., 0.));
    }
}
