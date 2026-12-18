//! Single-flight readiness bridge for a nonblocking desktop descriptor.
//! A queued callback has to rearm the waiter. Closing the control endpoint
//! cancels both states, so shutdown never depends on UI progress.
use std::{
    io::{self, Read, Write},
    os::{fd::AsRawFd, unix::net::UnixStream},
    thread::{self, JoinHandle},
};

pub(crate) struct Readable {
    wake: UnixStream,
    thread: Option<JoinHandle<()>>,
}

impl Readable {
    pub(crate) fn listen(
        source: &impl AsRawFd,
        notify: impl Fn() -> bool + Send + 'static,
    ) -> io::Result<Self> {
        let (wake, mut stop) = UnixStream::pair()?;
        let fd = |fd| libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        };
        let mut fds = [fd(stop.as_raw_fd()), fd(source.as_raw_fd())];
        let thread = thread::Builder::new()
            .name("pulse-events".into())
            .stack_size(192 * 1024)
            .spawn(move || loop {
                // The owner drops this guard before closing source.
                if unsafe { libc::poll(fds.as_mut_ptr(), 2, -1) } < 0 {
                    if io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
                        continue;
                    }
                    break;
                }
                if fds[0].revents != 0
                    || fds[1].revents != libc::POLLIN
                    || !notify()
                    || stop.read_exact(&mut [0]).is_err()
                {
                    break;
                }
            })?;
        Ok(Self {
            wake,
            thread: Some(thread),
        })
    }

    pub(crate) fn rearm(&self) {
        let _ = (&self.wake).write_all(&[1]);
    }
}

impl Drop for Readable {
    fn drop(&mut self) {
        let _ = self.wake.shutdown(std::net::Shutdown::Both);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc, time::Duration};

    #[test]
    fn one_callback_until_rearmed_and_cancellation_works_in_both_states() {
        let (mut src, mut tx) = UnixStream::pair().unwrap();
        let (send, rx) = mpsc::channel();
        let watch = Readable::listen(&src, move || send.send(()).is_ok()).unwrap();
        tx.write_all(&[1, 2]).unwrap();
        rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(rx.try_recv().is_err());
        src.read_exact(&mut [0]).unwrap();
        watch.rearm();
        rx.recv_timeout(Duration::from_secs(2)).unwrap();
        drop(watch);
        src.read_exact(&mut [0]).unwrap();
        drop(Readable::listen(&src, || panic!("idle descriptor")).unwrap());
    }
}
