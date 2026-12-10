# PulsePad

`pulse_pad` 是一个 320px 宽的 Linux 桌面监控器和速记本。四张卡片查看 CPU、内存、根分区和网络。切换到备忘页可以管理待办或粘贴多行文本。Rust + Slint，固定使用 Winit 和软件渲染。

A compact Linux desktop monitor and scratchpad. Four 68px cards share a smoked-glass panel. CPU, memory and network graphs show the last 60 seconds. A capacity ring shows root filesystem usage. All metrics are collected in-process.

## 构建与运行 · Build and run

使用官方 stable Rust，在 Ubuntu 桌面环境执行以下命令。

```sh
sudo apt install build-essential pkg-config libfontconfig1-dev libxkbcommon-dev libxkbcommon-x11-0
cargo build --release --locked -j 2
./target/release/pulse_pad
```

在仓库根目录运行 `./install.sh` 可构建并安装到 `~/.local/bin/pulse_pad`。在 GNOME 应用菜单搜索 **PulsePad**，或从设置页开启「开机自启」。应用菜单、Dock 和登录自启共用 `pulse_pad` 桌面标识。运行 `./uninstall.sh` 可移除程序、图标和桌面入口，配置与备忘会保留。

Run `./install.sh` for a per-user desktop installation, or `./uninstall.sh` to remove it. The binary embeds its fonts, including common CJK text and tabular digits. Run it from an X11 or Wayland desktop session.

## 操作 · Controls

| 操作 / Action | 功能 / Behavior |
| --- | --- |
| 监控、备忘或 `Ctrl+1` / `Ctrl+2` | 切换页面 · Switch pages |
| 图钉 / Pin | 切换置顶，效果取决于窗口管理器 · Keep above where supported |
| 齿轮 / Settings | 打开内嵌设置，点齿轮返回，或点击分段胶囊直接切页 · Open settings or return to the previous page |
| 铅笔 / Edit | 仅监控页显示，可调整卡片顺序、显隐和网卡过滤 · Manage monitor cards and interfaces |
| 卡片 / Card | 展开或收起详情，根目录排名支持手动刷新 · Open one drawer at a time |
| 顶栏空白 / Toolbar space | 拖动窗口 · Drag the frameless window |
| `×` / `Ctrl+W` | 保存并关闭 · Flush and close |

待办按回车或点击输入栏的 + 新增，点击圆圈勾选。点击文字直接改写，右侧星标和删除按钮始终可用；有完成项时可一键清理。未完成项优先，同组内星标优先。速记支持多行编辑、字符数与保存状态。备忘修改防抖 400ms 后原子保存，正常关闭时立即写入。

The pad supports starred tasks, completion, cleanup and multiline notes. Chart generation stops in the pad and settings. Settings continues to discover network interfaces. CPU and RSS process scans run only while the corresponding drawer is open. Directory scans run in a cancellable worker, skip other mounts and cache the result.

**CPU 与内存 Top 10** 默认按应用合并。展开后点「进程」可看单个进程；两个抽屉共享此偏好。分组依次采用 systemd 应用 scope、可执行文件名和进程名。CPU 为组内单核百分比之和，多核应用可超过 100%。内存从 `statm` 按页估算：组内私有页之和，加上最大的单进程共享页数。单进程视图显示 RSS。最多展示 10 行，抽屉随实际条数调整高度。根目录排名保留前 5。

## 数据与配置 · Settings and data

默认目录为 `~/.config/pulse_pad/`，支持 `XDG_CONFIG_HOME`。首次启动会生成 `config.toml`，备忘保存在同目录的 `memos.json`。升级时如需沿用原有记录，退出程序后将旧目录中的这两个文件复制到新目录。编辑 TOML 后重启。

```toml
frameless = true
window_opacity = 0.90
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

`window_opacity` 默认为 0.90。设置滑块支持 50%–100%，实时调整面板与卡片的背景透明度。升级会保留已有的有效配置值。带合成器的 32 位 X11 窗口支持透明圆角和桌面透色。普通 Xvfb 和当前 Wayland 软件缓冲区使用不透明深色面板。设置 `frameless = false` 可启用系统标题栏。

Network filters accept exact names and trailing-star prefix patterns. Per-interface switches override the filters. In automatic mode, a challenger must exceed the current interface’s throughput by 20% for at least four continuous seconds. A disconnected interface is replaced immediately. Settings also supports choosing a device explicitly. The network drawer shows the interface name and cumulative TX/RX. Refresh choices are 1, 2 and 3 seconds. Pin defaults to on and respects an existing `pinned` preference from older configs. Each detected interface has its own TX/RX history, capped at 60 points over 60 seconds. Root capacity is sampled every ten seconds. The ring image is reused while its displayed percentage and warning color stay the same.

## 版本更新 · Updates

设置页底部显示当前版本。构建时从 GitHub `origin` 或 Actions 仓库名推导默认的 `owner/repo`；本地仓库没有 GitHub 地址时，在设置中填写即可。启动检查和手动检查都在后台运行，支持 `HTTPS_PROXY`、`https_proxy`、`ALL_PROXY`、`all_proxy` 和 `NO_PROXY`。

齿轮上的蓝点表示有新版本。点击「更新并重启」会下载所选 Release 的 Linux x86_64 GNU 二进制及同版清单，按 SHA-256 校验、保存配置和备忘、原子替换并重启。下载或校验出错时保留原程序。更新来源由设置中的 GitHub 仓库决定。

For maintainers, set the Cargo package version and update the lockfile before tagging the matching commit (e.g. `v1.1.0`). Pushing that tag triggers the Ubuntu release workflow and publishes `pulse_pad` and `SHA256SUMS.txt`.

## 验证 · Verification

```sh
cargo fetch --locked
cargo test --locked --offline -j 2 -- --test-threads=1
cargo build --release --locked --offline -j 2
sudo apt install xvfb xauth xdotool x11-apps x11-utils jwm xcompmgr
xvfb-run -a -s "-screen 0 800x800x24 -dpi 96" python3 .github/check_desktop.py
```

单元测试使用无显示器的软件窗口，对实际 Slint 控件注入指针事件，并验证设置同步、抽屉、排序、400ms 防抖和关闭时的原子保存。X11 桌面回归在独立配置目录内运行 JWM 与合成器，检查真实拖动、窗口管理器的置顶状态、滑块拖动后的窗口 Alpha、四个抽屉、备忘编辑和重启恢复。回归会把实际窗口像素合成到白底，检查小字对比度，并在 CPU Top 10 展开、1 秒刷新时连续测量 60 秒。验收上限为单核 CPU 3%、VmRSS 和 VmHWM 各 50,000,000 字节。

v1.0 单进程视图在 Ubuntu 22.04.5 的 QEMU/Xvfb 对照测试中，运行 JWM 与 xcompmgr，显示全部四张卡片并保持 233 个可见进程。相同条件下，优化前后 PulsePad 单核 CPU 从 20.98% 降至 2.73%，实测重绘从 19.13 降至 1.00 帧/秒。优化后展开态 VmRSS 为 15.21 MB。

Top 10 在 Ubuntu 22.04.5 的 QEMU/Xvfb 环境实测，启用 X11 共享内存，保留 233 个可见进程、全部四张卡片与 1 秒采样。每种视图连续测量 60 秒。CPU 抽屉按应用和按进程时分别占单核 2.93% 和 2.56%，内存抽屉分别为 2.10% 和 2.38%，展开态 VmRSS 为 16.62–16.84 MB。满 10 行时窗口为 320 × 578 px，收起后为 320 × 348 px。相同虚拟机缺少 `/dev/shm` 时，软件后端回退到整窗传输，实测最高单核占用为 3.35%。

The X11 regression also checks the desktop window class, per-user autostart file, update settings, grouped and individual views, and save-on-SIGTERM. Offline update tests cover valid and tampered downloads, executable replacement, successful launch and rollback. The workflow builds and tests with two Cargo jobs. Bundled Noto glyphs are distributed under the [SIL Open Font License](ui/assets/OFL.txt).
