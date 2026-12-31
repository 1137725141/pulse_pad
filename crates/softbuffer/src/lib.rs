//! The small part of softbuffer 0.4 used by Slint's Winit software renderer.
//! Keep this adapter until Slint can use upstream's single-buffer CoreGraphics
//! backend (rust-windowing/softbuffer#343) with its newer pixel and stride API.

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(not(any(
    windows,
    target_os = "macos",
    all(target_os = "linux", feature = "x11")
)))]
pub use upstream::*;

#[cfg(all(target_os = "linux", feature = "x11"))]
mod linux;
#[cfg(all(target_os = "linux", feature = "x11"))]
pub use linux::*;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
mod pixels;
#[cfg(target_os = "macos")]
pub use macos::*;
