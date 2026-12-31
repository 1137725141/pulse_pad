# Third-party notices for PulsePad

PulsePad uses GPL-3.0-only. See [LICENSE](LICENSE) for the complete terms,
including permission to redistribute and the warranty disclaimer.
Each component below retains its upstream terms. Names link to the
project listed in Cargo metadata, or its registry entry. Cargo.lock
records versions, registry checksums and the complete Git revision.

## Bundled material

- **KDE Wayland protocols on Linux**. Winit uses the generated blur protocol
  bindings, © 2015 Martin Gräßlin and Marco Martin. The protocol and its
  use are covered by LGPL-2.1-or-later. For the complete license open
  **wayland-protocols-plasma 0.3.8** below or in the offline notice reader.
  The matching source archive includes the original XML, the generator and
  the application sources needed to modify the protocol and relink the
  program. See [rebuilding on Linux](docs/licensing.md#linux-relinking).
- **Slint 1.12.1** © SixtyFPS GmbH. PulsePad selects GPL-3.0-only for the
  linked runtime and the corresponding Slint tools. See the [upstream policy](https://github.com/slint-ui/slint/blob/v1.12.1/LICENSE.md).
  Independent helper crates retain the selected terms listed below.
- **Slint resources** follow the [v1.12.1 attribution map](https://github.com/slint-ui/slint/blob/v1.12.1/REUSE.toml).
  PulsePad selects Fluent Dark. Fluent widget icons are © Microsoft
  Corporation (MIT). The compiler source
  package also carries Material Icons (Apache-2.0), Cosmic Icons by System76
  ([CC-BY-SA-4.0](https://github.com/pop-os/cosmic-icons)), the unmodified MadeWithSlint marks © SixtyFPS GmbH
  (CC-BY-ND-4.0). Slint Common carries DejaVu Sans (DejaVu Font Authors,
  Bitstream Vera terms). The inactive LinuxKMS backend has a pointer by
  © 2018 Dave Gandy & Fork Awesome (MIT). See the compiler, common and
  LinuxKMS rows for their texts.
- **Noto Sans CJK SC 2.004**, Regular and Medium, © 2014–2021 Adobe,
  Copyright 2010–2012 Google Corporation. [Upstream](https://github.com/notofonts/noto-cjk)
  · [copyright and SIL OFL 1.1](ui/assets/OFL.txt). PulsePad UI, Medium,
  Captions, Reading and Notes are renamed subsets or converted bitmap
  faces. Reading includes the 22 px interface subset in reading-extra.a8.
  The build creates signed-distance masks. All five retain the OFL.
- **Cantarell Regular 0.05** in sctk-adwaita, © Understanding Limited and
  Jakub Steiner, remains under SIL OFL 1.1. Three glyphs were rasterized
  into credits.a8 for the offline reader. See that package's text IDs.
- **Image codecs and filters**. This software is based in part on the work
  of the Independent JPEG Group. The image crate contains a Rust translation
  from IJG 9a. The resvg entry also includes Pascal Getreuer's simplified
  BSD notice for Gaussian convolution. See the corresponding source files.
- **softbuffer 0.4.6** © 2022 Kirill Chibisov, MIT option, Git revision
  `ad3bd6d2f930391e5840752a0f4514874821d5ea`. The [local adapter](crates/softbuffer/README.md)
  documents the separate Linux, AppKit and Windows presentation changes.
- **Protocol and data files** include individual Wayland author and permission
  notices, Unicode data, CCADB-derived root data and the component notices
  for ring. The selected column describes each crate's top-level choice.
  Additional terms for individual files accompany those choices. The KDE
  protocol XML used by wayland-protocols-plasma includes LGPL-2.1-or-later,
  MIT-CMU, BSD-3-Clause and MIT notices. That row also preserves the
  Weston 1.5.0 terms for the fullscreen-shell protocol by Jason Ekstrand.
  Winit and cursor-icon incorporate
  W3C material. Winit documentation also includes CC-BY-SA-4.0 keyboard
  artwork. MPL-2.0 applies to the WebAssembly polyfill and is retained for
  the rounded header implementation in sctk-adwaita, which credits
  [snui](https://gitlab.com/snakedye/snui/-/tree/2c79e2e73a1d15dd6180262d57c155cf2b52e1f3).
  The unmodified sctk-adwaita/src/lib.rs is available under MPL-2.0 as
  part of the larger GPL work. The source download for this exact release
  contains both files under vendor, together with their original notices.
- **Additional terms**. The simd_helpers author explicitly includes
  0.1.0 and its generated code under MIT. drm-fourcc includes definitions
  from the Linux DRM header (Intel Corporation). The libfuzzer-sys
  package includes unmodified [compiler-rt files](https://github.com/llvm/llvm-project/tree/ab51eccf88f5321e7c60591c5546b254b6afab99/compiler-rt/lib/fuzzer).
  For these we retain Apache-2.0 WITH LLVM-exception together with
  the legacy NCSA terms, the compiler-rt notice and credits. Its Rust
  wrapper uses the MIT option. objc2 0.6.1 credits the Rust Project
  Contributors for [the OS version code](https://github.com/rust-lang/rust/pull/138944)
  and [objrs](https://gitlab.com/objrs/objrs/-/tree/b4f6598696b3fa622e6fddce7aff281770b0a8c2)
  for its no-prelude test. Both MIT notices appear in the objc2 entry.
- **Apple bindings**. We select MIT for the Rust interfaces. The source
  archive omits API prose from generated framework bindings and retains
  declarations, generator headers, attribution and the upstream SDK caveat.
  Building for macOS requires a separately obtained Xcode SDK.
- **dispatch 0.2.0**. The MIT credit to Steven Sheldon is supplied from
  the crate author's name and license in the published Cargo manifest.
- **PulsePad artwork**. The application icon, tray artwork and UI symbols
  are tracked individually in the [asset inventory](LICENSES/review.json).
  The project owner confirmed the in-house design of the SVG, PNG and ICO
  assets on 2026-12-30. These project graphics are covered by GPL-3.0-only.
  The documentation screenshots show the same artwork.

## Index

NOTICE marks reviewed distribution decisions with residual provenance
questions documented in [the audit](docs/licensing.md). A pending REVIEW
or a BLOCKED item prevents release.

[Collected texts and copyright notices](LICENSES/third-party.txt) are keyed
by the first twelve hexadecimal digits of their SHA-256. GPL points to
[LICENSE](LICENSE). The same texts are available offline in Settings → About
PulsePad. See [license notes](docs/licensing.md) for evidence, open questions,
asset origins and corresponding source instructions.

Uppercase L, M and W denote normal, non-procedural-macro dependency paths for
Linux, macOS and Windows. Lowercase denotes build or macro use only on that
platform. An asterisk denotes test-only use. A dash marks a locked package
outside these builds. These are conservative source and notice boundaries.
Link-time optimization can remove unused code. “Direct” includes build and
development edges. The index preserves additional notices from individual
files even where Cargo lists a single license.
