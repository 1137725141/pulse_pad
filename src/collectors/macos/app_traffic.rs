//! Attribute connected sockets to their recorded owner, without listing PIDs.
use super::{socket_stats, Flow, MAX_FLOWS};
use crate::collectors::{darwin, native};
use std::{collections::HashMap, ffi::CStr, ptr, rc::Rc, sync::atomic::AtomicBool};

pub(super) const COVERAGE: &str = "TCP/UDP 采样";
const LIMIT: usize = 4 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Source {
    buffer: Vec<u8>,
    names: HashMap<i32, Option<Rc<str>>>,
}

fn snapshot<'a>(key: &CStr, buffer: &'a mut Vec<u8>) -> Option<&'a [u8]> {
    let mut n = 0;
    // Ask for the estimated size first. Cap and reuse the same buffer for
    // both protocols, even if the host has an unusual number of open sockets.
    if unsafe { libc::sysctlbyname(key.as_ptr(), ptr::null_mut(), &mut n, ptr::null_mut(), 0) } != 0
        || n == 0
        || n > LIMIT
    {
        return None;
    }
    if buffer.len() < n {
        let capacity = n.next_multiple_of(65536);
        buffer.try_reserve_exact(capacity - buffer.len()).ok()?;
        buffer.resize(capacity, 0);
    }
    n = buffer.len();
    if unsafe {
        libc::sysctlbyname(
            key.as_ptr(),
            buffer.as_mut_ptr().cast(),
            &mut n,
            ptr::null_mut(),
            0,
        )
    } != 0
    {
        return None;
    }
    buffer.get(..n)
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
        Source::default()
            .sample(&mut flows, &AtomicBool::new(false))
            .unwrap();
    }
}
