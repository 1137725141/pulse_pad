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

The binary embeds its fonts, including common CJK text and tabular digits. Run it from an X11 or Wayland desktop session.

## 操作 · Controls

| 操作 / Action | 功能 / Behavior |
| --- | --- |
| 监控、备忘或 `Ctrl+1` / `Ctrl+2` | 切换页面 · Switch pages |
| 图钉 / Pin | 切换置顶，效果取决于窗口管理器 · Keep above where supported |
| 齿轮 / Settings | 打开内嵌设置，调节透明度、置顶、采样周期、卡片或监测接口 · Open settings, then return to the previous page |
| 铅笔 / Edit | 显隐和排序卡片，或编辑待办文字和管理列表 · Edit cards, interfaces or tasks |
| 卡片 / Card | 展开或收起详情，根目录排名支持手动刷新 · Open one drawer at a time |
| 顶栏空白 / Toolbar space | 拖动窗口 · Drag the frameless window |
| `×` / `Ctrl+W` | 保存并关闭 · Flush and close |

待办按回车或点击输入栏的 + 新增，点击圆圈勾选。悬停可星标或删除，铅笔模式可直接改写待办文字。未完成项优先，同组内星标优先。速记支持多行编辑、字符数与保存状态。备忘修改防抖 400ms 后原子保存，正常关闭时立即写入。

The pad supports starred tasks, completion, cleanup and multiline notes. Opening the pad pauses sampling and chart updates. CPU and RSS process scans run only while the corresponding drawer is open. Directory scans run in a cancellable worker, skip other mounts and cache the result.

## 数据与配置 · Settings and data

默认目录为 `~/.config/pulse_pad/`，支持 `XDG_CONFIG_HOME`。首次启动会生成 `config.toml`，备忘保存在同目录的 `memos.json`。升级时如需沿用原有记录，退出程序后将旧目录中的这两个文件复制到新目录。编辑 TOML 后重启。

```toml
frameless = true
window_opacity = 0.86
always_on_top = true
refresh_seconds = 1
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

`window_opacity` 接受 0.45–1.0，实时调整面板与卡片的背景透明度。带合成器的 32 位 X11 窗口支持透明圆角和桌面透色。普通 Xvfb 和当前 Wayland 软件缓冲区使用不透明深色面板。设置 `frameless = false` 可启用系统标题栏。

Network filters accept exact names and trailing-star prefix patterns. Per-interface switches override the filters. Choose automatic selection for the busiest visible interface or select a specific device in Settings. The network drawer shows the interface name and cumulative TX/RX. Refresh choices are 1, 2 and 3 seconds. Pin defaults to on and respects an existing `pinned` preference from older configs. Each visible interface has its own history. Root capacity refreshes every ten seconds.

## 验证 · Verification

```sh
cargo fetch --locked
cargo test --locked --offline -j 2 -- --test-threads=1
cargo build --release --locked --offline -j 2
sudo apt install xvfb xauth xdotool x11-apps x11-utils jwm xcompmgr
xvfb-run -a -s "-screen 0 800x800x24 -dpi 96" python3 .github/check_desktop.py
```

单元测试使用无显示器的软件窗口，对实际 Slint 控件注入指针事件，并验证设置同步、抽屉、排序、400ms 防抖和关闭时的原子保存。X11 桌面回归在独立配置目录内运行 JWM 与合成器，检查真实拖动、窗口管理器的置顶状态、滑块拖动后的窗口 Alpha、四个抽屉、备忘编辑和重启恢复。采样持续一分钟，进程 VmRSS 和内核 VmHWM 的上限均为 50,000,000 字节。

The X11 regression checks the 320 × 348 collapsed window, toolbar controls and persistence. The workflow builds and tests with two Cargo jobs. Bundled Noto glyphs are distributed under the [SIL Open Font License](ui/assets/OFL.txt).
