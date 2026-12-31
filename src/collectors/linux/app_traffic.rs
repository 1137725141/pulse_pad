//! Unprivileged TCP byte counters. The cgroup ID exported by SOCK_DIAG is
//! the cgroup v2 directory inode. A desktop scope needs no process walk.
use super::{Bytes, Flow, MAX_FLOWS};
use crate::collectors::{display, native::apps};
use std::{
    collections::HashMap,
    fs,
    net::Ipv6Addr,
    os::unix::{
        fs::{DirEntryExt, MetadataExt},
        io::{AsRawFd, FromRawFd, OwnedFd},
    },
    path::{Path, PathBuf},
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

pub(super) const COVERAGE: &str = "traffic.tcp";
const SOCK_DIAG_BY_FAMILY: u16 = 20;
const INET_DIAG_INFO: u16 = 2;
const INET_DIAG_CGROUP_ID: u16 = 21;

#[derive(Default)]
pub(super) struct Source {
    sockets: Vec<Socket>,
    groups: HashMap<u64, Rc<str>>,
    owners: HashMap<u64, Rc<str>>,
    indexed: Option<Instant>,
    resolved: Option<Instant>,
    lookup: Option<Lookup>,
}

struct Socket {
    id: u64,
    group: u64,
    inode: u32,
    bytes: Bytes,
}

fn word(data: &[u8], offset: usize) -> Option<u64> {
    Some(u64::from_ne_bytes(
        data.get(offset..offset + 8)?.try_into().ok()?,
    ))
}

// The Linux UAPI appends fields to tcp_info. Read only the stable prefix,
// without assuming that the libc copy knows these extensions.
fn parse(data: &[u8], uid: u32, include_local: bool) -> Option<Socket> {
    let mut attrs = data.get(72..)?; // struct inet_diag_msg
    if data[64..68] != uid.to_ne_bytes() {
        return None;
    }
    if !include_local {
        let local = match i32::from(data[0]) {
            libc::AF_INET => data[24] == 127 || data[8..12] == data[24..28],
            libc::AF_INET6 => {
                let peer = Ipv6Addr::from(<[u8; 16]>::try_from(&data[24..40]).ok()?);
                peer.to_ipv4_mapped().is_some_and(|a| a.is_loopback())
                    || peer.is_loopback()
                    || data[8..24] == data[24..40]
            }
            _ => true,
        };
        if local {
            return None;
        }
    }
    let id = word(data, 44)?; // idiag_cookie, stable over the socket lifetime
    if id == 0 || id == u64::MAX {
        return None;
    }
    let mut group = 0;
    let mut bytes = None;
    while attrs.len() >= 4 {
        let len = u16::from_ne_bytes([attrs[0], attrs[1]]) as usize;
        let value = attrs.get(4..len)?;
        match u16::from_ne_bytes([attrs[2], attrs[3]]) {
            INET_DIAG_INFO => {
                bytes = Some(Bytes {
                    // bytes_sent includes retransmissions. bytes_acked would
                    // also charge the SYN, including on a completely idle link.
                    up: word(value, 200)?.saturating_sub(word(value, 208)?),
                    down: word(value, 128)?,
                });
            }
            INET_DIAG_CGROUP_ID => group = word(value, 0)?,
            _ => (),
        }
        attrs = attrs.get(len.next_multiple_of(4)..)?;
    }
    Some(Socket {
        id,
        group,
        inode: u32::from_ne_bytes(data[68..72].try_into().ok()?),
        bytes: bytes?,
    })
}

fn snapshot(sockets: &mut Vec<Socket>, uid: u32, include_local: bool) -> Option<()> {
    // One AF_INET dump includes IPv4 and v4-mapped sockets only on some
    // kernels. Request both families explicitly, on a fresh private descriptor.
    let fd = unsafe {
        libc::socket(
            libc::AF_NETLINK,
            libc::SOCK_DGRAM | libc::SOCK_CLOEXEC,
            libc::NETLINK_SOCK_DIAG,
        )
    };
    if fd < 0 {
        return None;
    }
    let socket = unsafe { OwnedFd::from_raw_fd(fd) };
    let mut kernel: libc::sockaddr_nl = unsafe { std::mem::zeroed() };
    kernel.nl_family = libc::AF_NETLINK as _;
    let addr_len = std::mem::size_of_val(&kernel) as libc::socklen_t;
    let mut buf = [0u8; 32 * 1024];
    let start = Instant::now();
    for family in [libc::AF_INET, libc::AF_INET6] {
        // nlmsghdr + inet_diag_req_v2. Exclude listeners and TIME_WAIT.
        let mut req = [0u8; 72];
        req[..4].copy_from_slice(&72u32.to_ne_bytes());
        req[4..6].copy_from_slice(&SOCK_DIAG_BY_FAMILY.to_ne_bytes());
        req[6..8].copy_from_slice(&((libc::NLM_F_REQUEST | libc::NLM_F_DUMP) as u16).to_ne_bytes());
        req[8..12].copy_from_slice(&family.to_ne_bytes());
        req[16] = family as u8;
        req[17] = libc::IPPROTO_TCP as u8;
        req[18] = 1 << (INET_DIAG_INFO - 1);
        // ESTABLISHED, SYN_SENT, FIN_WAIT_1/2, CLOSE_WAIT, LAST_ACK, CLOSING.
        req[20..24].copy_from_slice(&0x0b36u32.to_ne_bytes());
        let sent = unsafe {
            libc::sendto(
                socket.as_raw_fd(),
                req.as_ptr().cast(),
                req.len(),
                0,
                (&raw const kernel).cast(),
                addr_len,
            )
        };
        if sent != req.len() as isize {
            return None;
        }
        'dump: loop {
            let mut poll = libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            };
            if start.elapsed() > Duration::from_millis(150)
                || unsafe { libc::poll(&mut poll, 1, 100) } <= 0
            {
                return None;
            }
            let mut sender = kernel;
            let mut len = addr_len;
            let n = unsafe {
                libc::recvfrom(
                    fd,
                    buf.as_mut_ptr().cast(),
                    buf.len(),
                    libc::MSG_TRUNC | libc::MSG_DONTWAIT,
                    (&raw mut sender).cast(),
                    &mut len,
                )
            };
            if n <= 0 || n as usize > buf.len() || len != addr_len || sender.nl_pid != 0 {
                return None;
            }
            let mut block = &buf[..n as usize];
            while block.len() >= 16 {
                let length = u32::from_ne_bytes(block[..4].try_into().ok()?) as usize;
                let payload = block.get(16..length)?;
                let flags = u16::from_ne_bytes([block[6], block[7]]);
                if flags & libc::NLM_F_DUMP_INTR as u16 != 0 || block[8..12] != family.to_ne_bytes()
                {
                    return None;
                }
                match u16::from_ne_bytes([block[4], block[5]]) as i32 {
                    libc::NLMSG_DONE => {
                        if payload.get(..4).is_some_and(|code| code != [0; 4]) {
                            return None;
                        }
                        break 'dump;
                    }
                    libc::NLMSG_ERROR => {
                        let error = i32::from_ne_bytes(payload.get(..4)?.try_into().ok()?);
                        // Some Ubuntu kernels have no IPv6 protocol family.
                        // A complete IPv4 snapshot remains valid in that case.
                        if family == libc::AF_INET6 && error == -libc::EAFNOSUPPORT {
                            break 'dump;
                        }
                        return None;
                    }
                    libc::NLMSG_OVERRUN => return None,
                    typ if typ == i32::from(SOCK_DIAG_BY_FAMILY) => {
                        if let Some(s) = parse(payload, uid, include_local) {
                            if sockets.len() == MAX_FLOWS {
                                return None;
                            }
                            sockets.push(s);
                        }
                    }
                    _ => (),
                }
                block = block.get(length.next_multiple_of(4)..)?;
            }
        }
    }
    Some(())
}

fn group_label(unit: &str) -> Option<String> {
    if let Some(id) = apps::scope_id(unit) {
        return Some(display(&id));
    }
    if let Some(snap) = unit.strip_prefix("snap.")?.strip_suffix(".scope") {
        return Some(display(snap.split('.').next()?));
    }
    None
}

fn index(path: &Path, level: usize, groups: &mut HashMap<u64, Rc<str>>) {
    let Ok(entries) = fs::read_dir(path) else {
        return;
    };
    for entry in entries.flatten() {
        if groups.len() >= 512 {
            break;
        }
        if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            continue;
        }
        let unit = entry.file_name();
        let Some(unit) = unit.to_str() else { continue };
        if let Some(label) = group_label(unit) {
            groups.insert(entry.ino(), label.into());
        } else if level > 0 && (unit.ends_with(".slice") || unit.starts_with("user@")) {
            index(&entry.path(), level - 1, groups);
        }
    }
}

// Resume at the previous directory position on busy desktops. Starting
// over each time would starve applications behind a large browser process.
struct Lookup {
    processes: fs::ReadDir,
    current: Option<(PathBuf, fs::ReadDir)>,
}

fn resolve(
    root: &Path,
    uid: u32,
    cursor: Option<Lookup>,
    wanted: &mut HashMap<u32, u64>,
    owners: &mut HashMap<u64, Rc<str>>,
    mut allowed: impl FnMut() -> bool,
) -> Option<Lookup> {
    let mut scan = match cursor {
        Some(scan) => scan,
        None => Lookup {
            processes: fs::read_dir(root).ok()?,
            current: None,
        },
    };
    let mut label = None;
    while !wanted.is_empty() {
        if !allowed() {
            return Some(scan);
        }
        let Some((dir, fds)) = &mut scan.current else {
            let Ok(entry) = scan.processes.next()? else {
                continue;
            };
            if entry
                .file_name()
                .as_encoded_bytes()
                .iter()
                .all(u8::is_ascii_digit)
                && entry.metadata().is_ok_and(|m| m.uid() == uid)
            {
                let dir = entry.path();
                if let Ok(fds) = fs::read_dir(dir.join("fd")) {
                    scan.current = Some((dir, fds));
                    label = None;
                }
            }
            continue;
        };
        let Some(fd) = fds.next() else {
            scan.current = None;
            continue;
        };
        let Ok(link) = fd.and_then(|fd| fs::read_link(fd.path())) else {
            continue;
        };
        let Some(inode) = link.to_str().and_then(|s| {
            s.strip_prefix("socket:[")?
                .strip_suffix(']')?
                .parse::<u32>()
                .ok()
        }) else {
            continue;
        };
        if let Some(id) = wanted.remove(&inode) {
            let name = label.get_or_insert_with(|| Rc::<str>::from(apps::identify(dir, b"")));
            if super::valid_label(name) {
                owners.insert(id, name.clone());
            }
        }
    }
    None
}

impl Source {
    pub(super) fn sample(&mut self, flows: &mut Vec<Flow>, active: &AtomicBool) -> Option<()> {
        let uid = unsafe { libc::geteuid() };
        self.sockets.clear();
        snapshot(&mut self.sockets, uid, false)?;
        if self
            .sockets
            .iter()
            .any(|s| s.group != 0 && !self.groups.contains_key(&s.group))
            && self
                .indexed
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(5))
        {
            self.groups.clear();
            index(
                Path::new(&format!("/sys/fs/cgroup/user.slice/user-{uid}.slice")),
                5,
                &mut self.groups,
            );
            self.indexed = Some(Instant::now());
        }
        if !active.load(Ordering::Acquire) {
            self.lookup = None;
        } else if self
            .resolved
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(5))
        {
            let mut wanted: HashMap<_, _> = self
                .sockets
                .iter()
                .filter(|s| {
                    s.inode != 0
                        && !self.groups.contains_key(&s.group)
                        && !self.owners.contains_key(&s.id)
                })
                .map(|s| (s.inode, s.id))
                .collect();
            if !wanted.is_empty() {
                let start = Instant::now();
                self.lookup = resolve(
                    Path::new("/proc"),
                    uid,
                    self.lookup.take(),
                    &mut wanted,
                    &mut self.owners,
                    || {
                        active.load(Ordering::Acquire)
                            && start.elapsed() < Duration::from_millis(25)
                    },
                );
                self.resolved = Some(Instant::now());
            } else {
                self.lookup = None;
            }
        }
        let mut keep = HashMap::new();
        for s in &self.sockets {
            let app = self.groups.get(&s.group).cloned().or_else(|| {
                let name = self.owners.remove(&s.id)?;
                keep.insert(s.id, name.clone());
                Some(name)
            });
            flows.push(Flow {
                id: s.id,
                bytes: s.bytes,
                app,
            });
        }
        self.owners = keep;
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::{Ipv4Addr, TcpListener, TcpStream},
    };

    #[test]
    fn tcp_attributes_filter_by_uid_peer_and_length_and_exclude_retransmits() {
        let mut d = vec![0u8; 72 + 12 + 220];
        d[0] = libc::AF_INET as _;
        d[24..28].copy_from_slice(&[192, 0, 2, 1]);
        d[44..52].copy_from_slice(&42u64.to_ne_bytes());
        d[64..68].copy_from_slice(&7u32.to_ne_bytes());
        d[72..74].copy_from_slice(&12u16.to_ne_bytes());
        d[74..76].copy_from_slice(&INET_DIAG_CGROUP_ID.to_ne_bytes());
        d[76..84].copy_from_slice(&98u64.to_ne_bytes());
        d[84..86].copy_from_slice(&220u16.to_ne_bytes());
        d[86..88].copy_from_slice(&INET_DIAG_INFO.to_ne_bytes());
        d[88 + 128..88 + 136].copy_from_slice(&23u64.to_ne_bytes());
        d[88 + 200..88 + 208].copy_from_slice(&117u64.to_ne_bytes());
        d[88 + 208..88 + 216].copy_from_slice(&17u64.to_ne_bytes());
        let s = parse(&d, 7, false).unwrap();
        assert_eq!((s.id, s.group), (42, 98));
        assert_eq!(s.bytes, Bytes { up: 100, down: 23 });
        assert!(parse(&d, 8, false).is_none());
        for len in 0..d.len() {
            assert!(parse(&d[..len], 7, false).is_none());
        }
        d[24] = 127;
        assert!(parse(&d, 7, false).is_none());
        d[0] = libc::AF_INET6 as _;
        d[24..40].copy_from_slice(&Ipv6Addr::LOCALHOST.octets());
        assert!(parse(&d, 7, false).is_none());
        d[24..40].copy_from_slice(&Ipv4Addr::LOCALHOST.to_ipv6_mapped().octets());
        assert!(parse(&d, 7, false).is_none());
    }

    #[test]
    fn socket_owner_by_desktop_scope_or_visible_drawer_only() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let uid = unsafe { libc::geteuid() };
        let scope = root
            .join(format!("user@{uid}.service"))
            .join("app.slice/app-gnome-google\\x2dchrome-12.scope");
        fs::create_dir_all(&scope).unwrap();
        let mut groups = HashMap::new();
        index(root, 5, &mut groups);
        assert_eq!(&*groups[&fs::metadata(scope).unwrap().ino()], "Chrome");
        assert_eq!(
            group_label("snap.firefox.firefox-example.scope").as_deref(),
            Some("Firefox")
        );
        let dir = root.join("123");
        fs::create_dir_all(dir.join("fd")).unwrap();
        std::os::unix::fs::symlink("socket:[42]", dir.join("fd/3")).unwrap();
        std::os::unix::fs::symlink("/bin/code", dir.join("exe")).unwrap();
        let mut wanted = HashMap::from([(42, 99)]);
        let mut owners = HashMap::new();
        let cursor = resolve(root, uid, None, &mut wanted, &mut owners, || false);
        assert!(owners.is_empty());
        // Give each scan just one entry. It must still reach later processes.
        let mut cursor = cursor;
        for _ in 0..10 {
            let mut first = true;
            cursor = resolve(root, uid, cursor, &mut wanted, &mut owners, || {
                std::mem::take(&mut first)
            });
            if cursor.is_none() {
                break;
            }
        }
        assert!(cursor.is_none());
        assert_eq!(&*owners[&99], "VS Code");
        assert!(wanted.is_empty());
    }

    fn complete_snapshot(include_local: bool) -> Vec<Socket> {
        // A cold or interrupted SOCK_DIAG dump can miss the worker's 150 ms
        // budget. Discard partial rows just like the next sampling cycle.
        let uid = unsafe { libc::geteuid() };
        for attempt in 0..4 {
            if attempt > 0 {
                std::thread::sleep(Duration::from_millis(20));
            }
            let mut rows = Vec::new();
            if snapshot(&mut rows, uid, include_local).is_some() {
                return rows;
            }
        }
        panic!(
            "no complete SOCK_DIAG snapshot after four attempts (include_local={include_local})"
        );
    }

    #[test]
    fn native_loopback_has_directional_counters_and_is_excluded_in_production() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let mut server = listener.accept().unwrap().0;
        client.write_all(&[8; 4096]).unwrap();
        server.read_exact(&mut [0; 4096]).unwrap();
        server.write_all(&[1; 3072]).unwrap();
        client.read_exact(&mut [0; 3072]).unwrap();
        let all = complete_snapshot(true);
        let filtered = complete_snapshot(false);
        for (stream, up, down) in [(&client, 4096, 3072), (&server, 3072, 4096)] {
            let inode = fs::metadata(format!("/proc/self/fd/{}", stream.as_raw_fd()))
                .unwrap()
                .ino() as u32;
            let row = all
                .iter()
                .find(|s| s.inode == inode)
                .expect("established loopback socket missing from complete dump");
            assert_eq!(row.bytes, Bytes { up, down });
            assert!(!filtered.iter().any(|s| s.inode == inode));
        }
    }
}
