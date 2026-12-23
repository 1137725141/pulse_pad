//! Per-session auto-reset event. The kernel removes the name when the last
//! handle closes, including after a crash. The hash separates test profiles.
use sha2::{Digest, Sha256};
use std::{
    io,
    path::Path,
    ptr::null,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{Foundation::*, System::Threading::*};

struct Event(HANDLE);
// Kernel event operations are thread-safe. Only the last owner closes it.
unsafe impl Send for Event {}
unsafe impl Sync for Event {}
impl Drop for Event {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
pub struct Instance {
    wake: Arc<Event>,
    worker: Option<thread::JoinHandle<()>>,
    stop: Arc<AtomicBool>,
    queued: Arc<AtomicBool>,
}
impl Instance {
    pub fn acquire(dir: &Path) -> io::Result<Option<Self>> {
        std::fs::create_dir_all(dir)?;
        let path = dir.canonicalize()?;
        let hash = Sha256::digest(path.as_os_str().as_encoded_bytes());
        let name: Vec<u16> = format!("Local\\PulsePad-{hash:x}")
            .encode_utf16()
            .chain([0])
            .collect();
        let restart = std::env::var_os("PULSE_PAD_RESTART_FROM").is_some();
        std::env::remove_var("PULSE_PAD_RESTART_FROM");
        let start = Instant::now();
        loop {
            let handle = unsafe { CreateEventW(null(), 0, 0, name.as_ptr()) };
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            let exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
            let event = Event(handle);
            if !exists {
                return Ok(Some(Self {
                    wake: Arc::new(event),
                    worker: None,
                    stop: Default::default(),
                    queued: Default::default(),
                }));
            }
            if !restart {
                if unsafe { SetEvent(handle) } == 0 {
                    return Err(io::Error::last_os_error());
                }
                return Ok(None);
            }
            drop(event);
            if start.elapsed() > Duration::from_secs(15) {
                return Err(io::Error::other("instance did not exit"));
            }
            thread::sleep(Duration::from_millis(40));
        }
    }
    pub fn watch(&mut self, ui: slint::Weak<crate::App>) -> io::Result<()> {
        let (wake, stop, queued) = (self.wake.clone(), self.stop.clone(), self.queued.clone());
        self.worker = Some(thread::Builder::new().name("pulse-instance".into()).spawn(
            move || {
                while unsafe { WaitForSingleObject(wake.0, INFINITE) } == WAIT_OBJECT_0
                    && !stop.load(Ordering::Acquire)
                {
                    if !queued.swap(true, Ordering::AcqRel)
                        && ui
                            .upgrade_in_event_loop(|ui| ui.invoke_desktop_action("instance".into()))
                            .is_err()
                    {
                        break;
                    }
                }
            },
        )?);
        Ok(())
    }
    pub fn toggled(&self) -> bool {
        self.queued.swap(false, Ordering::AcqRel)
    }
}
impl Drop for Instance {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        unsafe {
            SetEvent(self.wake.0);
        }
        if let Some(thread) = self.worker.take() {
            let _ = thread.join();
        }
    }
}
#[test]
fn second_launch_wakes_only_the_matching_profile() {
    let tmp = tempfile::tempdir().unwrap();
    let a = Instance::acquire(tmp.path()).unwrap().unwrap();
    assert!(Instance::acquire(tmp.path()).unwrap().is_none());
    assert_eq!(unsafe { WaitForSingleObject(a.wake.0, 100) }, WAIT_OBJECT_0);
    drop(a);
    assert!(Instance::acquire(tmp.path()).unwrap().is_some());
}
