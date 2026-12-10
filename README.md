# PulsePad

一个 320 像素宽的 Linux 桌面监控器和速记本。四张卡片查看 CPU、内存、根分区和网络；切到备忘页即可记待办或粘贴命令。Rust + Slint，使用 Winit 与软件渲染器。

A compact Linux system monitor and scratchpad. Four accordion cards share a 320 × 399 logical-pixel window. Open a card for details, or switch to the pad for starred tasks and free-form notes.

## 构建与运行 · Build and run

在 Ubuntu 桌面使用当前稳定版 Rust（含 Cargo）、C 链接器、Fontconfig 和 X11 或 Wayland。界面内嵌中文标签字体，备忘输入和任务列表使用预渲染的中日韩字库。Ubuntu 可安装以下依赖。

Use current stable Rust and an Ubuntu desktop. The UI embeds its Chinese labels, monospaced digits and a pre-rendered CJK face for user-entered text. The software renderer reads the glyph masks directly from the executable.

```sh
sudo apt install build-essential pkg-config libfontconfig1-dev libxkbcommon-dev libxkbcommon-x11-0 fonts-dejavu-core fonts-noto-cjk
cargo build --release
./target/release/pulse-pad
```

## 操作 · Controls

| 操作 / Action | 行为 / Behavior |
| --- | --- |
| `Ctrl+1` / `Ctrl+2` | 监控 / 备忘 · Monitor / Pad |
| 图钉 / Pin | 切换置顶，实际效果取决于窗口管理器 · Always on top where supported |
| `1s` / `2s` / `+` | 切换采样周期或聚焦待办输入框 · Sample interval or focus quick entry |
| 铅笔 / Edit | 显隐和排序卡片、切换网卡；在备忘页删除待办或清理已完成项 · Customize cards and interfaces or clean up tasks |
| 点击卡片 / Card header | 展开或收起，一个抽屉独占 · Open or close the single detail drawer |
| 顶栏空白或名称 / Header | 拖动窗口 · Drag the window |
| `×` / `Ctrl+W` | 保存并关闭 · Flush changes and close |

输入待办后按回车，点击圆圈勾选，点击星号置顶。速记支持多行、选择和粘贴。备忘修改在最后一次输入 500 ms 后写入同目录临时文件，随后原子替换，正常关闭时会立即保存。

Press Enter to add a task. Click its circle to complete it or its star to pin it. The multiline editor supports selection and paste. Memo writes are debounced for 500 ms and flushed on close.

## 数据与配置 · Data and settings

首次启动生成 `~/.config/pulse-pad/config.toml`，备忘保存在同目录的 `memos.json`。支持 `XDG_CONFIG_HOME`。退出编辑模式会保存排序和显隐设置。以下是可选配置示例，编辑配置文件后重新启动。

Settings and notes live under `$XDG_CONFIG_HOME/pulse-pad` (default `~/.config/pulse-pad`). Restart after editing the TOML file. Set `frameless = false` for a native title bar.

```toml
frameless = true
pinned = false
refresh_seconds = 1
order = ["cpu", "memory", "storage", "network"]
hidden = []

[network]
include = ["*"]
exclude = ["lo", "veth*", "br-*"]

[network.aliases]
enp3s0 = "LAN"
tun0 = "Mihomo"

[network.overrides]
docker0 = false
```

网卡匹配支持精确名称和末尾 `*` 前缀通配。首先匹配 include，然后排除 exclude，单接口开关优先级最高。卡片显示当前吞吐量最高的可见接口，其折线记录该接口收发总速率，各可见接口独立保留最近 60 秒的历史。

CPU and network rates use sample deltas. Process CPU uses one logical core as 100%. Process lists are sampled only while their drawer is open. Storage capacity uses `statvfs("/")` every ten seconds. Directory ranking counts allocated blocks per top-level directory, skips other filesystems and mount points, ignores inaccessible entries, and does not follow symlinks. Reopening the storage drawer reuses the last completed scan. The refresh button starts a new scan. The pad pauses monitor sampling. Minimize and occlusion detection depend on the compositor.

## 离线测试与内存验收 · Offline tests and RSS

Ubuntu 22.04 x86-64 虚拟机、X11/Xvfb、1× 缩放下，Release 桌面回归记录的进程内存峰值为 **15.19 MB**（内核 VmHWM）。四张卡片全部收起时窗口为 **320 × 399**，展开一个抽屉时为 **320 × 543**。不同桌面、屏幕缩放和备忘内容可能影响 RSS。

The Ubuntu 22.04 X11 desktop run reached **15.19 MB** peak process RSS across monitoring, drawer scans, card editing and memo changes. All **9 offline unit tests** passed.

仓库已包含 `Cargo.lock`。首次联网运行 `cargo fetch --locked` 缓存依赖，之后即可断网测试。单测无需图形会话。桌面验收使用隔离的备忘目录，覆盖一分钟采样、四个抽屉、快捷键、待办和退出前保存，并按十进制 50 MB 检查实际采样的 VmRSS 和内核记录的 VmHWM。

Fetch dependencies once before disconnecting. The repository includes the dependency lockfile. Unit tests run without a display. The optional X11 smoke test samples the release process's RSS during a full minute of monitoring and interaction with both pages. It exits with an error above 50,000,000 bytes.

```sh
cargo fetch --locked
cargo test --locked --offline -- --test-threads=1
cargo build --release --locked --offline
sudo apt install xvfb xauth xdotool
xvfb-run -a -s "-screen 0 800x800x24 -dpi 96" python3 tools/check-desktop.py
```

GitHub Actions runs these checks on Ubuntu. The bundled Noto and DejaVu glyphs retain their font licenses. [Noto license](ui/assets/OFL.txt) · [DejaVu license](ui/assets/DejaVu-LICENSE.txt)
