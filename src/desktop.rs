use crate::config::{atomic_write, invalid};
use std::{fs, io, path::Path};

const TEMPLATE: &str = include_str!("../assets/pulse_pad.desktop.in");

pub fn entry(exe: &Path) -> io::Result<String> {
    let path = exe
        .to_str()
        .filter(|s| exe.is_absolute() && !s.chars().any(char::is_control))
        .ok_or_else(|| invalid("desktop Exec requires an absolute UTF-8 path"))?;
    // Exec has both desktop-string escaping and command-line quoting.
    let mut arg = String::from("\"");
    for c in path.chars() {
        match c {
            '%' => arg.push_str("%%"),
            '\\' => arg.push_str("\\\\\\\\"),
            '"' | '`' | '$' => {
                arg.push_str("\\\\");
                arg.push(c);
            }
            _ => arg.push(c),
        }
    }
    arg.push('"');
    Ok(TEMPLATE.replace("@EXEC@", &arg))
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn entry_and_autostart_round_trip() {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join("autostart/pulse_pad.desktop");
        let exe = Path::new("/home/Test User/100%/.local/bin/pulse_pad");
        assert!(entry(Path::new("~/bin/pulse_pad")).is_err());
        assert!(entry(Path::new("/tmp/o\nn")).is_err());
        set_autostart(&file, true, exe).unwrap();
        let text = fs::read_to_string(&file).unwrap();
        assert!(text.contains("Exec=\"/home/Test User/100%%/.local/bin/pulse_pad\"\n"));
        assert!(text.contains("StartupWMClass=pulse_pad\n"));
        set_autostart(&file, false, exe).unwrap();
        assert!(!file.exists());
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
                if ui.upgrade_in_event_loop(|w| w.invoke_close_app()).is_err() {
                    break;
                }
            }
        })?;
    Ok(())
}
