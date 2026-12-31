<div align="center">

[English](../README.md) · **简体中文** · [繁體中文](README.zh-TW.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [Español](README.es.md) · [Français](README.fr.md) · [Português (Brasil)](README.pt-BR.md)

<h1><img src="../assets/pulse_pad.svg" alt="" width="40" height="40" align="absmiddle"> PulsePad</h1>

[![Latest release](https://img.shields.io/github/v/release/1137725141/pulse_pad)](https://github.com/1137725141/pulse_pad/releases/latest) [![GPL-3.0-only](https://img.shields.io/badge/license-GPL--3.0--only-blue)](../LICENSE) [![GitHub Stars](https://img.shields.io/github/stars/1137725141/pulse_pad?style=flat)](https://github.com/1137725141/pulse_pad) [![Desktop CI](https://github.com/1137725141/pulse_pad/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/1137725141/pulse_pad/actions/workflows/ci.yml)

**在一个桌面面板里查看 CPU 和 GPU 负载、安排待办、监控三台 VPS。**

**下载 PulsePad**

[**Windows 10/11 x64 (.exe)**](https://github.com/1137725141/pulse_pad/releases/latest/download/PulsePad-windows-x64-setup.exe) · [**Ubuntu x86_64 (.deb)**](https://github.com/1137725141/pulse_pad/releases/latest/download/PulsePad-linux-amd64.deb) · [**macOS Apple Silicon (.dmg)**](https://github.com/1137725141/pulse_pad/releases/latest/download/PulsePad-macos-arm64.dmg)

![PulsePad 展示 CPU、内存、独显、存储、网络、待办、三台 VPS 和 Mini 胶囊](images/overview-zh-CN.png)

<sub>本机监控为实测读数，待办和三台 VPS 使用示例数据。下方是深色 Mini 胶囊。</sub>

⭐ 如果 PulsePad 对你有帮助，欢迎点一个 [Star](https://github.com/1137725141/pulse_pad)，让更多人发现它。

首次启动默认英文。打开 **Settings → Language**（设置 → 语言），即可在 8 种语言间即时切换。选择会自动保存。

</div>

## 先试试这几件事

- **[排查卡顿](guide.md#回看最近一分钟)**　把鼠标移到曲线上，对照过去 **60 秒** 同一时刻的 CPU、内存和网速。展开 CPU 或内存查看前 10 名。点名称再选「+ 关注」，最多固定 3 项。

- **查看谁在占用显存**　在 Ubuntu 或 Windows 上识别到独显后，打开 **设置 → 监控与采样 → 独立显卡**。卡片显示 GPU 使用率、显存、温度和功耗，点击即可按显存占用查看进程排行。

- **[查磁盘和流量](guide.md#磁盘空间去了哪里)**　点 **存储** 逐层查看最大的 5 个子目录。点 [网络](guide.md#网络与流量) 看实时网速前 5 名的应用，以及今天和本月的上传、下载榜。

- **[留住刚复制的文字](guide.md#剪贴板与隐私)**　在 **备忘 → 剪贴板** 找到那条文字，点「转待办」或「转笔记」。点待办旁的时钟设置重复提醒，或开始一轮专注。

- **[只留一行读数](guide.md#mini-胶囊)**　点击顶栏齿轮右侧的 **−**，或双击顶栏空白处，即可切到 **Mini**。单击 CPU、内存或网速直达详情，双击空白处恢复完整面板。

- **[查看 VPS 状态](vps.md)**　同时监测最多 3 台主机。点延迟回看 5 分钟的线路变化，接入只读采集端后还能看 24 小时资源趋势、进程排行和流量额度。

在「监控」页按住卡片上下拖动即可排序，松手自动保存。窗口默认宽 320 个逻辑像素，紧凑档宽 272。点太阳或月亮换色，也可以跟随系统。两种主题分别记住透明度。

## 下载与启动

- **Windows** 双击 EXE 安装程序，安装后从开始菜单启动。
- **Ubuntu** 双击 DEB，选择安装，从应用程序菜单启动。
- **macOS** 打开 DMG，将 PulsePad 拖入“应用程序”，从那里启动。

v1.12.0 及更早版本请退出旧程序，手动安装一次，沿用原配置和备忘。以后在“设置 → 版本与更新”中升级。卸载默认保留数据。

Windows 安装器尚未签名。Mac 应用使用临时签名，尚未公证。请核实下载来源并遵循系统安全提示。 [SHA-256 校验与旧快捷方式迁移](install.md) · [SHA256SUMS.txt](https://github.com/1137725141/pulse_pad/releases/latest/download/SHA256SUMS.txt)

## 常用快捷键

在窗口内按 `Ctrl+1`、`Ctrl+2`、`Ctrl+3` 切到监控、备忘、VPS。以下快捷键在 Mac 上也可用 `⌘` 替代 `Ctrl`。

- `Ctrl+T` 新增待办，`Ctrl+N` 新建笔记，`Ctrl+F` 同时搜索待办、笔记和剪贴板。
- `Ctrl+Shift+P` 切换隐私遮罩。共享屏幕时隐藏备忘、主机信息和进程名，同时暂停剪贴板记录。

## 数据与隐私

- **本机数据**　配置、待办、笔记和收藏保存在本机，文件未加密。剪贴板最多保留 25 条纯文本，临时记录退出即清。复制敏感内容前可点「暂停记录 10m」。
- **联网范围**　默认启动时向 GitHub 检查更新，可关闭。VPS 和网络探针按需配置。只看延迟可使用自己的现有服务端口。采集资源时请通过 Tailscale 等加密私网连接，切勿公开采集端口或令牌。

## 常驻开销

PulsePad 用 Rust 和 Slint 软件渲染，直接读取系统指标。下表来自 [v1.9.0 的 Desktop CI](development.md#如何读性能数据)，每格为**单核平均 CPU / 进程内存峰值**。

| 场景 | Ubuntu · Xvfb | macOS · Retina 2× |
| --- | ---: | ---: |
| 深色监控 | 0.197% / 22.01 MB | 1.106% / 24.73 MB |
| Mini | 0.115% / 21.99 MB | 0.378% / 19.07 MB |
| 隐藏后台 | 0.033% / 22.38 MB | 0.133% / 24.68 MB |

每组预热 10 秒，测量至少 61 秒。Linux 取 VmHWM，Mac 取物理内存占用峰值。硬件、系统和负载都会影响结果。

## 深入了解

[桌面操作与设置](guide.md) · [接入与排查 VPS](vps.md) · [构建与性能测试](development.md) · [反馈问题](https://github.com/1137725141/pulse_pad/issues)

反馈时请附版本、系统和复现步骤。截图前请遮住私人信息，勿上传配置和备忘文件。

## 许可证

PulsePad 采用 GNU 通用公共许可证第 3 版（仅此版本，GPL-3.0-only）。第三方组件和素材保留各自的许可证。

[许可证全文](../LICENSE) · [第三方许可声明](../THIRD_PARTY_NOTICES.md) · [授权与对应源码](licensing.md)
