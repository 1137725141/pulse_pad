#[cfg(target_os = "linux")]
mod linux;
#[cfg(unix)]
pub(crate) mod readable;
#[cfg(windows)]
mod windows;
#[cfg(target_os = "linux")]
pub use linux::Desktop;
#[cfg(windows)]
pub use windows::Desktop;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::Desktop;

#[cfg(target_os = "linux")]
mod clipboard_x11;
