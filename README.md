<div align="center">

**简体中文** · [English](docs/README.en.md) · [繁體中文](docs/README.zh-TW.md) · [日本語](docs/README.ja.md) · [한국어](docs/README.ko.md) · [Español](docs/README.es.md) · [Français](docs/README.fr.md) · [Português (Brasil)](docs/README.pt-BR.md)

<h1><img src="assets/pulse_pad.svg" alt="" width="40" height="40" align="absmiddle"> PulsePad</h1>

**在桌面一角看系统负载、记待办、查 VPS 状态。**

[安装步骤](#下载与启动) · [Ubuntu x86_64](https://github.com/1137725141/pulse_pad/releases/latest/download/pulse_pad-linux-x86_64) · [macOS Apple Silicon](https://github.com/1137725141/pulse_pad/releases/latest/download/PulsePad-macos-arm64.tar.gz) · [Windows x64](https://github.com/1137725141/pulse_pad/releases/latest/download/pulse_pad-windows-x86_64.exe) · [SHA256](https://github.com/1137725141/pulse_pad/releases/latest/download/SHA256SUMS.txt)

![PulsePad 的监控卡片、单行 Mini、日间待办清单和三台 VPS 的状态](docs/images/overview.png)

<sub>同一窗口的四种视图，使用示例数据。应用界面以简体中文为主。</sub>

</div>

## 先试试这几件事

- **[排查卡顿](docs/guide.md#回看最近一分钟)**　把鼠标移到曲线上，对照过去 **60 秒** 同一时刻的 CPU、内存和网速。展开 CPU 或内存查看前 10 名。点名称再选「+ 关注」，最多固定 3 项。

- **[查磁盘和流量](docs/guide.md#磁盘空间去了哪里)**　点 **Storage** 逐层查看最大的 5 个子目录。点 [Network](docs/guide.md#网络与流量) 看实时网速前 5 名的应用，以及今天和本月的上传、下载榜。

- **[留住刚复制的文字](docs/guide.md#剪贴板与隐私)**　在 **备忘 → 剪贴板** 找到那条文字，点「转待办」或「转笔记」。点待办旁的时钟设置重复提醒，或开始一轮专注。

- **[只留一行读数](docs/guide.md#mini-胶囊)**　双击顶栏空白处切到 **Mini**。单击 CPU、内存或网速直达详情，双击空白处恢复完整面板。

- **[查看 VPS 状态](docs/vps.md)**　同时监测最多 3 台主机。点延迟回看 5 分钟的线路变化，接入只读采集端后还能看 24 小时资源趋势、进程排行和流量额度。

在「监控」页按住卡片上下拖动即可排序，松手自动保存。窗口默认宽 320 个逻辑像素，紧凑档宽 272。点太阳或月亮换色，也可以跟随系统。两种主题分别记住透明度。

## 下载与启动

从上方下载适合你电脑的文件和同一版本的 **SHA256SUMS.txt**，在下载目录打开终端。也可以到[发布页](https://github.com/1137725141/pulse_pad/releases/latest)查看所有附件。本机监控与备忘无需注册或配置服务器。

### Ubuntu · x86_64

下面的命令会先核对文件，校验通过才启动。需要桌面图标和应用菜单入口时，请看[从源码安装](docs/development.md#ubuntu)。

```sh
grep '  pulse_pad-linux-x86_64$' SHA256SUMS.txt | sha256sum -c - &&
  chmod +x ./pulse_pad-linux-x86_64 &&
  ./pulse_pad-linux-x86_64
```

### Windows 10 / 11 · x64

下载 **`pulse_pad-windows-x86_64.exe`** 和同版校验清单。在下载目录用 PowerShell 运行下方命令。校验通过后，直接双击 `.exe` 即可，无需安装 Rust。建议放在当前账号可写的固定目录，方便以后在应用内更新。

```powershell
$file = 'pulse_pad-windows-x86_64.exe'
$hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash
if ((Get-Content -LiteralPath SHA256SUMS.txt) -notcontains "$hash  $file") { throw 'SHA-256 mismatch' }
'SHA-256 OK'
```

Windows 版暂未签名。请确认下载来源和校验结果，遵守系统安全提示。数据保存在 `%LOCALAPPDATA%\PulsePad`。网络页提供实时网速、整机流量和七日统计，按应用流量排行目前仅支持 Ubuntu 和 macOS。

### macOS · Apple Silicon

首次安装用 `PulsePad-macos-arm64.tar.gz`。先校验压缩包。

```sh
grep '  PulsePad-macos-arm64[.]tar[.]gz$' SHA256SUMS.txt | shasum -a 256 -c -
```

看到 `OK` 后解压，将 **PulsePad.app** 拖入「应用程序」并打开。应用采用临时签名，未经 Apple 公证。若首次打开被拦截，确认来源可信后，在「系统设置 → 隐私与安全性」中选择「仍要打开」。

三个平台都可以在 **设置 → 版本与更新** 检查更新。再次启动 PulsePad 会显示或隐藏现有窗口。

## 常用快捷键

在窗口内按 `Ctrl+1`、`Ctrl+2`、`Ctrl+3` 切到监控、备忘、VPS。以下快捷键在 Mac 上也可用 `⌘` 替代 `Ctrl`。

- `Ctrl+T` 新增待办，`Ctrl+N` 新建笔记，`Ctrl+F` 同时搜索待办、笔记和剪贴板。
- `Ctrl+Shift+P` 切换隐私遮罩。共享屏幕时隐藏备忘、主机信息和进程名，同时暂停剪贴板记录。

## 数据与隐私

- **本机数据**　配置、待办、笔记和收藏保存在本机，文件未加密。剪贴板最多保留 25 条纯文本，临时记录退出即清。复制敏感内容前可点「暂停记录 10m」。
- **联网范围**　默认启动时向 GitHub 检查更新，可关闭。VPS 和网络探针按需配置。只看延迟可使用自己的现有服务端口。采集资源时请通过 Tailscale 等加密私网连接，切勿公开采集端口或令牌。

## 常驻开销

PulsePad 用 Rust 和 Slint 软件渲染，直接读取系统指标。下表来自 [v1.9.0 的 Desktop CI](https://github.com/1137725141/pulse_pad/actions/runs/50861140894)，每格为**单核平均 CPU / 进程内存峰值**。

| 场景 | Ubuntu · Xvfb | macOS · Retina 2× |
| --- | ---: | ---: |
| 深色监控 | 0.197% / 22.01 MB | 1.106% / 24.73 MB |
| Mini | 0.115% / 21.99 MB | 0.378% / 19.07 MB |
| 隐藏后台 | 0.033% / 22.38 MB | 0.133% / 24.68 MB |

每组预热 10 秒，测量至少 61 秒。Linux 取 VmHWM，Mac 取物理内存占用峰值。硬件、系统和负载都会影响结果。

## 深入了解

[桌面操作与设置](docs/guide.md) · [接入与排查 VPS](docs/vps.md) · [构建与性能测试](docs/development.md) · [反馈问题](https://github.com/1137725141/pulse_pad/issues)

反馈时请附版本、系统和复现步骤。截图前请遮住私人信息，勿上传配置和备忘文件。
