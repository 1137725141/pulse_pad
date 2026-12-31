//! Attribute connected sockets to their recorded owner, without listing PIDs.
use super::{socket_stats, Flow, MAX_FLOWS};
use crate::collectors::{darwin, native};
use std::{collections::HashMap, ffi::CStr, ptr, rc::Rc, sync::atomic::AtomicBool};

pub(super) const COVERAGE: &str = "traffic.tcp_udp";
const LIMIT: usize = 4 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Source {
    buffer: Vec<u8>,
    names: HashMap<i32, Option<Rc<str>>>,
}

fn read_pcbs(key: &CStr, dst: &mut [u8]) -> std::io::Result<usize> {
    let mut n = dst.len();
    let out = if dst.is_empty() {
        ptr::null_mut()
    } else {
        dst.as_mut_ptr().cast()
    };
    // SAFETY: a null output asks for the size. Otherwise n bounds the write
    // to the supplied slice. Never parse partial data even on ENOMEM.
    if unsafe { libc::sysctlbyname(key.as_ptr(), out, &mut n, ptr::null_mut(), 0) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(n)
}

fn snapshot<'a>(key: &CStr, buffer: &'a mut Vec<u8>) -> Option<&'a [u8]> {
    // Both protocols share one bounded buffer. After warm-up a snapshot
    // takes one sysctl; query the size again only if the table has grown.
    if !buffer.is_empty() {
        match read_pcbs(key, buffer) {
            Ok(n) => return buffer.get(..n),
            Err(e) if e.raw_os_error() == Some(libc::ENOMEM) => (),
            Err(_) => return None,
        }
    }
    let n = read_pcbs(key, &mut []).ok()?;
    if n == 0 || n > LIMIT {
        return None;
    }
    if n > buffer.len() {
        let capacity = n.next_multiple_of(65536);
        buffer.try_reserve_exact(capacity - buffer.len()).ok()?;
        buffer.resize(capacity, 0);
    }
    let len = read_pcbs(key, buffer).ok()?;
    buffer.get(..len)
}

impl Source {
    pub(super) fn sample(&mut self, flows: &mut Vec<Flow>, _active: &AtomicBool) -> Option<()> {
        let uid = unsafe { libc::geteuid() };
        self.names.clear();
        for key in [c"net.inet.tcp.pcblist_n", c"net.inet.udp.pcblist_n"] {
            let data = snapshot(key, &mut self.buffer)?;
            socket_stats::parse(data, uid, false, |id, pid, bytes| {
                if flows.len() == MAX_FLOWS {
                    return None;
                }
                // Key the cache to this snapshot only. An unrelated process
                // could reuse the same PID before the next observation.
                let app = self.names.entry(pid).or_insert_with(|| {
                    let mut buf = [0; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
                    native::executable(pid, &mut buf).map(|path| darwin::app_name(path).into())
                });
                flows.push(Flow {
                    id,
                    bytes,
                    app: app.clone(),
                });
                Some(())
            })?;
        }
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
    fn native_loopback_observes_the_current_app_without_a_pid_walk() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let mut server = listener.accept().unwrap().0;
        client.write_all(&[1; 4096]).unwrap();
        server.read_exact(&mut [0; 4096]).unwrap();
        let uid = unsafe { libc::geteuid() };
        let mut buf = Vec::new();
        let data = snapshot(c"net.inet.tcp.pcblist_n", &mut buf).unwrap();
        let mut found = false;
        socket_stats::parse(data, uid, true, |_, pid, bytes| {
            if pid as u32 == std::process::id() && bytes.up >= 4096 {
                found = true;
            }
            Some(())
        })
        .unwrap();
        assert!(found, "missing current user's TCP byte counters");
        let mut flows = vec![];
        let mut source = Source::default();
        for _ in 0..2 {
            flows.clear();
            source.sample(&mut flows, &AtomicBool::new(false)).unwrap();
            assert!((1..=LIMIT).contains(&source.buffer.len()));
        }
    }
}
