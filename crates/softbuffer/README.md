# PulsePad software surface adapter

Cargo's crates.io patch substitutes this local package for the API used by
Slint 1.12.1. Upstream [softbuffer 0.4.6](https://github.com/rust-windowing/softbuffer/tree/ad3bd6d2f930391e5840752a0f4514874821d5ea)
is a separate Git dependency. Cargo locks that exact revision. Its upstream
terms are MIT OR Apache-2.0. PulsePad selects [MIT](LICENSE-MIT) for the
upstream code and retains the upstream [Apache text](LICENSE-APACHE) as well.

The local source is a compatibility layer. On Linux, `linux.rs` delegates
visual validation, Wayland and fallback presentation to the Git dependency.
It adds reusable X11 shared memory buffers and checked completion. On macOS,
`macos.rs` and `pixels.rs` handle CoreGraphics lifetime, retained pixels and
buffer age. On Windows, `windows.rs` presents reusable DIBs via layered
windows. The local module selection and feature wiring live in `lib.rs` and
`Cargo.toml`. See the Git history of this directory for dated changes.

PulsePad's own changes are covered by the [project license](../../LICENSE).
Upstream portions retain their copyright and permission notices. Both
packages are included in the corresponding source archive, under distinct
paths. The metrics feature is for the hardware regression harness.
