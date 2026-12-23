//! Native sampling shared by the GUI and the headless service.
use super::{
    memory::{Memory, Pressure},
    native,
    network::Rate,
    storage::{self, Capacity},
    traffic::{Daily, Totals, Tracker},
};
use serde::{Deserialize, Serialize};
use std::{
    net::{IpAddr, Ipv4Addr},
    sync::OnceLock,
    time::{Duration, Instant},
};

// Instant alone can exclude suspend time. Anchor a suspend-aware OS clock in
// Instant's domain so existing differential samplers can use the same timestamps.
#[cfg(windows)]
fn boot_clock() -> Option<Duration> {
    Some(Duration::from_millis(unsafe {
        windows_sys::Win32::System::SystemInformation::GetTickCount64()
    }))
}
#[cfg(unix)]
fn boot_clock() -> Option<Duration> {
    #[cfg(target_os = "linux")]
    let clock = libc::CLOCK_BOOTTIME;
    #[cfg(target_os = "macos")]
    let clock = libc::CLOCK_MONOTONIC;

    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    if unsafe { libc::clock_gettime(clock, &mut t) } != 0 {
        return None;
    }
    Some(Duration::new(t.tv_sec as u64, t.tv_nsec as u32))
}
pub fn uptime() -> Option<u64> {
    boot_clock().map(|duration| duration.as_secs())
}
pub fn now() -> Instant {
    static START: OnceLock<(Instant, Duration)> = OnceLock::new();
    let Some(boot) = boot_clock() else {
        return Instant::now();
    };
    let (origin, base) = START.get_or_init(|| (Instant::now(), boot));
    *origin + boot.saturating_sub(*base)
}

#[derive(Default, Serialize, Deserialize, Clone)]
pub struct Addresses {
    #[serde(rename = "lan")]
    pub lan_ip: Option<Ipv4Addr>,
    pub tailscale: Option<Ipv4Addr>,
}
impl Addresses {
    fn consider(&mut self, name: &str, addr: Ipv4Addr) {
        if addr.is_loopback()
            || addr.is_link_local()
            || addr.is_unspecified()
            || addr.is_multicast()
            || addr.is_broadcast()
        {
            return;
        }
        let [a, b, ..] = addr.octets();
        if a == 100 && (64..128).contains(&b) || name.starts_with("tailscale") {
            self.tailscale = Some(addr);
        } else if name.starts_with("utun") {
            self.tailscale.get_or_insert(addr);
        } else if addr.is_private()
            && !["docker", "veth", "br-", "bridge", "tun", "virbr"]
                .iter()
                .any(|p| name.starts_with(p))
            && (self.lan_ip.is_none()
                || name.starts_with("en")
                || name.starts_with("wl")
                || name.starts_with("eth"))
        {
            self.lan_ip = Some(addr);
        }
    }
    pub fn read() -> Self {
        let mut result = Self::default();
        for_each_address(|name, addr| {
            if let IpAddr::V4(addr) = addr {
                result.consider(name, addr);
            }
        });
        result
    }
}

// Both the address drawer and VPS probes need the interface that owns an IP.
#[cfg(windows)]
pub(crate) use native::for_each_address;
#[cfg(unix)]
use std::{ffi::CStr, net::Ipv6Addr};
#[cfg(unix)]
pub(crate) fn for_each_address(mut visit: impl FnMut(&str, IpAddr)) -> bool {
    let mut head = std::ptr::null_mut();
    if unsafe { libc::getifaddrs(&mut head) } != 0 {
        return false;
    }
    let mut p = head;
    // The list owns the names and address structures until freeifaddrs.
    while !p.is_null() {
        let item = unsafe { &*p };
        p = item.ifa_next;
        if item.ifa_name.is_null()
            || item.ifa_addr.is_null()
            || item.ifa_flags & libc::IFF_UP as u32 == 0
        {
            continue;
        }
        let addr = item.ifa_addr;
        let ip = match unsafe { (*addr).sa_family as i32 } {
            libc::AF_INET => {
                let value = unsafe { (*addr.cast::<libc::sockaddr_in>()).sin_addr.s_addr };
                IpAddr::V4(Ipv4Addr::from(value.to_ne_bytes()))
            }
            libc::AF_INET6 => {
                let bytes = unsafe { (*addr.cast::<libc::sockaddr_in6>()).sin6_addr.s6_addr };
                IpAddr::V6(Ipv6Addr::from(bytes))
            }
            _ => continue,
        };
        if let Ok(name) = unsafe { CStr::from_ptr(item.ifa_name) }.to_str() {
            visit(name, ip);
        }
    }
    unsafe { libc::freeifaddrs(head) };
    true
}

#[derive(Default, Serialize, Deserialize, Clone)]
pub struct Flags {
    pub hot: bool,
    pub memory: bool,
    pub low_disk: bool,
    // Optional for compatibility with agents predating pressure-aware alerts.
    // The collector, not the desktop OS, knows whether it had a real sensor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pressure_measured: Option<bool>,
}

#[derive(Default, Copy, Clone, Debug, Eq, PartialEq)]
pub enum Advisory {
    #[default]
    Normal,
    Hot,
    LowDisk,
    Pressure,
    Elevated,
    HighUsage,
}
impl Advisory {
    pub fn severity(self) -> i32 {
        match self {
            Self::Normal => 0,
            Self::Elevated => 1,
            _ => 2,
        }
    }
}

#[derive(Default, Serialize, Deserialize, Clone)]
pub struct Summary {
    pub sampled_at: u64,
    #[serde(default)]
    pub uptime_secs: Option<u64>,
    #[serde(default)]
    pub traffic: Option<Totals>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub daily: Vec<Daily>,
    pub cpu: Option<f64>,
    pub peak: Option<f64>,
    pub temperature: Option<f64>,
    pub memory: Option<Memory>,
    pub storage: Option<Capacity>,
    pub network: Vec<Rate>,
    pub addresses: Addresses,
    pub alerts: Flags,
}
impl Summary {
    pub fn advisory(&self) -> Advisory {
        if self.alerts.hot {
            return Advisory::Hot;
        }
        if self.alerts.low_disk {
            return Advisory::LowDisk;
        }
        // Older agents also set the warning flag simply for high occupancy.
        // Trust their reported level, but honour an explicit fallback from
        // a newer agent that lacks PSI or native pressure measurements.
        if self.alerts.pressure_measured == Some(false) && self.alerts.memory {
            return Advisory::HighUsage;
        }
        match self.memory.map(|m| m.pressure) {
            Some(Pressure::Normal) => Advisory::Normal,
            Some(Pressure::Elevated) => Advisory::Elevated,
            Some(Pressure::Critical) => Advisory::Pressure,
            _ if self.alerts.memory => Advisory::HighUsage,
            _ => Advisory::Normal,
        }
    }
}

// The interval belongs to the elapsed sampling period, including a tray
// period that just ended. Both counters and traces must agree on a gap.
pub fn interrupted(last: Option<Instant>, now: Instant, interval: u64) -> bool {
    last.is_some_and(|t| now.duration_since(t) > Duration::from_millis(interval * 1700))
}

#[derive(Default)]
pub struct Sampler {
    cpu: native::Cpu,
    links: native::Network,
    disk: Option<Capacity>,
    last_disk: Option<Instant>,
    pub(crate) traffic: Option<Tracker>,
    last: Option<Instant>,
}
impl Sampler {
    pub fn track(&mut self, file: Option<std::path::PathBuf>) {
        self.traffic = Some(Tracker::open(file));
    }

    // The headless service has no UI clock. Only read byte counters on idle
    // ticks, without perturbing the rate baseline used by summary requests.
    pub fn idle_traffic(&mut self, t: Instant) {
        if let Some(traffic) = &mut self.traffic {
            let links = native::network(&mut Default::default(), t);
            traffic.update(crate::memo::now() / 1000, &links);
        }
    }

    pub fn reset(&mut self) {
        self.cpu.reset();
        self.links = Default::default();
        self.last = None;
    }
    pub fn read(&mut self, now: Instant, interval: u64, network: bool, addresses: bool) -> Summary {
        if interrupted(self.last, now, interval) {
            self.reset();
        }
        self.last = Some(now);
        let (cpu, peak, temperature) = self.cpu.sample();
        let memory = native::memory();
        if self
            .last_disk
            .is_none_or(|t| now.duration_since(t) >= Duration::from_secs(10))
        {
            self.disk = storage::capacity();
            self.last_disk = Some(now);
        }
        let sampled_at = crate::memo::now() / 1000;
        let links = if network || self.traffic.is_some() {
            native::network(&mut self.links, now)
        } else {
            Vec::new()
        };
        let traffic = self
            .traffic
            .as_mut()
            .and_then(|ledger| ledger.update(sampled_at, &links));
        Summary {
            sampled_at,
            uptime_secs: uptime(),
            traffic,
            daily: Vec::new(),
            cpu,
            peak,
            temperature,
            memory,
            storage: self.disk,
            network: links,
            addresses: if addresses {
                Addresses::read()
            } else {
                Addresses::default()
            },
            alerts: Flags {
                hot: temperature.is_some_and(|t| t > 88.),
                memory: memory.is_some_and(|m| m.warning()),
                pressure_measured: memory.map(|m| m.measured_pressure()),
                low_disk: self.disk.is_some_and(|d| d.free_percent < 10.),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_high_usage_flags_never_override_the_reported_pressure() {
        let mut summary = Summary::default();
        summary.alerts.memory = true;
        for (pressure, severity) in [
            (Pressure::Unknown, 2),
            (Pressure::Normal, 0),
            (Pressure::Elevated, 1),
            (Pressure::Critical, 2),
        ] {
            summary.memory = Some(Memory {
                total: 100,
                used: 97,
                swap_used: 0,
                swap_total: None,
                psi: None,
                pressure,
            });
            assert_eq!(summary.advisory().severity(), severity);
        }
        summary.alerts.memory = false;
        assert_eq!(summary.advisory().severity(), 2);
        summary.memory.as_mut().unwrap().pressure = Pressure::Normal;
        summary.alerts.pressure_measured = Some(false);
        summary.alerts.memory = true;
        let wire = serde_json::to_string(&summary).unwrap();
        let on_client: Summary = serde_json::from_str(&wire).unwrap();
        assert_eq!(on_client.advisory(), Advisory::HighUsage);
        summary.alerts.hot = true;
        assert_eq!(summary.advisory(), Advisory::Hot);
    }

    #[test]
    fn previous_agent_summary_has_no_fabricated_uptime_or_totals() {
        let previous = serde_json::json!({
            "sampled_at": 123, "cpu": 15.5, "peak": 30., "temperature": null,
            "storage": null, "memory": null, "network": [], "addresses": {},
            "alerts": {"hot": false, "memory": false, "low_disk": false}
        });
        let reply: Summary = serde_json::from_value(previous).unwrap();
        assert_eq!(reply.cpu, Some(15.5));
        assert!(reply.uptime_secs.is_none() && reply.traffic.is_none());
    }

    #[test]
    fn local_and_overlay_addresses_are_separate() {
        let mut ips = Addresses::default();
        ips.consider("lo", Ipv4Addr::LOCALHOST);
        ips.consider("en0", Ipv4Addr::new(10, 0, 0, 1));
        assert_eq!(ips.lan_ip, Some(Ipv4Addr::new(10, 0, 0, 1)));
        for b in [63, 128] {
            ips.consider("other", Ipv4Addr::new(100, b, 0, 1));
        }
        assert!(ips.tailscale.is_none());
        for b in [64, 127] {
            let ip = Ipv4Addr::new(100, b, 0, 1);
            ips.consider("other", ip);
            ips.consider("utun2", Ipv4Addr::new(10, 0, 1, 1));
            assert_eq!(ips.tailscale, Some(ip));
        }
    }
    #[test]
    fn pause_and_suspend_restart_cpu_and_link_baselines() {
        let mut s = Sampler::default();
        let t = now();
        s.read(t, 1, true, false);
        for secs in [10, 11] {
            let m = s.read(t + Duration::from_secs(secs), 1, true, false);
            assert!(m.cpu.is_none());
            assert!(m.network.iter().all(|r| r.up == 0. && r.down == 0.));
            s.reset();
        }
    }
}
