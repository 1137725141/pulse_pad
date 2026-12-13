use super::super::memory::{Memory, Pressure};

pub fn psi(text: &str) -> Option<f64> {
    let mut fields = text
        .lines()
        .map(str::split_whitespace)
        .find(|f| f.clone().next() == Some("some"))?;
    let value = fields
        .find_map(|v| v.strip_prefix("avg10="))?
        .parse::<f64>()
        .ok()?;
    (0.0..=100.).contains(&value).then_some(value)
}

impl Memory {
    pub fn parse(text: &str) -> Option<Self> {
        let mut total = None;
        let mut available = None;
        let (mut swap, mut swap_free) = (None, None);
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
                "SwapTotal" => swap = value(),
                "SwapFree" => swap_free = value(),
                _ => {}
            }
        }
        let total = total.filter(|&t| t > 0)?;
        Some(Self {
            total,
            used: total.saturating_sub(available?),
            swap_used: swap.zip(swap_free).map_or(0, |(t, f)| t.saturating_sub(f)),
            swap_total: swap.filter(|_| swap_free.is_some()),
            psi: None,
            pressure: Pressure::Unknown,
        })
    }

    pub fn with_psi(mut self, wait: Option<f64>) -> Self {
        self.psi = wait;
        self.pressure = match wait {
            Some(v) if v >= 10. => Pressure::Critical,
            Some(v) if v >= 1. => Pressure::Elevated,
            Some(_) => Pressure::Normal,
            None if self.percent() >= 98. => Pressure::Critical,
            None if self.percent() >= 95. => Pressure::Elevated,
            None => Pressure::Unknown,
        };
        self
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn available_and_swap_boundaries() {
        let m = Memory::parse("MemTotal: 100 kB\nMemAvailable: 15 kB\nMemFree: 0 kB").unwrap();
        assert_eq!(m.used, 85 * 1024);
        assert_eq!(m.with_psi(None).pressure.badge(), "");
        assert_eq!(psi("full avg10=10.00"), None);
        assert_eq!(psi("some avg10=NaN"), None);
        assert_eq!(psi("some avg60=3 avg10=1.20\nfull avg10=1"), Some(1.2));
        assert_eq!(m.with_psi(Some(1.)).pressure, Pressure::Elevated);
        assert_eq!(m.with_psi(Some(10.)).pressure, Pressure::Critical);
        let high =
            Memory::parse("MemTotal: 100\nMemAvailable: 2\nSwapTotal: 80\nSwapFree: 30").unwrap();
        assert_eq!(high.swap_used, 50 * 1024);
        assert_eq!(high.with_psi(None).pressure, Pressure::Critical);
        assert_eq!(high.with_psi(Some(0.)).pressure, Pressure::Normal);
        assert!(Memory::parse("MemTotal: 20 kB").is_none());
    }
}
