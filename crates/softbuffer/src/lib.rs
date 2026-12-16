//! The small part of softbuffer 0.4 used by Slint's Winit software renderer.
//! Keep this adapter until Slint can use upstream's single-buffer CoreGraphics
//! backend (rust-windowing/softbuffer#343) with its newer pixel and stride API.

#[cfg(not(target_os = "macos"))]
pub use upstream::*;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
mod pixels;
#[cfg(target_os = "macos")]
pub use macos::*;
