pub(super) mod apps;
mod cpu;
mod memory;
mod mounts;
mod network;
mod process;

use super::memory::Memory;
pub use super::network::Network;
pub use mounts::mountpoints;
pub use network::sample as network;
pub use process::Processes;
use std::path::{Path, PathBuf};

pub struct Cpu {
    ticks: cpu::Cpu,
    sensors: Vec<PathBuf>,
}

impl Default for Cpu {
    fn default() -> Self {
        Self {
            ticks: Default::default(),
            sensors: cpu::temperature_paths(Path::new("/sys/class/hwmon")),
        }
    }
}

impl Cpu {
    pub fn reset(&mut self) {
        self.ticks = Default::default();
    }
    pub fn sample(&mut self) -> (Option<f64>, Option<f64>, Option<f64>) {
        let stat = std::fs::read_to_string("/proc/stat").unwrap_or_default();
        let (total, peak) = self.ticks.update(&stat);
        (total, peak, cpu::temperature(&self.sensors))
    }
}

pub fn memory() -> Option<Memory> {
    let m = Memory::parse(&std::fs::read_to_string("/proc/meminfo").ok()?)?;
    let wait = std::fs::read_to_string("/proc/pressure/memory")
        .ok()
        .and_then(|s| memory::psi(&s));
    Some(m.with_psi(wait))
}

pub fn boot_time() -> Option<u64> {
    std::fs::read_to_string("/proc/stat")
        .ok()?
        .lines()
        .find_map(|s| s.strip_prefix("btime ")?.parse().ok())
}
