//! Opt-in health checks. A slow resolver can occupy at most one worker per item.
use crate::{model, App, HealthRow};
use slint::{ComponentHandle, Model};
use std::{
    io,
    net::{TcpStream, ToSocketAddrs},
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

pub(crate) fn connect(address: &str, start: Instant, budget: Duration) -> io::Result<u64> {
    let mut last = io::ErrorKind::NotFound;
    for endpoint in address.to_socket_addrs()?.take(4) {
        let remaining = budget.saturating_sub(start.elapsed());
        if remaining.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let handshake = Instant::now();
        match TcpStream::connect_timeout(&endpoint, remaining) {
            Ok(_) => return Ok(handshake.elapsed().as_millis() as u64),
            Err(e) => last = e.kind(),
        }
    }
    Err(last.into())
}

#[derive(Default)]
struct Check {
    last: Option<Instant>,
    receiver: Option<mpsc::Receiver<io::Result<u64>>>,
    result: Option<io::Result<u64>>,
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
            if let Some(rx) = &check.receiver {
                match rx.try_recv() {
                    Ok(result) => {
                        check.receiver = None;
                        check.result = Some(result);
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        check.receiver = None;
                        check.result = Some(Err(io::ErrorKind::Other.into()));
                    }
                    Err(mpsc::TryRecvError::Empty) => {
                        if check.last.is_some_and(|t| t.elapsed() >= TIMEOUT) {
                            check.result = Some(Err(io::ErrorKind::TimedOut.into()));
                        }
                    }
                }
            }
            if start
                && check.receiver.is_none()
                && check
                    .last
                    .is_none_or(|t| t.elapsed().as_secs() >= item.interval_secs.max(1))
            {
                let address = item.address.clone();
                let weak = ui.as_weak();
                let (tx, rx) = mpsc::channel();
                let at = Instant::now();
                check.last = Some(at);
                check.receiver = Some(rx);
                let _ = std::thread::Builder::new()
                    .name("pulse-health".into())
                    .spawn(move || {
                        let result = connect(&address, at, TIMEOUT);
                        if tx.send(result).is_ok() {
                            let _ = weak.upgrade_in_event_loop(|w| w.invoke_worker_ready());
                        }
                    });
            }
            let (level, text) = match &check.result {
                Some(Ok(ms)) => (i32::from(*ms >= 300), format!("{ms} ms")),
                Some(Err(e))
                    if matches!(
                        e.kind(),
                        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                    ) =>
                {
                    (2, "超时".into())
                }
                Some(Err(_)) => (2, "离线".into()),
                None => (-1, "…".into()),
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
    #[test]
    fn loopback_latency_deadline_and_closed_listener() {
        let l = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).unwrap();
        let a = l.local_addr().unwrap().to_string();
        assert!(connect(&a, Instant::now(), TIMEOUT).unwrap() < 1500);
        assert_eq!(
            connect(&a, Instant::now(), Duration::ZERO)
                .unwrap_err()
                .kind(),
            io::ErrorKind::TimedOut
        );
        drop(l);
        assert!(connect(&a, Instant::now(), TIMEOUT).is_err());
    }
}
