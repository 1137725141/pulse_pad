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
| `1s` / `2s` / `+` | 切换采样周期，或聚焦待办输入框 · Change interval or focus quick entry |
| 铅笔 / Edit | 显隐和排序卡片、切换网卡，或删除待办和清理已完成项 · Edit cards, interfaces or tasks |
| 卡片 / Card | 展开或收起详情，根目录排名支持手动刷新 · Open one drawer at a time |
| 顶栏空白 / Toolbar space | 拖动窗口 · Drag the frameless window |
| `×` / `Ctrl+W` | 保存并关闭 · Flush and close |

待办按回车新增，点击圆圈勾选，点击星号置顶。备忘修改在最后一次输入 500ms 后原子保存，正常关闭时立即写入。

The pad supports starred tasks, completion, cleanup and multiline notes. Opening the pad pauses sampling and chart updates. CPU and RSS process scans run only while the corresponding drawer is open. Directory scans run in a cancellable worker, skip other mounts and cache the result.

## 数据与配置 · Settings and data

默认目录为 `~/.config/pulse_pad/`，支持 `XDG_CONFIG_HOME`。首次启动会生成 `config.toml`，备忘保存在同目录的 `memos.json`。升级时如需沿用原有记录，退出程序后将旧目录中的这两个文件复制到新目录。编辑 TOML 后重启。

```toml
frameless = true
window_opacity = 0.84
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

`window_opacity` 接受 0.65–1.0，仅影响面板底色。带合成器的 32 位 X11 窗口支持透明圆角和桌面透色。普通 Xvfb 和当前 Wayland 软件缓冲区使用不透明深色面板。设置 `frameless = false` 可启用系统标题栏。

Network filters accept exact names and trailing-star prefix patterns. Per-interface switches override the filters. The network card shows the busiest visible interface, its alias, and TX/RX on a shared scale. Each visible interface has its own history. Root capacity refreshes every ten seconds.

## 验证 · Verification

```sh
cargo fetch --locked
cargo test --locked --offline -j 2 -- --test-threads=1
cargo build --release --locked --offline -j 2
sudo apt install xvfb xauth xdotool
xvfb-run -a -s "-screen 0 800x800x24 -dpi 96" python3 .github/check_desktop.py
```

12 项单测可在无显示器环境中离线运行，覆盖系统指标解析、配置与备忘、双色折线和圆环边界。桌面测试使用独立配置目录，持续采样一分钟，并操作四个抽屉、卡片排序、待办和中文速记。测试分别读取 Release 进程的 VmRSS 和内核 VmHWM，上限为 50,000,000 字节。

Ubuntu 22.04 x86-64、Xvfb、1× 缩放的桌面回归中，采样峰值 VmRSS 与内核 VmHWM 均为 **15.13 MB**。在带 xcompmgr 的 32 位窗口还验证了 0.65、0.84、1.0 三档面板 Alpha 和透明圆角。

The X11 regression checks the 320 × 348 collapsed window, toolbar controls and persistence. The workflow builds and tests with two Cargo jobs. Bundled Noto glyphs are distributed under the [SIL Open Font License](ui/assets/OFL.txt).
