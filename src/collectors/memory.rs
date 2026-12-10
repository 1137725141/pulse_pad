pub const GIB: f64 = 1_073_741_824.0;

pub struct Memory {
    pub total: u64,
    pub used: u64,
    pub swap_used: u64,
}

impl Memory {
    pub fn parse(text: &str) -> Option<Self> {
        let mut total = None;
        let mut available = None;
        let (mut swap, mut swap_free) = (0u64, 0u64);
        for line in text.lines() {
            let Some((key, rest)) = line.split_once(':') else {
                continue;
            };
            let value = || {
                rest.split_whitespace()
                    .next()?
                    .parse::<u64>()
                    .ok()?
                    .checked_mul(1024)
            };
            match key {
                "MemTotal" => total = value(),
                "MemAvailable" => available = value(),
                "SwapTotal" => swap = value().unwrap_or(0),
                "SwapFree" => swap_free = value().unwrap_or(0),
                _ => {}
            }
        }
        let total = total.filter(|&t| t > 0)?;
        Some(Self {
            total,
            used: total.saturating_sub(available?),
            swap_used: swap.saturating_sub(swap_free),
        })
    }

    pub fn percent(&self) -> f64 {
        self.used as f64 * 100.0 / self.total as f64
    }
    pub fn warn(&self) -> bool {
        self.swap_used > 0 || self.percent() > 85.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn available_and_swap_boundaries() {
        let m = Memory::parse("MemTotal: 100 kB\nMemAvailable: 15 kB\nMemFree: 0 kB").unwrap();
        assert_eq!(m.used, 85 * 1024);
        assert!(!m.warn());
        assert!(Memory { swap_used: 1, ..m }.warn());
        assert!(Memory::parse("MemTotal: 20 kB").is_none());
    }
}
