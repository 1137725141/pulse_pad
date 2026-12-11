// Byte counters used only by the AppKit benchmark and its offline tests.
use std::fmt;

pub(super) const FOOTPRINT_LIMIT: u64 = 50_000_000;
// One leaked 16 KiB page per second adds almost 1 MB per measurement window.
pub(super) const GROWTH_LIMIT: i128 = 512 * 1024;

pub(super) struct Bytes {
    start: u64,
    end: u64,
    peak: u64,
}

impl Bytes {
    pub(super) fn new(start: u64) -> Self {
        Self {
            start,
            end: start,
            peak: start,
        }
    }

    pub(super) fn observe(&mut self, value: u64) {
        self.end = value;
        self.peak = self.peak.max(value);
    }

    fn delta(&self) -> i128 {
        i128::from(self.end) - i128::from(self.start)
    }

    pub(super) fn footprint_ok(&self, warmup_peak: u64) -> bool {
        self.peak.max(warmup_peak) < FOOTPRINT_LIMIT && self.delta() <= GROWTH_LIMIT
    }
}

impl fmt::Display for Bytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "start={} end={} peak={} delta={:+}",
            self.start,
            self.end,
            self.peak,
            self.delta()
        )
    }
}

#[test]
fn window_reports_signed_growth_and_rejects_even_transient_cap_hits() {
    let mut bytes = Bytes::new(30_000_000);
    bytes.observe(35_000_000);
    bytes.observe(29_000_000);
    assert_eq!(
        bytes.to_string(),
        "start=30000000 end=29000000 peak=35000000 delta=-1000000"
    );
    assert!(bytes.footprint_ok(FOOTPRINT_LIMIT - 1));
    assert!(!bytes.footprint_ok(FOOTPRINT_LIMIT));
    bytes.observe(FOOTPRINT_LIMIT);
    bytes.observe(29_000_000);
    assert!(!bytes.footprint_ok(0));
}

#[test]
fn sustained_growth_below_the_absolute_cap_can_still_fail() {
    let mut bytes = Bytes::new(20_000_000);
    bytes.observe(20_000_000 + GROWTH_LIMIT as u64);
    assert!(bytes.footprint_ok(0));
    bytes.observe(20_000_001 + GROWTH_LIMIT as u64);
    assert!(!bytes.footprint_ok(0));
}
