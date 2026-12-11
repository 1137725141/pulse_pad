# PulsePad

`pulse_pad` 是一个标准宽 320 逻辑像素、紧凑宽 272 逻辑像素的 Ubuntu 与 macOS（Apple Silicon）桌面监控器和速记本。四张卡片查看 CPU、内存、根分区和网络。备忘页可切换待办清单与多条轻笔记。Rust + Slint，固定使用 Winit 和软件渲染。

A compact Ubuntu and Apple Silicon desktop monitor with a task list and pinnable notes. Four 60-unit cards share a smoked-glass panel. Settings offers 85% and 100% interface sizes. CPU, memory and network graphs show the last 60 seconds. A capacity ring shows root filesystem usage. All metrics are collected in-process.

## 构建与运行 · Build and run

使用官方 stable Rust，在 Ubuntu 桌面环境执行以下命令。

```sh
sudo apt install build-essential pkg-config libfontconfig1-dev libxkbcommon-dev libxkbcommon-x11-0
cargo build --release --locked -j 2
./target/release/pulse_pad
```

在仓库根目录运行 `./install.sh` 可构建并安装到 `~/.local/bin/pulse_pad`。在 GNOME 应用菜单搜索 **PulsePad**，或从设置页开启「开机自启」。应用菜单、Dock 和登录自启共用 `pulse_pad` 桌面标识。运行 `./uninstall.sh` 可移除程序、图标和桌面入口，配置与备忘会保留。

Run `./install.sh` for a per-user desktop installation, or `./uninstall.sh` to remove it. The binary embeds its fonts, including common CJK text and tabular digits. Run it from an X11 or Wayland desktop session.

## 在 Apple Silicon Mac 安装 · Install on macOS

1. 在 [GitHub Releases](https://github.com/1137725141/pulse_pad/releases) 下载同一版本的 `PulsePad-macos-arm64.tar.gz` 和 `SHA256SUMS.txt`。在下载目录运行下面的命令核对压缩包，输出应为 `OK`。

   ```sh
   cd ~/Downloads
   grep '  PulsePad-macos-arm64.tar.gz$' SHA256SUMS.txt | shasum -a 256 -c -
   ```

2. 双击压缩包解压，将 **PulsePad.app** 拖入「应用程序」。发行包使用 ad-hoc 签名。确认来源和校验结果后，在终端执行以下命令放行并启动。

   ```sh
   xattr -dr com.apple.quarantine /Applications/PulsePad.app
   open /Applications/PulsePad.app
   ```

3. 在齿轮设置页将更新仓库设为 `1137725141/pulse_pad`，开启「启动时自动检查更新」。此后点「更新并重启」即可升级。开启「开机自启」后，LaunchAgent 将在下次登录时启动当前路径的应用。移动应用后重新切换一次开关即可更新路径。

The download includes a signed arm64 executable, icon and fonts. On a Mac build host, install Xcode Command Line Tools, Rust and `brew install librsvg`, then run `scripts/package_macos_app.sh`. Outputs are in `target/macos/`.

## 操作 · Controls

| 操作 / Action | 功能 / Behavior |
| --- | --- |
| 监控、备忘或 `Ctrl+1` / `Ctrl+2` | 切换页面 · Switch pages |
| 图钉 / Pin | 切换置顶，效果取决于窗口管理器 · Keep above where supported |
| 齿轮 / Settings | 打开内嵌设置，点齿轮返回，或点击分段胶囊直接切页 · Open settings or return to the previous page |
| 设置 → 监控卡片 / 网络监测接口 | 显隐和排序卡片，选择或过滤网卡 · Manage cards and interfaces in Settings |
| 卡片 / Card | 展开或收起详情，根目录排名支持手动刷新 · Open one drawer at a time |
| 顶栏空白 / Toolbar space | 拖动窗口 · Drag the frameless window |
| `×` / `Ctrl+W` | 保存并关闭 · Flush and close |

备忘页内的「待办」和「笔记」各占整页。待办按 Enter 或点击 + 添加，点击未完成项的文字即可编辑，Enter 保存、Esc 取消。星标优先，完成项沉底，可单条删除或清理已完成。

「笔记」以第一行非空文本为标题，下一行作预览。可新建、复制全文、置顶或删除，置顶优先，同组按最近编辑排序。点击卡片进入多行编辑器，返回时自动丢弃从未输入正文的空白草稿。备忘在最后一次修改后 400ms 原子保存，返回、切页和关闭时立即写入。旧速记会从 `memos.json` 的 `scratch` 或 `scratchpad` 字段自动迁移，保留原文和待办。

The pad supports starred tasks, completion, cleanup and multiline notes. Chart generation stops in the pad and settings. Settings continues to discover network interfaces. CPU and RSS process scans run only while the corresponding drawer is open. Directory scans run in a cancellable worker, skip other mounts and cache the result.

**CPU 与内存 Top 10** 默认按应用合并。展开后点「进程」可看单个进程；两个抽屉共享此偏好。Ubuntu 分组依次采用 systemd 应用 scope、可执行文件名和进程名。CPU 为组内单核百分比之和，多核应用可超过 100%。Linux 内存从 `statm` 按页估算：组内私有页之和，加上最大的单进程共享页数。单进程视图显示 RSS。最多展示 10 行，抽屉随实际条数调整高度。根目录排名保留前 5。

macOS 通过 Mach 读取总 CPU 和单核峰值，缺少温度读数时隐藏温度徽章。内存使用内部页减去可清除页，再加 wired 页和压缩器页。Top 10 从 libproc 读取各进程的 CPU 和物理内存占用（physical footprint），按最外层 `.app` 分组后求和。网络读取 AF_LINK 接口计数，保留 `en*` 和 `utun*`，默认隐藏回环及系统辅助接口。根目录排名只计算根卷内可读的目录，跳过 `/System/Volumes`、外部卷以及位于其他设备的 Data 卷 firmlink。

## 数据与配置 · Settings and data

Ubuntu 默认目录为 `~/.config/pulse_pad/`，支持 `XDG_CONFIG_HOME`。macOS 默认目录为 `~/Library/Application Support/pulse_pad/`。两端设置绝对路径 `PULSE_PAD_CONFIG_DIR` 可直接指定存放文件的目录。首次启动会生成 `config.toml`，备忘保存在同目录的 `memos.json`。升级时如需沿用原有记录，退出程序后将旧目录中的这两个文件复制到新目录。编辑 TOML 后重启。

```toml
frameless = true
window_opacity = 0.90
ui_scale_percent = 100
always_on_top = true
refresh_seconds = 1
group_processes_by_app = true
auto_check_updates = true
github_repo = ""  # GitHub owner/repo
order = ["cpu", "memory", "storage", "network"]
hidden = []

[network]
include = ["*"]
exclude = ["lo", "veth*", "br-*"]
# selected = "tun0"

[network.aliases]
enp3s0 = "LAN"
tun0 = "Mihomo"

[network.overrides]
docker0 = false
```

在设置页顶部可选 **85%**（紧凑）或 **100%**（标准，默认）。切换后立即生效，应用会保存 `ui_scale_percent`。四卡折叠时标准尺寸为 320 × 310 逻辑像素，紧凑档约为 272 × 264。Retina 上的每个逻辑点由屏幕对应的物理像素绘制。

不透明度滑块支持 50%–100%，默认 90%。在带合成器的 32 位 X11 窗口中，滑块调节玻璃背景。macOS 由 AppKit 裁切圆角并合成阴影，滑块控制整窗透明度，文字也随之变化。缺少合成器的 X11 环境和当前 Wayland 软件缓冲区使用深色底板。设置 `frameless = false` 可启用系统标题栏。

Network filters accept exact names and trailing-star prefix patterns. Per-interface switches override the filters. In automatic mode, a challenger must exceed the current interface’s throughput by 20% for at least four continuous seconds. A disconnected interface is replaced immediately. Settings also supports choosing a device explicitly. The network drawer shows the interface name and cumulative TX/RX. Refresh choices are 1, 2 and 3 seconds. Pin defaults to on and respects an existing `pinned` preference from older configs. Each detected interface has its own TX/RX history, capped at 60 points over 60 seconds. Root capacity is sampled every ten seconds. The ring image is reused while its displayed percentage and warning color stay the same.

## 版本更新 · Updates

设置页底部显示当前版本。构建时从 GitHub `origin` 或 Actions 仓库名推导默认的 `owner/repo`；本地仓库没有 GitHub 地址时，在设置中填写即可。启动检查和手动检查都在后台运行，支持 `HTTPS_PROXY`、`https_proxy`、`ALL_PROXY`、`all_proxy` 和 `NO_PROXY`。

齿轮上的蓝点表示有新版本。点击「更新并重启」会下载对应平台的二进制及同版校验清单，按 SHA-256 校验、保存配置和备忘、原子替换并重启。下载或校验出错时保留原程序。更新来源由设置中的 GitHub 仓库决定。

Linux 优先取 `pulse_pad-linux-x86_64`，旧 Release 可回退到 `pulse_pad`。Mac 取 `pulse_pad-macos-arm64`。已安装的应用还会校验同版压缩包，核对二进制与签名资源，然后原子切换 `Contents`。更新需要当前用户对安装位置有写权限。

Ubuntu 开发后推送到 `main` 或提交 PR，会触发 Ubuntu 和 Apple Silicon 两个原生 CI 作业。用户决定发版并推送与 Cargo 包版本相符的 `v*` 标签后，Actions 并行构建两个平台并发布上述四个附件与合并的 `SHA256SUMS.txt`。保留同内容的 `pulse_pad` 是为了兼容 Linux v1.1.0 客户端。

## 验证 · Verification

```sh
cargo fetch --locked
cargo test --locked --offline -j 2 -- --test-threads=1
cargo build --release --locked --offline -j 2
sudo apt install xvfb xauth xdotool x11-apps x11-utils jwm xcompmgr
xvfb-run -a -s "-screen 0 800x800x24 -dpi 96" python3 .github/check_desktop.py
```

单元测试使用无显示器的软件窗口，对实际 Slint 控件注入指针事件，并验证设置同步、抽屉、排序、400ms 防抖和关闭时的原子保存。X11 桌面回归在独立配置目录内运行 JWM 与合成器，检查真实拖动、窗口管理器的置顶状态、滑块拖动后的窗口 Alpha、四个抽屉、备忘编辑和重启恢复。回归会把实际窗口像素合成到白底，检查小字对比度，并在 CPU / Memory Top 10 的应用、进程四种视图下以 1 秒刷新各测量 60 秒。验收上限为单核 CPU 3%、VmRSS 和 VmHWM 各 50,000,000 字节。

v1.0 单进程视图在 Ubuntu 22.04.5 的 QEMU/Xvfb 对照测试中，运行 JWM 与 xcompmgr，显示全部四张卡片并保持 233 个可见进程。相同条件下，优化前后 PulsePad 单核 CPU 从 20.98% 降至 2.73%，实测重绘从 19.13 降至 1.00 帧/秒。优化后展开态 VmRSS 为 15.21 MB。

Top 10 在 Ubuntu 22.04.5 的 QEMU/Xvfb 环境实测，启用 X11 共享内存，保留 233 个可见进程、全部四张卡片与 1 秒采样。每种视图连续测量 60 秒。CPU 抽屉按应用和按进程时分别占单核 2.93% 和 2.56%，内存抽屉分别为 2.10% 和 2.38%，展开态 VmRSS 为 16.62–16.84 MB。相同虚拟机缺少 `/dev/shm` 时，软件后端回退到整窗传输，实测最高单核占用为 3.35%。

Apple Silicon CI also packages the real Release app and checks its signature and update rollback. One Release-profile process checks opacity, both scale presets and opening the CPU drawer immediately after restoring standard scale. A fresh process runs the AppKit/Winit window and samples its own libproc physical footprint and resident size once per second. Each Top 10 view warms up for 10 seconds, then reports start, end, peak and signed delta over at least 61 seconds. Both processes also check the kernel lifetime footprint peak to catch allocations between samples. The footprint peak must stay below 50,000,000 bytes including warm-up, steady-state net growth must be at most 512 KiB, and single-core CPU must stay below 3%. The benchmark can be run locally with an isolated data directory:

```sh
SLINT_SCALE_FACTOR=2 cargo bench --locked -j 2 --bench macos_resources -- --appearance
SLINT_SCALE_FACTOR=2 cargo bench --locked -j 2 --bench macos_resources
```

The X11 regression also checks the desktop window class, per-user autostart file, update settings, grouped and individual views, and save-on-SIGTERM. Offline update tests cover valid and tampered downloads, executable replacement, successful launch and rollback. The workflow builds and tests with two Cargo jobs. Bundled Noto glyphs are distributed under the [SIL Open Font License](ui/assets/OFL.txt).
