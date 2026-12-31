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

| Component | Scope | Declared | Selected | Text IDs | Review |
| --- | --- | --- | --- | --- | --- |
| [ab_glyph 0.2.29](https://github.com/alexheretic/ab-glyph) | L | Apache-2.0 | Apache-2.0 | 4bf96504d6e8 6dc0e068dcf3 | PASS |
| [ab_glyph_rasterizer 0.1.8](https://github.com/alexheretic/ab-glyph) | L | Apache-2.0 | Apache-2.0 | 91becab400c2 6dc0e068dcf3 | PASS |
| [adler2 2.0.1](https://github.com/oyvindln/adler2) | LMW | 0BSD OR MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [ahash 0.8.12](https://github.com/tkaitchuck/ahash) | L | MIT OR Apache-2.0 | MIT | d03325792f3d | PASS |
| [aho-corasick 1.1.3](https://github.com/BurntSushi/aho-corasick) | - | Unlicense OR MIT | MIT | 65314a6c9668 154c1af2b38e | PASS |
| [aligned-vec 0.6.4](https://github.com/sarah-ek/aligned-vec/) | lmw | MIT | MIT | f3d5a6ab65e6 | PASS |
| [allocator-api2 0.2.21](https://github.com/zakarumych/allocator-api2) | LMW | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [android-activity 0.6.0](https://github.com/rust-mobile/android-activity) | - | MIT OR Apache-2.0 | MIT | db7f7af795f9 4bf96504d6e8 1847e0e06981 | PASS |
| [android-properties 0.2.2](https://github.com/miklelappo/android-properties) | - | MIT | MIT | 2493da6dbf29 | PASS |
| [android-tzdata 0.1.1](https://github.com/RumovZ/android-tzdata) | - | MIT OR Apache-2.0 | MIT | a406579cd136 | PASS |
| [android_system_properties 0.1.5](https://github.com/nical/android_system_properties) | - | MIT/Apache-2.0 | MIT | af6e2a74133b | PASS |
| [anyhow 1.0.98](https://github.com/dtolnay/anyhow) | lmw | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [arbitrary 1.4.1](https://github.com/rust-fuzz/arbitrary/) | - | MIT OR Apache-2.0 | MIT | 66a2ea9ed607 | PASS |
| [arg_enum_proc_macro 0.3.4](https://github.com/lu-zero/arg_enum_proc_macro) | lmw | MIT | MIT | d35b20f68e40 | PASS |
| [arrayref 0.3.9](https://github.com/droundy/arrayref) | LMW | BSD-2-Clause | BSD-2-Clause | 112d1beb5fcb | PASS |
| [arrayvec 0.7.6](https://github.com/bluss/arrayvec) | LMW | MIT OR Apache-2.0 | MIT | 92c666480f81 | PASS |
| [as-raw-xcb-connection 1.0.1](https://github.com/psychon/as-raw-xcb-connection) | L | MIT OR Apache-2.0 | MIT | 5de94d6e6075 | PASS |
| [async-broadcast 0.7.2](https://github.com/smol-rs/async-broadcast) | L | MIT OR Apache-2.0 | MIT | 48d36a6709db | PASS |
| [async-channel 2.3.1](https://github.com/smol-rs/async-channel) | L | Apache-2.0 OR MIT | MIT | 30fefc3a7d6a | PASS |
| [async-executor 1.13.2](https://github.com/smol-rs/async-executor) | L | Apache-2.0 OR MIT | MIT | 30fefc3a7d6a | PASS |
| [async-io 2.4.1](https://github.com/smol-rs/async-io) | L | Apache-2.0 OR MIT | MIT | 30fefc3a7d6a | PASS |
| [async-lock 3.4.0](https://github.com/smol-rs/async-lock) | L | Apache-2.0 OR MIT | MIT | 30fefc3a7d6a | PASS |
| [async-process 2.3.1](https://github.com/smol-rs/async-process) | L | Apache-2.0 OR MIT | MIT | 30fefc3a7d6a | PASS |
| [async-recursion 1.1.1](https://github.com/dcchut/async-recursion) | - | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [async-signal 0.2.11](https://github.com/smol-rs/async-signal) | L | Apache-2.0 OR MIT | MIT | 30fefc3a7d6a | PASS |
| [async-task 4.7.1](https://github.com/smol-rs/async-task) | L | Apache-2.0 OR MIT | MIT | 30fefc3a7d6a | PASS |
| [async-trait 0.1.88](https://github.com/dtolnay/async-trait) | l | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [atomic-waker 1.1.2](https://github.com/smol-rs/atomic-waker) | L | Apache-2.0 OR MIT | MIT | 30fefc3a7d6a 20746cc8a2fd | PASS |
| [auto_enums 0.8.7](https://github.com/taiki-e/auto_enums) | lmw | Apache-2.0 OR MIT | MIT | 30fefc3a7d6a | PASS |
| [autocfg 1.5.0](https://github.com/cuviper/autocfg) | lmw | Apache-2.0 OR MIT | MIT | 99afaa30c178 | PASS |
| [av1-grain 0.2.4](https://github.com/rust-av/av1-grain) | lmw | BSD-2-Clause | BSD-2-Clause | c65bfe3f2047 | PASS |
| [avif-serialize 0.8.4](https://github.com/kornelski/avif-serialize) | lmw | BSD-3-Clause | BSD-3-Clause | a0d6ea9932a4 | PASS |
| [base64 0.22.1](https://github.com/marshallpierce/rust-base64) | LMW | MIT OR Apache-2.0 | MIT | 6a8da4c78c72 | PASS |
| [bindgen 0.71.1](https://github.com/rust-lang/rust-bindgen) | - | BSD-3-Clause | BSD-3-Clause | 0f3a69e2be47 | PASS |
| [bit_field 0.10.2](https://github.com/phil-opp/rust-bit-field) | lmw | Apache-2.0/MIT | MIT | 3e772b508808 | PASS |
| [bitflags 1.3.2](https://github.com/bitflags/bitflags) | LMW | MIT/Apache-2.0 | MIT | 14435fbcd271 | PASS |
| [bitflags 2.9.1](https://github.com/bitflags/bitflags) | LMW | MIT OR Apache-2.0 | MIT | 14435fbcd271 | PASS |
| [bitstream-io 2.6.0](https://github.com/tuffy/bitstream-io) | lmw | MIT/Apache-2.0 | MIT | 39cf2da102e4 | PASS |
| [block-buffer 0.10.4](https://github.com/RustCrypto/utils) | LMW | MIT OR Apache-2.0 | MIT | 5ff5253f2cb9 | PASS |
| [block2 0.5.1](https://github.com/madsmtm/objc2) | M | MIT | MIT | 20712cc56fa0 1aa0a3422448 | PASS |
| [block2 0.6.1](https://github.com/madsmtm/objc2) | M | MIT | MIT | 20712cc56fa0 1aa0a3422448 | PASS |
| [blocking 1.6.1](https://github.com/smol-rs/blocking) | L | Apache-2.0 OR MIT | MIT | 30fefc3a7d6a | PASS |
| [borsh 1.5.7](https://github.com/near/borsh-rs) | - | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [built 0.7.7](https://github.com/lukaslueg/built) | lmw | MIT | MIT | 20005777a5fe | PASS |
| [bumpalo 3.19.0](https://github.com/fitzgen/bumpalo) | - | MIT OR Apache-2.0 | MIT | 5662394bebb1 | PASS |
| [by_address 1.2.1](https://github.com/mbrubeck/by_address) | lmw | MIT OR Apache-2.0 | MIT | 44739c315806 | PASS |
| [bytemuck 1.23.1](https://github.com/Lokathor/bytemuck) | LMW | Zlib OR Apache-2.0 OR MIT | MIT | dfbd1c2a36dc | PASS |
| [bytemuck_derive 1.8.1](https://github.com/Lokathor/bytemuck) | lmw | Zlib OR Apache-2.0 OR MIT | MIT | dfbd1c2a36dc | PASS |
| [byteorder 1.5.1](https://github.com/BurntSushi/byteorder) | LMW | Unlicense OR MIT | MIT | 65314a6c9668 154c1af2b38e | PASS |
| [byteorder-lite 0.1.0](https://github.com/image-rs/byteorder-lite) | LMW | Unlicense OR MIT | MIT | 154c1af2b38e | PASS |
| [bytes 1.10.1](https://github.com/tokio-rs/bytes) | LMW | MIT | MIT | 51f778ffff2c | PASS |
| [calloop 0.13.0](https://github.com/Smithay/calloop) | L | MIT | MIT | 13c0147abe1c | PASS |
| [calloop 0.14.2](https://github.com/Smithay/calloop) | - | MIT | MIT | 13c0147abe1c | PASS |
| [calloop-wayland-source 0.3.0](https://github.com/smithay/calloop-wayland-source) | L | MIT | MIT | e7ed841a425b | PASS |
| [cc 1.2.27](https://github.com/rust-lang/cc-rs) | lmw | MIT OR Apache-2.0 | MIT | 84e1bbfebd74 | PASS |
| [cesu8 1.1.0](https://github.com/emk/cesu8-rs) | - | Apache-2.0/MIT | MIT | 9691fb0518c7 | PASS |
| [cexpr 0.6.0](https://github.com/jethrogb/rust-cexpr) | - | Apache-2.0/MIT | MIT | bd06f57a824a | PASS |
| [cfg-expr 0.15.8](https://github.com/EmbarkStudios/cfg-expr) | - | MIT OR Apache-2.0 | MIT | 6d182023b788 | PASS |
| [cfg-if 1.0.1](https://github.com/rust-lang/cfg-if) | LMW | MIT OR Apache-2.0 | MIT | 84e1bbfebd74 | PASS |
| [cfg_aliases 0.2.1](https://github.com/katharostech/cfg_aliases) | lmw | MIT | MIT | 48513346d335 bc56efd19e4d | PASS |
| [cgl 0.3.2](https://github.com/servo/cgl-rs) | - | MIT / Apache-2.0 | MIT | 537db9073524 3bfacc197ff2 | PASS |
| [chrono 0.4.41](https://github.com/chronotope/chrono) | LMW | MIT OR Apache-2.0 | MIT | 3a678ce5e12f | PASS |
| [clang-sys 1.8.1](https://github.com/KyleMayes/clang-sys) | - | Apache-2.0 | Apache-2.0 | 283ea6cc2997 6dc0e068dcf3 | PASS |
| [clipboard-win 5.4.0](https://github.com/DoumanAsh/clipboard-win) | W | BSL-1.0 | BSL-1.0 | 8d8291caf1ce | PASS |
| [clru 0.6.2](https://github.com/marmeladema/clru-rs) | LMW | MIT | MIT | 0cf169dd3aef | PASS |
| [codemap 0.1.3](https://github.com/kevinmehall/codemap) | lmw | MIT/Apache-2.0 | MIT | d9652467fdd5 | PASS |
| [codemap-diagnostic 0.1.2](https://github.com/kevinmehall/codemap-diagnostic) | lmw | MIT/Apache-2.0 | MIT | 6f4fc6c739e6 | PASS |
| [color_quant 1.1.0](https://github.com/image-rs/color_quant) | LMW | MIT | MIT | a24abca538cd 67732f0b6970 | PASS |
| [combine 4.6.7](https://github.com/Marwes/combine) | - | MIT | MIT | a8d7d8157c71 | PASS |
| [concurrent-queue 2.5.0](https://github.com/smol-rs/concurrent-queue) | L | Apache-2.0 OR MIT | MIT | 30fefc3a7d6a | PASS |
| [const-field-offset 0.1.5](https://github.com/slint-ui/slint) | LMW | MIT OR Apache-2.0 | MIT | c274f80372d9 c3b1b78bc8bd 03166c5c9659 | PASS |
| [const-field-offset-macro 0.1.5](https://github.com/slint-ui/slint) | lmw | MIT OR Apache-2.0 | MIT | b295617ffe57 03166c5c9659 | PASS |
| [copypasta 0.10.2](https://github.com/alacritty/copypasta) | LMW | MIT / Apache-2.0 | MIT | 6dc0e068dcf3 acee26f04302 | PASS |
| [core-foundation 0.10.1](https://github.com/servo/core-foundation-rs) | - | MIT OR Apache-2.0 | MIT | 3bfacc197ff2 | PASS |
| [core-foundation 0.9.4](https://github.com/servo/core-foundation-rs) | M | MIT OR Apache-2.0 | MIT | 3bfacc197ff2 | PASS |
| [core-foundation-sys 0.8.7](https://github.com/servo/core-foundation-rs) | M | MIT OR Apache-2.0 | MIT | 3bfacc197ff2 | PASS |
| [core-graphics 0.23.2](https://github.com/servo/core-foundation-rs) | M | MIT OR Apache-2.0 | MIT | 537db9073524 3bfacc197ff2 | PASS |
| [core-graphics 0.24.0](https://github.com/servo/core-foundation-rs) | - | MIT OR Apache-2.0 | MIT | 537db9073524 3bfacc197ff2 | PASS |
| [core-graphics-types 0.1.3](https://github.com/servo/core-foundation-rs) | M | MIT OR Apache-2.0 | MIT | 3bfacc197ff2 | PASS |
| [core-graphics-types 0.2.0](https://github.com/servo/core-foundation-rs) | - | MIT OR Apache-2.0 | MIT | 3bfacc197ff2 | PASS |
| [core_maths 0.1.1](https://github.com/robertbastian/core_maths) | LMW | MIT | MIT | 9ebf8c4cc0b7 | PASS |
| [countme 3.0.1](https://github.com/matklad/countme) | lmw | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [cpufeatures 0.2.17](https://github.com/RustCrypto/utils) | LMW | MIT OR Apache-2.0 | MIT | 6334e52844d6 | PASS |
| [crc32fast 1.4.2](https://github.com/srijs/rust-crc32fast) | LMW | MIT OR Apache-2.0 | MIT | 9599127e421e | PASS |
| [critical-section 1.2.0](https://github.com/rust-embedded/critical-section) | LMW | MIT OR Apache-2.0 | MIT | 371764961047 | PASS |
| [crossbeam-channel 0.5.15](https://github.com/crossbeam-rs/crossbeam) | MW | MIT OR Apache-2.0 | MIT | 5a7d13c6710c d10fa7c720bc | PASS |
| [crossbeam-deque 0.8.6](https://github.com/crossbeam-rs/crossbeam) | lmw | MIT OR Apache-2.0 | MIT | 5a7d13c6710c | PASS |
| [crossbeam-epoch 0.9.18](https://github.com/crossbeam-rs/crossbeam) | lmw | MIT OR Apache-2.0 | MIT | 5a7d13c6710c | PASS |
| [crossbeam-utils 0.8.21](https://github.com/crossbeam-rs/crossbeam) | LMW | MIT OR Apache-2.0 | MIT | 5a7d13c6710c | PASS |
| [crunchy 0.2.4](https://github.com/eira-fransham/crunchy) | - | MIT | MIT | e35e8f8a37b5 | PASS |
| [crypto-common 0.1.7](https://github.com/RustCrypto/traits) | LMW | MIT OR Apache-2.0 | MIT | 692b1604961d | PASS |
| [ctor-lite 0.1.0](https://codeberg.org/notgull/ctor-lite) | L | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [cursor-icon 1.2.0](https://github.com/rust-windowing/cursor-icon) | LMW | MIT OR Apache-2.0 OR Zlib | MIT | 0e4063eaaed0 04aa40d08175 | PASS |
| [data-url 0.3.1](https://github.com/servo/rust-url) | LMW | MIT OR Apache-2.0 | MIT | 270843d81871 | PASS |
| [derive_more 2.0.1](https://github.com/JelteF/derive_more) | LMW | MIT | MIT | 4a4d43f3f90d | PASS |
| [derive_more-impl 2.0.1](https://github.com/JelteF/derive_more) | lmw | MIT | MIT | 4a4d43f3f90d | PASS |
| [derive_utils 0.15.0](https://github.com/taiki-e/derive_utils) | lmw | Apache-2.0 OR MIT | MIT | 30fefc3a7d6a | PASS |
| [digest 0.10.7](https://github.com/RustCrypto/traits) | LMW | MIT OR Apache-2.0 | MIT | 9c5127ab88e8 | PASS |
| [dispatch 0.2.0](https://github.com/SSheldon/rust-dispatch) | M | MIT | MIT | 20712cc56fa0 | NOTICE |
| [dispatch2 0.3.0](https://github.com/madsmtm/objc2) | - | Zlib OR Apache-2.0 OR MIT | MIT | 20712cc56fa0 1aa0a3422448 | NOTICE |
| [displaydoc 0.2.5](https://github.com/yaahc/displaydoc) | lmw | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [dlib 0.5.2](https://github.com/elinorbgr/dlib) | L | MIT | MIT | 10e5daea68c3 | PASS |
| [downcast-rs 1.2.1](https://github.com/marcianx/downcast-rs) | L | MIT/Apache-2.0 | MIT | 32979a7dea17 | PASS |
| [dpi 0.1.2](https://github.com/rust-windowing/winit) | LMW | Apache-2.0 AND MIT | Apache-2.0 AND MIT | 6dc0e068dcf3 e07664cb9e31 | PASS |
| [drm 0.14.1](https://github.com/Smithay/drm-rs) | - | MIT | MIT | 30fefc3a7d6a | PASS |
| [drm-ffi 0.9.0](https://github.com/Smithay/drm-rs) | - | MIT | MIT | 30fefc3a7d6a | PASS |
| [drm-fourcc 2.2.0](https://github.com/danielzfranklin/drm-fourcc-rs) | - | MIT | MIT | 30fefc3a7d6a 007d4824f8df 7044ec53fd65 | PASS |
| [drm-sys 0.8.0](https://github.com/Smithay/drm-rs) | - | MIT | MIT | 30fefc3a7d6a | PASS |
| [either 1.15.0](https://github.com/rayon-rs/either) | lmw | MIT OR Apache-2.0 | MIT | fdd1c2117bcf | PASS |
| [endi 1.1.0](https://github.com/zeenix/endi) | L | MIT | MIT | 30fefc3a7d6a | PASS |
| [enumflags2 0.7.12](https://github.com/meithecatte/enumflags2) | L | MIT OR Apache-2.0 | MIT | de561d2b653a | PASS |
| [enumflags2_derive 0.7.12](https://github.com/meithecatte/enumflags2) | l | MIT OR Apache-2.0 | MIT | 12a9724e2927 | PASS |
| [equator 0.4.2](https://github.com/sarah-ek/equator/) | lmw | MIT | MIT | fcda9ee8d6c9 | PASS |
| [equator-macro 0.4.2](https://github.com/sarah-ek/equator/) | lmw | MIT | MIT | fcda9ee8d6c9 | PASS |
| [equivalent 1.0.2](https://github.com/indexmap-rs/equivalent) | LMW | Apache-2.0 OR MIT | MIT | 4428cd87371a | PASS |
| [errno 0.3.13](https://github.com/lambda-fairy/rust-errno) | M | MIT OR Apache-2.0 | MIT | 7f91c2a4eddb | PASS |
| [error-code 3.3.2](https://github.com/DoumanAsh/error-code) | W | BSL-1.0 | BSL-1.0 | 8d8291caf1ce | PASS |
| [euclid 0.22.11](https://github.com/servo/euclid) | LMW | MIT OR Apache-2.0 | MIT | 537db9073524 3bfacc197ff2 | PASS |
| [event-listener 5.4.0](https://github.com/smol-rs/event-listener) | L | Apache-2.0 OR MIT | MIT | 30fefc3a7d6a | PASS |
| [event-listener-strategy 0.5.4](https://github.com/smol-rs/event-listener-strategy) | L | Apache-2.0 OR MIT | MIT | 30fefc3a7d6a | PASS |
| [exr 1.73.0](https://github.com/johannesvollmer/exrs) | lmw | BSD-3-Clause | BSD-3-Clause | 330abe188e3a | PASS |
| [fastrand 2.3.0](https://github.com/smol-rs/fastrand) | LMW | Apache-2.0 OR MIT | MIT | 30fefc3a7d6a | PASS |
| [fdeflate 0.3.7](https://github.com/image-rs/fdeflate) | LMW | MIT OR Apache-2.0 | MIT | 77949ead506e | PASS |
| [field-offset 0.3.6](https://github.com/Diggsey/rust-field-offset) | LMW | MIT OR Apache-2.0 | MIT | f4bc3f3c5bfd | PASS |
| [filetime 0.2.25](https://github.com/alexcrichton/filetime) | - | MIT/Apache-2.0 | MIT | 84e1bbfebd74 | PASS |
| [flate2 1.1.2](https://github.com/rust-lang/flate2-rs) | LMW | MIT OR Apache-2.0 | MIT | e8bac4ebed6c | PASS |
| [float-cmp 0.9.0](https://github.com/mikedilger/float-cmp) | LMW | MIT | MIT | f0736819cfc3 | PASS |
| [foldhash 0.1.5](https://github.com/orlp/foldhash) | LMW | Zlib | Zlib | b1181a40b2a7 | PASS |
| [fontconfig-parser 0.5.8](https://github.com/Riey/fontconfig-parser) | Lmw | MIT | MIT | d8760bc3517a | PASS |
| [fontdb 0.23.0](https://github.com/RazrFalcon/fontdb) | LMW | MIT | MIT | c80c671db143 | PASS |
| [fontdue 0.9.3](https://github.com/mooman219/fontdue) | LMW | MIT OR Apache-2.0 OR Zlib | MIT | cbe017adcfca a8b05f567483 42926e590380 255e14ff7469 | PASS |
| [foreign-types 0.5.0](https://github.com/sfackler/foreign-types) | M | MIT/Apache-2.0 | MIT | c9067b1cc20b | PASS |
| [foreign-types-macros 0.2.3](https://github.com/sfackler/foreign-types) | m | MIT/Apache-2.0 | MIT | c9067b1cc20b | PASS |
| [foreign-types-shared 0.3.1](https://github.com/sfackler/foreign-types) | M | MIT/Apache-2.0 | MIT | c9067b1cc20b | PASS |
| [form_urlencoded 1.2.1](https://github.com/servo/rust-url) | lmw | MIT OR Apache-2.0 | MIT | 33ed9a8ecf55 | PASS |
| [futures 0.3.31](https://github.com/rust-lang/futures-rs) | L | MIT OR Apache-2.0 | MIT | b420d8add23b | PASS |
| [futures-channel 0.3.31](https://github.com/rust-lang/futures-rs) | L | MIT OR Apache-2.0 | MIT | b420d8add23b ee7ca69b38c6 | PASS |
| [futures-core 0.3.31](https://github.com/rust-lang/futures-rs) | L | MIT OR Apache-2.0 | MIT | b420d8add23b | PASS |
| [futures-executor 0.3.31](https://github.com/rust-lang/futures-rs) | L | MIT OR Apache-2.0 | MIT | b420d8add23b | PASS |
| [futures-io 0.3.31](https://github.com/rust-lang/futures-rs) | L | MIT OR Apache-2.0 | MIT | b420d8add23b | PASS |
| [futures-lite 2.6.0](https://github.com/smol-rs/futures-lite) | L | Apache-2.0 OR MIT | MIT | 30fefc3a7d6a 20746cc8a2fd | PASS |
| [futures-macro 0.3.31](https://github.com/rust-lang/futures-rs) | l | MIT OR Apache-2.0 | MIT | b420d8add23b | PASS |
| [futures-sink 0.3.31](https://github.com/rust-lang/futures-rs) | L | MIT OR Apache-2.0 | MIT | b420d8add23b | PASS |
| [futures-task 0.3.31](https://github.com/rust-lang/futures-rs) | L | MIT OR Apache-2.0 | MIT | b420d8add23b | PASS |
| [futures-util 0.3.31](https://github.com/rust-lang/futures-rs) | L | MIT OR Apache-2.0 | MIT | b420d8add23b | PASS |
| [generic-array 0.14.7](https://github.com/fizyk20/generic-array) | LMW | MIT | MIT | ad4fcfaf8d5b | PASS |
| [gethostname 0.4.3](https://github.com/swsnr/gethostname.rs) | - | Apache-2.0 | Apache-2.0 | 954f335b8baf 6dc0e068dcf3 | PASS |
| [getrandom 0.2.16](https://github.com/rust-random/getrandom) | LMW | MIT OR Apache-2.0 | MIT | 478d530cbce7 | PASS |
| [getrandom 0.3.3](https://github.com/rust-random/getrandom) | LMW | MIT OR Apache-2.0 | MIT | 73af2019a565 | PASS |
| [gif 0.13.3](https://github.com/image-rs/image-gif) | LMW | MIT OR Apache-2.0 | MIT | 1b6f7ab81ae2 | PASS |
| [gl_generator 0.14.0](https://github.com/brendanzab/gl-rs/) | - | Apache-2.0 | Apache-2.0 | 6dc0e068dcf3 | PASS |
| [glob 0.3.2](https://github.com/rust-lang/glob) | - | MIT OR Apache-2.0 | MIT | 14435fbcd271 | PASS |
| [glow 0.16.0](https://github.com/grovesNL/glow) | - | MIT OR Apache-2.0 OR Zlib | MIT | 30fefc3a7d6a | PASS |
| [glutin 0.32.3](https://github.com/rust-windowing/glutin) | - | Apache-2.0 | Apache-2.0 | 1fc3bc7f4a1b 6dc0e068dcf3 | PASS |
| [glutin-winit 0.5.0](https://github.com/rust-windowing/glutin) | - | MIT | MIT | 77ef4dd0b88b | PASS |
| [glutin_egl_sys 0.7.1](https://github.com/rust-windowing/glutin) | - | Apache-2.0 | Apache-2.0 | 1fc3bc7f4a1b 6dc0e068dcf3 | PASS |
| [glutin_glx_sys 0.6.1](https://github.com/rust-windowing/glutin) | - | Apache-2.0 | Apache-2.0 | 1fc3bc7f4a1b 6dc0e068dcf3 | PASS |
| [glutin_wgl_sys 0.6.1](https://github.com/rust-windowing/glutin) | - | Apache-2.0 | Apache-2.0 | 1fc3bc7f4a1b 6dc0e068dcf3 | PASS |
| [half 2.6.0](https://github.com/VoidStarKat/half-rs) | lmw | MIT OR Apache-2.0 | MIT | 1847e0e06981 | PASS |
| [hashbrown 0.14.5](https://github.com/rust-lang/hashbrown) | lmw | MIT OR Apache-2.0 | MIT | ae9791f02f2b | PASS |
| [hashbrown 0.15.4](https://github.com/rust-lang/hashbrown) | LMW | MIT OR Apache-2.0 | MIT | ae9791f02f2b | PASS |
| [heck 0.5.0](https://github.com/withoutboats/heck) | lmw | MIT OR Apache-2.0 | MIT | 033a9383ff21 | PASS |
| [hermit-abi 0.3.9](https://github.com/hermit-os/hermit-rs) | - | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [hermit-abi 0.5.2](https://github.com/hermit-os/hermit-rs) | - | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [hex 0.4.3](https://github.com/KokaKiwi/rust-hex) | L | MIT OR Apache-2.0 | MIT | 9dde4a6ad496 | PASS |
| [http 1.6.0](https://github.com/hyperium/http) | LMW | MIT OR Apache-2.0 | MIT | f47894ff9c86 | PASS |
| [httparse 1.10.1](https://github.com/seanmonstar/httparse) | direct LMW | MIT OR Apache-2.0 | MIT | 8502803cebb3 | PASS |
| [i-slint-backend-linuxkms 1.12.1](https://github.com/slint-ui/slint) | - | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | GPL-3.0-only | GPL c3b1b78bc8bd 03166c5c9659 | PASS |
| [i-slint-backend-selector 1.12.1](https://github.com/slint-ui/slint) | LMW | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | GPL-3.0-only | GPL 03166c5c9659 | PASS |
| [i-slint-backend-winit 1.12.1](https://github.com/slint-ui/slint) | LMW | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | GPL-3.0-only | GPL 03166c5c9659 | PASS |
| [i-slint-common 1.12.1](https://github.com/slint-ui/slint) | LMW | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | GPL-3.0-only | GPL 0c9541c9d6fb 03166c5c9659 | PASS |
| [i-slint-compiler 1.12.1](https://github.com/slint-ui/slint) | lmw | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | GPL-3.0-only | GPL c274f80372d9 0272fc6a6b6c c3b1b78bc8bd 03166c5c9659 56694295348e d2773ab0b396 | PASS |
| [i-slint-core 1.12.1](https://github.com/slint-ui/slint) | LMW | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | GPL-3.0-only | GPL 03166c5c9659 | PASS |
| [i-slint-core-macros 1.12.1](https://github.com/slint-ui/slint) | lmw | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | GPL-3.0-only | GPL 03166c5c9659 | PASS |
| [i-slint-renderer-skia 1.12.1](https://github.com/slint-ui/slint) | - | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | GPL-3.0-only | GPL 03166c5c9659 | PASS |
| [iana-time-zone 0.1.63](https://github.com/strawlab/iana-time-zone) | LM | MIT OR Apache-2.0 | MIT | 3444712f3370 | PASS |
| [iana-time-zone-haiku 0.1.2](https://github.com/strawlab/iana-time-zone) | - | MIT OR Apache-2.0 | MIT | 3444712f3370 | PASS |
| [icu_collections 2.0.0](https://github.com/unicode-org/icu4x) | lmw | Unicode-3.0 | Unicode-3.0 | cde87abe221f | PASS |
| [icu_locale_core 2.0.0](https://github.com/unicode-org/icu4x) | lmw | Unicode-3.0 | Unicode-3.0 | cde87abe221f | PASS |
| [icu_normalizer 2.0.0](https://github.com/unicode-org/icu4x) | lmw | Unicode-3.0 | Unicode-3.0 | cde87abe221f | PASS |
| [icu_normalizer_data 2.0.0](https://github.com/unicode-org/icu4x) | lmw | Unicode-3.0 | Unicode-3.0 | cde87abe221f | PASS |
| [icu_properties 2.0.1](https://github.com/unicode-org/icu4x) | lmw | Unicode-3.0 | Unicode-3.0 | cde87abe221f | PASS |
| [icu_properties_data 2.0.1](https://github.com/unicode-org/icu4x) | lmw | Unicode-3.0 | Unicode-3.0 | cde87abe221f | PASS |
| [icu_provider 2.0.0](https://github.com/unicode-org/icu4x) | lmw | Unicode-3.0 | Unicode-3.0 | cde87abe221f | PASS |
| [idna 1.0.3](https://github.com/servo/rust-url/) | lmw | MIT OR Apache-2.0 | MIT | 270843d81871 | PASS |
| [idna_adapter 1.2.1](https://github.com/hsivonen/idna_adapter) | lmw | Apache-2.0 OR MIT | MIT | 0d8a0aecbcba | PASS |
| [image 0.25.6](https://github.com/image-rs/image) | LMW | MIT OR Apache-2.0 | MIT | 77949ead506e 70beec137e6a 1439254e9865 | PASS |
| [image-webp 0.2.3](https://github.com/image-rs/image-webp) | LMW | MIT OR Apache-2.0 | MIT | 77949ead506e | PASS |
| [imagesize 0.13.0](https://github.com/Roughsketch/imagesize) | LMW | MIT | MIT | 46404bc95dfc | PASS |
| [imgref 1.11.0](https://github.com/kornelski/imgref) | LMW | CC0-1.0 OR Apache-2.0 | Apache-2.0 | 283ea6cc2997 6d489af62926 6dc0e068dcf3 | PASS |
| [indexmap 2.9.0](https://github.com/indexmap-rs/indexmap) | LMW | Apache-2.0 OR MIT | MIT | 4f2ac128e429 | PASS |
| [input 0.9.1](https://github.com/Drakulix/input.rs) | - | MIT | MIT | e1926b3d9f1e | PASS |
| [input-sys 1.18.0](https://github.com/Drakulix/input.rs/tree/master/input-sys) | - | MIT | MIT | e1926b3d9f1e 6f61efa233d2 | PASS |
| [integer-sqrt 0.1.5](https://github.com/derekdreery/integer-sqrt-rs) | LMW | Apache-2.0/MIT | MIT | 12449c18ac42 | PASS |
| [interpolate_name 0.2.4](https://github.com/lu-zero/interpolate_name) | - | MIT | MIT | d35b20f68e40 | PASS |
| [io-lifetimes 1.0.11](https://github.com/sunfishcode/io-lifetimes) | - | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | MIT | ced9d1e3612f 30fefc3a7d6a | PASS |
| [itertools 0.12.1](https://github.com/rust-itertools/itertools) | lmw | MIT OR Apache-2.0 | MIT | fdd1c2117bcf | PASS |
| [itertools 0.13.0](https://github.com/rust-itertools/itertools) | - | MIT OR Apache-2.0 | MIT | fdd1c2117bcf | PASS |
| [itertools 0.14.0](https://github.com/rust-itertools/itertools) | lmw | MIT OR Apache-2.0 | MIT | fdd1c2117bcf | PASS |
| [itoa 1.0.15](https://github.com/dtolnay/itoa) | LMW | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [jni 0.21.1](https://github.com/jni-rs/jni-rs) | - | MIT/Apache-2.0 | MIT | 6c1dcd86d8ae | PASS |
| [jni-sys 0.3.0](https://github.com/sfackler/rust-jni-sys) | - | MIT/Apache-2.0 | MIT | 3a771adcf280 | PASS |
| [jobserver 0.1.33](https://github.com/rust-lang/jobserver-rs) | - | MIT OR Apache-2.0 | MIT | 84e1bbfebd74 | PASS |
| [jpeg-decoder 0.3.2](https://github.com/image-rs/jpeg-decoder) | lmw | MIT OR Apache-2.0 | MIT | 497d42e498db | PASS |
| [js-sys 0.3.77](https://github.com/rustwasm/wasm-bindgen/tree/master/crates/js-sys) | - | MIT OR Apache-2.0 | MIT | 84e1bbfebd74 | PASS |
| [keyboard-types 0.7.0](https://github.com/pyfisch/keyboard-types) | MW | MIT OR Apache-2.0 | MIT | 31dbbab009f1 | PASS |
| [khronos_api 3.1.0](https://github.com/brendanzab/gl-rs/) | - | Apache-2.0 | Apache-2.0 | 6dc0e068dcf3 | PASS |
| [kurbo 0.11.2](https://github.com/linebender/kurbo) | LMW | Apache-2.0 OR MIT | MIT | 0e297345cbd9 | PASS |
| [lazy_static 1.5.0](https://github.com/rust-lang-nursery/lazy-static.rs) | - | MIT OR Apache-2.0 | MIT | 9e0027807b0c | PASS |
| [lebe 0.5.2](https://github.com/johannesvollmer/lebe) | lmw | BSD-3-Clause | BSD-3-Clause | 2ac8da4536fb | PASS |
| [libc 0.2.174](https://github.com/rust-lang/libc) | direct LMW | MIT OR Apache-2.0 | MIT | 98ed3581f1f1 | PASS |
| [libfuzzer-sys 0.4.9](https://github.com/rust-fuzz/libfuzzer) | - | (MIT OR Apache-2.0) AND NCSA | MIT AND NCSA | 9e0027807b0c 66e0bf92673a | PASS |
| [libloading 0.8.8](https://github.com/nagisa/rust_libloading/) | direct LmW | ISC | ISC | bbf1ea3140c4 | PASS |
| [libm 0.2.15](https://github.com/rust-lang/compiler-builtins) | LMW | MIT | MIT | 5f5535fee8ec ee7eebe7b351 d661db1b18c5 110dee34c7ea 62ab64ad2341 d9bd1235d4d5 85f8a8ec7347 bb3ce88f775a eb2168986eaf 0b047d4b31ee f39e04cb8a8b b9e678e703d3 cfe0906f659c c0eb5f07664d 2e84c06e4831 | PASS |
| [libredox 0.1.3](https://gitlab.redox-os.org/redox-os/libredox) | - | MIT | MIT | 7dbbefcddfaa | PASS |
| [libudev-sys 0.1.4](https://github.com/dcuddeback/libudev-sys) | - | MIT | MIT | 34d584cb5970 | PASS |
| [linereader 0.4.0](https://github.com/Freaky/rust-linereader) | lmw | MIT | MIT | 108ec5865cfa | PASS |
| [linked-hash-map 0.5.6](https://github.com/contain-rs/linked-hash-map) | lmw | MIT/Apache-2.0 | MIT | 033a9383ff21 | PASS |
| [linked_hash_set 0.1.5](https://github.com/alexheretic/linked-hash-set) | lmw | Apache-2.0 | Apache-2.0 | 4bf96504d6e8 6dc0e068dcf3 | PASS |
| [linux-raw-sys 0.4.15](https://github.com/sunfishcode/linux-raw-sys) | L | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | MIT | 7813bacdaa2b 30fefc3a7d6a | PASS |
| [linux-raw-sys 0.6.5](https://github.com/sunfishcode/linux-raw-sys) | - | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | MIT | 7813bacdaa2b 30fefc3a7d6a | PASS |
| [linux-raw-sys 0.9.4](https://github.com/sunfishcode/linux-raw-sys) | L | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | MIT | 7813bacdaa2b 30fefc3a7d6a | PASS |
| [litemap 0.8.0](https://github.com/unicode-org/icu4x) | lmw | Unicode-3.0 | Unicode-3.0 | cde87abe221f | PASS |
| [log 0.4.27](https://github.com/rust-lang/log) | LMW | MIT OR Apache-2.0 | MIT | 14435fbcd271 | PASS |
| [loop9 0.1.5](https://gitlab.com/kornelski/loop9) | lmw | MIT | MIT | e8b343631bd8 | PASS |
| [lyon_algorithms 1.0.5](https://github.com/nical/lyon) | LMW | MIT OR Apache-2.0 | MIT | af6e2a74133b | PASS |
| [lyon_extra 1.0.3](https://github.com/nical/lyon) | LMW | MIT OR Apache-2.0 | MIT | af6e2a74133b | PASS |
| [lyon_geom 1.0.6](https://github.com/nical/lyon) | LMW | MIT OR Apache-2.0 | MIT | af6e2a74133b | PASS |
| [lyon_path 1.0.7](https://github.com/nical/lyon) | LMW | MIT OR Apache-2.0 | MIT | af6e2a74133b | PASS |
| [maybe-rayon 0.1.1](https://github.com/shssoichiro/maybe-rayon) | lmw | MIT | MIT | 0492c8a4e61d | PASS |
| [memchr 2.7.5](https://github.com/BurntSushi/memchr) | LMW | Unlicense OR MIT | MIT | 65314a6c9668 154c1af2b38e | PASS |
| [memmap2 0.9.5](https://github.com/RazrFalcon/memmap2-rs) | LMW | MIT OR Apache-2.0 | MIT | c18ee669bac9 | PASS |
| [memoffset 0.9.1](https://github.com/Gilnaa/memoffset) | LMW | MIT | MIT | 3234ac558162 650cb71d4891 | PASS |
| [minimal-lexical 0.2.1](https://github.com/Alexhuszagh/minimal-lexical) | lmw | MIT/Apache-2.0 | MIT | 30fefc3a7d6a 7d4bef28325e ee7eebe7b351 | PASS |
| [miniz_oxide 0.8.9](https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide) | LMW | MIT OR Zlib OR Apache-2.0 | MIT | 7427abc63036 ac9859ce4e9a | PASS |
| [muda 0.17.0](https://github.com/amrbashir/muda) | MW | Apache-2.0 OR MIT | MIT | 859a90323b68 b99f9d43803f | PASS |
| [ndk 0.9.0](https://github.com/rust-mobile/ndk) | - | MIT OR Apache-2.0 | MIT | 1847e0e06981 | PASS |
| [ndk-context 0.1.1](https://github.com/rust-windowing/android-ndk-rs) | - | MIT OR Apache-2.0 | MIT | 1847e0e06981 | PASS |
| [ndk-sys 0.6.0+11769913](https://github.com/rust-mobile/ndk) | - | MIT OR Apache-2.0 | MIT | 1847e0e06981 | PASS |
| [new_debug_unreachable 1.0.6](https://github.com/mbrubeck/rust-debug-unreachable) | lmw | MIT | MIT | 42d8a095dbff | PASS |
| [nix 0.30.1](https://github.com/nix-rust/nix) | L | MIT | MIT | b9b039b5058c | PASS |
| [nom 7.1.3](https://github.com/Geal/nom) | lmw | MIT | MIT | e9f8a16f9ed6 | PASS |
| [noop_proc_macro 0.3.0](https://github.com/lu-zero/noop_proc_macro) | lmw | MIT | MIT | c458d35c33fe | PASS |
| [num-bigint 0.4.6](https://github.com/rust-num/num-bigint) | lmw | MIT OR Apache-2.0 | MIT | 14435fbcd271 5a3d81ef7696 | PASS |
| [num-derive 0.4.2](https://github.com/rust-num/num-derive) | lmw | MIT OR Apache-2.0 | MIT | 14435fbcd271 | PASS |
| [num-integer 0.1.46](https://github.com/rust-num/num-integer) | lmw | MIT OR Apache-2.0 | MIT | 14435fbcd271 | PASS |
| [num-rational 0.4.2](https://github.com/rust-num/num-rational) | lmw | MIT OR Apache-2.0 | MIT | 14435fbcd271 | PASS |
| [num-traits 0.2.19](https://github.com/rust-num/num-traits) | LMW | MIT OR Apache-2.0 | MIT | 14435fbcd271 | PASS |
| [num_enum 0.7.4](https://github.com/illicitonion/num_enum) | lmw | BSD-3-Clause OR MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [num_enum_derive 0.7.4](https://github.com/illicitonion/num_enum) | lmw | BSD-3-Clause OR MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [objc-sys 0.3.5](https://github.com/madsmtm/objc2) | M | MIT | MIT | 20712cc56fa0 1aa0a3422448 | PASS |
| [objc2 0.5.2](https://github.com/madsmtm/objc2) | direct M | MIT | MIT | 20712cc56fa0 1aa0a3422448 | PASS |
| [objc2 0.6.1](https://github.com/madsmtm/objc2) | M | MIT | MIT | 20712cc56fa0 1aa0a3422448 ed52e551bb77 8b44ffab928a | PASS |
| [objc2-app-kit 0.2.2](https://github.com/madsmtm/objc2) | direct M | MIT | MIT | 20712cc56fa0 1aa0a3422448 | NOTICE |
| [objc2-app-kit 0.3.1](https://github.com/madsmtm/objc2) | M | Zlib OR Apache-2.0 OR MIT | MIT | 20712cc56fa0 1aa0a3422448 | NOTICE |
| [objc2-cloud-kit 0.2.2](https://github.com/madsmtm/objc2) | - | MIT | MIT | 20712cc56fa0 1aa0a3422448 | NOTICE |
| [objc2-cloud-kit 0.3.1](https://github.com/madsmtm/objc2) | M | Zlib OR Apache-2.0 OR MIT | MIT | 20712cc56fa0 1aa0a3422448 | NOTICE |
| [objc2-contacts 0.2.2](https://github.com/madsmtm/objc2) | - | MIT | MIT | 20712cc56fa0 1aa0a3422448 | NOTICE |
| [objc2-core-data 0.2.2](https://github.com/madsmtm/objc2) | - | MIT | MIT | 20712cc56fa0 1aa0a3422448 | NOTICE |
| [objc2-core-data 0.3.1](https://github.com/madsmtm/objc2) | M | Zlib OR Apache-2.0 OR MIT | MIT | 20712cc56fa0 1aa0a3422448 | NOTICE |
| [objc2-core-foundation 0.3.1](https://github.com/madsmtm/objc2) | M | Zlib OR Apache-2.0 OR MIT | MIT | 20712cc56fa0 1aa0a3422448 | NOTICE |
| [objc2-core-graphics 0.3.1](https://github.com/madsmtm/objc2) | M | Zlib OR Apache-2.0 OR MIT | MIT | 20712cc56fa0 1aa0a3422448 | NOTICE |
| [objc2-core-image 0.2.2](https://github.com/madsmtm/objc2) | - | MIT | MIT | 20712cc56fa0 1aa0a3422448 | NOTICE |
| [objc2-core-image 0.3.1](https://github.com/madsmtm/objc2) | M | Zlib OR Apache-2.0 OR MIT | MIT | 20712cc56fa0 1aa0a3422448 | NOTICE |
| [objc2-core-location 0.2.2](https://github.com/madsmtm/objc2) | - | MIT | MIT | 20712cc56fa0 1aa0a3422448 | NOTICE |
| [objc2-encode 4.1.0](https://github.com/madsmtm/objc2) | M | MIT | MIT | 20712cc56fa0 1aa0a3422448 | PASS |
| [objc2-foundation 0.2.2](https://github.com/madsmtm/objc2) | direct M | MIT | MIT | 20712cc56fa0 1aa0a3422448 | NOTICE |
| [objc2-foundation 0.3.1](https://github.com/madsmtm/objc2) | M | MIT | MIT | 20712cc56fa0 1aa0a3422448 | NOTICE |
| [objc2-io-surface 0.3.1](https://github.com/madsmtm/objc2) | - | Zlib OR Apache-2.0 OR MIT | MIT | 20712cc56fa0 1aa0a3422448 | NOTICE |
| [objc2-link-presentation 0.2.2](https://github.com/madsmtm/objc2) | - | MIT | MIT | 20712cc56fa0 1aa0a3422448 | NOTICE |
| [objc2-metal 0.2.2](https://github.com/madsmtm/objc2) | - | MIT | MIT | 20712cc56fa0 1aa0a3422448 | NOTICE |
| [objc2-metal 0.3.1](https://github.com/madsmtm/objc2) | - | Zlib OR Apache-2.0 OR MIT | MIT | 20712cc56fa0 1aa0a3422448 | NOTICE |
| [objc2-quartz-core 0.2.2](https://github.com/madsmtm/objc2) | direct M | MIT | MIT | 20712cc56fa0 1aa0a3422448 | NOTICE |
| [objc2-quartz-core 0.3.1](https://github.com/madsmtm/objc2) | M | Zlib OR Apache-2.0 OR MIT | MIT | 20712cc56fa0 1aa0a3422448 | NOTICE |
| [objc2-symbols 0.2.2](https://github.com/madsmtm/objc2) | - | MIT | MIT | 20712cc56fa0 1aa0a3422448 | NOTICE |
| [objc2-ui-kit 0.2.2](https://github.com/madsmtm/objc2) | - | MIT | MIT | 20712cc56fa0 1aa0a3422448 | NOTICE |
| [objc2-uniform-type-identifiers 0.2.2](https://github.com/madsmtm/objc2) | - | MIT | MIT | 20712cc56fa0 1aa0a3422448 | NOTICE |
| [objc2-user-notifications 0.2.2](https://github.com/madsmtm/objc2) | - | MIT | MIT | 20712cc56fa0 1aa0a3422448 | NOTICE |
| [once_cell 1.21.3](https://github.com/matklad/once_cell) | LMW | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [orbclient 0.3.48](https://gitlab.redox-os.org/redox-os/orbclient) | - | MIT | MIT | ba096b9958e5 | PASS |
| [ordered-stream 0.2.0](https://github.com/danieldg/ordered-stream) | L | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [owned_ttf_parser 0.25.0](https://github.com/alexheretic/owned-ttf-parser) | L | Apache-2.0 | Apache-2.0 | 4bf96504d6e8 6dc0e068dcf3 | PASS |
| [parking 2.2.1](https://github.com/smol-rs/parking) | L | Apache-2.0 OR MIT | MIT | 30fefc3a7d6a c43e20176655 | PASS |
| [paste 1.0.15](https://github.com/dtolnay/paste) | lmw | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [percent-encoding 2.3.1](https://github.com/servo/rust-url/) | LMW | MIT OR Apache-2.0 | MIT | 270843d81871 | PASS |
| [pico-args 0.5.0](https://github.com/RazrFalcon/pico-args) | LMW | MIT | MIT | 426cb3e489bc | PASS |
| [pin-project 1.1.10](https://github.com/taiki-e/pin-project) | LMW | Apache-2.0 OR MIT | MIT | 30fefc3a7d6a | PASS |
| [pin-project-internal 1.1.10](https://github.com/taiki-e/pin-project) | lmw | Apache-2.0 OR MIT | MIT | 30fefc3a7d6a | PASS |
| [pin-project-lite 0.2.16](https://github.com/taiki-e/pin-project-lite) | LMW | Apache-2.0 OR MIT | MIT | 30fefc3a7d6a | PASS |
| [pin-utils 0.1.0](https://github.com/rust-lang-nursery/pin-utils) | Lmw | MIT OR Apache-2.0 | MIT | e768d9875925 | PASS |
| [pin-weak 1.1.0](https://github.com/sixtyfpsui/pin-weak) | LMW | MIT | MIT | 431b0387e5da | PASS |
| [piper 0.2.4](https://github.com/smol-rs/piper) | L | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [pkg-config 0.3.32](https://github.com/rust-lang/pkg-config-rs) | l | MIT OR Apache-2.0 | MIT | 84e1bbfebd74 | PASS |
| [png 0.17.16](https://github.com/image-rs/image-png) | LMW | MIT OR Apache-2.0 | MIT | 80cdd90699e4 | PASS |
| [polib 0.2.0](https://github.com/brettdong/polib) | lmw | MIT | MIT | a4a408831dba | PASS |
| [polling 3.8.0](https://github.com/smol-rs/polling) | L | Apache-2.0 OR MIT | MIT | 30fefc3a7d6a | PASS |
| [portable-atomic 1.11.1](https://github.com/taiki-e/portable-atomic) | LMW | Apache-2.0 OR MIT | MIT | 30fefc3a7d6a | PASS |
| [potential_utf 0.1.2](https://github.com/unicode-org/icu4x) | lmw | Unicode-3.0 | Unicode-3.0 | cde87abe221f | PASS |
| [ppv-lite86 0.2.21](https://github.com/cryptocorrosion/cryptocorrosion) | - | MIT OR Apache-2.0 | MIT | b2a541f10560 | PASS |
| [prettyplease 0.2.35](https://github.com/dtolnay/prettyplease) | - | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [proc-macro-crate 3.3.0](https://github.com/bkchr/proc-macro-crate) | lmw | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [proc-macro2 1.0.95](https://github.com/dtolnay/proc-macro2) | Lmw | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [profiling 1.0.17](https://github.com/aclysma/profiling) | lmw | MIT OR Apache-2.0 | MIT | c8167fdeeed4 | PASS |
| [profiling-procmacros 1.0.17](https://github.com/aclysma/profiling) | lmw | MIT OR Apache-2.0 | MIT | c8167fdeeed4 | PASS |
| [qoi 0.4.1](https://github.com/aldanor/qoi-rust) | lmw | MIT/Apache-2.0 | MIT | f2b5bb927926 868a6a527e1d b183458ee583 454e243591f5 | PASS |
| [quick-error 2.0.1](https://github.com/tailhook/quick-error) | LMW | MIT/Apache-2.0 | MIT | cf798811e9a0 | PASS |
| [quick-xml 0.37.5](https://github.com/tafia/quick-xml) | l | MIT | MIT | 12bfa73c9eac | PASS |
| [quote 1.0.40](https://github.com/dtolnay/quote) | Lmw | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [r-efi 5.3.0](https://github.com/r-efi/r-efi) | - | MIT OR Apache-2.0 OR LGPL-2.1-or-later | MIT | f30e9ee33dbf | PASS |
| [rand 0.8.5](https://github.com/rust-random/rand) | - | MIT OR Apache-2.0 | MIT | 2411d70acb18 cc367a7134c2 | PASS |
| [rand_chacha 0.3.1](https://github.com/rust-random/rand) | - | MIT OR Apache-2.0 | MIT | 2411d70acb18 cc367a7134c2 | PASS |
| [rand_core 0.6.4](https://github.com/rust-random/rand) | - | MIT OR Apache-2.0 | MIT | 2411d70acb18 cc367a7134c2 | PASS |
| [rav1e 0.7.1](https://github.com/xiph/rav1e/) | lmw | BSD-2-Clause | BSD-2-Clause | c0333bf27066 866e55f80e93 f790792e23be 399d66919ccd d35471020f7a a170f3913ad2 92c3002d9e27 4413f0b7a749 b59c5b20ea83 4c5c73f39148 10c83bdadc71 f48e0345e4af f20ea5a1a227 1a3b2445ba80 ae3dad653eee 6c33d97d592e cbd8437afe1a c99e3465d6a0 03ab3dcc6452 f9510687850b c4458cbaf089 9d8155468b79 8c235df866af a9c5e1805b84 dc04cee84d06 5917a227fc36 2891f64fa416 6cf00b136f29 6137f8feac29 f81c788924db 7020fd6b6d4e | PASS |
| [ravif 0.11.20](https://github.com/kornelski/cavif-rs) | lmw | BSD-3-Clause | BSD-3-Clause | 15422e729573 | PASS |
| [raw-window-handle 0.6.2](https://github.com/rust-windowing/raw-window-handle) | LMW | MIT OR Apache-2.0 OR Zlib | MIT | aa69fda6dd94 | PASS |
| [raw-window-metal 1.1.0](https://github.com/rust-windowing/raw-window-metal) | - | MIT OR Apache-2.0 | MIT | 21a2121221d2 | PASS |
| [rayon 1.10.0](https://github.com/rayon-rs/rayon) | lmw | MIT OR Apache-2.0 | MIT | 9e0027807b0c | PASS |
| [rayon-core 1.12.1](https://github.com/rayon-rs/rayon) | lmw | MIT OR Apache-2.0 | MIT | 9e0027807b0c | PASS |
| [redox_syscall 0.4.1](https://gitlab.redox-os.org/redox-os/syscall) | - | MIT | MIT | fde59e25bf53 | PASS |
| [redox_syscall 0.5.13](https://gitlab.redox-os.org/redox-os/syscall) | - | MIT | MIT | fde59e25bf53 | PASS |
| [regex 1.11.1](https://github.com/rust-lang/regex) | - | MIT OR Apache-2.0 | MIT | 14435fbcd271 | PASS |
| [regex-automata 0.4.9](https://github.com/rust-lang/regex/tree/master/regex-automata) | - | MIT OR Apache-2.0 | MIT | 14435fbcd271 | PASS |
| [regex-syntax 0.8.5](https://github.com/rust-lang/regex/tree/master/regex-syntax) | - | MIT OR Apache-2.0 | MIT | 14435fbcd271 ea8df489e83b | PASS |
| [resvg 0.45.1](https://github.com/linebender/resvg) | LMW | Apache-2.0 OR MIT | MIT | bf23df5f4fa1 1afcebce8bb2 | NOTICE |
| [rgb 0.8.50](https://github.com/kornelski/rust-rgb) | LMW | MIT | MIT | c7d50fa44b04 | PASS |
| [ring 0.17.14](https://github.com/briansmith/ring) | direct LMW | Apache-2.0 AND ISC | Apache-2.0 AND ISC | edb9c6dbff46 473867fcf89f 07414b6c33f3 f1954d2b51ee 954f335b8baf 740a360e4d9c 6dc0e068dcf3 a7799d3c802f | PASS |
| [rowan 0.16.1](https://github.com/rust-analyzer/rowan) | lmw | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [roxmltree 0.20.0](https://github.com/RazrFalcon/roxmltree) | LMW | MIT OR Apache-2.0 | MIT | 92f2a160c78f | PASS |
| [rustc-hash 1.1.0](https://github.com/rust-lang-nursery/rustc-hash) | lmw | Apache-2.0/MIT | MIT | 30fefc3a7d6a | PASS |
| [rustc-hash 2.1.1](https://github.com/rust-lang/rustc-hash) | - | Apache-2.0 OR MIT | MIT | 30fefc3a7d6a | PASS |
| [rustc_version 0.4.1](https://github.com/djc/rustc-version-rs) | lmw | MIT OR Apache-2.0 | MIT | 8d1f81ea4e87 | PASS |
| [rustix 0.38.44](https://github.com/bytecodealliance/rustix) | L | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | MIT | fde2a68c47d2 30fefc3a7d6a | PASS |
| [rustix 1.0.7](https://github.com/bytecodealliance/rustix) | LM | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | MIT | fde2a68c47d2 30fefc3a7d6a | PASS |
| [rustls 0.23.48](https://github.com/rustls/rustls) | LMW | Apache-2.0 OR ISC OR MIT | MIT | a3320aa8d192 | PASS |
| [rustls-pki-types 1.16.0](https://github.com/rustls/pki-types) | LMW | MIT OR Apache-2.0 | MIT | c5e7f780f961 | PASS |
| [rustls-webpki 0.103.17](https://github.com/rustls/webpki) | LMW | ISC | ISC | 3ac27594ed56 a55d4d348a60 f801434f6fde 5410febe8049 e5ea01f558e6 bfc92b64dfef 112ceeb05eb6 | PASS |
| [rustversion 1.0.21](https://github.com/dtolnay/rustversion) | lmw | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [rustybuzz 0.20.1](https://github.com/harfbuzz/rustybuzz) | LMW | MIT | MIT | 31b628c2f6d7 ff82c90f8494 | PASS |
| [ryu 1.0.20](https://github.com/dtolnay/ryu) | LMW | Apache-2.0 OR BSL-1.0 | Apache-2.0 | 85ad950cce87 8d8291caf1ce 6dc0e068dcf3 | PASS |
| [same-file 1.0.6](https://github.com/BurntSushi/same-file) | - | Unlicense/MIT | MIT | 65314a6c9668 739620ea44ad | PASS |
| [scoped-tls 1.0.1](https://github.com/alexcrichton/scoped-tls) | L | MIT/Apache-2.0 | MIT | 84e1bbfebd74 | PASS |
| [scoped-tls-hkt 0.1.5](https://github.com/Diggsey/scoped-tls-hkt) | LMW | MIT/Apache-2.0 | MIT | e076ba03e579 | PASS |
| [scopeguard 1.2.0](https://github.com/bluss/scopeguard) | LMW | MIT OR Apache-2.0 | MIT | 1a6aa2616e74 | PASS |
| [sctk-adwaita 0.10.1](https://github.com/PolyMeilex/sctk-adwaita) | L | MIT | MIT | 1a6dd9555214 0381e2cb1d3d 86cf9656479f | PASS |
| [semver 1.0.26](https://github.com/dtolnay/semver) | direct LMW | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [serde 1.0.219](https://github.com/serde-rs/serde) | direct LMW | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [serde_derive 1.0.219](https://github.com/serde-rs/serde) | lmw | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [serde_json 1.0.140](https://github.com/serde-rs/json) | direct LMW | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [serde_repr 0.1.20](https://github.com/dtolnay/serde-repr) | l | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [serde_spanned 0.6.9](https://github.com/toml-rs/toml) | LMW | MIT OR Apache-2.0 | MIT | 4498464c2864 | PASS |
| [sha2 0.10.9](https://github.com/RustCrypto/hashes) | direct LMW | MIT OR Apache-2.0 | MIT | 4031faf6212e | PASS |
| [shlex 1.3.0](https://github.com/comex/rust-shlex) | lmw | MIT OR Apache-2.0 | MIT | cc5ba5589dfb | PASS |
| [signal-hook-registry 1.4.5](https://github.com/vorner/signal-hook) | L | Apache-2.0/MIT | MIT | aaac889d0a4a | PASS |
| [simd-adler32 0.3.7](https://github.com/mcountryman/simd-adler32) | LMW | MIT | MIT | 627eff66d6c4 | PASS |
| [simd_helpers 0.1.0](https://github.com/lu-zero/simd_helpers) | lmw | MIT | MIT | 164f326a0806 | PASS |
| [simplecss 0.2.2](https://github.com/linebender/simplecss) | LMW | Apache-2.0 OR MIT | MIT | 98e243d996fc c1ecaa7721a2 | PASS |
| [siphasher 1.0.1](https://github.com/jedisct1/rust-siphash) | LMW | MIT/Apache-2.0 | MIT | 2fdb774d3569 fa361c27c310 | PASS |
| [skia-bindings 0.86.1](https://github.com/rust-skia/rust-skia) | - | MIT | MIT | 13c427f9baf3 | PASS |
| [skia-safe 0.86.1](https://github.com/rust-skia/rust-skia) | - | MIT | MIT | 13c427f9baf3 | PASS |
| [slab 0.4.10](https://github.com/tokio-rs/slab) | LMW | MIT | MIT | 12c7116c4425 | PASS |
| [slint 1.12.1](https://github.com/slint-ui/slint) | direct LMW | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | GPL-3.0-only | GPL c3b1b78bc8bd 03166c5c9659 | PASS |
| [slint-build 1.12.1](https://github.com/slint-ui/slint) | direct lmw | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | GPL-3.0-only | GPL 03166c5c9659 | PASS |
| [slint-macros 1.12.1](https://github.com/slint-ui/slint) | lmw | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | GPL-3.0-only | GPL 03166c5c9659 | PASS |
| [slotmap 1.0.7](https://github.com/orlp/slotmap) | LMW | Zlib | Zlib | 0825a545d3d5 | PASS |
| [smallvec 1.15.1](https://github.com/servo/rust-smallvec) | LMW | MIT OR Apache-2.0 | MIT | 7f194ae45c25 | PASS |
| [smithay-client-toolkit 0.19.2](https://github.com/smithay/client-toolkit) | L | MIT | MIT | 13c0147abe1c | PASS |
| [smithay-clipboard 0.7.2](https://github.com/smithay/smithay-clipboard) | L | MIT | MIT | d501c719f881 | PASS |
| [smol_str 0.2.2](https://github.com/rust-analyzer/smol_str) | LMW | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [smol_str 0.3.2](https://github.com/rust-analyzer/smol_str) | lmw | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [socks 0.3.4](https://github.com/sfackler/rust-socks) | LMW | MIT/Apache-2.0 | MIT | ced1357fd594 | PASS |
| [softbuffer 0.4.6](https://github.com/rust-windowing/softbuffer/tree/ad3bd6d2f930391e5840752a0f4514874821d5ea) | L | MIT OR Apache-2.0 | MIT | f8babf2965a4 | PASS |
| [softbuffer 0.4.6 adapter](crates/softbuffer/README.md) | direct LMW | GPL-3.0-only AND MIT | GPL-3.0-only AND MIT | GPL f8babf2965a4 | PASS |
| [spin_on 0.1.1](https://crates.io/crates/spin_on/0.1.1) | lmw | Apache-2.0 OR MIT | MIT | 30fefc3a7d6a | PASS |
| [stable_deref_trait 1.2.0](https://github.com/storyyeller/stable_deref_trait) | LMW | MIT/Apache-2.0 | MIT | 5e05b024f653 | PASS |
| [static_assertions 1.1.0](https://github.com/nvzqz/static-assertions-rs) | L | MIT OR Apache-2.0 | MIT | 95a6a71a30f3 | PASS |
| [strict-num 0.1.1](https://github.com/RazrFalcon/strict-num) | LMW | MIT | MIT | d6629d8c4e7d | PASS |
| [strum 0.27.1](https://github.com/Peternator7/strum) | LMW | MIT | MIT | 26da0e99dd33 | PASS |
| [strum_macros 0.27.1](https://github.com/Peternator7/strum) | lmw | MIT | MIT | 26da0e99dd33 | PASS |
| [subtle 2.6.1](https://github.com/dalek-cryptography/subtle) | direct LMW | BSD-3-Clause | BSD-3-Clause | 24fa06d8eae3 | PASS |
| [svgtypes 0.15.3](https://github.com/linebender/svgtypes) | LMW | Apache-2.0 OR MIT | MIT | fbe44730541a 0b3a181cccee | PASS |
| [syn 2.0.104](https://github.com/dtolnay/syn) | Lmw | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [synstructure 0.13.2](https://github.com/mystor/synstructure) | lmw | MIT | MIT | 3a036676ec8c | PASS |
| [sys-locale 0.3.2](https://github.com/1Password/sys-locale) | LMW | MIT OR Apache-2.0 | MIT | 29243dcc52a7 | PASS |
| [system-deps 6.2.2](https://github.com/gdesmott/system-deps) | - | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [tar 0.4.44](https://github.com/alexcrichton/tar-rs) | - | MIT OR Apache-2.0 | MIT | 84e1bbfebd74 | PASS |
| [target-lexicon 0.12.16](https://github.com/bytecodealliance/target-lexicon) | - | Apache-2.0 WITH LLVM-exception | Apache-2.0 WITH LLVM-exception | 2f213ec6b135 6dc0e068dcf3 | PASS |
| [tempfile 3.20.0](https://github.com/Stebalien/tempfile) | direct LMW | MIT OR Apache-2.0 | MIT | 7bdd5c5e8ad0 | PASS |
| [termcolor 1.4.1](https://github.com/BurntSushi/termcolor) | lmw | Unlicense OR MIT | MIT | 65314a6c9668 154c1af2b38e | PASS |
| [text-size 1.1.1](https://github.com/rust-analyzer/text-size) | lmw | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [thiserror 1.0.69](https://github.com/dtolnay/thiserror) | LMW | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [thiserror 2.0.12](https://github.com/dtolnay/thiserror) | MW | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [thiserror-impl 1.0.69](https://github.com/dtolnay/thiserror) | lmw | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [thiserror-impl 2.0.12](https://github.com/dtolnay/thiserror) | mw | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [tiff 0.9.1](https://github.com/image-rs/image-tiff) | lmw | MIT | MIT | 8aaaf39c2b50 | PASS |
| [tiny-skia 0.11.4](https://github.com/RazrFalcon/tiny-skia) | LMW | BSD-3-Clause | BSD-3-Clause | b6300e2c10f1 | PASS |
| [tiny-skia-path 0.11.4](https://github.com/RazrFalcon/tiny-skia/tree/master/path) | LMW | BSD-3-Clause | BSD-3-Clause | b6300e2c10f1 | PASS |
| [tiny-xlib 0.2.4](https://github.com/notgull/tiny-xlib) | L | MIT OR Apache-2.0 OR Zlib | MIT | 63d9c5d6b970 | PASS |
| [tinystr 0.8.1](https://github.com/unicode-org/icu4x) | lmw | Unicode-3.0 | Unicode-3.0 | cde87abe221f | PASS |
| [tinyvec 1.9.0](https://github.com/Lokathor/tinyvec) | LMW | Zlib OR Apache-2.0 OR MIT | MIT | bccaa8b6c09f | PASS |
| [tinyvec_macros 0.1.1](https://github.com/Soveu/tinyvec_macros) | LMW | MIT OR Apache-2.0 OR Zlib | MIT | d9ec1d89801f | PASS |
| [toml 0.8.23](https://github.com/toml-rs/toml) | direct LMW | MIT OR Apache-2.0 | MIT | 4498464c2864 | PASS |
| [toml_datetime 0.6.11](https://github.com/toml-rs/toml) | LMW | MIT OR Apache-2.0 | MIT | 4498464c2864 | PASS |
| [toml_edit 0.22.27](https://github.com/toml-rs/toml) | LMW | MIT OR Apache-2.0 | MIT | 4498464c2864 | PASS |
| [toml_write 0.1.2](https://github.com/toml-rs/toml) | LMW | MIT OR Apache-2.0 | MIT | 4498464c2864 | PASS |
| [tracing 0.1.41](https://github.com/tokio-rs/tracing) | LMW | MIT | MIT | c1e08ee9a728 | PASS |
| [tracing-attributes 0.1.30](https://github.com/tokio-rs/tracing) | l | MIT | MIT | c1e08ee9a728 | PASS |
| [tracing-core 0.1.34](https://github.com/tokio-rs/tracing) | LMW | MIT | MIT | c1e08ee9a728 6ac8711fb340 | PASS |
| [ttf-parser 0.21.1](https://github.com/RazrFalcon/ttf-parser) | LMW | MIT OR Apache-2.0 | MIT | 0b3a181cccee | PASS |
| [ttf-parser 0.25.1](https://github.com/harfbuzz/ttf-parser) | LMW | MIT OR Apache-2.0 | MIT | 0b3a181cccee | PASS |
| [typed-index-collections 3.2.3](https://github.com/zheland/typed-index-collections) | lmw | MIT OR Apache-2.0 | MIT | 675bbc9dfe23 | PASS |
| [typenum 1.20.1](https://github.com/paholg/typenum) | LMW | MIT OR Apache-2.0 | MIT | db11fec99467 87ebb37988ef | PASS |
| [udev 0.9.3](https://github.com/Smithay/udev-rs) | - | MIT | MIT | 34d584cb5970 | PASS |
| [uds_windows 1.1.0](https://github.com/haraldh/rust_uds_windows) | - | MIT | MIT | 8e1c6bd583a7 | PASS |
| [unicode-bidi 0.3.18](https://github.com/servo/unicode-bidi) | LMW | MIT OR Apache-2.0 | MIT | d5de29d766d2 7c7940368dc9 033a9383ff21 | PASS |
| [unicode-bidi-mirroring 0.4.0](https://github.com/RazrFalcon/unicode-bidi-mirroring) | LMW | MIT/Apache-2.0 | MIT | c80c671db143 | PASS |
| [unicode-ccc 0.4.0](https://github.com/RazrFalcon/unicode-ccc) | LMW | MIT/Apache-2.0 | MIT | c80c671db143 | PASS |
| [unicode-ident 1.0.18](https://github.com/dtolnay/unicode-ident) | Lmw | (MIT OR Apache-2.0) AND Unicode-3.0 | MIT AND Unicode-3.0 | 30fefc3a7d6a 361d79129578 | PASS |
| [unicode-linebreak 0.1.5](https://github.com/axelf4/unicode-linebreak) | LMW | Apache-2.0 | Apache-2.0 | 283ea6cc2997 6dc0e068dcf3 | PASS |
| [unicode-properties 0.1.3](https://github.com/unicode-rs/unicode-properties) | LMW | MIT/Apache-2.0 | MIT | 20cec30ad778 033a9383ff21 | PASS |
| [unicode-script 0.5.7](https://github.com/unicode-rs/unicode-script) | LMW | MIT OR Apache-2.0 | MIT | 66a2ea9ed607 | PASS |
| [unicode-segmentation 1.12.0](https://github.com/unicode-rs/unicode-segmentation) | LMW | MIT OR Apache-2.0 | MIT | 20cec30ad778 033a9383ff21 | PASS |
| [unicode-vo 0.1.0](https://github.com/RazrFalcon/unicode-vo) | LMW | MIT/Apache-2.0 | MIT | c1ecaa7721a2 | PASS |
| [unicode-xid 0.2.6](https://github.com/unicode-rs/unicode-xid) | lmw | MIT OR Apache-2.0 | MIT | 20cec30ad778 033a9383ff21 | PASS |
| [untrusted 0.9.0](https://github.com/briansmith/untrusted) | LMW | ISC | ISC | a1fff3442978 76469f881690 e5ea01f558e6 | PASS |
| [ureq 3.2.0](https://github.com/algesten/ureq) | direct LMW | MIT OR Apache-2.0 | MIT | 299aa079a485 | PASS |
| [ureq-proto 0.5.3](https://github.com/algesten/ureq-proto) | LMW | MIT OR Apache-2.0 | MIT | bdcf37a4554a | PASS |
| [url 2.5.4](https://github.com/servo/rust-url) | lmw | MIT OR Apache-2.0 | MIT | 270843d81871 | PASS |
| [usvg 0.45.1](https://github.com/linebender/resvg) | LMW | Apache-2.0 OR MIT | MIT | bf23df5f4fa1 | PASS |
| [utf-8 0.7.6](https://github.com/SimonSapin/rust-utf8) | LMW | MIT OR Apache-2.0 | MIT | 30fefc3a7d6a | PASS |
| [utf8_iter 1.0.4](https://github.com/hsivonen/utf8_iter) | lmw | Apache-2.0 OR MIT | MIT | 76c0e37c107d 7dc2f6402447 | PASS |
| [v_frame 0.3.9](https://github.com/rust-av/v_frame) | lmw | BSD-2-Clause | BSD-2-Clause | 615e13b59408 | PASS |
| [version-compare 0.2.0](https://gitlab.com/timvisee/version-compare) | - | MIT | MIT | 2970d8b03b77 | PASS |
| [version_check 0.9.5](https://github.com/SergioBenitez/version_check) | lmw | MIT/Apache-2.0 | MIT | ed2fda479dac | PASS |
| [vtable 0.3.0](https://github.com/slint-ui/slint) | LMW | MIT OR Apache-2.0 | MIT | c274f80372d9 c3b1b78bc8bd 03166c5c9659 | PASS |
| [vtable-macro 0.3.0](https://github.com/slint-ui/slint) | lmw | MIT OR Apache-2.0 | MIT | c274f80372d9 c3b1b78bc8bd 03166c5c9659 | PASS |
| [walkdir 2.5.0](https://github.com/BurntSushi/walkdir) | - | Unlicense/MIT | MIT | 65314a6c9668 154c1af2b38e | PASS |
| [wasi 0.11.1+wasi-snapshot-preview1](https://github.com/bytecodealliance/wasi) | - | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | MIT | 30fefc3a7d6a | PASS |
| [wasi 0.14.2+wasi-0.2.4](https://github.com/bytecodealliance/wasi-rs) | - | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | MIT | 30fefc3a7d6a | PASS |
| [wasm-bindgen 0.2.100](https://github.com/rustwasm/wasm-bindgen) | - | MIT OR Apache-2.0 | MIT | 84e1bbfebd74 | PASS |
| [wasm-bindgen-backend 0.2.100](https://github.com/rustwasm/wasm-bindgen/tree/master/crates/backend) | - | MIT OR Apache-2.0 | MIT | 84e1bbfebd74 | PASS |
| [wasm-bindgen-futures 0.4.50](https://github.com/rustwasm/wasm-bindgen/tree/master/crates/futures) | - | MIT OR Apache-2.0 | MIT | 84e1bbfebd74 86cf9656479f adbc5e7ebea5 | PASS |
| [wasm-bindgen-macro 0.2.100](https://github.com/rustwasm/wasm-bindgen/tree/master/crates/macro) | - | MIT OR Apache-2.0 | MIT | 84e1bbfebd74 | PASS |
| [wasm-bindgen-macro-support 0.2.100](https://github.com/rustwasm/wasm-bindgen/tree/master/crates/macro-support) | - | MIT OR Apache-2.0 | MIT | 84e1bbfebd74 | PASS |
| [wasm-bindgen-shared 0.2.100](https://github.com/rustwasm/wasm-bindgen/tree/master/crates/shared) | - | MIT OR Apache-2.0 | MIT | 84e1bbfebd74 | PASS |
| [wayland-backend 0.3.10](https://github.com/smithay/wayland-rs) | L | MIT | MIT | b5c6626f6831 | PASS |
| [wayland-client 0.31.10](https://github.com/smithay/wayland-rs) | L | MIT | MIT | b5c6626f6831 | PASS |
| [wayland-csd-frame 0.3.0](https://github.com/rust-windowing/wayland-csd-frame) | L | MIT | MIT | 0e4063eaaed0 | PASS |
| [wayland-cursor 0.31.10](https://github.com/smithay/wayland-rs) | L | MIT | MIT | b5c6626f6831 | PASS |
| [wayland-protocols 0.32.8](https://github.com/smithay/wayland-rs) | L | MIT | MIT | b5c6626f6831 7a577c3e137d cc87c66375d8 5873125fac52 1ef6ac12d90b faa39c7a074a bbb0b0e2cd16 fbf81244bf41 bdd232b598ad 6d6bc898192d 5e7d33cf5e40 8871a3a73c07 dd519ab95e18 025ea9a635eb a737847e1688 6f3359b575b1 addf58139df4 20844a89b44e 947ca77480a4 809e038619bf 5d36506d011d 72f71ec2c53f 35e191ebdce7 294985d41f3e 4330dffce96e db6cf42d5910 1ccab73c5262 4416356ebf54 d7f0aab7c475 a9e54f920a59 bfbee39c4dba b1e4259392ff 4ab13d498308 30835eb499fe aa5714323da8 2d0452725e46 5fc668a6570b bf778e5af411 5edc220be2cb d0c286ea5b11 d708be79379c 2c8540465837 a80491744d74 f645fafbc428 f8979cd2a281 4d046e52ddf9 c498e0c1cc0b | PASS |
| [wayland-protocols-plasma 0.3.8](https://github.com/smithay/wayland-rs) | L | MIT | MIT | b5c6626f6831 095805d6039e 6d489af62926 ff84f1fb44b2 0441c59a58d9 4925728049d0 63928fac6316 1f0b2110ff8e ddd896ab9b48 da29dd2e949f 21d86b2f7f30 276e0601a782 9e7e86186912 b0889adc71f7 1097e5df33d3 7aef0f23b8ec b27b787710cf 121f82c1a172 317e9edfc7cf 810b856bf75a 5927fefe1936 31bf1851a57f 8ffb4469649b 89fc638e51a3 24c2ad0f89dd 7aafeb7cc9f9 089ed829cd21 | PASS |
| [wayland-protocols-wlr 0.3.8](https://github.com/smithay/wayland-rs) | L | MIT | MIT | b5c6626f6831 e32d755ebaa5 7ae6846726bc b8caea0f6c0f 7ea5ad9ac655 62764f615a86 b77b83694679 350b786c2334 e056508a6a65 4969b1285417 20fa257e3aa6 | PASS |
| [wayland-scanner 0.31.6](https://github.com/smithay/wayland-rs) | l | MIT | MIT | b5c6626f6831 | PASS |
| [wayland-sys 0.31.6](https://github.com/smithay/wayland-rs) | L | MIT | MIT | b5c6626f6831 | PASS |
| [web-sys 0.3.77](https://github.com/rustwasm/wasm-bindgen/tree/master/crates/web-sys) | - | MIT OR Apache-2.0 | MIT | 84e1bbfebd74 | PASS |
| [web-time 1.1.0](https://github.com/daxpedda/web-time) | - | MIT OR Apache-2.0 | MIT | 32ae0b6c9e4c | PASS |
| [webpki-roots 1.0.12](https://github.com/rustls/webpki-roots) | LMW | CDLA-Permissive-2.0 | CDLA-Permissive-2.0 | d30183ec6610 | PASS |
| [weezl 0.1.10](https://github.com/image-rs/weezl) | LMW | MIT OR Apache-2.0 | MIT | 603c83c4c200 | PASS |
| [winapi 0.3.9](https://github.com/retep998/winapi-rs) | W | MIT/Apache-2.0 | MIT | 2d0114559617 | PASS |
| [winapi-i686-pc-windows-gnu 0.4.0](https://github.com/retep998/winapi-rs) | - | MIT/Apache-2.0 | MIT | 2d0114559617 | PASS |
| [winapi-util 0.1.9](https://github.com/BurntSushi/winapi-util) | - | Unlicense OR MIT | MIT | 65314a6c9668 739620ea44ad | PASS |
| [winapi-x86_64-pc-windows-gnu 0.4.0](https://github.com/retep998/winapi-rs) | - | MIT/Apache-2.0 | MIT | 2d0114559617 | PASS |
| [windows 0.61.3](https://github.com/microsoft/windows-rs) | direct W | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows-collections 0.2.0](https://github.com/microsoft/windows-rs) | W | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows-core 0.61.2](https://github.com/microsoft/windows-rs) | W | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows-future 0.2.1](https://github.com/microsoft/windows-rs) | W | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows-implement 0.60.0](https://github.com/microsoft/windows-rs) | w | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows-interface 0.59.1](https://github.com/microsoft/windows-rs) | w | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows-link 0.1.3](https://github.com/microsoft/windows-rs) | W | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows-numerics 0.2.0](https://github.com/microsoft/windows-rs) | W | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows-result 0.3.4](https://github.com/microsoft/windows-rs) | W | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows-strings 0.4.2](https://github.com/microsoft/windows-rs) | W | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows-sys 0.45.0](https://github.com/microsoft/windows-rs) | - | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows-sys 0.48.0](https://github.com/microsoft/windows-rs) | - | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows-sys 0.52.0](https://github.com/microsoft/windows-rs) | W | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows-sys 0.59.0](https://github.com/microsoft/windows-rs) | W | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows-sys 0.60.2](https://github.com/microsoft/windows-rs) | direct W | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows-targets 0.42.2](https://github.com/microsoft/windows-rs) | - | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows-targets 0.48.5](https://github.com/microsoft/windows-rs) | - | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows-targets 0.52.6](https://github.com/microsoft/windows-rs) | W | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows-targets 0.53.2](https://github.com/microsoft/windows-rs) | W | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows-threading 0.1.0](https://github.com/microsoft/windows-rs) | W | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows_aarch64_gnullvm 0.42.2](https://github.com/microsoft/windows-rs) | - | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows_aarch64_gnullvm 0.48.5](https://github.com/microsoft/windows-rs) | - | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows_aarch64_gnullvm 0.52.6](https://github.com/microsoft/windows-rs) | - | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows_aarch64_gnullvm 0.53.0](https://github.com/microsoft/windows-rs) | - | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows_aarch64_msvc 0.42.2](https://github.com/microsoft/windows-rs) | - | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows_aarch64_msvc 0.48.5](https://github.com/microsoft/windows-rs) | - | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows_aarch64_msvc 0.52.6](https://github.com/microsoft/windows-rs) | - | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows_aarch64_msvc 0.53.0](https://github.com/microsoft/windows-rs) | - | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows_i686_gnu 0.42.2](https://github.com/microsoft/windows-rs) | - | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows_i686_gnu 0.48.5](https://github.com/microsoft/windows-rs) | - | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows_i686_gnu 0.52.6](https://github.com/microsoft/windows-rs) | - | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows_i686_gnu 0.53.0](https://github.com/microsoft/windows-rs) | - | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows_i686_gnullvm 0.52.6](https://github.com/microsoft/windows-rs) | - | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows_i686_gnullvm 0.53.0](https://github.com/microsoft/windows-rs) | - | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows_i686_msvc 0.42.2](https://github.com/microsoft/windows-rs) | - | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows_i686_msvc 0.48.5](https://github.com/microsoft/windows-rs) | - | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows_i686_msvc 0.52.6](https://github.com/microsoft/windows-rs) | - | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows_i686_msvc 0.53.0](https://github.com/microsoft/windows-rs) | - | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows_x86_64_gnu 0.42.2](https://github.com/microsoft/windows-rs) | - | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows_x86_64_gnu 0.48.5](https://github.com/microsoft/windows-rs) | - | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows_x86_64_gnu 0.52.6](https://github.com/microsoft/windows-rs) | - | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows_x86_64_gnu 0.53.0](https://github.com/microsoft/windows-rs) | - | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows_x86_64_gnullvm 0.42.2](https://github.com/microsoft/windows-rs) | - | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows_x86_64_gnullvm 0.48.5](https://github.com/microsoft/windows-rs) | - | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows_x86_64_gnullvm 0.52.6](https://github.com/microsoft/windows-rs) | - | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows_x86_64_gnullvm 0.53.0](https://github.com/microsoft/windows-rs) | - | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows_x86_64_msvc 0.42.2](https://github.com/microsoft/windows-rs) | - | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows_x86_64_msvc 0.48.5](https://github.com/microsoft/windows-rs) | - | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows_x86_64_msvc 0.52.6](https://github.com/microsoft/windows-rs) | W | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [windows_x86_64_msvc 0.53.0](https://github.com/microsoft/windows-rs) | W | MIT OR Apache-2.0 | MIT | ff82c90f8494 | PASS |
| [winit 0.30.11](https://github.com/rust-windowing/winit) | LMW | Apache-2.0 | Apache-2.0 | 6dc0e068dcf3 e1c82e93f86e 433444accba2 56694295348e | PASS |
| [winnow 0.7.11](https://github.com/winnow-rs/winnow) | LMW | MIT | MIT | 8793aa4141de | PASS |
| [wit-bindgen-rt 0.39.0](https://github.com/bytecodealliance/wit-bindgen) | - | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | MIT | 30fefc3a7d6a | PASS |
| [writeable 0.6.1](https://github.com/unicode-org/icu4x) | lmw | Unicode-3.0 | Unicode-3.0 | cde87abe221f | PASS |
| [x11-clipboard 0.9.3](https://github.com/quininer/x11-clipboard) | L | MIT | MIT | 5832565f490e | PASS |
| [x11-dl 2.21.0](https://github.com/AltF02/x11-rs) | L | MIT | MIT | 30fefc3a7d6a | PASS |
| [x11rb 0.13.1](https://github.com/psychon/x11rb) | direct L | MIT OR Apache-2.0 | MIT | a0b5ebe9ffb2 | PASS |
| [x11rb-protocol 0.13.1](https://github.com/psychon/x11rb) | L | MIT OR Apache-2.0 | MIT | a0b5ebe9ffb2 | PASS |
| [xattr 1.5.0](https://github.com/Stebalien/xattr) | - | MIT/Apache-2.0 | MIT | 7bdd5c5e8ad0 | PASS |
| [xcursor 0.3.10](https://github.com/esposm03/xcursor-rs) | L | MIT | MIT | a946b53db313 | PASS |
| [xkbcommon 0.8.0](https://github.com/rust-x-bindings/xkbcommon-rs) | - | MIT | MIT | 9fc7dc87fb29 35a6ef69981a | PASS |
| [xkbcommon-dl 0.4.2](https://github.com/rust-windowing/xkbcommon-dl) | L | MIT | MIT | bddfa77a3498 | PASS |
| [xkeysym 0.2.1](https://github.com/notgull/xkeysym) | L | MIT OR Apache-2.0 OR Zlib | MIT | cfbf6a2ee585 | PASS |
| [xml-rs 0.8.26](https://github.com/kornelski/xml-rs) | - | MIT | MIT | 06250c7066bc | PASS |
| [xmlwriter 0.1.0](https://github.com/RazrFalcon/xmlwriter) | LMW | MIT | MIT | 772abf07e583 | PASS |
| [yoke 0.8.0](https://github.com/unicode-org/icu4x) | lmw | Unicode-3.0 | Unicode-3.0 | cde87abe221f | PASS |
| [yoke-derive 0.8.0](https://github.com/unicode-org/icu4x) | lmw | Unicode-3.0 | Unicode-3.0 | cde87abe221f | PASS |
| [zbus 5.7.1](https://github.com/dbus2/zbus/) | direct L | MIT | MIT | a0e7d0739e03 | PASS |
| [zbus_macros 5.7.1](https://github.com/dbus2/zbus/) | l | MIT | MIT | a0e7d0739e03 | PASS |
| [zbus_names 4.2.0](https://github.com/dbus2/zbus/) | L | MIT | MIT | a0e7d0739e03 | PASS |
| [zerocopy 0.8.26](https://github.com/google/zerocopy) | L | BSD-2-Clause OR Apache-2.0 OR MIT | MIT | a03d4daa4f46 | PASS |
| [zerocopy-derive 0.8.26](https://github.com/google/zerocopy) | - | BSD-2-Clause OR Apache-2.0 OR MIT | MIT | a03d4daa4f46 | PASS |
| [zerofrom 0.1.6](https://github.com/unicode-org/icu4x) | lmw | Unicode-3.0 | Unicode-3.0 | cde87abe221f | PASS |
| [zerofrom-derive 0.1.6](https://github.com/unicode-org/icu4x) | lmw | Unicode-3.0 | Unicode-3.0 | cde87abe221f | PASS |
| [zeroize 1.9.2](https://github.com/RustCrypto/utils) | LMW | Apache-2.0 OR MIT | MIT | 836ed921bbad | PASS |
| [zerotrie 0.2.2](https://github.com/unicode-org/icu4x) | lmw | Unicode-3.0 | Unicode-3.0 | cde87abe221f | PASS |
| [zerovec 0.11.2](https://github.com/unicode-org/icu4x) | lmw | Unicode-3.0 | Unicode-3.0 | cde87abe221f | PASS |
| [zerovec-derive 0.11.1](https://github.com/unicode-org/icu4x) | lmw | Unicode-3.0 | Unicode-3.0 | cde87abe221f | PASS |
| [zune-core 0.4.12](https://github.com/etemesi254/zune-image/tree/dev/zune-core) | LMW | MIT OR Apache-2.0 OR Zlib | MIT | 3d9796539a28 4b7cfbd299de | PASS |
| [zune-inflate 0.2.54](https://github.com/etemesi254/zune-image/tree/main/zune-inflate) | lmw | MIT OR Apache-2.0 OR Zlib | MIT | e870d7fd7819 4b7cfbd299de | PASS |
| [zune-jpeg 0.4.18](https://github.com/etemesi254/zune-image/tree/dev/crates/zune-jpeg) | LMW | MIT OR Apache-2.0 OR Zlib | MIT | 3d9796539a28 fb04629b64ce | PASS |
| [zvariant 5.5.3](https://github.com/dbus2/zbus/) | L | MIT | MIT | a0e7d0739e03 | PASS |
| [zvariant_derive 5.5.3](https://github.com/dbus2/zbus/) | l | MIT | MIT | a0e7d0739e03 | PASS |
| [zvariant_utils 3.2.0](https://github.com/dbus2/zbus/) | L | MIT | MIT | 30fefc3a7d6a | PASS |
