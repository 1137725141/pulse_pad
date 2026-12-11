// cargo bench --bench macos_resources starts the real executable's main on
// the Cocoa main thread. Only the bench/test build contains the sampler.
#![allow(unused_imports, dead_code)] // Unit test modules also compile without a test harness.
#[cfg(target_os = "macos")]
include!("../src/main.rs");

#[cfg(not(target_os = "macos"))]
fn main() {}
