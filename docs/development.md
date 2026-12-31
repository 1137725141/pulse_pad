[PulsePad 首页](../README.md) · [桌面指南](guide.md) · [VPS 指南](vps.md) · **构建与验证** · [English](development.en.md)

# 从源码构建与验证

只想使用应用时，按[下载与启动](../README.md#下载与启动)选择预编译文件即可。以下命令均从仓库根目录执行。使用稳定版 Rust，`Cargo.toml` 声明最低版本为 1.85。首次构建要联网下载锁定的依赖，包括 softbuffer 的固定 Git 提交。项目采用 Rust、Slint、Winit 和软件渲染。随包 Noto 字形采用 [SIL Open Font License](../ui/assets/OFL.txt)。

[Windows](#windows) · [Ubuntu](#ubuntu) · [Apple Silicon](#apple-silicon) · [测试](#离线测试) · [性能数据](#如何读性能数据) · [长测](#可选的-8-小时稳定性检测)

## v1.12.0 更新记录

- 首次启动、旧配置缺少语言和语言代码无效时使用英文。设置第一项可即时切换八种语言。翻译格式、字体子集及截图检查见[国际化维护指南](i18n.md)。
- 顶栏新增 **−** 进入 Mini，支持从任意完整页面切换。保留双击空白处切换和单击读数查看详情。
- 设置底部新增「关于 PulsePad」，可离线阅读 GPL、按包搜索第三方声明。项目授权为 GPL-3.0-only。分发前核对[许可审计与对应源码](licensing.md)。

## 构建隐私与公开提交

分发前请使用 Python 3.10 及以上版本运行[构建脚本](../scripts/build_release.py)。它保留编译参数，重映射源码、依赖、主目录及工具链路径，随后扫描可执行文件。直接调用 Cargo 生成的程序可能包含本机路径。macOS 和 Windows 打包脚本会再次检查成品。扫描未通过时禁止分发。

每次重新克隆后执行 `git config --local core.hooksPath .githooks`，仅使用本仓库规定的 GitHub noreply 身份。在完整检出中执行 `python3 -B scripts/test_public.py` 和 `python3 -B scripts/check_public.py --history`。本机标识、令牌、用户配置、历史备份和私有禁用词表均留在仓库外。历史脱敏后请重新克隆，逐项检查并移植仍需保留的本地改动，禁止合并旧克隆。

## Windows

安装稳定版 Rust 的 x64 MSVC 工具链、Visual Studio C++ 生成工具和 Windows SDK。在 PowerShell 中构建与 CI 同规格的独立程序。打包脚本会检查版本、架构与图形子系统，并启动临时窗口做预检。

```powershell
$env:RUSTFLAGS = '-Dwarnings -C target-feature=+crt-static'
python -B scripts/build_release.py --target x86_64-pc-windows-msvc
./scripts/package_windows.ps1 -Binary target/x86_64-pc-windows-msvc/release/pulse_pad.exe
```

产物位于 `target/windows/pulse_pad-windows-x86_64.exe`。Windows CI 跑离线测试、成品更新与回滚，并通过 [.github/check_windows.py](../.github/check_windows.py) 使用临时配置验证真实窗口、单例与资源占用。每组预热 10 秒、采样至少 61 秒。

## Ubuntu

在 X11 或 Wayland 桌面会话中构建并试跑。首次安装依赖需要管理员权限，运行 PulsePad 本身使用普通账号。

```sh
sudo apt install build-essential pkg-config libfontconfig1-dev libxkbcommon-dev libxkbcommon-x11-0
python3 -B scripts/build_release.py
./target/release/pulse_pad
```

默认情况下，试跑版会与已安装版共用数据和单例锁。需要独立窗口时，可以使用临时数据目录。

```sh
(
  set -eu
  sandbox=$(mktemp -d)
  trap 'rm -rf -- "$sandbox"' EXIT
  PULSE_PAD_CONFIG_DIR="$sandbox/pad" XDG_CONFIG_HOME="$sandbox" ./target/release/pulse_pad
)
```

临时窗口退出后，上面的命令会清除本次数据。测试时请勿输入真实备忘或凭据。

**安装桌面图标**　确认构建效果后，可自行运行 [`./install.sh`](../install.sh)。它会重新构建，停止当前用户正在使用的本仓库版或已安装版，替换 `~/.local/bin/pulse_pad` 并安装图标和桌面入口。之后在应用菜单里搜索 PulsePad。可在「设置 → 启动与托盘」开启开机自启。[卸载脚本](../uninstall.sh)移除程序、图标、桌面入口和登录自启，保留用户数据。

## Apple Silicon

准备 Xcode 命令行工具、Rust 和 Homebrew。在 Apple Silicon Mac 上执行以下命令。脚本检查架构、动态链接库和应用标识，打包图标并进行临时签名。

```sh
brew install librsvg
rustup target add aarch64-apple-darwin
scripts/package_macos_app.sh
```

[`scripts/package_macos_app.sh`](../scripts/package_macos_app.sh) 在 `target/macos/` 生成 `PulsePad-macos-arm64.tar.gz` 和 `pulse_pad-macos-arm64`。前者包含首次安装需要的应用包，后者供更新器使用。正常使用 Mac 发行包无需安装开发工具。

## 离线测试

首次执行 `cargo fetch --locked` 缓存依赖。以下命令按顺序运行，测试数据与日常配置分开。

```sh
(
  set -eu
  sandbox=$(mktemp -d)
  trap 'rm -rf -- "$sandbox"' EXIT
  export PULSE_PAD_CONFIG_DIR="$sandbox/pad" XDG_CONFIG_HOME="$sandbox"
  cargo test --locked --offline -j 2 -- --test-threads=1
  python3 -B scripts/build_release.py --offline --target-dir target
  test -x target/release/pulse_pad
)
```

单元测试通过软件窗口验证 Slint 控件交互、设置同步、排行榜和编辑保存。更新测试覆盖下载内容校验、替换、启动失败回滚。安装了 Clippy 时，另可运行 `cargo clippy --locked --offline -j 2 --all-targets -- -D warnings`。

### Ubuntu 桌面回归

下面的安装回归仅使用临时目录和模拟服务。窗口回归在独立的虚拟显示器内运行，桌面门户使用专用测试总线。

```sh
sudo apt install xvfb xauth xdotool x11-apps x11-utils python3-tk python3-dbus python3-gi python3-fonttools python3-pil dbus-daemon jwm xcompmgr fonts-dejavu-core
python3 .github/check_vps_setup.py
(
  set -eu
  sandbox=$(mktemp -d)
  trap 'rm -rf -- "$sandbox"' EXIT
  export PULSE_PAD_CONFIG_DIR="$sandbox/pad" XDG_CONFIG_HOME="$sandbox"
  export DBUS_SESSION_BUS_ADDRESS=disabled:
  screen="-screen 0 800x800x24 -dpi 96 -noreset"
  xvfb-run -a -s "$screen" cargo test --locked --offline -j 2 --bin pulse_pad x11_frames:: -- --ignored --nocapture --test-threads=1
  xvfb-run -a -s "$screen" /usr/bin/python3 -B .github/check_portal.py
  xvfb-run -a -s "$screen" python3 .github/check_desktop.py
)
```

- **画布**　X11 共享内存和局部重绘回归检查两档缩放下 1× / 2× 的像素、连续 32,768 帧的堆增长和画布释放。画布按帧确认服务器已读完，避免积累请求序号。动画最多每 16 毫秒更新一次，到位后停止。
- **桌面**　回归包括窗口类名、单例、置顶、贴边、鼠标穿透、锁屏与恢复、剪贴板暂停、卡片详情、备忘写入与恢复。切换「CPU + 内存」和「全部」时，核对窗口高度、独显卡片的显隐和保存的顺序。透明度和日间模式通过实际像素检查。
- **开销**　CPU 与 Memory 各测按应用和进程两种视图，Network 测应用流量双榜和实时网速榜。共六种展开场景，各以 1 秒间隔刷新，测量 60 秒。深色监控、日间监控、Mini、隐藏后台另用独立进程测量。

### Mac 原生回归

```sh
export SLINT_SCALE_FACTOR=2
cargo bench --locked --offline -j 2 --bench macos_resources -- --appearance
for mode in dashboard daylight mini background
do
  cargo bench --locked --offline -j 2 --bench macos_resources -- "--$mode"
done
cargo bench --locked --offline -j 2 --bench macos_resources
```

Mac 先检查透明度、两档尺寸和缩放后展开 CPU 的瞬时占用，再分别测四种常驻模式与六种展开状态。软件画布尺寸不变时复用上一帧，Quartz 仍在读取时才复制。日志中 `draws` 是取帧次数，`reused` 是复用次数，`copies` 是整帧复制次数，`presented` 是实际提交次数，`partial` 是其中的局部重绘次数。

## 如何读性能数据

下表保留了 v1.9.0 发布提交的 Desktop CI 实测记录。原运行日志已无法公开访问，测量流程可查阅[该版本的工作流定义](https://github.com/1137725141/pulse_pad/blob/v1.9.0/.github/workflows/ci.yml)。常驻模式每组独立启动并预热 10 秒，随后至少测量 61 秒。内存取该进程从启动起的峰值，单位为十进制 MB。CPU 是测量期间相对单个逻辑核心的平均使用率。

每格为**单核平均 CPU / 内存峰值**。Ubuntu 取 VmHWM，macOS 取物理内存占用峰值。

| 场景 | Ubuntu · Xvfb | macOS · Retina 2× |
| --- | ---: | ---: |
| 深色监控 | 0.197% / 22.01 MB | 1.106% / 24.73 MB |
| 日间监控 | 0.197% / 22.08 MB | 1.071% / 24.87 MB |
| Mini | 0.115% / 21.99 MB | 0.378% / 19.07 MB |
| 隐藏后台 | 0.033% / 22.38 MB | 0.133% / 24.68 MB |
| 展开视图¹ | 0.78% / 27.13 MB | 2.58% / 37.16 MB |

¹ 末行列出六种展开视图中各项指标的最大值。CPU 和内存峰值可能出现在不同视图。Mac 同时输出原始 RSS 供诊断，共享页使它与物理占用不同。测试要求单核 CPU 低于 3%，Ubuntu 的 VmRSS 和 VmHWM、Mac 的物理占用峰值低于 50,000,000 字节，Mac 稳态净增不超过 512 KiB。实测结果受显示倍率、进程数和运行环境影响。

<details>
<summary>早期版本的 Ubuntu 虚拟机对照数据</summary>

旧版在 Ubuntu 22.04.5 的 QEMU / Xvfb 环境下使用 JWM、xcompmgr 和 233 个可见进程。v1.0 单进程视图优化后，平均单核 CPU 从 20.98% 降至 2.73%，重绘从 19.13 降至 1.00 帧/秒，展开时 VmRSS 为 15.21 MB。

早期 Top 10 对照使用共享内存、四卡和 1 秒采样。各测 60 秒，CPU 抽屉按应用、按进程分别为 2.93%、2.56%，内存抽屉分别为 2.10%、2.38%，VmRSS 为 16.62–16.84 MB。虚拟机缺少 `/dev/shm` 时回退到整窗传输，最高单核占用达到 3.35%。这些数据用于说明运行环境的影响。

</details>

## 可选的 8 小时稳定性检测

在 Ubuntu 上完成以上 Release 构建并安装桌面回归依赖后，单独运行[常驻测试](../.github/check_stability.py)。测试使用临时配置和回环采集端，默认每段 120 秒。输出文件名必须尚未使用。

```sh
xvfb-run -a -s "-screen 0 800x800x24 -dpi 96 -noreset" \
  python3 -B .github/check_stability.py --appearance --inspect --report target/stability.json
```

- `--appearance` 反复换色并启用离开淡化。`--inspect` 反复固定、取消关注，查看回环主机的趋势与诊断。追加 `--seconds 120 --segment 3` 可验证流程。短跑无法替代长时间观察。
- 测试循环切换监控、Mini、隐藏、备忘、VPS、CPU 与内存详情等场景。记录 CPU、VmRSS、匿名常驻内存、线程和文件描述符。展开榜单时最多缓存 512 个进程文件句柄，收起后必须归零。从第二轮比较同场景净增，超过 4 MiB、3 个线程或 6 个描述符需复查。CPU 门禁仅适用于至少 60 秒的完整观测。
- 下一轮用 `--compare target/stability.json --report target/stability-next.json` 替换原报告参数，比较平均值、分段峰值、净变化和前后四分之一观测的中位数差。保持场景、主题选项、分段长度、运行时长和环境一致。

## 发布与兼容

推送至 main 或提交 PR 时，[Desktop CI](../.github/workflows/ci.yml) 在 Ubuntu、Apple Silicon 和 Windows x64 上分别测试并构建，Mac 额外验证打包签名及应用更新回滚。8 小时长测独立运行。

[发布工作流](../.github/workflows/release.yml) 核对标签、构建提交及编译器版本，检查许可审计状态，并用空 Cargo 缓存重建源码包。五个程序下载项、同版本源码包与许可包共用一份 SHA-256 清单。`pulse_pad` 与 `pulse_pad-linux-x86_64` 内容相同，前者保留给旧版 Linux 更新器。Mac 安装包和更新程序来自同一次签名。提交、脱敏检查与发版要求见 [AGENTS.md](../AGENTS.md)。

[返回首页](../README.md) · [桌面指南](guide.md) · [VPS 指南](vps.md)
