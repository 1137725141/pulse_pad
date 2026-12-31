<div align="center">

**English** · [简体中文](docs/README.zh-CN.md) · [繁體中文](docs/README.zh-TW.md) · [日本語](docs/README.ja.md) · [한국어](docs/README.ko.md) · [Español](docs/README.es.md) · [Français](docs/README.fr.md) · [Português (Brasil)](docs/README.pt-BR.md)

<h1><img src="assets/pulse_pad.svg" alt="" width="40" height="40" align="absmiddle"> PulsePad</h1>

[![Latest release](https://img.shields.io/github/v/release/1137725141/pulse_pad)](https://github.com/1137725141/pulse_pad/releases/latest) [![GPL-3.0-only](https://img.shields.io/badge/license-GPL--3.0--only-blue)](LICENSE) [![GitHub Stars](https://img.shields.io/github/stars/1137725141/pulse_pad?style=flat)](https://github.com/1137725141/pulse_pad) [![Desktop CI](https://github.com/1137725141/pulse_pad/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/1137725141/pulse_pad/actions/workflows/ci.yml)

**Track CPU and GPU usage, plan your day and check three servers from a single desktop panel.**

**Download PulsePad**

[**Windows 10/11 x64 (.exe)**](https://github.com/1137725141/pulse_pad/releases/latest/download/PulsePad-windows-x64-setup.exe) · [**Ubuntu x86_64 (.deb)**](https://github.com/1137725141/pulse_pad/releases/latest/download/PulsePad-linux-amd64.deb) · [**macOS Apple Silicon (.dmg)**](https://github.com/1137725141/pulse_pad/releases/latest/download/PulsePad-macos-arm64.dmg)

![PulsePad showing CPU, memory, GPU, storage and network activity, a task list, three VPS hosts and Mini mode](docs/images/overview.png)

<sub>Live desktop readings, sample tasks and three demo servers. Mini mode is shown in dark mode.</sub>

⭐ If PulsePad makes your desktop better, consider giving it a [star on GitHub](https://github.com/1137725141/pulse_pad)!

PulsePad starts in English. Switch instantly between eight languages in **Settings → Language**. PulsePad remembers your choice.

</div>

## Try it out

- **[Trace a slowdown](docs/guide.en.md#compare-the-last-minute)** Hover over a chart in **Monitor** to compare CPU, memory and network activity at the same instant in the last **60 seconds**. Open CPU or Memory for the top 10. Click a name, then **+ Pin** to pin it. You can pin up to three.

- **See what’s using your GPU** On Ubuntu or Windows, enable **Settings → Monitoring → Discrete GPU** when a dedicated GPU is detected. Check utilization, VRAM, temperature and power at a glance. Open the card to see which processes use the most video memory.

- **[Check disk space and traffic](docs/guide.en.md#follow-disk-usage)** **Storage** lets you drill into the five largest subfolders at each level. [Network](docs/guide.en.md#network-and-traffic) shows the five busiest apps now and separate upload and download rankings for today or this month.

- **[Turn a clip into a task](docs/guide.en.md#clipboard-and-privacy)** Open **Memo → Clipboard** and choose **+ Task** or **+ Note** beside the text. Click the clock beside a task to schedule a recurring reminder or start a focus session.

- **[Shrink to one line](docs/guide.en.md#mini-pill)** Click **−** next to the gear or double-click the blank space in the title bar to enter **Mini**. Click CPU, memory or network speed to jump to that card. Double-click again to restore the panel.

- **[Check a slow server](docs/vps.en.md)** Follow up to three hosts in **VPS**. Click a latency reading for five minutes of connection history. The optional read-only agent adds 24-hour resource trends, top processes and traffic budgets.

The panel is 320 logical pixels wide, or 272 in compact mode. Click the sun or moon to switch themes, or follow your system. Each theme remembers its own opacity.

## Download and run

- **Windows** Run Setup, then open PulsePad from Start.
- **Ubuntu** Double-click the DEB, choose Install and open PulsePad from Applications.
- **macOS** Open the DMG, drag PulsePad to Applications and launch it there.

Using v1.12.0 or earlier? Quit the old app and install once by hand. Your settings and notes carry over. Use Settings → Version & updates for future upgrades. Uninstalling keeps your data.

Windows Setup is unsigned. The Mac app has an ad hoc signature and is not notarized. Check the download source and follow system prompts. [Verify SHA-256 and migrate shortcuts](docs/install.md) · [SHA256SUMS.txt](https://github.com/1137725141/pulse_pad/releases/latest/download/SHA256SUMS.txt)

## Shortcuts

With PulsePad focused, use `Ctrl+1`, `Ctrl+2` and `Ctrl+3` for Monitor, Memo and VPS. On Mac, you can also use `⌘` in place of `Ctrl` for the shortcuts below.

- `Ctrl+T` adds a task, `Ctrl+N` opens a new note and `Ctrl+F` searches tasks, notes and clipboard history together.
- `Ctrl+Shift+P` toggles the privacy mask for screen sharing. It hides memo content, host details and process names and pauses clipboard recording.

## Data and privacy

- **On your device.** Settings, tasks, notes and favorites are local, unencrypted files. Clipboard history holds up to 25 text entries. Temporary clips disappear on exit. Click **Pause 10 min** before copying sensitive text.
- **Network access.** You can disable the default startup check for updates on GitHub. VPS monitoring and network probes are optional. For latency alone, use an existing service port on your own host. Keep the resource agent on an encrypted private network such as Tailscale. Never expose its port or share its token.

## Resource use

PulsePad uses Rust, Slint software rendering and native system counters. Each cell shows **average CPU on one core / peak process memory** from [Desktop CI for v1.9.0](docs/development.en.md#reading-the-benchmarks).

| Mode | Ubuntu · Xvfb | macOS · Retina 2× |
| --- | ---: | ---: |
| Dark dashboard | 0.197% / 22.01 MB | 1.106% / 24.73 MB |
| Mini | 0.115% / 21.99 MB | 0.378% / 19.07 MB |
| Hidden | 0.033% / 22.38 MB | 0.133% / 24.68 MB |

Each run had a 10-second warm-up and at least 61 seconds of measurement. Linux reports VmHWM and macOS reports peak physical footprint. Results depend on hardware, OS and workload.

## Learn more

[Desktop guide](docs/guide.en.md) · [VPS setup and troubleshooting](docs/vps.en.md) · [Build and benchmark](docs/development.en.md) · [Report an issue](https://github.com/1137725141/pulse_pad/issues)

Include your app version, OS and steps to reproduce. Redact screenshots and keep configuration files and notes private.

## License

PulsePad is licensed under the GNU General Public License v3.0 only (GPL-3.0-only). Third-party components and assets remain subject to their respective licenses.

[Full license](LICENSE) · [Third-party notices](THIRD_PARTY_NOTICES.md) · [Licensing and corresponding source](docs/licensing.md)
