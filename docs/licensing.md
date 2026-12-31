# PulsePad 的许可证与对应源码

**GPL-3.0-only** · [GNU GPL 第 3 版英文原文](../LICENSE) · [第三方声明](../THIRD_PARTY_NOTICES.md) · [逐项审计记录](../LICENSES/review.json)

个人和企业可以免费使用 PulsePad，也可以用于商业活动、研究、修改、销售副本和提供收费支持。分发受 GPL 覆盖的修改版时，请保留版权、许可和免责信息，注明修改及日期，按 GPL 第 3 版授予接收者相同的自由。分发二进制程序还需要按第 6 条提供对应源码。项目选择的版本仅为第 3 版，以英文原文为准。程序按原样提供，在适用法律允许的范围内不提供担保。

维护者可以提供商业服务，并可在拥有相应权利的范围内另行授权。贡献者保留其贡献的权利。提交贡献不会自动转让版权或授予维护者另行许可的权利。免费开源是本版的发行方式，未来产品和服务的定价另行决定。已获得的本版 GPL 权利继续受该许可证保障。

## Corresponding source

For releases using this workflow, open the [release list](https://github.com/1137725141/pulse_pad/releases) and select the **exact version** shown in Settings → About PulsePad. Download the following files from that release, alongside the binary, at no extra charge.

- `PulsePad-vX.Y.Z-source.tar.gz` contains the project at the build commit, Rust and Slint sources, locale tables, resource inputs, installer, tests, build and packaging scripts, Cargo.lock, the local surface adapter and vendored dependencies. Its Cargo source replacement also covers the pinned Git dependency.
- `PulsePad-vX.Y.Z-licenses.tar.gz` contains the GPL, the notice index, collected texts, font and surface licenses, this guide, the audit record and the Rust distribution's standard library copyright report.
- `SHA256SUMS.txt` covers both archives and all five binary downloads. Verify the entries for the files you downloaded. Both archives include `source-info.json` with the exact commit, lockfile digest, compiler version, Rust source revision and softbuffer revision.

Extract the source archive into a short, empty path. From its top directory, use the Rust toolchain identified by `source-info.json` and the [platform prerequisites](development.en.md). The following commands use the included sources even with an empty Cargo download cache.

```sh
cargo metadata --format-version 1 --locked --offline > /dev/null
python3 -B scripts/build_release.py --offline
```

On Windows x64 use the MSVC developer tools and the static CRT flags in the [Windows build instructions](development.en.md). On Apple Silicon use the documented Xcode tools and [packaging script](../scripts/package_macos_app.sh). The release uses the unmodified compiler, target standard libraries, operating system SDKs, system libraries and general build tools installed on each platform. The source archive includes the notices for that compiler's library and a link to its exact source commit. Keep the Microsoft and Apple SDKs on their licensed build hosts. The source archive supports rebuilding and modifying PulsePad on the three specified targets. It omits unrelated dependency test media, example keys and import libraries for other targets. Windows import libraries, ring's build inputs and the release resources are retained.

The GPL selection covers the PulsePad application. The individual components and artwork retain their own terms. The original English license texts govern. The application is provided without warranty to the extent permitted by law. The source archive contains the same notices as the separate license download. The GPL, third-party index, per-crate terms and font notices are also readable offline in the app.

### Linux relinking

The Linux build uses the KDE blur protocol via Winit and wayland-protocols-plasma 0.3.8. The protocol is © 2015 Martin Gräßlin and Marco Martin, LGPL-2.1-or-later. See the full text in the [collected notices](../LICENSES/third-party.txt) under `ff84f1fb44b2`. The source download supplies both sides of the link under section 6(a) and (d) of LGPL 2.1. You may modify and relink them and debug those modifications.

To test a change in an extracted source archive, copy `vendor/wayland-protocols-plasma-0.3.8` to `local-protocols` at its root. Edit `local-protocols/plasma-wayland-protocols/src/protocols/blur.xml` and add this entry under the existing `[patch.crates-io]` table in the root Cargo.toml.

```toml
wayland-protocols-plasma = { path = "local-protocols" }
```

Re-resolve that path locally. Building regenerates the bindings from XML and links your modified copy into the executable. These steps work offline with the toolchain and system prerequisites installed.

```sh
cargo update --offline -p wayland-protocols-plasma
python3 -B scripts/build_release.py --offline
```

## 授权依据

审计基线为 v1.12.0 工作区。当前主线的 79 条提交记录指向同一公开 GitHub 身份 `1137725141`。Git 署名可以查证提交来源，单凭署名无法证明每个素材的版权链。项目方对其有权授权的 Rust、Slint、脚本、文档和新增八语文本选择 GPL-3.0-only。下表对外部材料单独记录。

| 范围 | 取证及处理 |
| --- | --- |
| Slint | 锁定 slint 和 slint-build 1.12.1。按 [v1.12.1 授权说明](https://github.com/slint-ui/slint/blob/v1.12.1/LICENSE.md) 选择 GPL-3.0-only。11 个包提供该选项，保留 SixtyFPS GmbH 的声明。静态链接的桌面程序连同对应版本的 Slint 源码、生成输入和构建步骤一同提供。独立辅助库按各自清单选择。 |
| Slint 素材 | [上游文件级标记](https://github.com/slint-ui/slint/blob/v1.12.1/REUSE.toml) 和各包 LICENSES 目录用于核对 Fluent、Material、Cosmic、DejaVu、指针和项目标识。编译样式为 Fluent Dark。随源码提供的其他样式保留原条款和署名。 |
| softbuffer | [适配说明](../crates/softbuffer/README.md) 区分本地三端呈现层和 Linux 的 [0.4.6 上游源码](https://github.com/rust-windowing/softbuffer/tree/ad3bd6d2f930391e5840752a0f4514874821d5ea)。上游选 MIT，保留原 MIT、Apache-2.0 文件。本地新增部分采用 GPL-3.0-only。 |
| 常规依赖 | 对照 Cargo.lock、元数据、目标依赖树、源码中的单文件授权和版权头。多选时见 Selected 列，AND 组合同时满足。保留适用的 NOTICE、专利条款、BSD 声明、Unicode、网络协议和数据集文本。 |
| 补充证据 | [补充原文](../LICENSES/supplements.txt) 包括对应版本上游工作区条款、IJG 9a、图像滤镜、字体、LLVM 和 MPL 文件级声明等。[simd_helpers](https://github.com/lu-zero/simd_helpers/commit/1f2abcdd342c33f85d9ccddeabc3e957583caa61) 明确追溯覆盖 0.1.0 和生成代码。[drm-fourcc](https://github.com/dzfranklin/drm-fourcc-rs/pull/21) 补入清单声明的 MIT 正文，同时附 Linux v5.10 DRM 头文件的 Intel 许可。 |
| 安装与打包 | 根目录脚本和三平台打包流程纳入对应源码。Linux 入口模板见 6231c04。应用内托盘图形由项目代码绘制或调用系统图标接口，Windows ICO 和 Mac 从 SVG 转换的图标沿用下表审核。 |

### 字体和图标

两种字体来源均按 SIL OFL 1.1 处理。允许在应用中嵌入和再分发，可制作子集、转换格式并修改。保留署名和完整 OFL，修改后的字体继续按 OFL 提供，遵守保留字体名称条款，字体组件不得单独出售。使用 PulsePad 系列名称，位图和 SDF 也按同一方式处理。上游授权说明见 [Noto Sans CJK 2.004](https://github.com/notofonts/noto-cjk/tree/523d033d6cb47f4a80c58a35753646f5c3608a78) 和 [SIL OFL 正文](https://openfontlicense.org/open-font-license-official-text/)。

| 文件 | 来源和版权 | 处理与证据 | 状态 |
| --- | --- | --- | --- |
| ui.ttf | Noto Sans CJK SC Regular 2.004，Adobe、Google | 重命名子集，223 个轮廓与上游转换结果逐字匹配 | PASS |
| medium.ttf | 同系列 Medium 2.004，Adobe、Google | 223 个轮廓，保留数字宽度 | PASS |
| captions.ttf | 同系列 Regular 2.004，Adobe、Google | 436 个轮廓，复核两档转换容差 | PASS |
| notes.a8 | 同系列 Regular 2.004，Adobe、Google | 13 px，44,810 个字形，逐字复核度量和像素 | PASS |
| reading.a8 | 同系列 Regular 2.004，Adobe、Google | 22 px，4,487 个字形，逐字复核度量和像素 | PASS |
| reading-extra.a8 | 同系列 Regular 2.004，Adobe、Google | 补齐界面在 22 px 缺少的 675 个字形，复用 Reading 索引，逐字复核度量和像素 | PASS |
| credits.a8 | Cantarell Regular 0.05，Understanding Limited、Jakub Steiner | sctk-adwaita 0.10.1 中字体的三个 13 px 字形，归入 PulsePad Notes。原版权和 OFL 见该包的声明 | PASS |
| pulse_pad.svg、pulse_pad.ico | 分别追至 6231c04、562310d | 应用、桌面、关于页和安装包共用。所有者已确认两种格式均为项目自制 | PASS |
| disclose.png、disclose_right.png、pin.png、refresh.png、settings.png、play.png、presets.png | 各自引入提交见审计记录 | 所有者确认的项目自绘控件 | PASS |
| sun.svg、moon.svg、gpu.svg | 332513b、484c507 | 所有者确认的项目自绘图形 | PASS |
| docs/images 下 12 张 PNG | 3445114，八语 overview 图为 v1.13.0 实拍，使用合成待办和回环测试主机 | 截图内图标的项目来源已确认 | PASS |

2026 年 12 月 30 日，项目所有者确认全部应用和工具栏 SVG、PNG、ICO 均由本项目设计或绘制。上述 12 项图标按 GPL-3.0-only 随项目分发。5 张文档截图使用相同界面和图标，字体另按各自 OFL 条款处理。审计清单同时保留引入提交和文件指纹。

[字体复核脚本](../scripts/check_fonts.py) 检查整段字体选择和字形覆盖，使用 `--upstream` 还能核实轮廓和位图。原始可修改的字体子集和位图随源码提供，构建时用 build.rs 生成 SDF。使用 `--build-credits` 从锁定的 Cantarell 重建三个署名字形。使用 `--upstream <TTC 目录> --build-reading` 从 Noto Sans CJK SC 2.004 重建界面专用补集。[OFL 与署名](../ui/assets/OFL.txt) 和第三方声明都随包提供。

### 单文件和子目录条款

- **libfuzzer-sys 0.4.9**。锁内未启用，随离线源码归档。按包内 `update-libfuzzer.sh` 指定的 [LLVM 树](https://github.com/llvm/llvm-project/tree/ab51eccf88f5321e7c60591c5546b254b6afab99/compiler-rt/lib/fuzzer) 对照了全部 61 个文件的 Git Blob。57 个文件头含 Apache-2.0 WITH LLVM-exception，另四个是 README、构建脚本和两份 CMakeLists。按 [compiler-rt 本目录的完整条款](https://github.com/llvm/llvm-project/blob/ab51eccf88f5321e7c60591c5546b254b6afab99/compiler-rt/LICENSE.TXT) 保留 LLVM 例外、旧 NCSA/MIT 文本和 CREDITS。Rust 包装选 MIT。表中 Selected 对应 Cargo 声明，文件级条款另行累加。
- **sctk-adwaita 0.10.1**。对照了 2022 年 4 月 [snui 的矩形路径代码](https://gitlab.com/snakedye/snui/-/blob/2c79e2e73a1d15dd6180262d57c155cf2b52e1f3/src/widgets/shapes/rectangle.rs) 和 [sctk 早期实现](https://github.com/PolyMeilex/sctk-adwaita/blob/5c5050dfdc71af864c1d9515c2bd6c2dfa101016/src/lib.rs)。两者的游标、圆角绘制和注释对应。snui 已采用 MPL-2.0，未见适用的 Exhibit B 声明。保留 MIT、snui 归属注释和完整 MPL，按文件范围提供 `vendor/sctk-adwaita-0.10.1/src/lib.rs` 原样源码，接收者可继续按 MPL 获取和修改该文件。组合程序用 GPL 第 3 版。[Mozilla 对第 3.3 条的说明](https://www.mozilla.org/en-US/MPL/2.0/combining-mpl-and-gpl/)
- **objc2-encode 4.1.0**。六个 Rust 文件实现类型编码的解析、展示和比较，未包含框架绑定或生成自 SDK 的文件，采用 MIT。对 `objc2 0.6.1` 的系统版本读取及测试另按上游明确引用的 [Rust 变更](https://github.com/rust-lang/rust/pull/138944) 和 [objrs 用例](https://gitlab.com/objrs/objrs/-/tree/b4f6598696b3fa622e6fddce7aff281770b0a8c2) 补入 MIT 声明。
- **wayland-protocols-plasma 0.3.8**。Rust 包装采用 MIT，30 个 XML 分别复核。17 个 LGPL-2.1-or-later、10 个 MIT-CMU、1 个 BSD-3-Clause、1 个 MIT。Linux 上 Winit 引用了 `blur.xml`。保留协议署名、完整条款与[重新链接说明](#linux-relinking)，分发方式按 LGPL 2.1 第 6 条处理。
- **fullscreen-shell.xml** 是余下的 1 个 XML。[KDE 引入提交](https://github.com/KDE/kwayland/commit/03d462bbbac0c292beed03d3a5682bb90c893633) 明确说明复制自 Weston 1.5。两个文件逐字节相同，SHA-256 为 `2ccd919a865e8d5cc107842a387989746d78ec6c1ff07e163ffd6aa78e3807b5`。沿后续拼写修正和[目录迁移](https://github.com/KDE/plasma-wayland-protocols/commit/29372f6283ac346c1a59864f47b44fbac6c27dab) 追到锁定版本。保留 [Weston 1.5.0 COPYING](https://github.com/wayland-mirror/weston/blob/1.5.0/COPYING) 和协议作者署名。另一个包 wayland-protocols 中较新的不稳定版按其[独立许可声明](https://github.com/wayland-mirror/wayland-protocols/commit/18032f6672ea26033c9fce2134c5f3357c62b414)保留。

### 分发范围与复核结论

PASS 表示本轮查到了适用条款、对应来源和保留的声明。NOTICE 表示已核对本版分发范围、已落实署名或内容调整，并记录剩余证据局限。REVIEW 表示存在待处理的问题。BLOCKED 用于已确认缺少必要授权或条款不兼容的情况。发布门禁同时阻止 REVIEW 和 BLOCKED。清单校验只能证明当前内容和已检查的材料一致。

- **Apple 绑定**。30 个包选择 MIT。25 个含 `src/generated` 的包来自两个版本的框架生成器，另有 objc-sys 0.3.5、objc2 0.5.2 和 0.6.1、block2 0.5.1 和 0.6.1 共 5 个运行时、FFI 与 Block 包。16 个在 macOS 运行依赖图中，14 个仅在锁定的源码包中。已对照各包的 `.cargo_vcs_info.json`、`header-translator` 标记及文件内容。5 个手写运行时包按 MIT 保留原声明，列入 PASS。25 个生成绑定保留接口和上游 SDK 风险说明，列入 NOTICE。归档从生成的 Rust 文件中去除接口文档正文，保留生成标记、署名、许可及宏所用的文档属性。未发现随包分发 Apple SDK 原始头文件或库。构建者自行取得 Xcode。Apple 的协议分别涉及 macOS 应用分发与 SDK 本身的复制及衍生作品，上游仍对后者提出疑问。[上游说明](https://github.com/madsmtm/objc2/blob/e68410e22a2d29d5f37a0b4c1b7e8e194808eade/LICENSE.md) · [Apple 协议第 2 节](https://www.apple.com/legal/sla/docs/xcode.pdf)
- **dispatch 0.2.0**。Cargo 明确声明 MIT。已保留作者署名和 MIT 条款。发行包和[对应提交](https://github.com/SSheldon/rust-dispatch/tree/82d6c7a5b75dc0c71c3f46f87bb6c16a476f7748)均缺少独立许可文本，本次按该版清单中的作者和 MIT 声明提供无年份的 Copyright (c) Steven Sheldon 及完整许可文本。该署名由分发方根据上游元数据整理，列入 NOTICE。[上游记录](https://github.com/SSheldon/rust-dispatch/issues/18)
- **resvg 0.45.1**。[IIR 模糊实现](https://github.com/linebender/resvg/blob/1b6c2fddbcbeffa8135df4323b02aaae84890907/crates/resvg/src/filter/iir_blur.rs)引述 Pascal Getreuer 的简化 BSD 代码。核对了该链接在 2017 年 12 月 12 日的作者页面，明确将 `gaussianiir2d.c` 纳入简化 BSD 或 GPL 第 3 版及以后版本的可选授权，下载文件名为 `gaussianiir-20111112.zip`。沿用 resvg 选用的简化 BSD 路线。已附作者 2013 年同一算法的许可。另一份[早期实现](https://github.com/FFmpeg/FFmpeg/blob/n3.3/libavfilter/vf_gblur.c)列出 2011 年署名及 BSD 两条款。已同时保留 2011 年 Pascal Getreuer 署名、2011–2013 年原声明及完整简化 BSD 条款。原压缩包内逐字措辞未独立核实，列入 NOTICE。

作者网页的 Common Crawl 证据位于 `CC-MAIN-2017-51`，记录 ID 为 `b9c0db1e-4f4e-457c-be93-ceeeb9ff4229`。文件路径为 `crawl-data/CC-MAIN-2017-51/segments/1512948517350.12/warc/CC-MAIN-20171212153808-20171212173808-00283.warc.gz`，偏移 349273601 字节，压缩长度 9310 字节。按 WARC 标注长度提取后，记录和正文均与存档摘要吻合，HTML 正文的 SHA-256 为 `734fa186fccd1996917a2f197ccee23f7672f4fe897ab07fb7042723875afa95`。该记录带有长度截断标记，保存了授权段落和下载链接，取证范围限于网页。

下表按发行包内 `.cargo_vcs_info.json` 的提交号归并 30 项 Apple 绑定复核记录。「运行」是三端发行目标的正常依赖路径。这些包仅在 Mac 上进入运行路径。源码归档还附带完整锁文件所需的 14 个包。

| 上游提交及声明 | 涉及包 | 运行 | 仅源码 | 核对位置 |
| --- | --- | ---: | ---: | --- |
| [4fc083f1](https://github.com/madsmtm/objc2/blob/4fc083f1c6d6784577e38b0ee8dbd344481e2fd2/LICENSE.txt) | objc-sys 0.3.5、objc2 0.5.2、block2 0.5.1 | 3 | 0 | objc-sys 的运行时声明、objc2 的消息和引用计数实现、Block.h 绑定 |
| [e282618b](https://github.com/madsmtm/objc2/blob/e282618be4c3a3b9542957e0c8540e9588472ce8/LICENSE.txt) | 14 个 objc2 框架包 0.2.2 | 3 | 11 | 各包 `src/generated` 下带 header-translator 标记的声明及文档 |
| [e68410e2](https://github.com/madsmtm/objc2/blob/e68410e22a2d29d5f37a0b4c1b7e8e194808eade/LICENSE.md) | objc2 0.6.1、block2 0.6.1 | 2 | 0 | `src/ffi`、消息发送和 Block.h 绑定 |
| [e68410e2](https://github.com/madsmtm/objc2/blob/e68410e22a2d29d5f37a0b4c1b7e8e194808eade/LICENSE.md) | dispatch2 0.3.0、10 个 objc2 框架包 0.3.1 | 8 | 3 | 各包 `src/generated` 下生成代码及相应 SDK 版本 |

对照打包源码和上游的生成记录，生成环境可归为两组。

- 0.2.2 系列的 14 个框架包对应 Xcode 15.4。上游列出的 macOS 覆盖范围截至 14.5。[对应提交的生成说明](https://github.com/madsmtm/objc2/blob/e282618be4c3a3b9542957e0c8540e9588472ce8/crates/objc2/src/topics/about_generated/README.md)
- 0.3.1 系列的 10 个框架包与 dispatch2 0.3.0 位于同一提交。该提交的生成器回归指定 Xcode 16.3，更新记录也说明从 16.2 升到 16.3。上游明确提到头文件中的部分文档会进入生成结果。复核范围包括随源码归档的注释和未启用模块。[生成器回归](https://github.com/madsmtm/objc2/blob/e68410e22a2d29d5f37a0b4c1b7e8e194808eade/.github/workflows/ci.yml#L277-L310) · [更新记录](https://github.com/madsmtm/objc2/blob/e68410e22a2d29d5f37a0b4c1b7e8e194808eade/crates/objc2/src/topics/about_generated/CHANGELOG.md#L128) · [文档来源](https://github.com/madsmtm/objc2/blob/e68410e22a2d29d5f37a0b4c1b7e8e194808eade/crates/objc2/src/topics/about_generated/README.md)

本版共 518 项 PASS、27 项 NOTICE，33 项素材均为 PASS。正式归档先核对 Cargo 文件摘要，再对上述绑定的生成文档做限定处理，重算文件校验值并核对整包源文件指纹。版本、许可、用途或通知变化均触发复核。

## 复核与维护

首次从 Git 检出后运行 `cargo fetch --locked`，随后离线核对。

```sh
python3 -B scripts/check_licenses.py
python3 -B scripts/check_fonts.py
python3 -B scripts/package_source.py --preview
python3 -B scripts/package_source.py --preview --verify
```

新版本或素材发生变化时，用 `scripts/check_licenses.py --generate` 生成供评审的声明与统计，按 `scripts/package_source.py --inventory` 对照 vendored 文件的 SHA-256 清单。逐项检查新文件来源、许可证选择、授权头、修改记录和构建用途，再由维护者更新审计文件及公开文本的精确指纹。保留原始声明，避免把作者联系人当成应用用户数据。开发演练包标为 `uncommitted-preview`，仅供本地核对。

`review.json` 的 `inventory.components` 按审核状态记录各组件及版本，指纹关联来源、使用范围、许可选择和声明正文编号。新包及条件变化的包自动进入 REVIEW。原 BLOCKED 须单独处理。补全证据后再移动相应条目并重新生成，核对统计和差异。本地 softbuffer 适配代码也单独校验。更换已核实声明时，在公开扫描脚本相应文件的指纹集合中追加新值，以便历史内容继续接受原有校验。

正式工作流按构建提交执行 `scripts/check_licenses.py --release` 和 `scripts/package_source.py --commit <SHA>`。源码发布前要求干净检出、同一锁文件、已复核的第三方文件、可从空缓存离线构建的源码包。汇总时再次逐文件校验两份归档，与安装包共用 SHA-256 清单。应在提供二进制下载的同时持续提供对应源码，迁移下载位置时保留同等访问方式和明确链接。

**历史发布**。只读核对了 v1.1.0 至 v1.11.0 的 16 个 Release 和标签。下载的 16 份 `SHA256SUMS.txt` 的摘要及其中列出的 63 个程序和安装包摘要均与 GitHub 附件元数据一致。本次核对范围是清单和远端摘要。各标签根目录均缺少 `LICENSE` 与 `THIRD_PARTY_NOTICES.md`，各 Release 均缺少独立的对应源码和许可归档。旧版本应逐一追溯实际构建提交、当时的依赖和素材授权，保存旧程序的校验记录，再评估由维护者单独提供可查证的历史源码与声明。当前版本的许可选择和源码归档仅对应本版。


## Installer tooling

Windows Setup is built with [Inno Setup 7.1.1](https://github.com/jrsoftware/issrc/tree/is-7_1_1) by Jordan Russell and Martijn Laan. The installer engine and included translations retain their [upstream terms](https://github.com/jrsoftware/issrc/blob/is-7_1_1/license.txt). The packaging script checks the compiler download against a pinned SHA-256. The macOS packaging host uses ds-store 1.3.1 to write Finder layout metadata. Debian builds use dpkg-deb and dpkg-shlibdeps. These tools are build prerequisites. The corresponding source archive includes the packaging scripts and installer definitions.
