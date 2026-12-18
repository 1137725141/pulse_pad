//! A user-private, locked Unix socket. At most one wakeup can be queued.
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::{
        fd::AsRawFd,
        unix::{
            fs::{OpenOptionsExt, PermissionsExt},
            net::{UnixListener, UnixStream},
        },
    },
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub struct Instance {
    watch: Option<crate::desktop::readable::Readable>,
    listener: UnixListener,
    _lock: File,
    socket: PathBuf,
}
impl Instance {
    pub fn acquire(data: &Path) -> io::Result<Option<Self>> {
        let hash = format!("{:x}", Sha256::digest(data.as_os_str().as_encoded_bytes()));
        let dir = std::env::temp_dir().join(format!(
            "pulse_pad-{}-{}",
            unsafe { libc::getuid() },
            &hash[..16]
        ));
        match fs::create_dir(&dir) {
            Ok(()) => fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
        use std::os::unix::fs::MetadataExt;
        let m = fs::symlink_metadata(&dir)?;
        if !m.is_dir() || m.uid() != unsafe { libc::getuid() } || m.mode() & 0o077 != 0 {
            return Err(io::Error::other("unsafe instance directory"));
        }
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(dir.join("lock"))?;
        let socket = dir.join("control");
        let restart = std::env::var_os("PULSE_PAD_RESTART_FROM").is_some();
        std::env::remove_var("PULSE_PAD_RESTART_FROM");
        let deadline = Instant::now() + Duration::from_secs(if restart { 15 } else { 2 });
        loop {
            if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
                break;
            }
            if !restart {
                if let Ok(mut peer) = UnixStream::connect(&socket) {
                    peer.set_write_timeout(Some(Duration::from_millis(200)))?;
                    peer.write_all(b"toggle\n")?;
                    return Ok(None);
                }
            }
            if Instant::now() >= deadline {
                return Err(io::Error::other("existing instance did not respond"));
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        match fs::remove_file(&socket) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        let listener = UnixListener::bind(&socket)?;
        listener.set_nonblocking(true)?;
        Ok(Some(Self {
            watch: None,
            listener,
            _lock: lock,
            socket,
        }))
    }
    pub fn watch(&mut self, ui: slint::Weak<crate::App>) -> io::Result<()> {
        self.watch = Some(crate::desktop::readable::Readable::listen(
            &self.listener,
            move || {
                ui.upgrade_in_event_loop(|ui| ui.invoke_desktop_action("instance".into()))
                    .is_ok()
            },
        )?);
        Ok(())
    }
    pub fn toggled(&self) -> bool {
        let mut toggle = false;
        // Bound work even if another local client floods the control socket.
        for _ in 0..8 {
            let Ok((mut stream, _)) = self.listener.accept() else {
                break;
            };
            let _ = stream.set_read_timeout(Some(Duration::from_millis(5)));
            let mut buf = [0; 7];
            if stream.read_exact(&mut buf).is_ok() {
                toggle |= &buf == b"toggle\n";
            }
        }
        if let Some(watch) = &self.watch {
            watch.rearm();
        }
        toggle
    }
}
impl Drop for Instance {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.socket);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn singleton_protocol_stale_socket_and_reacquire() {
        let dir = tempfile::tempdir().unwrap();
        let first = Instance::acquire(dir.path()).unwrap().unwrap();
        assert!(Instance::acquire(dir.path()).unwrap().is_none());
        assert!(first.toggled());
        let mut bad = UnixStream::connect(&first.socket).unwrap();
        bad.write_all(b"invalid").unwrap();
        assert!(!first.toggled());
        let path = first.socket.clone();
        drop(first);
        drop(UnixListener::bind(&path).unwrap());
        assert!(Instance::acquire(dir.path()).unwrap().is_some());
    }
}
