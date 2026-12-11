use slint::winit_030::winit::window::{Window, WindowAttributes};
use std::{
    io,
    path::{Path, PathBuf},
};

pub fn default_dir() -> io::Result<PathBuf> {
    Ok(super::home()?.join("Library/Application Support/pulse_pad"))
}
pub fn autostart_path() -> io::Result<PathBuf> {
    Ok(super::home()?.join("Library/LaunchAgents/com.pulsepad.app.plist"))
}
pub fn entry(exe: &Path) -> io::Result<String> {
    super::launch_agent::plist(exe)
}
pub fn window_attributes(attrs: WindowAttributes) -> WindowAttributes {
    attrs
}
pub fn supports_alpha(_: &Window) -> bool {
    // softbuffer's CoreGraphics path uses kCGImageAlphaNoneSkipFirst.
    false
}
pub const NETWORK_EXCLUDE: &[&str] = &["lo*", "awdl*", "llw*", "anpi*", "bridge*", "gif*", "stf*"];
