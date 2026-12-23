//! One bounded HTTP request per connection. Never initialize the desktop here.
use crate::collectors::{
    native::Processes,
    storage,
    summary::{now, Sampler, Summary},
};
use sha2::{Digest, Sha256};
use std::{
    io::{self, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    path::Path,
    sync::mpsc,
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;

pub type Rows = Vec<(String, f64)>;
// Check the opened file, not a path that can change between stat and read.
fn open_credential(path: &Path) -> io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = options.open(path)?;
    let metadata = file.metadata()?;
    #[cfg(unix)]
    let private = {
        use std::os::unix::fs::MetadataExt;
        metadata.uid() == unsafe { libc::geteuid() } && metadata.mode() & 0o077 == 0
    };
    #[cfg(windows)]
    let private = crate::platform::private_credential(&file, &metadata)?;
    if !metadata.is_file() || !private {
        return Err(crate::config::invalid("expected a private credential file"));
    }
    Ok(file)
}

pub fn credential(path: Option<&Path>, inline: Option<&str>) -> io::Result<String> {
    let mut input = String::new();
    if let Some(path) = path {
        open_credential(path)?
            .take(1025)
            .read_to_string(&mut input)?;
    } else if let Some(value) = inline {
        input.push_str(value);
    }
    let key = input.trim();
    if input.len() > 1024 || key.is_empty() || !key.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(crate::config::invalid(
            "missing or invalid agent credential",
        ));
    }
    Ok(key.to_owned())
}

// A system service without a login environment may have no HOME. Existing
// PulsePad units still specify an absolute credential path. Only use our own
// installation layout, never treat an arbitrary secrets directory as storage.
fn installed_data_dir(key: &Path) -> Option<&Path> {
    if key.is_absolute() && key.ends_with(".config/pulse_pad/agent.token") {
        key.parent()
    } else {
        None
    }
}

pub fn run() -> io::Result<()> {
    let mut args = std::env::args_os().skip(2).peekable();
    // An updater can check the verified candidate before replacing a running
    // agent, even if the desktop and the released agent share a version string.
    // This command does not read credentials, sample the host or open a socket.
    if args.len() == 1 && args.peek().is_some_and(|arg| arg == "--capabilities") {
        println!("uptime traffic daily");
        return Ok(());
    }
    let mut listen = SocketAddr::from(([127, 0, 0, 1], 19190));
    let mut file = None;
    while let Some(arg) = args.next() {
        match (arg.to_str(), args.next()) {
            (Some("--listen"), Some(v)) => {
                listen = v
                    .to_string_lossy()
                    .parse()
                    .map_err(|_| crate::config::invalid("expected a socket address"))?
            }
            (Some("--token-file"), Some(v)) => file = Some(std::path::PathBuf::from(v)),
            _ => {
                return Err(crate::config::invalid(
                    "--agent [--listen IP:PORT] [--token-file PATH]",
                ))
            }
        }
    }
    let key = credential(
        file.as_deref(),
        std::env::var("PULSE_PAD_AGENT_TOKEN").ok().as_deref(),
    )?;
    let listener = TcpListener::bind(listen)?;
    // Wake the blocking poll on service stop or Ctrl+C. Only the event loop
    // touches the ledger, so termination cannot race an in-flight checkpoint.
    #[cfg(unix)]
    let signals = crate::platform::block_termination(&[libc::SIGTERM, libc::SIGINT])?;
    #[cfg(unix)]
    let (stop, mut wake) = std::os::unix::net::UnixStream::pair()?;
    #[cfg(unix)]
    crate::platform::watch_termination(signals, move || {
        let _ = wake.write_all(&[1]);
        false
    })?;
    let mut service = Service::new(&key);
    drop(key);
    #[cfg(unix)]
    use std::os::fd::AsRawFd;
    let dir = crate::config::directory().ok().or_else(|| {
        if std::env::var_os("PULSE_PAD_CONFIG_DIR").is_some() {
            return None;
        }
        file.as_deref()
            .and_then(installed_data_dir)
            .map(Path::to_path_buf)
    });
    service
        .sampler
        .track(dir.map(|p| p.join("agent-traffic.json")));
    #[cfg(unix)]
    let mut events = [listener.as_raw_fd(), stop.as_raw_fd()].map(|fd| libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    });
    let period = Duration::from_secs(30);
    let mut tick = now();
    loop {
        let t = now();
        if t >= tick {
            if service
                .latest
                .as_ref()
                .is_none_or(|(last, _)| t.saturating_duration_since(*last) >= period)
            {
                service.sampler.idle_traffic(t);
            }
            tick = t + period;
        }
        // Both streams own the descriptors for the entire poll. Idle ticks
        // keep the ledger current even when every desktop is disconnected.
        let ms = tick.saturating_duration_since(t).as_millis().max(1) as i32;
        #[cfg(unix)]
        match unsafe { libc::poll(events.as_mut_ptr(), events.len() as _, ms) } {
            0 => continue,
            -1 => {
                let err = io::Error::last_os_error();
                if err.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(err);
            }
            _ => {}
        }
        #[cfg(unix)]
        if events[1].revents != 0 {
            service.sampler.idle_traffic(now());
            return Ok(());
        }
        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawSocket;
            use windows_sys::Win32::Networking::WinSock::*;
            let mut socket = WSAPOLLFD {
                fd: listener.as_raw_socket() as _,
                events: POLLIN,
                revents: 0,
            };
            match unsafe { WSAPoll(&mut socket, 1, ms) } {
                0 => continue,
                -1 => return Err(io::Error::from_raw_os_error(unsafe { WSAGetLastError() })),
                _ => {}
            }
        }
        match listener.accept() {
            Ok((stream, _)) => {
                let _ = service.handle(stream);
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
}

pub(crate) struct Service {
    digest: [u8; 32],
    sampler: Sampler,
    latest: Option<(Instant, Summary)>,
    scan: Option<mpsc::Receiver<Option<Rows>>>,
    disk: Option<(Instant, Rows)>,
}

impl Service {
    pub(crate) fn new(key: &str) -> Self {
        Self {
            digest: Sha256::digest(key.as_bytes()).into(),
            sampler: Sampler::default(),
            latest: None,
            scan: None,
            disk: None,
        }
    }

    fn route(&self, bytes: &[u8]) -> Result<String, u16> {
        let mut headers = [httparse::EMPTY_HEADER; 32];
        let mut req = httparse::Request::new(&mut headers);
        if !matches!(req.parse(bytes), Ok(httparse::Status::Complete(_))) || req.version != Some(1)
        {
            return Err(400);
        }
        let mut credentials = req
            .headers
            .iter()
            .filter(|h| h.name.eq_ignore_ascii_case("authorization"));
        let value = credentials
            .next()
            .and_then(|h| h.value.strip_prefix(b"Bearer "))
            .ok_or(401u16)?;
        let supplied: [u8; 32] = Sha256::digest(value).into();
        if credentials.next().is_some() || !bool::from(self.digest.ct_eq(&supplied)) {
            return Err(401);
        }
        if req.method != Some("GET") {
            return Err(405);
        }
        Ok(req.path.ok_or(400u16)?.to_owned())
    }

    fn summary(&mut self) -> &Summary {
        let mut t = now();
        if self
            .latest
            .as_ref()
            .is_none_or(|(last, _)| t.duration_since(*last) >= Duration::from_millis(750))
        {
            // Only sample on demand. Warm the CPU/link baseline on cold starts
            // or long disconnections, never run a background process scanner.
            if self
                .latest
                .as_ref()
                .is_none_or(|(last, _)| t.duration_since(*last) > Duration::from_secs(60))
            {
                self.sampler.reset();
                self.sampler.read(t, 60, true, false);
                std::thread::sleep(Duration::from_millis(200));
                t = now();
            }
            let mut sample = self.sampler.read(t, 60, true, true);
            if let Some(ledger) = self
                .sampler
                .traffic
                .as_ref()
                .filter(|_| sample.traffic.is_some())
            {
                sample.daily = ledger.daily(31);
                // Keep a complete week of dated rows even on a new machine.
                while sample.daily.len() > 7
                    && sample.daily.last().is_some_and(|d| d.bytes.is_none())
                {
                    sample.daily.pop();
                }
            }
            self.latest = Some((t, sample));
        }
        &self.latest.as_ref().unwrap().1
    }

    fn directories(&mut self, refresh: bool) -> Result<Rows, u16> {
        if let Some(rx) = &self.scan {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return Err(202),
                Ok(Some(rows)) => self.disk = Some((now(), rows)),
                _ => {
                    self.scan = None;
                    return Err(503);
                }
            }
            self.scan = None;
        }
        if let Some((at, rows)) = &self.disk {
            if !refresh && now().duration_since(*at) < Duration::from_secs(300) {
                return Ok(rows.clone());
            }
        }
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("agent-storage".into())
            .spawn(move || {
                let rows = storage::largest(&storage::root(), || false)
                    .map(|r| r.into_iter().map(|(n, v)| (n, v as f64)).collect());
                let _ = tx.send(rows);
            })
            .map_err(|_| 503u16)?;
        self.scan = Some(rx);
        Err(202)
    }

    fn get(&mut self, path: &str) -> Result<Vec<u8>, u16> {
        if path == "/v1/summary" {
            return serde_json::to_vec(self.summary()).map_err(|_| 503);
        }
        let rows = match path {
            "/v1/top/storage" | "/v1/top/storage?refresh=true" => {
                self.directories(path.ends_with("true"))?
            }
            _ => {
                let (kind, grouped) = path.split_once("?grouped=").unwrap_or((path, "true"));
                let grouped = grouped.parse::<bool>().map_err(|_| 400u16)?;
                let cpu = match kind {
                    "/v1/top/cpu" => true,
                    "/v1/top/memory" => false,
                    _ => return Err(404),
                };
                let mut processes = Processes::default();
                if cpu {
                    processes.sample(true, grouped, || false).ok_or(503u16)?;
                    std::thread::sleep(Duration::from_millis(400));
                }
                let rows = processes.sample(cpu, grouped, || false).ok_or(503u16)?;
                if cpu && !grouped {
                    processes.individual
                } else {
                    rows
                }
            }
        };
        serde_json::to_vec(&rows).map_err(|_| 503)
    }

    pub(crate) fn handle(&mut self, mut stream: TcpStream) -> io::Result<()> {
        let until = Instant::now() + Duration::from_secs(2);
        let mut bytes = [0; 8192];
        let mut len = 0;
        let result = loop {
            if len == bytes.len() {
                break Err(431);
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break Err(408);
            }
            stream.set_read_timeout(Some(left))?;
            let n = stream.read(&mut bytes[len..])?;
            if n == 0 {
                return Ok(());
            }
            len += n;
            if bytes[len.saturating_sub(n + 3)..len]
                .windows(4)
                .any(|v| v == b"\r\n\r\n")
            {
                break self.route(&bytes[..len]).and_then(|path| self.get(&path));
            }
        };
        let (status, body) = match result {
            Ok(v) => ("200 OK", v),
            Err(code) => (
                match code {
                    401 => "401 Unauthorized",
                    405 => "405 Method Not Allowed",
                    404 => "404 Not Found",
                    202 => "202 Accepted",
                    503 => "503 Service Unavailable",
                    408 => "408 Request Timeout",
                    431 => "431 Request Header Fields Too Large",
                    _ => "400 Bad Request",
                },
                b"{}".to_vec(),
            ),
        };
        stream.set_write_timeout(Some(Duration::from_secs(2)))?;
        write!(stream,"HTTP/1.1 {status}\r\nConnection: close\r\nCache-Control: no-store\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",body.len())?;
        if status.starts_with("401") {
            stream.write_all(b"WWW-Authenticate: Bearer\r\n")?;
        }
        if status.starts_with("405") {
            stream.write_all(b"Allow: GET\r\n")?;
        }
        stream.write_all(b"\r\n")?;
        stream.write_all(&body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_an_absolute_installed_path_can_supply_a_missing_home() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join(".config/pulse_pad");
        assert_eq!(
            installed_data_dir(&dir.join("agent.token")),
            Some(dir.as_path())
        );
        assert!(installed_data_dir(&tmp.path().join("agent.token")).is_none());
        assert!(installed_data_dir(&dir.join("custom")).is_none());
        assert!(installed_data_dir(Path::new(".config/pulse_pad/agent.token")).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn credentials_reject_shared_files_links_and_special_files_without_inline_fallback() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("key");
        let link = temp.path().join("link");
        let key = std::process::id().to_string();
        std::fs::write(&file, &key).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o640)).unwrap();
        assert!(credential(Some(&file), Some(&key)).is_err());
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        symlink(&file, &link).unwrap();
        assert!(credential(Some(&link), Some(&key)).is_err());
        assert!(credential(Some(temp.path()), None).is_err());
        assert!(credential(Some(Path::new("/dev/null")), None).is_err());
        assert!(credential(Some(&file), None).unwrap() == key);
    }

    #[test]
    fn only_authenticated_read_requests_are_allowed() {
        let key = std::process::id().to_string();
        let s = Service::new(&key);
        let call = |method: &str, header: &str| {
            s.route(format!("{method} /v1/summary HTTP/1.1\r\n{header}\r\n").as_bytes())
        };
        let header = format!("{}: Bearer {key}\r\n", "Authorization");
        assert_eq!(call("GET", ""), Err(401));
        assert_eq!(call("GET", &header.repeat(2)), Err(401));
        assert_eq!(call("POST", &header), Err(405));
        assert_eq!(call("GET", &header).unwrap(), "/v1/summary");
        assert!(credential(None, Some("  ")).is_err());
        assert!(credential(None, Some("a\nb")).is_err());
    }
}
