// Keep the crate attribute out of the shared AppKit benchmark include.
#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]
include!("main.rs");
