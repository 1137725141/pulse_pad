//! Opt-in health checks. A slow resolver can occupy at most one worker per item.
use crate::i18n::tr;
use crate::{model, App, HealthRow, LinkReading, LinkState, LinkTiming};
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
    #[serde(flatten)]
    extensions: toml::Table,
}
fn interval() -> u64 {
    20
}
const TIMEOUT: Duration = Duration::from_millis(1500);

// Only TCP connections and actual first-byte events have a duration.
// A connected tunnel with no reply must never expose its local handshake.
#[derive(Debug, Copy, Clone)]
pub(crate) struct Sample {
    pub peer: Option<IpAddr>,
    source: Option<IpAddr>,
    pub timing: LinkTiming,
    pub(crate) ms: Option<u64>,
}

impl Sample {
    pub fn tcp(ms: u64, peer: Option<IpAddr>) -> Self {
        Self {
            peer,
            source: None,
            timing: LinkTiming::Tcp,
            ms: Some(ms),
        }
    }

    fn reading(self) -> LinkReading {
        let mut reading = self.ms.map_or_else(
            || LinkReading {
                status: LinkState::NoResponse,
                ..Default::default()
            },
            latency,
        );
        reading.timing = self.timing;
        reading
    }
}

fn interface_timing(name: &str) -> LinkTiming {
    let lower = name.to_ascii_lowercase();
    if lower.starts_with("mihomo") || lower.starts_with("clash") {
        return LinkTiming::Proxy;
    }
    if ["utun", "tun", "tap", "wg", "tailscale"]
        .iter()
        .any(|prefix| lower.starts_with(prefix))
    {
        return LinkTiming::Tunnel;
    }
    // A Linux TUN device can have an arbitrary name.
    #[cfg(target_os = "linux")]
    if std::path::Path::new("/sys/class/net")
        .join(name)
        .join("tun_flags")
        .is_file()
    {
        return LinkTiming::Tunnel;
    }
    LinkTiming::Tcp
}

fn source_timing(source: IpAddr) -> LinkTiming {
    let mut timing = LinkTiming::Tcp;
    if !source.is_loopback() {
        crate::collectors::summary::for_each_address(|name, addr| {
            if source == addr.to_canonical() && timing != LinkTiming::Proxy {
                let candidate = interface_timing(name);
                if candidate != LinkTiming::Tcp {
                    timing = candidate;
                }
            }
        });
    }
    timing
}

// A TUN stack can finish connect() locally. Wait on the very same socket
// for the configured service to speak first. Never send or inspect payload.
// EOF and errors also wake poll, so require actual queued bytes.
#[cfg(windows)]
fn first_byte(stream: &TcpStream, dial: Instant, deadline: Instant) -> Option<u64> {
    use std::os::windows::io::AsRawSocket;
    use windows_sys::Win32::Networking::WinSock::*;
    let mut fd = WSAPOLLFD {
        fd: stream.as_raw_socket() as _,
        events: POLLIN,
        revents: 0,
    };
    let timeout = deadline
        .checked_duration_since(Instant::now())?
        .as_nanos()
        .div_ceil(1_000_000) as i32;
    let mut queued = 0;
    if unsafe { WSAPoll(&mut fd, 1, timeout) } <= 0
        || unsafe { ioctlsocket(fd.fd, FIONREAD, &mut queued) } != 0
        || queued == 0
    {
        return None;
    }
    let now = Instant::now();
    (now <= deadline).then(|| now.duration_since(dial).as_millis() as u64)
}
#[cfg(unix)]
use std::os::fd::AsRawFd;
#[cfg(unix)]
fn first_byte(stream: &TcpStream, dial: Instant, deadline: Instant) -> Option<u64> {
    let mut fd = libc::pollfd {
        fd: stream.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    loop {
        let left = deadline.checked_duration_since(Instant::now())?;
        let timeout = left.as_nanos().div_ceil(1_000_000) as i32;
        // One valid pollfd, owned by the caller throughout the wait.
        let result = unsafe { libc::poll(&mut fd, 1, timeout) };
        if result < 0 && io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
            continue;
        }
        let arrived = Instant::now();
        if result <= 0 || arrived > deadline {
            return None;
        }
        // FIONREAD writes a single int. The byte itself stays in the kernel.
        let mut count: libc::c_int = 0;
        if unsafe { libc::ioctl(fd.fd, libc::FIONREAD, &mut count) } != 0 || count <= 0 {
            return None;
        }
        return Some(arrived.duration_since(dial).as_millis() as u64);
    }
}

// DNS and waiting share the budget. Start timing only the selected endpoint.
fn connect(
    address: &str,
    start: Instant,
    budget: Duration,
    classify: impl FnOnce(IpAddr, IpAddr) -> LinkTiming,
) -> io::Result<Sample> {
    let deadline = start + budget.min(TIMEOUT);
    let mut last = io::ErrorKind::NotFound;
    for endpoint in address.to_socket_addrs()?.take(4) {
        let dial = Instant::now();
        let Some(remaining) = deadline
            .checked_duration_since(dial)
            .filter(|d| !d.is_zero())
        else {
            return Err(io::ErrorKind::TimedOut.into());
        };
        match TcpStream::connect_timeout(&endpoint, remaining) {
            Ok(stream) => {
                let elapsed = dial.elapsed();
                let peer = endpoint.ip().to_canonical();
                let source = stream.local_addr()?.ip().to_canonical();
                let timing = classify(source, peer);
                let ms = match timing {
                    LinkTiming::Tcp => Some(elapsed.as_millis() as u64),
                    _ => first_byte(&stream, dial, deadline),
                };
                return Ok(Sample {
                    ms,
                    peer: Some(peer),
                    source: Some(source),
                    timing,
                });
            }
            Err(e) => last = e.kind(),
        }
    }
    Err(last.into())
}

pub(crate) fn service(address: &str, private: impl FnOnce(IpAddr) -> bool) -> io::Result<Sample> {
    connect(address, Instant::now(), TIMEOUT, |source, peer| {
        // A standalone card may deliberately time an internal service over a VPN.
        if private(peer) {
            LinkTiming::Tcp
        } else {
            source_timing(source)
        }
    })
}

// Never mix service response times with TCP handshakes, even if both
// connections use the same pair of addresses.
#[derive(Default)]
pub(crate) struct Median {
    samples: [u64; 3],
    len: usize,
    endpoints: (Option<IpAddr>, Option<IpAddr>, LinkTiming),
    last: Option<Instant>,
}
impl Median {
    pub fn push(&mut self, sample: Sample, now: Instant, interval: Duration) -> LinkReading {
        let Some(ms) = sample.ms else {
            *self = Self::default();
            return sample.reading();
        };
        let endpoints = (sample.source, sample.peer, sample.timing);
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
        self.samples[0] = ms;
        self.len = (self.len + 1).min(self.samples.len());
        let mut sorted = self.samples;
        sorted[..self.len].sort_unstable();
        let median = if self.len == 2 {
            sorted[0].midpoint(sorted[1])
        } else {
            sorted[self.len / 2]
        };
        LinkReading {
            timing: sample.timing,
            ..latency(median)
        }
    }
}

#[derive(Default)]
pub(crate) struct Check {
    last: Option<Instant>,
    receiver: Option<mpsc::Receiver<io::Result<Sample>>>,
    result: LinkReading,
    completed: Option<Option<Sample>>,
    expired: bool,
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

    fn complete(&mut self, result: io::Result<Sample>) {
        self.completed = Some(result.as_ref().ok().copied());
        self.result = match result {
            Ok(sample) => match &mut self.median {
                Some(history) => {
                    history.push(sample, crate::collectors::summary::now(), self.interval)
                }
                None => sample.reading(),
            },
            Err(e) => {
                if let Some(history) = &mut self.median {
                    *history = Median::default();
                }
                let status = match e.kind() {
                    io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => LinkState::Timeout,
                    _ => LinkState::Offline,
                };
                LinkReading {
                    status,
                    ..Default::default()
                }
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
                if !self.expired && self.last.is_some_and(|t| t.elapsed() >= TIMEOUT) {
                    self.expired = true;
                    self.complete(Err(io::ErrorKind::TimedOut.into()));
                }
                return;
            }
        };
        self.receiver = None;
        if !self.expired {
            self.complete(result);
        }
    }

    // Consume a single raw measurement, even if other workers wake the UI.
    pub(crate) fn measurement(&mut self) -> Option<Option<Sample>> {
        self.collect();
        self.completed.take()
    }

    /// A result started in the overview must not turn into a new sample
    /// after a pause. Keep the worker slot until the resolver actually exits.
    pub(crate) fn pause(&mut self) {
        self.expired = true;
        self.completed = None;
        self.collect();
    }

    pub(crate) fn refresh(&mut self) {
        if self.receiver.is_none() {
            self.last = None;
        }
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
        self.expired = false;
        self.last = Some(at);
        self.interval = interval;
        let inspect_path = self.median.is_some();
        let worker = std::thread::Builder::new()
            .name("pulse-health".into())
            .spawn(move || {
                let result = connect(&address, at, TIMEOUT, |source, _| {
                    if inspect_path {
                        source_timing(source)
                    } else {
                        LinkTiming::Tcp
                    }
                });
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
        timing: LinkTiming::Tcp,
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
                LinkState::Timeout => (2, tr("link.timeout").into()),
                LinkState::Connected | LinkState::Slow => (
                    i32::from(reading.status == LinkState::Slow),
                    format!("{} ms", reading.ms),
                ),
                _ => (2, tr("link.offline").into()),
            };
            rows.push(HealthRow {
                name: if ui.get_masked() {
                    format!("TCP {:02}", rows.len() + 1).into()
                } else {
                    item.name.as_str().into()
                },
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
    use std::{
        io::{Read, Write},
        net::{Ipv4Addr, TcpListener},
    };

    fn sample(ms: u64) -> Sample {
        Sample::tcp(ms, Some(Ipv4Addr::LOCALHOST.into()))
    }

    #[test]
    fn public_probe_distinguishes_a_tunnel_from_a_fast_handshake() {
        for name in ["Mihomo", "clash0", "CLASH"] {
            assert_eq!(interface_timing(name), LinkTiming::Proxy);
        }
        for name in ["utun3", "tun0", "tailscale0", "wg1"] {
            assert_eq!(interface_timing(name), LinkTiming::Tunnel);
        }
        for name in ["en0", "eth0", "wlp3s0", "lo"] {
            assert_eq!(interface_timing(name), LinkTiming::Tcp);
        }
        let mut check = Check::public();
        check.complete(Ok(sample(0)));
        assert_eq!(check.reading(), latency(0));
        for timing in [LinkTiming::Proxy, LinkTiming::Tunnel] {
            check.complete(Ok(Sample {
                timing,
                ms: None,
                ..sample(0)
            }));
            assert_eq!(check.reading().status, LinkState::NoResponse);
            assert_eq!(check.reading().timing, timing);
        }
        check.complete(Ok(sample(47)));
        assert_eq!(check.reading(), latency(47));
    }

    #[test]
    fn proxy_timing_includes_delayed_response_without_sending_or_reconnecting() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let worker = std::thread::spawn(move || {
            let (mut client, _) = listener.accept().unwrap();
            client
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            std::thread::sleep(Duration::from_millis(50));
            client.write_all(&[1]).unwrap();
            // Closing a socket with unread data can yield a reset on Unix.
            match client.read(&mut [0]) {
                Ok(0) => {}
                Err(err) if err.kind() == io::ErrorKind::ConnectionReset => {}
                result => panic!("unexpected client data or stalled connection: {result:?}"),
            }
            listener.set_nonblocking(true).unwrap();
            assert_eq!(
                listener.accept().unwrap_err().kind(),
                io::ErrorKind::WouldBlock
            );
        });
        let result = connect(&address, Instant::now(), TIMEOUT, |_, _| LinkTiming::Proxy);
        worker.join().unwrap();
        let mut check = Check::public();
        check.complete(result);
        let row = check.reading();
        assert_eq!(row.timing, LinkTiming::Proxy);
        assert!((50..=1500).contains(&row.ms), "{row:?}");
    }

    #[test]
    fn first_byte_requires_data_and_keeps_the_original_deadline() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let pair = || {
            let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
            let peer = listener.accept().unwrap().0;
            (client, peer)
        };
        let (mut client, mut peer) = pair();
        let start = Instant::now();
        assert_eq!(
            first_byte(&client, start, start + Duration::from_millis(30)),
            None
        );
        assert!(start.elapsed() < Duration::from_secs(1));
        peer.write_all(&[7]).unwrap();
        drop(peer);
        assert_eq!(first_byte(&client, start, start), None);
        assert!(first_byte(&client, start, Instant::now() + TIMEOUT).is_some());
        let mut byte = [0];
        client.read_exact(&mut byte).unwrap();
        assert_eq!(byte, [7], "the measurement must not consume the byte");
        let (client, peer) = pair();
        drop(peer);
        assert_eq!(first_byte(&client, start, Instant::now() + TIMEOUT), None);
    }

    #[test]
    fn response_window_resets_when_timing_changes_or_no_data_arrives() {
        let mut check = Check::public();
        let mut push = |timing, ms| {
            check.complete(Ok(Sample {
                timing,
                ms,
                ..sample(0)
            }));
            check.reading()
        };
        assert_eq!(push(LinkTiming::Tcp, Some(2)), latency(2));
        for (ms, expected) in [(62, 62), (410, 236), (70, 70)] {
            let response = push(LinkTiming::Proxy, Some(ms));
            assert_eq!(response.timing, LinkTiming::Proxy);
            assert_eq!(response.ms, expected);
        }
        assert_eq!(push(LinkTiming::Proxy, None).status, LinkState::NoResponse);
        assert_eq!(push(LinkTiming::Proxy, Some(389)).status, LinkState::Slow);
        assert_eq!(push(LinkTiming::Tunnel, Some(101)).ms, 101);
        assert_eq!(push(LinkTiming::Tcp, Some(9)), latency(9));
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
        let other = Sample {
            peer: Some(Ipv4Addr::new(192, 0, 2, 4).into()),
            ..sample(12)
        };
        assert_eq!(push(25, other), latency(12));
        assert_eq!(
            push(
                65,
                Sample {
                    ms: Some(56),
                    ..other
                }
            ),
            latency(56)
        );
        let new_link = Sample {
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
    fn a_paused_public_comparison_keeps_the_slot_and_discards_late_data() {
        let mut check = Check::public();
        check.complete(Ok(sample(9)));
        let (tx, rx) = mpsc::channel();
        check.receiver = Some(rx);
        check.pause();
        assert!(check.receiver.is_some());
        assert!(check.measurement().is_none());
        tx.send(Ok(sample(120))).unwrap();
        assert!(check.measurement().is_none());
        assert!(check.receiver.is_none());
        assert_eq!(check.reading(), latency(9));
    }

    #[test]
    fn one_timeout_is_consumed_once_even_if_a_late_reply_arrives() {
        let mut check = Check::public();
        let (tx, rx) = mpsc::channel();
        check.receiver = Some(rx);
        check.last = Some(Instant::now() - TIMEOUT);
        assert!(matches!(check.measurement(), Some(None)));
        assert!(check.measurement().is_none());
        tx.send(Ok(Sample::tcp(10, None))).unwrap();
        assert!(check.measurement().is_none());
        assert_eq!(check.reading().status, LinkState::Timeout);
        check.complete(Ok(Sample::tcp(30, None)));
        assert_eq!(check.measurement().flatten().unwrap().ms, Some(30));
        assert!(check.measurement().is_none());
    }

    #[test]
    fn loopback_latency_deadline_and_closed_listener() {
        let l = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).unwrap();
        let a = l.local_addr().unwrap().to_string();
        let observed = connect(&a, Instant::now(), TIMEOUT, |s, _| source_timing(s)).unwrap();
        assert!(observed.ms.unwrap() < 1500);
        assert_eq!(observed.timing, LinkTiming::Tcp);
        assert!(observed.peer.unwrap().is_loopback());
        assert!(observed.source.unwrap().is_loopback());
        assert_eq!(
            connect(&a, Instant::now(), Duration::ZERO, |s, _| source_timing(s))
                .unwrap_err()
                .kind(),
            io::ErrorKind::TimedOut
        );
        drop(l);
        assert!(connect(&a, Instant::now(), TIMEOUT, |s, _| source_timing(s)).is_err());
    }
}
