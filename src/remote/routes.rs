//! A poll shares one optional, read-only Tailscale LocalAPI snapshot.
//! No command execution, daemon credentials, extra peer traffic or DNS lookups.
use serde::Deserialize;
use std::os::fd::{AsRawFd, FromRawFd};
use std::{
    collections::HashMap,
    io::{self, Read, Write},
    net::IpAddr,
    os::unix::net::UnixStream,
    sync::OnceLock,
    time::{Duration, Instant},
};

#[cfg(target_os = "linux")]
const SOCKET: &str = "/var/run/tailscale/tailscaled.sock";
#[cfg(target_os = "macos")]
const SOCKET: &str = "/var/run/tailscaled.socket";
const BUDGET: Duration = Duration::from_millis(200);
const MAX_BYTES: usize = 512 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Route {
    Direct,
    PeerRelay,
    Relay(String),
}
impl Route {
    pub fn code(&self) -> &str {
        match self {
            Self::Direct => "direct",
            Self::PeerRelay => "peer",
            Self::Relay(code) => code,
        }
    }
}

#[derive(Deserialize)]
struct Status<'a> {
    #[serde(rename = "BackendState")]
    state: &'a str,
    #[serde(rename = "Peer", borrow)]
    peers: HashMap<&'a str, Peer<'a>>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
struct Peer<'a> {
    #[serde(rename = "TailscaleIPs")]
    ips: Option<Vec<IpAddr>>,
    online: bool,
    active: bool,
    cur_addr: Option<&'a str>,
    peer_relay: Option<&'a str>,
    relay: Option<&'a str>,
}
impl Peer<'_> {
    fn route(&self) -> Option<Route> {
        if !self.online || !self.active {
            return None;
        }
        // Relay is also the preferred region of a directly connected peer.
        if self.cur_addr.is_some_and(|s| !s.is_empty()) {
            return Some(Route::Direct);
        }
        if self.peer_relay.is_some_and(|s| !s.is_empty()) {
            return Some(Route::PeerRelay);
        }
        let region = self.relay.filter(|s| !s.is_empty())?;
        // Never forward arbitrary daemon strings or peer addresses to the UI.
        let code = if region.len() <= 5 && region.bytes().all(|b| b.is_ascii_alphanumeric()) {
            region.to_ascii_uppercase()
        } else {
            "relay".into()
        };
        Some(Route::Relay(code))
    }
}

type Paths = HashMap<IpAddr, Route>;

// Keep one deadline for the entire exchange. In particular, Darwin can reject
// setsockopt(SO_RCVTIMEO) after the daemon has written its response and closed.
// poll also wakes on HUP, so always drain queued data before interpreting EOF.
fn ready(stream: &UnixStream, events: libc::c_short, start: Instant) -> Option<()> {
    let mut fd = libc::pollfd {
        fd: stream.as_raw_fd(),
        events,
        revents: 0,
    };
    loop {
        let remaining = BUDGET.checked_sub(start.elapsed())?;
        let ms = remaining.as_millis().max(1) as i32;
        // fd is one live pollfd and the stream outlives this call.
        match unsafe { libc::poll(&mut fd, 1, ms) } {
            n if n > 0 => return Some(()),
            -1 if io::Error::last_os_error().kind() == io::ErrorKind::Interrupted => continue,
            _ => return None,
        }
    }
}

// UnixStream::connect has no deadline when the daemon's accept queue is full.
// A busy local daemon should only cost us the optional route caption.
fn open_status_socket(path: &str, start: Instant) -> Option<UnixStream> {
    // sockaddr_un only contains integer fields. Leave the pathname NUL terminated.
    let mut addr: libc::sockaddr_un = unsafe { std::mem::zeroed() };
    if path.is_empty() || path.len() >= addr.sun_path.len() || path.contains('\0') {
        return None;
    }
    addr.sun_family = libc::AF_UNIX as _;
    for (c, byte) in addr.sun_path.iter_mut().zip(path.bytes()) {
        *c = byte as _;
    }
    let len = std::mem::offset_of!(libc::sockaddr_un, sun_path) + path.len() + 1;
    #[cfg(target_os = "macos")]
    {
        addr.sun_len = len as u8;
    }
    #[cfg(target_os = "linux")]
    let kind = libc::SOCK_STREAM | libc::SOCK_CLOEXEC;
    #[cfg(target_os = "macos")]
    let kind = libc::SOCK_STREAM;
    let fd = unsafe { libc::socket(libc::AF_UNIX, kind, 0) };
    if fd < 0 {
        return None;
    }
    // Take sole ownership before any fallible step, including connect.
    let stream = unsafe { UnixStream::from_raw_fd(fd) };
    #[cfg(target_os = "macos")]
    if unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) } < 0 {
        return None;
    }
    stream.set_nonblocking(true).ok()?;
    if unsafe { libc::connect(fd, std::ptr::addr_of!(addr).cast(), len as _) } != 0 {
        if io::Error::last_os_error().raw_os_error() != Some(libc::EINPROGRESS) {
            return None;
        }
        ready(&stream, libc::POLLOUT, start)?;
        if stream.take_error().ok()?.is_some() {
            return None;
        }
    }
    Some(stream)
}

fn parse(bytes: &[u8]) -> Option<Paths> {
    let mut headers = [httparse::EMPTY_HEADER; 32];
    let mut response = httparse::Response::new(&mut headers);
    let httparse::Status::Complete(body) = response.parse(bytes).ok()? else {
        return None;
    };
    if response.code != Some(200) {
        return None;
    }
    for header in response.headers.iter() {
        if header.name.eq_ignore_ascii_case("content-length")
            && std::str::from_utf8(header.value)
                .ok()?
                .parse::<usize>()
                .ok()?
                != bytes.len() - body
        {
            return None;
        }
    }
    let status: Status<'_> = serde_json::from_slice(&bytes[body..]).ok()?;
    if status.state != "Running" {
        return None;
    }
    let mut paths = Paths::new();
    for peer in status.peers.into_values() {
        if let Some(route) = peer.route() {
            for ip in peer.ips.unwrap_or_default() {
                paths.insert(ip.to_canonical(), route.clone());
            }
        }
    }
    Some(paths)
}

fn read_status(socket: &str) -> Option<Paths> {
    let start = Instant::now();
    let mut stream = open_status_socket(socket, start)?;
    // HTTP/1.0 requests an EOF-delimited response even for large tailnets.
    stream
        .write_all(
            b"GET /localapi/v0/status HTTP/1.0\r\n\
        Host: local-tailscaled.sock\r\nConnection: close\r\n\r\n",
        )
        .ok()?;
    read_response(stream, start)
}

fn read_response(mut stream: UnixStream, start: Instant) -> Option<Paths> {
    let mut data = Vec::new();
    let mut buf = [0u8; 8192];
    while start.elapsed() < BUDGET {
        match stream.read(&mut buf) {
            Ok(0) => return parse(&data),
            Ok(n) if data.len() + n <= MAX_BYTES => data.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => ready(&stream, libc::POLLIN, start)?,
            _ => return None,
        }
    }
    None
}

#[derive(Default)]
pub(super) struct Batch(OnceLock<Paths>);
impl Batch {
    pub fn lookup(&self, peer: IpAddr) -> Option<Route> {
        self.lookup_from(peer, SOCKET)
    }

    fn lookup_from(&self, peer: IpAddr, socket: &str) -> Option<Route> {
        let ip = peer.to_canonical();
        let candidate = match ip {
            IpAddr::V4(v) => matches!(v.octets(), [100, 64..=127, _, _]),
            IpAddr::V6(v) => v.segments()[..3] == [0xfd7a, 0x115c, 0xa1e0],
        };
        if !candidate {
            return None;
        }
        self.0
            .get_or_init(|| read_status(socket).unwrap_or_default())
            .get(&ip)
            .cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        net::{Ipv4Addr, Ipv6Addr},
        os::unix::net::UnixListener,
    };

    fn peer(n: u8) -> IpAddr {
        Ipv4Addr::new(100, 64, 0, n).into()
    }
    fn v6() -> IpAddr {
        Ipv6Addr::new(0xfd7a, 0x115c, 0xa1e0, 0, 0, 0, 0, 1).into()
    }

    fn snapshot() -> Vec<u8> {
        let mut peers = serde_json::Map::new();
        for (id, direct, relay, region, active, online) in [
            (1, "fixture", "", "sin", true, true),
            (2, "", "", "sin", true, true),
            (3, "", "fixture", "hz", true, true),
            (4, "", "", "sin", false, true),
            (5, "", "", "sin", true, false),
            (6, "", "", "", true, true),
            (7, "", "", "hz", true, true),
            (8, "", "", "bad code", true, true),
        ] {
            let mut ips = vec![peer(id)];
            if id == 1 {
                ips.push(v6());
            }
            peers.insert(
                id.to_string(),
                serde_json::json!({
                    "TailscaleIPs": ips, "CurAddr": direct,
                    "PeerRelay": relay, "Relay": region, "Active":active, "Online":online
                }),
            );
        }
        let data = serde_json::json!({"BackendState":"Running","Peer":peers});
        format!("HTTP/1.0 200 OK\r\nConnection: close\r\n\r\n{data}").into_bytes()
    }

    #[test]
    fn only_active_online_peers_report_a_path_and_direct_precedes_a_home_relay() {
        let paths = parse(&snapshot()).unwrap();
        assert_eq!(paths[&peer(1)], Route::Direct);
        assert_eq!(paths[&peer(2)].code(), "SIN");
        assert_eq!(paths[&peer(3)], Route::PeerRelay);
        for id in 4..=6 {
            assert!(!paths.contains_key(&peer(id)));
        }
        assert_eq!(paths[&peer(7)].code(), "HZ");
        assert_eq!(paths[&peer(8)].code(), "relay");
    }

    #[test]
    fn missing_denied_or_incomplete_local_status_never_claims_a_route() {
        let dir = tempfile::tempdir().unwrap();
        assert!(read_status(dir.path().join("missing").to_str().unwrap()).is_none());
        let data = snapshot();
        assert!(parse(&data[..data.len() - 1]).is_none());
        for broken in [
            ("200 OK", "403 Forbidden"),
            ("Running", "Stopped"),
            ("Connection: close", "Content-Length: 99999"),
        ] {
            let text = std::str::from_utf8(&data)
                .unwrap()
                .replace(broken.0, broken.1);
            assert!(parse(text.as_bytes()).is_none());
        }
    }

    #[test]
    fn already_closed_daemon_still_delivers_the_complete_buffered_response() {
        let (client, mut server) = UnixStream::pair().unwrap();
        client.set_nonblocking(true).unwrap();
        server.write_all(&snapshot()).unwrap();
        drop(server);
        let paths = read_response(client, Instant::now()).unwrap();
        assert_eq!(paths[&peer(1)], Route::Direct);
        assert_eq!(paths[&peer(2)].code(), "SIN");
    }

    #[test]
    fn stalled_status_socket_has_a_short_deadline() {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("stalled");
        let _listener = UnixListener::bind(&socket).unwrap();
        let start = Instant::now();
        assert!(read_status(socket.to_str().unwrap()).is_none());
        assert!(start.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn one_local_status_request_can_serve_multiple_vps_without_exposing_credentials() {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("status");
        let listener = UnixListener::bind(&socket).unwrap();
        let worker = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 256];
            let mut used = 0;
            while !request[..used].ends_with(b"\r\n\r\n") {
                let n = stream.read(&mut request[used..]).unwrap();
                assert!(n > 0);
                used += n;
            }
            assert_eq!(&request[..used], b"GET /localapi/v0/status HTTP/1.0\r\nHost: local-tailscaled.sock\r\nConnection: close\r\n\r\n");
            stream.write_all(&snapshot()).unwrap();
        });
        let batch = Batch::default();
        let lookup = |ip| batch.lookup_from(ip, socket.to_str().unwrap());
        // Ordinary agent addresses must not touch the daemon.
        assert!(lookup(Ipv4Addr::LOCALHOST.into()).is_none());
        assert!(batch.0.get().is_none());
        assert_eq!(lookup(peer(1)), Some(Route::Direct));
        worker.join().unwrap();
        assert_eq!(lookup(peer(2)).unwrap().code(), "SIN");
        assert_eq!(lookup(v6()), Some(Route::Direct));
        assert!(lookup(peer(9)).is_none());
        assert!(Batch::default()
            .lookup_from(peer(1), socket.to_str().unwrap())
            .is_none());
    }
}
