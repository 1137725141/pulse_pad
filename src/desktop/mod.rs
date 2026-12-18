#[cfg(target_os = "linux")]
mod linux;
pub(crate) mod readable;
#[cfg(target_os = "linux")]
pub use linux::Desktop;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::Desktop;

#[cfg(target_os = "linux")]
mod clipboard_x11;
