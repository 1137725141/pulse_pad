pub const GIB: f64 = 1_073_741_824.0;

pub struct Memory {
    pub total: u64,
    pub used: u64,
    pub swap_used: u64,
}

impl Memory {
    pub fn percent(&self) -> f64 {
        self.used as f64 * 100.0 / self.total as f64
    }
    pub fn warn(&self) -> bool {
        self.swap_used > 0 || self.percent() > 85.0
    }
}
