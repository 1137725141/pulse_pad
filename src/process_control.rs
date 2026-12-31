use crate::desktop_state::ProcessIdentity;
use crate::i18n::tr;

pub fn terminate(who: ProcessIdentity) -> Result<(), String> {
    if !who.allowed() {
        return Err(tr("process.protected").into());
    }
    if birth(who.pid) != Some(who.born) {
        return Err(tr("process.changed").into());
    }
    #[cfg(windows)]
    return close_windows(who);
    #[cfg(unix)]
    if unsafe { libc::kill(who.pid, libc::SIGTERM) } == 0 {
        Ok(())
    } else {
        Err(match std::io::Error::last_os_error().raw_os_error() {
            Some(libc::EPERM) => tr("process.denied").into(),
            Some(libc::ESRCH) => tr("process.exited").into(),
            _ => tr("process.failure").into(),
        })
    }
}
#[cfg(target_os = "linux")]
fn birth(pid: i32) -> Option<u64> {
    let line = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    line[line.rfind(')')? + 1..]
        .split_whitespace()
        .nth(19)?
        .parse()
        .ok()
}
#[cfg(target_os = "macos")]
fn birth(pid: i32) -> Option<u64> {
    let mut usage = std::mem::MaybeUninit::<libc::rusage_info_v4>::uninit();
    (unsafe { libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V4, usage.as_mut_ptr().cast()) } == 0)
        .then(|| unsafe { usage.assume_init().ri_proc_start_abstime })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guards_before_signalling() {
        for pid in [0, 1, std::process::id() as i32] {
            assert!(terminate(ProcessIdentity { pid, born: 1 }).is_err());
        }
        assert!(terminate(ProcessIdentity {
            pid: i32::MAX,
            born: 1
        })
        .is_err());
        assert!(birth(std::process::id() as i32).is_some());
    }
}

#[cfg(windows)]
use crate::collectors::native::birth;

#[cfg(windows)]
fn close_windows(who: ProcessIdentity) -> Result<(), String> {
    use windows_sys::Win32::{Foundation::*, UI::WindowsAndMessaging::*};
    struct Request {
        id: ProcessIdentity,
        sent: bool,
    }
    unsafe extern "system" fn visit(window: HWND, param: LPARAM) -> i32 {
        let req = &mut *(param as *mut Request);
        let mut pid = 0;
        GetWindowThreadProcessId(window, &mut pid);
        if pid as i32 == req.id.pid
            && IsWindowVisible(window) != 0
            && GetWindow(window, GW_OWNER).is_null()
            && birth(req.id.pid) == Some(req.id.born)
        {
            req.sent |= PostMessageW(window, WM_CLOSE, 0, 0) != 0;
        }
        1
    }
    let mut req = Request {
        id: who,
        sent: false,
    };
    unsafe {
        EnumWindows(Some(visit), std::ptr::from_mut(&mut req) as isize);
    }
    if req.sent {
        Ok(())
    } else {
        Err(tr("process.no_window").into())
    }
}
