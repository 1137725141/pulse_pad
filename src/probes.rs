//! Opt-in health checks. A slow resolver can occupy at most one worker per item.
use crate::{model, App, HealthRow, LinkReading, LinkState};
use slint::{ComponentHandle, Model};
use std::{
    io,
    net::{IpAddr, TcpStream, ToSocketAddrs},
    sync::mpsc,
    time::{Duration, Instant},
};

#[derive(serde::Deserialize, serde::Serialize, Clone)]
pub struct Probe {
    pub name: String,
    pub address: String,
    #[serde(default = "interval")]
    pub interval_secs: u64,
}
fn interval() -> u64 {
    20
}
const TIMEOUT: Duration = Duration::from_millis(1500);

#[derive(Debug, Copy, Clone)]
pub(crate) struct Handshake {
    pub ms: u64,
    pub peer: Option<IpAddr>,
    pub source: Option<IpAddr>,
    pub tunnel: bool,
}

fn tunnel_name(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    ["utun", "tun", "tap", "wg", "tailscale", "mihomo", "clash"]
        .iter()
        .any(|prefix| name.starts_with(prefix))
}

fn tunnel_source(source: IpAddr) -> bool {
    let source = source.to_canonical();
    if source.is_loopback() {
        return false;
    }
    let mut tunnel = false;
    crate::collectors::summary::for_each_address(|name, addr| {
        if source != addr.to_canonical() {
            return;
        }
        tunnel |= tunnel_name(name);
        // A Linux TUN device can have an arbitrary name.
        #[cfg(target_os = "linux")]
        if !tunnel {
            tunnel = std::path::Path::new("/sys/class/net")
                .join(name)
                .join("tun_flags")
                .is_file();
        }
    });
    tunnel
}

pub(crate) fn connect(
    address: &str,
    start: Instant,
    budget: Duration,
    inspect_path: bool,
) -> io::Result<Handshake> {
    let mut last = io::ErrorKind::NotFound;
    for endpoint in address.to_socket_addrs()?.take(4) {
        let remaining = budget.saturating_sub(start.elapsed());
        if remaining.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let handshake = Instant::now();
        match TcpStream::connect_timeout(&endpoint, remaining) {
            Ok(stream) => {
                let ms = handshake.elapsed().as_millis() as u64;
                // Use the source selected by the OS for this very connection.
                // No second probe, forced interface or latency-based guessing.
                let source = if inspect_path {
                    stream.local_addr().ok().map(|a| a.ip().to_canonical())
                } else {
                    None
                };
                drop(stream);
                return Ok(Handshake {
                    ms,
                    peer: Some(endpoint.ip().to_canonical()),
                    source,
                    tunnel: source.is_some_and(tunnel_source),
                });
            }
            Err(e) => last = e.kind(),
        }
    }
    Err(last.into())
}

// One window per VPS link. Only completed handshakes enter the window, never
// refreshes of the same UI row. Restart on a different peer or a missed poll.
#[derive(Default)]
pub(crate) struct Median {
    samples: [u64; 3],
    len: usize,
    endpoints: (Option<IpAddr>, Option<IpAddr>),
    last: Option<Instant>,
}
impl Median {
    pub fn push(&mut self, sample: Handshake, now: Instant, interval: Duration) -> LinkReading {
        if sample.tunnel {
            *self = Self::default();
            return LinkReading {
                status: LinkState::Tunnel,
                ms: 0,
            };
        }
        let endpoints = (sample.source, sample.peer);
        if endpoints != self.endpoints
            || self.last.is_some_and(|last| {
                now.duration_since(last) > interval.saturating_mul(2).saturating_add(TIMEOUT)
            })
        {
            self.len = 0;
        }
        self.endpoints = endpoints;
        self.last = Some(now);
        self.samples.rotate_right(1);
        self.samples[0] = sample.ms;
        self.len = (self.len + 1).min(self.samples.len());
        let mut sorted = self.samples;
        sorted[..self.len].sort_unstable();
        latency(if self.len == 2 {
            sorted[0].midpoint(sorted[1])
        } else {
            sorted[self.len / 2]
        })
    }
}

#[derive(Default)]
pub(crate) struct Check {
    last: Option<Instant>,
    receiver: Option<mpsc::Receiver<io::Result<Handshake>>>,
    result: LinkReading,
    interval: Duration,
    median: Option<Median>,
}
impl Check {
    pub(crate) fn public() -> Self {
        Self {
            median: Some(Median::default()),
            ..Self::default()
        }
    }

    fn complete(&mut self, result: io::Result<Handshake>) {
        self.result = match result {
            Ok(sample) => match &mut self.median {
                Some(history) => {
                    history.push(sample, crate::collectors::summary::now(), self.interval)
                }
                None => latency(sample.ms),
            },
            Err(e) => {
                if let Some(history) = &mut self.median {
                    *history = Median::default();
                }
                let status = match e.kind() {
                    io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => LinkState::Timeout,
                    _ => LinkState::Offline,
                };
                LinkReading { status, ms: 0 }
            }
        };
    }

    // A delayed name lookup keeps its slot until the resolver actually returns.
    pub(crate) fn collect(&mut self) {
        let Some(rx) = &self.receiver else { return };
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Disconnected) => Err(io::ErrorKind::Other.into()),
            Err(mpsc::TryRecvError::Empty) => {
                if self.last.is_some_and(|t| t.elapsed() >= TIMEOUT) {
                    self.complete(Err(io::ErrorKind::TimedOut.into()));
                }
                return;
            }
        };
        self.receiver = None;
        self.complete(result);
    }

    // The TCP worker only receives a service address. It sends no application data.
    pub(crate) fn start(&mut self, ui: &App, address: &str, interval: Duration) {
        if self.receiver.is_some()
            || self
                .last
                .is_some_and(|t| t.elapsed() + Duration::from_millis(50) < interval)
        {
            return;
        }
        let address = address.to_owned();
        let weak = ui.as_weak();
        let (tx, rx) = mpsc::channel();
        let at = Instant::now();
        self.last = Some(at);
        self.interval = interval;
        let inspect_path = self.median.is_some();
        let worker = std::thread::Builder::new()
            .name("pulse-health".into())
            .spawn(move || {
                let result = connect(&address, at, TIMEOUT, inspect_path);
                if tx.send(result).is_ok() {
                    let _ = weak.upgrade_in_event_loop(|w| w.invoke_worker_ready());
                }
            });
        if worker.is_ok() {
            self.receiver = Some(rx);
        } else {
            self.complete(Err(io::ErrorKind::Other.into()));
        }
    }

    pub(crate) fn reading(&self) -> LinkReading {
        self.result.clone()
    }
}

pub(crate) fn latency(ms: u64) -> LinkReading {
    LinkReading {
        status: if ms >= 300 {
            LinkState::Slow
        } else {
            LinkState::Connected
        },
        ms: ms as i32,
    }
}

#[derive(Default)]
pub struct Checks([Check; 4]);
impl Checks {
    pub fn poll(&mut self, ui: &App, items: &[Probe], start: bool) {
        if items.is_empty() {
            return;
        }
        let mut rows = Vec::new();
        for (check, item) in self.0.iter_mut().zip(items) {
            check.collect();
            if start {
                check.start(
                    ui,
                    &item.address,
                    Duration::from_secs(item.interval_secs.max(1)),
                );
            }
            let reading = check.reading();
            let (level, text) = match reading.status {
                LinkState::Waiting => (-1, "…".into()),
                LinkState::Timeout => (2, "超时".into()),
                LinkState::Connected | LinkState::Slow => (
                    i32::from(reading.status == LinkState::Slow),
                    format!("{} ms", reading.ms),
                ),
                _ => (2, "离线".into()),
            };
            rows.push(HealthRow {
                name: item.name.as_str().into(),
                level,
                text: text.into(),
            });
        }
        if !ui.get_health().iter().eq(rows.iter().cloned()) {
            ui.set_health(model(rows));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    fn sample(ms: u64) -> Handshake {
        Handshake {
            ms,
            peer: Some(Ipv4Addr::LOCALHOST.into()),
            source: None,
            tunnel: false,
        }
    }

    #[test]
    fn public_probe_distinguishes_a_tunnel_from_a_fast_handshake() {
        for name in ["utun3", "tun0", "Mihomo", "clash0", "tailscale0", "wg1"] {
            assert!(tunnel_name(name));
        }
        for name in ["en0", "eth0", "wlp3s0", "lo"] {
            assert!(!tunnel_name(name));
        }
        let mut check = Check::public();
        check.complete(Ok(sample(0)));
        assert_eq!(check.reading(), latency(0));
        for ms in [0, 21] {
            let via_tun = Handshake {
                tunnel: true,
                ..sample(ms)
            };
            check.complete(Ok(via_tun));
            assert_eq!(check.reading().status, LinkState::Tunnel);
            // The monitor's ordinary network health checks retain their raw timing.
            let mut monitor = Check::default();
            monitor.complete(Ok(via_tun));
            assert_eq!(monitor.reading(), latency(ms));
        }
        check.complete(Ok(sample(47)));
        assert_eq!(check.reading(), latency(47));
    }

    #[test]
    fn vps_median_tracks_three_real_samples_and_resets_on_peer_change_or_pause() {
        let mut window = Median::default();
        let start = Instant::now();
        let mut push =
            |n, v| window.push(v, start + Duration::from_secs(n), Duration::from_secs(5));
        for (n, ms, expected) in [
            (0, 32, 32),
            (5, 36, 34),
            (10, 900, 36),
            (15, 21, 36),
            (20, 305, 305),
        ] {
            assert_eq!(push(n, sample(ms)), latency(expected));
        }
        let other = Handshake {
            peer: Some(Ipv4Addr::new(192, 0, 2, 4).into()),
            ..sample(12)
        };
        assert_eq!(push(25, other), latency(12));
        assert_eq!(push(65, Handshake { ms: 56, ..other }), latency(56));
        let new_link = Handshake {
            source: Some(Ipv4Addr::new(192, 0, 2, 5).into()),
            ..other
        };
        assert_eq!(push(70, new_link), latency(12));
    }

    #[test]
    fn public_timeout_and_disconnect_are_immediate_and_do_not_taint_another_link() {
        let mut a = Check::public();
        let mut b = Check::public();
        for ms in [13, 800, 17] {
            a.complete(Ok(sample(ms)));
            b.complete(Ok(sample(ms + 310)));
        }
        assert_eq!(a.reading(), latency(17));
        assert_eq!(b.reading(), latency(327));
        for (err, state) in [
            (io::ErrorKind::TimedOut, LinkState::Timeout),
            (io::ErrorKind::ConnectionRefused, LinkState::Offline),
        ] {
            a.complete(Err(err.into()));
            assert_eq!(a.reading().status, state);
            a.complete(Ok(sample(42)));
            assert_eq!(a.reading(), latency(42));
            assert_eq!(b.reading(), latency(327));
            a.complete(Ok(sample(15)));
        }
    }

    #[test]
    fn loopback_latency_deadline_and_closed_listener() {
        let l = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).unwrap();
        let a = l.local_addr().unwrap().to_string();
        let observed = connect(&a, Instant::now(), TIMEOUT, true).unwrap();
        assert!(observed.ms < 1500 && !observed.tunnel);
        assert!(observed.peer.unwrap().is_loopback());
        assert!(observed.source.unwrap().is_loopback());
        assert_eq!(
            connect(&a, Instant::now(), Duration::ZERO, true)
                .unwrap_err()
                .kind(),
            io::ErrorKind::TimedOut
        );
        drop(l);
        assert!(connect(&a, Instant::now(), TIMEOUT, true).is_err());
    }
}
