# PulsePad

`pulse_pad` 是一个标准宽 320 逻辑像素、紧凑宽 272 逻辑像素的 Ubuntu 与 macOS（Apple Silicon）桌面监控器和速记本。四张卡片查看 CPU、内存、根分区和网络。备忘页可切换待办、轻笔记与纯文本剪贴板历史。VPS 页可同时查看最多三台主机的延迟与资源。Rust + Slint，固定使用 Winit 和软件渲染。

A compact Ubuntu and Apple Silicon desktop monitor with a task list and pinnable notes. Four 60-unit cards share one light or dark glass panel. Follow the system appearance or switch manually. Each theme remembers its own opacity. Settings offers 85% and 100% interface sizes. CPU, memory and network graphs show the last 60 seconds. A capacity ring shows root filesystem usage. All metrics are collected in-process.

## 构建与运行 · Build and run

在 Ubuntu 桌面上使用官方稳定版 Rust（最低 1.85）。以下命令从仓库根目录执行。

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
| 监控、备忘、VPS 或 `Ctrl+1` / `Ctrl+2` / `Ctrl+3` | 切换页面 · Switch pages |
| 太阳或月亮 / Sun or moon | 立即切换日间或深色，记住手动选择 · Switch theme and exit automatic mode |
| 图钉 / Pin | 切换置顶，效果取决于窗口管理器 · Keep above where supported |
| 齿轮 / Settings | 打开内嵌设置，点齿轮返回，或点击分段胶囊直接切页 · Open settings or return to the previous page |
| 设置 → 监控卡片 / 网络监测接口 | 显隐和排序卡片，选择或过滤网卡 · Manage cards and interfaces in Settings |
| 卡片 / Card | 展开或收起详情，根目录排名支持手动刷新 · Open one drawer at a time |
| 顶栏空白 / Toolbar space | 拖动窗口 · Drag the frameless window |
| `×` / `Ctrl+W` | 保存并退出，或按设置缩进可用托盘 · Flush and close or hide to tray |
| `Ctrl+F` / macOS `⌘F` | 在应用内搜索待办、笔记和剪贴板 · Find in Pad |
| 双击顶栏空白 / Double-click toolbar space | 切换 320 × 36 单行迷你模式 · Toggle Mini Pill |
| 再次启动 / Launch again | 唤出或隐藏现有实例 · Toggle the existing instance |

备忘页内的「待办」「笔记」「剪贴板」各占整页。待办按 Enter 或点击 + 添加，点击未完成项的文字即可编辑，Enter 保存、Esc 取消。星标优先，按住未完成项的文字上下拖动，可在同一组内排序。专注计时和提醒跟随任务。完成项沉底，可单条删除或清理已完成。

- 点待办右侧的小钟，选今天、明天或输入日期，时间用本地 24 小时制。可选单次、每天、工作日或每周。点「10 分钟后」或「1 小时后」可追加一次稍后提醒。延后跨过了原定时刻时，跳过这次原提醒，下一轮仍按原时间。跨多天只补发一次，完成或删除会取消提醒。退出期间错过的提醒在下次启动时补发。桌面通知需系统授权。
- 任一主页面按 `Ctrl+F`（macOS 用 `⌘F`），也可点备忘页的放大镜。搜索匹配正文，不区分大小写。点结果可定位待办、打开笔记或复制剪贴板内容。Enter 打开首项，Esc 退出搜索。

「笔记」以第一行非空文本为标题，下一行作预览。可新建、复制全文、置顶或删除，置顶优先，同组按最近编辑排序。误删后可在笔记列表上方点「撤销删除」，每条保留 5 秒，退出应用即失效。点击卡片进入多行编辑器，点「预览」查看标题、项目符号、引用和围栏代码块。预览是只读纯文本，不加载图片、HTML 或远端内容，长文只显示开头，可随时返回编辑全文。返回时自动丢弃从未输入正文的空白草稿。备忘在最后一次修改后 400ms 原子保存，返回、切页和关闭时立即写入。旧速记会从 `memos.json` 的 `scratch` 或 `scratchpad` 字段自动迁移，保留原文和待办。

The pad supports starred tasks, completion, cleanup and multiline notes. Local CPU, memory and network history keeps updating on the Pad, Settings and VPS pages and in Mini Pill, even with alerts off. A hidden or minimized window samples every five seconds. Returning to Monitor draws the last 60 seconds of readings. Local charts are rendered only on the visible Monitor page. By default, process scans run only with a visible CPU or Memory drawer. Optional CPU snapshots are described below. Directory scans run in a cancellable worker, skip other mounts and cache the result.

**CPU 与内存 Top 10** 默认按应用合并。展开后点「进程」可看单个进程；两个抽屉共享此偏好。抽屉中的 `60s ↑` 为最近一分钟的全机占用峰值。点本机排行榜的放大镜，按名称筛选全部可读进程或应用，再取前十项。下个采样周期更新，Esc 清除。Ubuntu 分组依次采用 systemd 应用 scope、可执行文件名和进程名。CPU 为组内单核百分比之和，多核应用可超过 100%。Linux 内存从 `statm` 按页估算：组内私有页之和，加上最大的单进程共享页数。单进程视图显示 RSS。最多展示 10 行，抽屉随实际条数调整高度。根目录排名保留前 5。

macOS 通过 Mach 读取总 CPU 和单核峰值，缺少温度读数时隐藏温度徽章。内存使用内部页减去可清除页，再加 wired 页和压缩器页。Top 10 从 libproc 读取各进程的 CPU 和物理内存占用（physical footprint），按最外层 `.app` 分组后求和。网络读取 AF_LINK 接口计数，保留 `en*` 和 `utun*`，默认隐藏回环及系统辅助接口。根目录排名只计算根卷内可读的目录，跳过 `/System/Volumes`、外部卷以及位于其他设备的 Data 卷 firmlink。

### 从读数到详情

- **回看刚才的波动**　把鼠标移到 CPU、Memory 或 Network 曲线上。三张卡片一起显示同一个采样时刻的读数。缺少对应样本时显示横线，移出曲线恢复实时数据。
- **固定关注**　点本机 CPU 或 Memory 排行里的名称，可同时看 CPU、内存、运行时长和最近 60 秒的峰值。点「+ 关注」将它留在榜单下方，退出前十也能查看，最多三项。点固定行再点「取消关注」可移除。按 Esc 返回排行。应用名保存在 `config.toml` 的 `watched_apps`，单进程按 PID 和启动标识区分，只在当前会话有效。打开这两个抽屉时才随排行采样，首个 CPU 差值要等下一次采样。
- **查大目录**　展开本机 Storage 后，点一个目录名进入下一层，查看其中占用最大的五个子目录。可停止统计、刷新、返回上级（Esc）或根目录、复制当前路径，或在系统文件管理器中打开。只计算同一文件系统内可读的目录，跳过挂载点和符号链接。嵌套目录的排行不写入磁盘历史。远端只读，仍提供根目录 Top 5。

### 误删与本机副本

点「设置 → 备忘与隐私」，按时间选择要恢复的副本，再次确认。恢复会替换全部待办和笔记，包含提醒、排序和每项累计专注分钟。请先停止关联专注。替换前自动保存当前内容，可再次恢复。剪贴板收藏和七日专注总计保持当前值。恢复后到期的提醒仍按原规则处理。

每次启动后首次修改已有内容时保存一份旧版，连续输入最多每 15 分钟备份一次，删除前还会备份尚未自动保存的修改。仅在本机保留最近 5 份有变化的副本，文件名为 `memo-history-0.json` 至 `memo-history-4.json`，权限为 0600，内容未加密。源文件超过 4 MiB 时仅保留正常保存功能，不再制作副本。副本不含剪贴板历史、收藏或远端配置。在同一页点击「清空副本」并确认可移除这 5 个位置的历史，不影响当前内容。后续修改仍会自动备份。

## 数据与配置 · Settings and data

Ubuntu 默认目录为 `~/.config/pulse_pad/`，支持 `XDG_CONFIG_HOME`。macOS 默认目录为 `~/Library/Application Support/pulse_pad/`。两端设置绝对路径 `PULSE_PAD_CONFIG_DIR` 可直接指定存放文件的目录。首次启动会生成 `config.toml`，备忘保存在同目录的 `memos.json`。迁移数据目录前先退出程序，将上述文件复制到新目录。同一台机器如需继续统计流量，请一并迁移已有的 `traffic.json` 或 `agent-traffic.json`，不要跨主机复用计数。编辑 TOML 后重启。

```toml
frameless = true
theme = "dark"
window_opacity = 0.90
light_window_opacity = 0.96
accent = "blue"
custom_accent = "#CC4884"
high_contrast = false
auto_fade = false
ui_scale_percent = 100
always_on_top = true
refresh_seconds = 1
group_processes_by_app = true
auto_check_updates = true
github_repo = "1137725141/pulse_pad"
close_to_tray = false
alerts_enabled = true
vps_background = true
mini_metrics = ["cpu", "memory", "timer"]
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

### 外观与窗口 · Appearance

- **快速换色**　点图钉左边的太阳切到日间，点月亮回到深色。所有页面和 Mini 胶囊同步换色。原来的页面、已展开的详情、计时和编辑内容都保留。
- **跟随系统**　在「设置 → 外观与窗口」中选择「跟随系统」。Ubuntu 监听桌面门户，macOS 监听原生窗口外观。Ubuntu 桌面报告“无偏好”时采用日间，未收到系统设置时沿用深色。手动点击顶栏按钮会退出跟随模式。配置项 `theme` 支持 `light`、`dark`（默认）和 `system`。
- **分别记住透明度**　在「设置 → 外观与窗口」调低当前配色的不透明度，范围 50%–100%。深色沿用 `window_opacity`（默认 90%），日间使用 `light_window_opacity`（默认 96%）。可点「通透」「均衡」「清晰」快速切换，或用滑块细调。macOS 与带合成器的 32 位 X11 窗口只调节玻璃和卡片底色。文字保持清晰，展开详情和编辑区保留较实的底色。无合成器的 X11 和当前 Wayland 软件缓冲使用对应主题的实色底板。设置 `frameless = false` 可启用系统标题栏。
- **强调色和增强对比度**　`accent` 可选海洋蓝 `blue`、薰衣草 `violet`、松石绿 `teal`、琥珀橙 `orange`。点「自选」输入六位 RGB 色值，例如 `#CC4884`，按 Enter 应用、Esc 取消。选择自选色时 `accent = "custom"`，原始色值保存在 `custom_accent`，日夜切换和增强对比度只调整显示亮度。交互控件跟随强调色，资源读数和告警保留各自配色。开启 `high_contrast` 可加深文字与背景的明暗差异，强化边框和卡片底色。
- **鼠标离开自动淡化**　`auto_fade` 默认关闭。开启后，鼠标离开监控、Mini 或 VPS 面板半秒，临时降低 15 个百分点，增强对比度下仅降低 7 个百分点，最低 50%。鼠标移入立即还原。设置、备忘、主机编辑和告警提示期间保持清晰，临时淡化不会写入偏好。

Network filters accept exact names and trailing-star prefix patterns. Per-interface switches override the filters. In automatic mode, a challenger must exceed the current interface’s throughput by 20% for at least four continuous seconds. A disconnected interface is replaced immediately. Settings also supports choosing a device explicitly. The network drawer shows the interface name and cumulative TX/RX. Refresh choices are 1, 2 and 3 seconds. Pin defaults to on and respects an existing `pinned` preference from older configs. Each detected interface has its own TX/RX history, covering the most recent 60 seconds. Root capacity is sampled every ten seconds. The ring image is reused while its displayed percentage and warning color stay the same.

## 版本更新 · Updates

展开设置中的「版本与更新」可查看当前版本，更新仓库默认预填 `1137725141/pulse_pad`，可自行覆盖。启动检查和手动检查都在后台运行，支持 `HTTPS_PROXY`、`https_proxy`、`ALL_PROXY`、`all_proxy` 和 `NO_PROXY`。

齿轮上的小圆点表示有新版本。点击「更新并重启」会下载对应平台的二进制及同版校验清单，按 SHA-256 校验、保存配置和备忘、原子替换并重启。下载时能看到进度和已收大小，服务器未提供总大小时只显示已收大小。下载或校验出错时保留原程序。窗口预检和替换在后台进行，交接期间暂时锁定操作。重启前会单独验证新版本的原生窗口初始化，再交接单例锁；安装位置权限、启动与网络错误均显示在更新卡片中。更新来源由设置中的 GitHub 仓库决定。

Linux 优先取 `pulse_pad-linux-x86_64`，旧 Release 可回退到 `pulse_pad`。Mac 取 `pulse_pad-macos-arm64`。已安装的应用还会校验同版压缩包，核对二进制与签名资源，然后原子切换 `Contents`。更新需要当前用户对安装位置有写权限。

Ubuntu 开发后推送到 `main` 或提交 PR，会触发 Ubuntu 和 Apple Silicon 两个原生 CI 作业。用户决定发版并推送与 Cargo 包版本相符的 `v*` 标签后，Actions 并行构建两个平台并发布上述四个附件与合并的 `SHA256SUMS.txt`。保留同内容的 `pulse_pad` 是为了兼容 Linux v1.1.0 客户端。

## 验证 · Verification

```sh
cargo fetch --locked
cargo test --locked --offline -j 2 -- --test-threads=1
cargo build --release --locked --offline -j 2
sudo apt install xvfb xauth xdotool x11-apps x11-utils python3-tk python3-dbus python3-gi dbus-daemon jwm xcompmgr
xvfb-run -a -s "-screen 0 800x800x24 -dpi 96 -noreset" cargo test --locked --offline -j 2 --bin pulse_pad x11_frames:: -- --ignored --nocapture --test-threads=1
xvfb-run -a -s "-screen 0 800x800x24 -dpi 96 -noreset" /usr/bin/python3 -B .github/check_portal.py
xvfb-run -a -s "-screen 0 800x800x24 -dpi 96 -noreset" python3 .github/check_desktop.py
```

安装了 Clippy 时，可另跑 `cargo clippy --locked --offline -j 2 --all-targets -- -D warnings`。桌面测试隔离会话总线。主题跟随、锁屏与解锁、文件管理器交互在专用测试总线上验证。

单元测试使用无显示器的软件窗口，对实际 Slint 控件注入指针事件，并验证设置同步、抽屉、排序、400ms 防抖和关闭时的原子保存。X11 桌面回归在独立配置目录内运行 JWM 与合成器，检查单例唤起时间、贴边隐藏与恢复、窗口穿透自救、连续复制和隐私暂停、真实拖动、窗口管理器的置顶状态、滑块拖动后的窗口 Alpha、四个抽屉、备忘编辑和重启恢复。回归会把实际窗口像素合成到白底，检查小字对比度，并在 CPU / Memory Top 10 的应用、进程四种视图以及 Network 的应用流量双榜、实时应用网速榜下以 1 秒刷新各测量 60 秒。深色监控、日间监控、Mini 和隐藏后台另用独立进程各预热 10 秒、测量至少 61 秒。各组单核 CPU 必须低于 3%，VmRSS 和 VmHWM 均须低于 50,000,000 字节。

v1.0 单进程视图在 Ubuntu 22.04.5 的 QEMU/Xvfb 对照测试中，运行 JWM 与 xcompmgr，显示全部四张卡片并保持 233 个可见进程。相同条件下，优化前后 PulsePad 单核 CPU 从 20.98% 降至 2.73%，实测重绘从 19.13 降至 1.00 帧/秒。优化后展开态 VmRSS 为 15.21 MB。

Top 10 在 Ubuntu 22.04.5 的 QEMU/Xvfb 环境实测，启用 X11 共享内存，保留 233 个可见进程、全部四张卡片与 1 秒采样。每种视图连续测量 60 秒。CPU 抽屉按应用和按进程时分别占单核 2.93% 和 2.56%，内存抽屉分别为 2.10% 和 2.38%，展开态 VmRSS 为 16.62–16.84 MB。相同虚拟机缺少 `/dev/shm` 时，软件后端回退到整窗传输，实测最高单核占用为 3.35%。

macOS 保留同尺寸的软件画布，Slint 仅重画有变化的区域。尺寸变化时重建画布，Quartz 仍在读取上一帧时才复制像素。Mac 基准中的 `draws` 统计取帧次数，`reused` 统计沿用上一帧的次数，`copies` 统计写入时发生的整帧复制。`presented` 是实际提交次数，其中 `partial` 表示 Slint 的重绘范围小于整窗。

Linux 在 X11 上复用匿名共享画布，每次局部提交都确认服务器读完，避免长期保留帧序号。分段条、开关和抽屉动画每 16 毫秒最多更新一次，到位后停止刷新。独立 Xvfb 回归校验两档缩放的 1x / 2x 像素、连续 32,768 帧后的堆增长和画布释放。Wayland、X11 窗口校验和非共享内存回退沿用上游 softbuffer 0.4.6。首次构建需通过 `cargo fetch --locked` 缓存其固定 Git 提交。

Apple Silicon CI also packages the real Release app and checks its signature and update rollback. One Release-profile process checks opacity, both scale presets and opening the CPU drawer immediately after restoring standard scale. A fresh process runs the AppKit/Winit window and samples its own libproc physical footprint and resident size once per second. Each of the four Top 10 views and the two local Network ranking views warms up for 10 seconds, then reports start, end, peak and signed delta over at least 61 seconds. Four additional processes measure dark and light dashboards, Mini and background no-draw states separately with the same warm-up and sampling window. All processes also check the kernel lifetime footprint peak to catch allocations between samples. The footprint peak must stay below 50,000,000 bytes including warm-up, steady-state net growth must be at most 512 KiB, and single-core CPU must stay below 3%. The benchmark can be run locally with an isolated data directory:

```sh
SLINT_SCALE_FACTOR=2 cargo bench --locked -j 2 --bench macos_resources -- --appearance
SLINT_SCALE_FACTOR=2 cargo bench --locked -j 2 --bench macos_resources
```

The X11 regression also checks the desktop window class, per-user autostart file, update settings, grouped and individual views, and save-on-SIGTERM. Offline update tests cover valid and tampered downloads, executable replacement, successful launch and rollback. The workflow builds and tests with two Cargo jobs. Bundled Noto glyphs are distributed under the [SIL Open Font License](ui/assets/OFL.txt).

## 桌面常驻与轻量工具

同一数据目录只运行一个实例，再次启动会显示或隐藏主窗口。窗口位置自动保存，显示器移除后钳制到可见区域。双击顶栏空白切换完整面板与 Mini Pill，再次双击恢复。原生托盘菜单提供显示/隐藏、迷你模式和退出。设置可启用关闭时缩进托盘，没有托盘宿主时正常退出。Linux 使用 D-Bus StatusNotifierItem，macOS 使用 NSStatusBar。

Ubuntu 可在「设置 → 键盘 → 自定义快捷键」中将 Alt+Space 绑定到以下命令。先解除系统已有的 Alt+Space 窗口菜单绑定。

```sh
~/.local/bin/pulse_pad
```

Top 10 的单进程视图提供结束按钮，第二次在 3 秒内确认才发送 SIGTERM。自身与 PID ≤ 1 受保护，并核对进程启动标识以防 PID 复用。切换视图或收起抽屉会取消确认。

剪贴板最多 25 条纯文本，每条不超过 8 KiB，忽略重复、空白、图片和超长内容。点击文本可复制，也可转为待办或笔记。

- **收藏**　点星标才把该条保存到本机的 `memos.json`，文件未加密，请勿收藏敏感信息。收藏优先占用名额，取消收藏后回到临时历史。「清历史」和重启仅清除未收藏项。
- **键盘**　在剪贴板页按 ↑ 或 ↓ 选择，Enter 复制纯文本，Esc 取消选择。收到新内容时清除选中，避免误复制别的条目。
- **隐私过滤**　默认跳过疑似短验证码、密钥前缀和带凭据标签的内容。可在「设置 → 备忘与隐私」关闭，重新开启会移除匹配的临时记录，保留已收藏条目。识别可能漏判或误判。复制敏感内容请先暂停。
- **暂停记录**　复制敏感文本前点「暂停记录 10m」，可提前恢复。暂停期间不读取新正文，恢复后不补录。此选项只控制 PulsePad，不影响系统剪贴板和其他程序。

macOS 用原生 NSPasteboard，在剪贴板页和复制后短时加快检查。X11 使用 XFixes 变更事件，Linux Wayland 依赖桌面的 XWayland 剪贴板桥接。无显示或剪贴板时安静降级。

异常预警默认开启，设置中可关闭。温度超过 88°C 持续 10 秒、系统内存压力连续紧绷 10 秒或磁盘可用空间低于 10% 时触发。温度低于 82°C、内存压力回到正常、磁盘可用空间高于 15% 时分别恢复，每类独立冷却 10 分钟。在「设置 → 网络与预警」关闭「内存预警优先看系统压力」（`pressure_alerts`），或系统缺少压力数据时，内存预警改用占用超过 90% 持续 10 秒、低于 85% 恢复。可见窗口短暂高亮边框，迷你模式或隐藏时通过原生通知提醒。macOS 没有温度读数时跳过温度预警。通知权限或 D-Bus 服务缺失时继续正常采样。

### 日常快捷操作

- 窗口内按 Ctrl+T 或 Ctrl+N 直接写待办或笔记，Mac 用 ⌘T 或 ⌘N。待办底栏汇总当天完成的专注轮次与分钟，含独立计时。点底栏专注统计查看最近七个本地日的分钟分布、轮次和累计时长。
- 在剪贴板页点击左上角切换临时记录有效期（退出清除、10 分钟、60 分钟），收藏始终保留。点「复制纯文本」后到目标应用按 Ctrl+V 或 ⌘V。
- 单击 Mini 的 CPU、内存或网速读数直接展开对应的可见卡片。窗口拖近屏幕边缘会吸附，按显示器布局分别记忆位置。在「外观与窗口」中可关闭磁吸或开启左右贴边隐藏。在「启动与托盘」可显示托盘 CPU 数值。鼠标离开贴边的监控窗口后移到外侧边缘即可唤回。实际定位依赖窗口管理器支持。
- 开启「外观与窗口 → 鼠标穿透」可直接操作面板后方的窗口，仅本次有效。按 Ctrl / ⌘ + Shift + X 在拥有键盘焦点时切换。窗口失去焦点后，再启动一次程序或使用托盘的显示菜单即可恢复点击。
- 有电池的设备可在 CPU 抽屉查看电量、供电状态和可用的剩余时间。点电量一行切到功率、健康度和循环次数。按系统实际提供的字段显示，最多每分钟更新一次。功率是电池端估算值。
- CPU 和内存读数突变 25 个百分点时短暂变色。「监控与采样 → 异常快照」默认关闭。开启后，在可见且未遮罩时，CPU 连续超过 90% 或内存压力持续紧绷达 10 秒，按需记录前三个应用。CPU 排行另采随后一秒的差值，榜单和触发时间分别标注。近一分钟内 Swap 增加至少 256 MiB 或可用空间减少至少 1 GiB 时记录一份摘要。每类独立冷却 10 分钟。点 CPU 抽屉底部查看最近 5 次，关闭选项或退出清空。
- 鼠标停在榜单上可查看较长的名称，双击左侧复制名称，双击右侧复制读数。网络信息行双击复制值。遮罩期间不可复制。应用流量只包含能识别归属的部分，代理可能单列，不能据此断言流量具体经过哪条线路。
- 展开 Storage 查看可用空间相对今天和七天前首个样本的变化，无基线显示横线。目录增减表示两次主动扫描中同名 Top 5 目录的占用差值。基线保存在本机私有的 `disk-history.json`。

## 内存、历史与专注

- **内存**主卡只显示已用量和总量。Linux 用 `MemAvailable` 计算占用，读取 PSI 的 `some avg10`。近 10 秒等待占比达到 1% 时提示「压力升高」，达到 10% 时提示「压力紧绷」。没有 PSI 时按占用 95% 和 98% 保守估算。macOS 读取系统压力等级。正常或未知时隐藏徽章。展开卡片查看实际 Swap 用量、容量和可用的 PSI 读数。
- **历史**按主机、接口保留最近 60 秒的样本。切到备忘、设置、VPS 或 Mini 模式后，本机仍按设置的 1、2 或 3 秒间隔记录数据，关闭异常预警也不影响记录。隐藏、最小化、贴边收起和收到系统休眠或锁屏通知时每 5 秒采样一次。GNOME 锁屏、macOS 显示器休眠或会话切换期间暂停读取剪贴板，恢复时不补采。其他桌面环境如未发送相应事件，请手动启用遮罩。返回监控页时一次绘出这段历史，正常切页不会断线。系统休眠等原因导致采样中断时，若前后有效读数相隔超过 4 秒，曲线会留白。
- **迷你模式**　双击顶栏空白进入 Mini Pill。默认显示 CPU、已用内存（GiB）和倒计时。设置 → Mini 胶囊可选「专注」或「网速」预设，或单独切换 CPU、内存、上下行网速和计时，至少保留一项。双击读数或空白区返回完整面板。温度留在完整面板，高温预警仍按设置运行。
- **专注倒计时**　点播放图标或时间开始、暂停或继续。点最右侧上下箭头，在原位置选 15、25、45 分钟或输入 1–99 分钟。按 Enter 或点确定会保存时长并回到待命。计时中打开设置会继续走时，点「重设」才按新时长重新待命。点「复位」恢复原时长，点 × 或 Esc 放弃修改。到点后边框高亮并尝试发送原生通知。也可在配置顶层填写 `focus_minutes = 45`。

### 从待办开始专注

点待办右边的时钟，切到「专注」，选 15、25 或 45 分钟。开始后 Mini 会临时显示任务标题和剩余时间，点时间暂停或继续，点方块停止。双击任务名回到完整面板，待办行显示剩余时间，点时间可回到计时。已有计时时，换一轮需要再次确认。专注与原有到期提醒相互独立。

一轮结束可点「完成」勾选待办、点「再来」重复相同时长、点「休息」计时 5 分钟，或点 × 保留待办并退出计时。只累计完整的专注轮次。当天总时长和该项累计分钟数随备忘保存，休息、提前停止与退出中的计时不计入。完成或删除正在计时的待办会结束本轮。普通 Mini 的布局与时长不变。

### 共享屏幕时的隐私遮罩

在「设置」顶部点「遮罩」，或在 PulsePad 获得焦点时按 **Ctrl + Shift + P**，Mac 也可用 **Command + Shift + P**。再按一次解除。状态保存在 `privacy_mask`，默认关闭。

遮罩保留资源数值，隐藏备忘、搜索、专注标题、地址、主机名、接口与探针名称、榜单名称及更新仓库输入框。通知改为通用提示，禁用地址复制和结束进程。剪贴板停止读取，恢复时跳过遮罩期间的复制内容，原来的 10 分钟暂停独立生效。这是屏幕展示保护，不会加密本地文件、删除已有历史或撤回已发出的系统通知。

## 网络抽屉与可选探针

展开 Network 查看系统运行时间和今日、本月的上传与下载量。统计独立于当前选中的接口。VPS 详情点「流量统计」可查看整机汇总。

**实时网速 Top 5**　点 Network →「实时网速」，默认按下载排序。点「↑ 上传」或「↓ 下载」切换，点应用查看今日和本月的双向累计。数值为最近 5 秒的平均字节速率，初次打开需等待有效样本。连接延迟识别后补记的历史字节只进入累计榜。

**近 7 天**　点「近 7 天」查看含今天在内的七个本地自然日，分别列出上传、下载与累计。浅色条的长度按每日双向总量比较。缺失显示「—」，不补成零。VPS 的「流量统计」按远端主机日历显示整机数据。

**本机应用流量 Top 5**　点击「今日」或「本月」整行，在原位同时查看上传和下载两份榜单。青绿色表示上传，蓝色表示下载。点另一行切换周期，再点选中行返回接口和探针详情。两个方向分别按累计字节降序排列，只列有流量的应用，最多各五项。

- 榜单从支持此功能的桌面版开始运行时累计，切页和收起后继续采样。应用榜展开时跟随刷新间隔，收起后约每 5 秒采样一次，Mini 约 10 秒，隐藏时约 30 秒。间隔越长，越容易漏掉短连接。网卡总量与网速仍按原刷新周期读取。原有网卡总量保留，无法追溯的旧流量不会分配给应用。应用名及日、月合计只写入本机私有的 `traffic.json`，不保存连接地址、端口或 PID。VPS 页面和无头采集端不提供应用流量榜。
- 只计入当前用户可识别的连接，排除本机回环。Ubuntu 采样 TCP，优先按桌面应用分组，打开榜单时补查仍在连接的程序。macOS 采样 TCP 和已连接的 UDP。短连接、无法归属的流量和退出期间的用量可能漏计，经代理或隧道的流量可能归到代理程序。榜单反映应用采样值，与下述网卡总量的统计范围不同。

**整机流量**

- 各主机按自己的本地日历结算。汇总常见以太网、云主网卡、无线和移动网络接口的累计字节，跳过隧道、网桥和容器虚拟网卡，减少重复计算。数值按十进制换算，仅供估算。特殊命名网卡、网络转发及云厂商计费规则可能影响对比。
- 初次启用时，若本次开机在当天或当月内，对应周期从开机计数开始。无法确定归属的旧用量不补算。跨午夜的两次采样按时间比例分摊。桌面与采集端各自每分钟在数据目录保存 `traffic.json` 和 `agent-traffic.json`，处理网卡切换、计数回退与重启。停机、断电、停采或网卡重置时可能漏计。显示「临时」时请检查数据目录权限和文件是否完好。

同一抽屉还可查看 LAN 和 Tailscale IPv4。地址来自系统接口枚举，按共享地址段、`tailscale*` 和 `utun*` 推断，其他 VPN 也可能匹配。没有匹配地址时隐藏对应行。可在配置末尾追加最多四个自己管理的 TCP 服务，默认无探针。仅在本机网络抽屉可见时检查。默认间隔 20 秒，连接预算 1.5 秒。绿灯表示低于 300 ms，黄灯表示较慢，红灯表示超时或离线。成功建连仅代表端口可达。

```toml
[[probes]]
name = "本机代理"
address = "127.0.0.1:7890"
interval_secs = 20

[[probes]]
name = "开发服务"
address = "<service_host>:443"
```

## 在应用内添加 VPS

打开 **VPS → + 添加**。名称可选，最多同时监测三台，保存后立即连接。常用读数直接显示。点卡片右上角「···」可刷新、复制地址、查看趋势、编辑、暂停或移除。复制只取主机地址，移除需再次确认。暂停状态会保留到下次启动。

- **仅延迟**　填写自己服务器上已开放的 `主机名:端口`，无需安装采集端。默认显示 TCP 建连时间。公网连接经可识别的代理或隧道接口时，改为等待服务的首字节。私网地址仍显示建连时间。
- **资源监控**　先在自己的 VPS 上运行 PulsePad 只读采集端，然后在应用中填写采集地址和令牌。概览显示 CPU、内存和根分区的已用百分比。点进主机，再点 CPU 或 Memory 看单进程 Top 10，也可切到按应用查看。点击 Storage 查看 Top 5 目录。远端不能结束进程。

### 看最近 5 分钟的线路变化

点击卡片上的延迟数字，就地展开迷你折线。初次采样时横轴从 15 秒逐步扩展到 5 分钟，左下角标出实际跨度。公网和内网分别记录原始样本，切换线路不会额外发请求。均值取有效样本，波动取相邻有效读数差的绝对值均值，跳过断档和线路切换。红点标记测量失败，未采样区间留白。切换 TCP 与首字节计时后重建该线路的统计。仅保存在内存中。

内网线路出现可确认的 Tailscale 直连或中继切换时，黄线和下方时间对应首次观测到新路径的样本。点切换记录可翻看其他事件。系统未提供可靠路径时不猜测。主机详情的线路趋势、事件、流量统计和排行榜一次只展开一项。

### 连接诊断和资源趋势

- **为什么连不上**　点主机「··· → 诊断」，也可在延迟曲线下方打开「诊断」。按已有结果区分本机离线、私网未连通、认证失败、服务响应超时、代理未收到首字节、采样过期和资源紧张，并显示下一步检查建议。只有近期有公网对照结果时才用于判断。无法确认时保留未知状态，不会发起新的网络请求。
- **过去一天的资源使用**　进入资源主机，点「趋势」。可切换 CPU、内存、根分区和 1、6、24 小时窗口。曲线按分钟显示均值，纵轴固定为 0–100%。下方显示有样本的分钟数、峰值时间、有效样本均值、峰值及首尾相差的百分点。缺测分钟留白，不当作零。鼠标移到曲线上，可查当前一分钟或该列覆盖的几分钟内的实际采样数、均值和峰值。按 Esc 收起。首次使用从收到新摘要开始积累，关闭后台守护后离开 VPS 页会产生缺口。
- 仅保存最近 24 小时内收到的有效汇总，复用本机私有的 `vps-history.json`。不保存连接详情、令牌或进程排行，也无需为这两项功能升级采集端。时间明显偏离的主机会提示检查时钟。

### 最近事件和流量额度

- **线路质量**　点击主机延迟，再点趋势右上角的 24h。按本小时与之前 23 个小时分别汇总主线路和可选公网对照的成功率、平均延迟、P95（5 ms 分桶）、中断次数、最长中断和观测时长。覆盖时长只累计连续采样的区间，暂停、长时间休眠与本机无可用网络的空档不计入。公网只在概览页采样，更换公网服务会重置该栏。两列反映客户端实际测量，不能当作服务器在线率。
- **最近事件**　点主机右上角「··· → 事件」，或进入详情后点「事件」。最近 24 小时按新到旧排列，每台最多 256 条。连续三次连接失败记为中断，恢复时显示中断时长。还会记录 CPU、磁盘告警与恢复、确认的直连和中继切换、额度提醒。只记录客户端实际观察到的变化。暂停、单次失败、公网对照失败不会被记成主机离线。
- **流量额度**　进入资源主机的「流量统计 → 设置月额度」，填整数 GB（1 GB = 10⁹ 字节），选择每月 1–31 日重置和双向合计、仅上传或仅下载。短月份取当月最后一天。默认没有额度，点「修改额度 → 关闭额度」可移除。每个账期达到 80% 和 95% 各提醒一次，一次跨过两档只提示较高档。本账期有至少 3 个连续完整观测日时，用最近最多 7 天的日均量估计本期总量，今天的实测值单独计入。未达 80% 且预计超额时，每个账期最多提前提醒一次。提醒遵循异常预警总开关。改名保留额度，更换采集地址需重新设置。
- **采集端兼容**　能上报本月总量的旧版支持月初重置。要看七日明细或自选重置日，请按下方说明升级采集端。自选账期若缺少历史，界面标记部分记录并只累计已知流量。网卡统计可能与服务商计费有差异，请以服务商账单为准。
- **本地存储**　私有文件 `vps-history.json` 保存主机标识摘要、事件、发生时间和跨重启的额度提醒进度。移除主机时清理对应记录。客户端不为日志或额度增加请求。每日流量随各机原账本滚动保留最多 31 天。

### 在同一张卡片比较两条线路

在 **VPS → ··· → 编辑主机 → 公网** 填写自己已有的公开服务。使用代理时，建议填平时登录这台 VPS 的 SSH 公网地址和实际端口，如 `<public_host>:22`。无需提供 SSH 用户名、密码或密钥。**采集** 保留原 Tailscale 地址，令牌留空沿用。保存即可，无需重装采集端。请勿为此开放新端口或公开采集端口 19190。

| 卡片读数 | 实际测量 |
| --- | --- |
| 公网建连 | 未识别到虚拟接口时，显示与指定服务建立 TCP 连接的时间。无法据此确认全程直连。 |
| 代理响应 / 隧道响应 | 识别到代理接口或其他隧道接口时，从发起连接计到同一连接首次有数据到达。包含建连、转发及服务准备时间，不能直接换算成网络往返时间或 SSH 输入延迟。 |
| 内网采集 | 使用获取资源摘要的那次 TCP 建连时间，不含 TLS 及采集端处理时间。摘要、排行榜和令牌始终只发往采集地址。 |

各行读数都排除 DNS 查询时间。每条线路独立取最近 3 次成功测量的中位数，达到 300 ms 时亮琥珀色点。失败、切换目标或计时方式、采集路径改变、长时间暂停后重新统计。公网异常不影响内网采集。内网断开时保留最后一次资源读数和离线时长。

- **显示「未响应」**　TCP 已连接，服务在本轮 1.5 秒预算内没有主动返回数据。HTTPS 等待客户端先发请求时也会这样显示，主机可能仍在线。PulsePad 仅检查有无数据到达，不读取内容，不发送任何应用数据，也不修改路由或代理。
- **控制频率**　资源卡的公网对照仅在 VPS 概览可见时运行。服务端可能记录这些未登录的连接。可调大 `poll_interval_secs` 降低整张卡的刷新频率，或清空「公网」仅保留采集。
- **主机名下的线路**　资源监控通过本机 Tailscale 的只读状态显示「直连」「节点中继」或「新加坡中继」等，时间表示资源样本的新鲜度。地区表示中继所在区域，与 VPS 的物理位置无关。未识别的地区用短代码或「中继」表示。
- **仍显示「资源监控」**　无法确认路径时保留通用文案。例如本机未提供 Tailscale 状态套接字、连接暂未活跃、地址无法唯一匹配。此功能无需修改 VPS 采集端。

双线路采集和所有 HTTP 采集都只允许回环或私网地址。域名解析结果中只要含有公网地址，就会在建连前停止并提示检查配置。单线路仍兼容明确配置的 HTTPS 网关。私网地址本身不提供加密，请使用 Tailscale 等可信加密隧道。

### 一次安装到 Ubuntu x86_64

1. 将电脑和 VPS 加入同一 Tailscale 私网，限制只有自己的设备能访问采集端口。在应用中打开 **VPS → 接入指南 → 复制常驻安装命令**。
2. 在 VPS 的私人 SSH 终端中，用准备长期运行采集端的账号粘贴整段命令并回车。命令自动读取本机 Tailscale IPv4，只绑定该私网地址。首次安装显示下载进度，校验 GitHub Release 的 SHA-256，安装到 `~/.local/bin/pulse-pad-agent`，并用 `openssl` 生成权限为 `0600` 的随机令牌。成功后可退出 SSH。
3. 在 **+ 添加 → 资源监控** 填入终端显示的采集地址和令牌。公网地址选填。已有「仅延迟」卡片可点击升级，原服务地址只供公网测速，采集地址须另填。裸主机名默认使用端口 19190。**勿分享令牌或终端截图**。
4. 应用内填写的令牌保存在本机权限为 `0600` 的 `config.toml` 中，未加密。更换采集地址须重新输入令牌。切回仅延迟会移除客户端的令牌配置。也可用下文的 `token_file` 单独存放。

安装命令使用 systemd。普通账号启用用户服务及该账号的 `linger`，使用户服务能在开机时启动、退出登录后继续运行。若系统要求授权，仅为启用 linger 请求 sudo。root 登录时使用系统服务。两种服务均在异常退出后等 10 秒再试，安装时确认自启、运行状态和私网监听。

| VPS 上的操作 | 普通账号 | root |
| --- | --- | --- |
| 查看状态 | `systemctl --user status pulse-pad-agent` | `systemctl status pulse-pad-agent` |
| 查看日志 | `journalctl --user -u pulse-pad-agent -n 30` | `journalctl -u pulse-pad-agent -n 30` |
| 停止并取消自启 | `systemctl --user disable --now pulse-pad-agent` | `systemctl disable --now pulse-pad-agent` |

**已有安装**　系统服务已经在线时无需重装。旧版前台运行的用户请先在原终端按 Ctrl+C，再用原账号执行常驻安装命令。重复执行会复用已有程序和令牌，不会升级二进制。若提示端口被占用或同名服务配置不同，先检查已有服务。需要重新查看令牌时，仅在私人终端执行 `cat ~/.config/pulse_pad/agent.token`。停用服务后，关闭账号的 linger 会影响该账号下的其他用户服务，请按需处理。

**流量账本**　采集端优先使用 `PULSE_PAD_CONFIG_DIR` 指定的绝对目录，默认使用本机数据目录。若系统服务缺少 `HOME` 且未设置数据目录，采集端可从安装脚本传入的 `…/.config/pulse_pad/agent.token` 绝对路径定位原目录。其他自定义密钥路径不会被用来存放数据。没有可用目录时显示「临时」，重启后计数不保留。

### 更新已有 VPS 采集端

**能看到 CPU、内存，却看不到流量？** VPS 上独立运行的 `pulse-pad-agent` 负责上报这些数据。桌面更新不会替换服务器程序。v1.5.0 正式版尚未上报运行时间和流量。仅有今日和本月汇总的采集端也需要升级才能查看每日明细。当前连接失败时先恢复连接，提示「暂无可统计的网卡」时请检查物理接口。

打开 **VPS → 选择主机 → 流量统计 → 如何更新**。该入口只在成功采样且缺少相应数据时出现。两种方式都适用于通过「接入指南」安装的 Ubuntu x86_64 常驻服务。使用原安装账号，普通用户和 root 均可。无需删除主机、重填令牌或开放新端口。

- **本地构建**　适合正在测试尚未发布的功能。在 Ubuntu x86_64 电脑的源码根目录，使用已编译的 `./target/release/pulse_pad` 运行下列命令。按提示输入原安装账号和 SSH 主机（格式为 `<user>@<host>`），也可输入已配置的 SSH 别名。脚本只通过 SSH 传输本地二进制和更新脚本，在 VPS 上核对 SHA-256。首次连接请核实主机指纹。

```bash
bash scripts/update_vps_agent.sh
```

- **正式版**　包含每日流量的新版发布后，点击「复制 VPS 更新命令」，登录 VPS，在私有终端粘贴执行。脚本下载 GitHub 最新正式版的 Linux 文件并校验同版 `SHA256SUMS.txt`。若下载的版本还不支持每日流量，会保留原程序和服务。

两种方式都先检查原服务配置、程序兼容性和令牌文件，再以同目录原子替换的方式更新并重启采集端。若重启或私网监听检查失败，脚本会恢复旧程序并尝试重启。原令牌、服务和流量账本保留。成功后等下一轮采样，运行时间会自动出现，无法追溯的流量日期仍显示「—」。

旧版前台进程需先按上文迁移到常驻服务。手动创建或修改过的服务请按自己的部署方式升级，核对 `ExecStart` 指向的程序和服务所属账号。更新脚本遇到不匹配的服务会停止。

## 无头采集与多主机

在远端 Ubuntu 上下载对应架构的 Release，核对 `SHA256SUMS.txt`。在二进制所在目录执行下列命令。首次启动生成仅当前用户可读的随机凭据，以后复用同一文件。默认只监听回环。跨主机使用时，将监听地址改为**本机的 Tailscale 地址**，并通过访问控制限定允许连接的客户端。

```bash
chmod +x ./pulse_pad-linux-x86_64
(umask 077 && mkdir -p ~/.config/pulse_pad && cd ~/.config/pulse_pad && { test -s agent.token || openssl rand -hex 32 > agent.token; })
./pulse_pad-linux-x86_64 --agent --listen 127.0.0.1:19190 --token-file ~/.config/pulse_pad/agent.token
```

也可由服务管理器提供环境变量 `PULSE_PAD_AGENT_TOKEN`。文件优先，凭据缺失或为空时拒绝启动。服务直接提供 HTTP，**只在回环或可信加密隧道内使用，不要暴露到公网**。不要把凭据放进 URL、启动参数、日志或仓库。运行时无需图形会话，服务不启动托盘、剪贴板或自动更新。

### 手动配置 systemd 用户服务

将二进制放到 `~/.local/bin/pulse-pad-agent`，保留上面生成的凭据。将以下内容放入 `~/.config/systemd/user/pulse-pad-agent.service`。根据部署环境修改监听地址。

```ini
[Unit]
Description=PulsePad read-only monitor
After=network-online.target

[Service]
ExecStart=%h/.local/bin/pulse-pad-agent --agent --listen 127.0.0.1:19190 --token-file %h/.config/pulse_pad/agent.token
Restart=on-failure
RestartSec=10
NoNewPrivileges=yes
UMask=0077

[Install]
WantedBy=default.target
```

仅在未使用应用内安装命令时操作。退出前台实例后执行 `loginctl enable-linger "$(id -un)" && systemctl --user daemon-reload && systemctl --user enable --now pulse-pad-agent.service`。

### 可选的手动配置

将凭据通过安全渠道复制到客户端私有文件并设置权限 `0600`。退出桌面客户端，将以下内容追加到 `config.toml`，用实际地址和客户端文件的绝对路径替换占位符，然后重新启动。每台主机对应一个表。也支持 `token` 字段，但它会以明文保存在配置中，建议使用 `token_file`。

```toml
[[remote_hosts]]
name = "开发机"
url = "http://<tailscale_address>:19190"
public_address = "<public_host>:22" # 可选，使用已有服务的实际端口
token_file = "<absolute_path_to_private_file>"
poll_interval_secs = 5

# 可选。优先在「流量统计」中设置
[remote_hosts.quota]
gb = 1000
reset_day = 1
direction = "both" # both、upload 或 download
```

原有配置直接在 VPS 页显示。若超过三台，仅监测前面三台，保留其余配置。圆点显示正常、告警或离线，离线时保留上次读数并标记时长。概览和选中的远端默认每 5 秒采样，进入详情后其他主机至少间隔 30 秒且只读取摘要。切页、隐藏或进入迷你模式后，默认每隔至少 30 秒只读取资源主机摘要。设置中可关闭「VPS 后台守护」或单独暂停某台主机。仅延迟和公网对照只在概览可见时运行。仅当前远端展开的抽屉请求排行，远端不提供结束进程操作。

主线路连续失败 3 次即记录中断，首次成功记录恢复。开启「异常预警」时，默认连续中断满 30 分钟才发一次桌面提醒。添加或编辑主机时点「告警」，可选 5、15、30、60 分钟或仅记录，可分别关闭恢复、资源和流量通知，或开启本地时间 22:00–07:00 免打扰。断连仅记录不影响另两类开关。若夜间中断持续至早晨，恢复通知时段后按已持续时长判断。本机没有可用网络地址时暂停判断。采集端鉴权和服务异常会单独提示，避免误认为 VPS 本身没有开机。返回并保存主机后生效，中途连通即重新计时。仅对已提醒的中断，在连续恢复满 1 分钟后通知一次，短暂重连合并为同一次异常。公网对照失败不会让资源主机离线。CPU 超过 90% 持续 1 分钟，或磁盘使用超过 90% 时提醒。持续高负载会让主机状态点变为琥珀色，严重告警和离线状态优先显示。两类资源告警独立冷却 10 分钟，低于 85% 后才重新计入下一次异常。暂停监控不算故障，恢复后保留已触发的资源告警与冷却时间。

| HTTP/1.1 GET 路径 | 内容 |
| --- | --- |
| `/v1/summary` | 采样 Unix 秒、运行时间、资源使用量、内存压力、交换空间、网卡、今日及本月流量、可选的整机每日流量 `daily` 和告警标记 |
| `/v1/top/cpu?grouped=true`、`/v1/top/memory?grouped=false` | 前十项名称与数值，CPU 单位为单核百分比，内存为字节 |
| `/v1/top/storage` | 根目录前五项及字节数。扫描期间返回 202，结果缓存 5 分钟，追加 `?refresh=true` 可刷新 |

所有请求使用 Bearer 鉴权，未授权返回 401。客户端直连并拒绝重定向。探针和远程轮询均不调用外部命令。

### 可选的 Ubuntu 常驻稳定性检测

桌面回归依赖 Xvfb、JWM、xcompmgr、xdotool、xprop 和 python3-tk。在仓库根目录构建 Release 后单独运行，默认 8 小时，每段 120 秒。仅在独立的虚拟显示器内执行。

    xvfb-run -a -s "-screen 0 800x800x24 -dpi 96 -noreset" python3 -B .github/check_stability.py

追加 `--appearance` 可在每次打开完整面板时切换主题，并开启鼠标离开自动淡化。追加 `--inspect` 还会反复固定并取消关注本机应用，在回环主机查看 24 小时资源趋势与诊断。追加 `--seconds 120 --segment 3` 可快速验证流程。脚本使用临时配置与回环采集端，循环监控、Mini、隐藏、备忘、VPS、CPU 和内存抽屉。每段输出 JSON，记录距测试开始的时间、单核 CPU、VmRSS、匿名驻留内存 RssAnon、历史峰值、线程数和文件描述符数。单列进程缓存句柄数，展开榜单时最多 512 个，收起后必须归零。总句柄和扣除进程缓存后的句柄数都要检查。从第二轮开始比较同场景净增，超过 4 MiB、3 个线程或 6 个描述符时提示复查。短测仅验证流程，CPU 门禁只应用于至少 60 秒的完整观测。结果反映本次运行环境。

用 `--report target/stability.json` 写入新的匿名报告。报告按场景列出 CPU 均值和最高分段值、内存峰值、净变化及前后四分之一观测的中位数差。下一轮在同一台机器上加 `--compare target/stability.json --report target/stability-next.json`，可直接对比两次运行。换色、详情选项和分段时长必须相同。对比时也应保持总时长和系统负载接近。此项为独立长测，日常 CI 和发版流程无需等待八小时。
