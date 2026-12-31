use crate::config::invalid;
use std::{
    io,
    path::{Path, PathBuf},
};

const TEMPLATE: &str = include_str!("../../assets/pulse_pad.desktop.in");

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::set_autostart;
    use std::fs;
    #[test]
    fn entry_and_autostart_round_trip() {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join("autostart/pulse_pad.desktop");
        let exe = home.path().join("Test App/100%/pulse_pad");
        assert!(entry(Path::new("~/bin/pulse_pad")).is_err());
        assert!(entry(Path::new("/tmp/o\nn")).is_err());
        set_autostart(&file, true, &exe).unwrap();
        let text = fs::read_to_string(&file).unwrap();
        let arg = text
            .lines()
            .find_map(|line| line.strip_prefix("Exec="))
            .unwrap();
        assert!(arg.starts_with("\"/") && arg.ends_with("/Test App/100%%/pulse_pad\""));
        assert!(text.contains("StartupWMClass=pulse_pad\n"));
        set_autostart(&file, false, &exe).unwrap();
        assert!(!file.exists());
    }
}

use slint::winit_030::winit::{
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};

use x11rb::{connection::Connection, protocol::xproto::ConnectionExt};

/// Winit's X11 surface carries ARGB pixels when the screen has a compositor.
/// The pinned softbuffer Wayland backend requests an opaque XRGB shm buffer.
pub fn supports_alpha(window: &Window) -> bool {
    let Ok(handle) = window.window_handle() else {
        return false;
    };
    let id = match handle.as_raw() {
        RawWindowHandle::Xlib(h) => h.window as u32,
        RawWindowHandle::Xcb(h) => h.window.get(),
        _ => return false,
    };
    x11_has_compositor(id).unwrap_or(false)
}

fn x11_has_compositor(window: u32) -> Option<bool> {
    let (connection, _) = x11rb::connect(None).ok()?;
    let geometry = connection.get_geometry(window).ok()?.reply().ok()?;
    let screen = connection
        .setup()
        .roots
        .iter()
        .position(|s| s.root == geometry.root)?;
    let selection = format!("_NET_WM_CM_S{screen}");
    let atom = connection
        .intern_atom(true, selection.as_bytes())
        .ok()?
        .reply()
        .ok()?
        .atom;
    if geometry.depth != 32 || atom == x11rb::NONE {
        return Some(false);
    }
    let owner = connection
        .get_selection_owner(atom)
        .ok()?
        .reply()
        .ok()?
        .owner;
    Some(owner != x11rb::NONE)
}

pub fn window_attributes(
    attrs: slint::winit_030::winit::window::WindowAttributes,
) -> slint::winit_030::winit::window::WindowAttributes {
    use slint::winit_030::winit::platform::{
        wayland::WindowAttributesExtWayland, x11::WindowAttributesExtX11,
    };
    let attrs = WindowAttributesExtWayland::with_name(attrs, "pulse_pad", "pulse_pad");
    WindowAttributesExtX11::with_name(attrs, "pulse_pad", "pulse_pad")
}

pub fn default_dir() -> io::Result<PathBuf> {
    if let Some(base) = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    {
        return Ok(base.join("pulse_pad"));
    }
    Ok(super::home()?.join(".config/pulse_pad"))
}

pub fn autostart_path() -> io::Result<PathBuf> {
    Ok(default_dir()?
        .with_file_name("autostart")
        .join("pulse_pad.desktop"))
}

pub const NETWORK_EXCLUDE: &[&str] = &["lo", "veth*", "br-*"];

// Percent encode path bytes, preserving the separator. D-Bus receives one
// file URI, even for a name containing whitespace, '#' or non-UTF8 bytes.
fn folder_uri(path: &std::path::Path) -> String {
    use std::{fmt::Write, os::unix::ffi::OsStrExt};
    let mut uri = String::from("file://");
    for &byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
            uri.push(byte as char);
        } else {
            let _ = write!(uri, "%{byte:02X}");
        }
    }
    uri
}

pub fn open_folder(path: std::path::PathBuf, ui: slint::Weak<crate::App>) {
    static OPENING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    use std::sync::atomic::Ordering;
    if OPENING.swap(true, Ordering::AcqRel) {
        return;
    }
    let on_failure = ui.clone();
    let spawned = std::thread::Builder::new()
        .name("pulse-folder".into())
        .spawn(move || {
            let opened = || -> zbus::Result<()> {
                let bus = zbus::blocking::Connection::session()?;
                let proxy = zbus::blocking::Proxy::new(
                    &bus,
                    "org.freedesktop.FileManager1",
                    "/org/freedesktop/FileManager1",
                    "org.freedesktop.FileManager1",
                )?;
                proxy.call("ShowFolders", &(vec![folder_uri(&path)], ""))
            };
            let result = opened();
            OPENING.store(false, Ordering::Release);
            if result.is_err() {
                let _ = ui.upgrade_in_event_loop(|ui| ui.invoke_folder_error());
            }
        });
    if spawned.is_err() {
        OPENING.store(false, Ordering::Release);
        if let Some(ui) = on_failure.upgrade() {
            ui.invoke_folder_error();
        }
    }
}

#[cfg(test)]
#[test]
fn folder_uri_escapes_fragment_query_and_spaces() {
    assert_eq!(
        folder_uri(std::path::Path::new("/a b/#?%")),
        "file:///a%20b/%23%3F%25"
    );
}

// Only an explicit About link can reach this desktop action. The launcher's
// argument is a compile-time URL and is never passed through a shell.
pub fn open_website(link: &'static str, ui: slint::Weak<crate::App>) {
    let result = ui.clone();
    if std::thread::Builder::new()
        .name("pulse-browser".into())
        .spawn(move || {
            use std::process::{Command, Stdio};
            let ok = Command::new("/usr/bin/xdg-open")
                .arg(link)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
            let _ = result.upgrade_in_event_loop(move |ui| crate::about::opened(&ui, link, ok));
        })
        .is_err()
    {
        if let Some(ui) = ui.upgrade() {
            crate::about::opened(&ui, link, false);
        }
    }
}
