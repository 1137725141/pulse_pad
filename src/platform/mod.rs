#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;
#[cfg(any(test, target_os = "macos"))]
mod launch_agent;

use crate::config::atomic_write;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

fn home() -> io::Result<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "missing absolute HOME"))
}
pub fn set_autostart(file: &Path, enabled: bool, exe: &Path) -> io::Result<()> {
    if enabled {
        atomic_write(file, entry(exe)?.as_bytes())
    } else {
        match fs::remove_file(file) {
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }
}

// Block SIGTERM before creating threads. The installer can then request the
// same save-and-close path as the toolbar, even while sampling is paused.
pub fn block_termination() -> io::Result<libc::sigset_t> {
    unsafe {
        let mut set = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        libc::sigaddset(&mut set, libc::SIGTERM);
        let err = libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut());
        if err != 0 {
            return Err(io::Error::from_raw_os_error(err));
        }
        Ok(set)
    }
}

pub fn watch_termination(set: libc::sigset_t, ui: slint::Weak<crate::App>) -> io::Result<()> {
    std::thread::Builder::new()
        .name("pulse-close".into())
        .stack_size(128 * 1024)
        .spawn(move || {
            let mut sig = 0;
            while unsafe { libc::sigwait(&set, &mut sig) } == 0 {
                if ui
                    .upgrade_in_event_loop(|w| w.invoke_desktop_action("quit".into()))
                    .is_err()
                {
                    break;
                }
            }
        })?;
    Ok(())
}
