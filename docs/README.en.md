<div align="center">

[简体中文](../README.md) · **English** · [繁體中文](README.zh-TW.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [Español](README.es.md) · [Français](README.fr.md) · [Português (Brasil)](README.pt-BR.md)

<h1><img src="../assets/pulse_pad.svg" alt="" width="40" height="40" align="absmiddle"> PulsePad</h1>

[![Latest release](https://img.shields.io/github/v/release/1137725141/pulse_pad)](https://github.com/1137725141/pulse_pad/releases/latest) [![GPL-3.0-only](https://img.shields.io/badge/license-GPL--3.0--only-blue)](../LICENSE) [![GitHub Stars](https://img.shields.io/github/stars/1137725141/pulse_pad?style=flat)](https://github.com/1137725141/pulse_pad) [![Desktop CI](https://github.com/1137725141/pulse_pad/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/1137725141/pulse_pad/actions/workflows/ci.yml)

**Monitor your computer, jot down tasks and check your servers in one small desktop panel.**

[Install](#download-and-run) · [Ubuntu x86_64](https://github.com/1137725141/pulse_pad/releases/latest/download/pulse_pad-linux-x86_64) · [macOS Apple Silicon](https://github.com/1137725141/pulse_pad/releases/latest/download/PulsePad-macos-arm64.tar.gz) · [Windows x64](https://github.com/1137725141/pulse_pad/releases/latest/download/pulse_pad-windows-x86_64.exe) · [SHA256](https://github.com/1137725141/pulse_pad/releases/latest/download/SHA256SUMS.txt)

![PulsePad in light mode with system metrics, tasks and language settings, plus Mini in dark mode](images/overview.png)

<sub>Four views of the same window with sample data.</sub>

⭐ If PulsePad makes your desktop better, consider giving it a [star on GitHub](https://github.com/1137725141/pulse_pad)!

PulsePad starts in English. Switch instantly between eight languages in **Settings → Language**. PulsePad remembers your choice.

<sub>English · 简体中文 · 繁體中文 · 日本語 · 한국어 · Español · Français · Português (Brasil)</sub>

</div>

## Try it out

- **[Trace a slowdown](guide.en.md#compare-the-last-minute)** Hover over a chart in **Monitor** to compare CPU, memory and network activity at the same instant in the last **60 seconds**. Open CPU or Memory for the top 10. Click a name, then **+ Pin** to pin it. You can pin up to three.

- **[Check disk space and traffic](guide.en.md#follow-disk-usage)** **Storage** lets you drill into the five largest subfolders at each level. [Network](guide.en.md#network-and-traffic) shows the five busiest apps now and separate upload and download rankings for today or this month.

- **[Turn a clip into a task](guide.en.md#clipboard-and-privacy)** Open **Memo → Clipboard** and choose **+ Task** or **+ Note** beside the text. Click the clock beside a task to schedule a recurring reminder or start a focus session.

- **[Shrink to one line](guide.en.md#mini-pill)** Click **−** next to the gear or double-click the blank space in the title bar to enter **Mini**. Click CPU, memory or network speed to jump to that card. Double-click again to restore the panel.

- **[Check a slow server](vps.en.md)** Follow up to three hosts in **VPS**. Click a latency reading for five minutes of connection history. The optional read-only agent adds 24-hour resource trends, top processes and traffic budgets.

The panel is 320 logical pixels wide, or 272 in compact mode. Click the sun or moon to switch themes, or follow your system. Each theme remembers its own opacity.

## Download and run

Download the file for your platform above and **SHA256SUMS.txt** from the same [release](https://github.com/1137725141/pulse_pad/releases/latest). Open a terminal in the download folder. The local monitor and notepad work without an account or server.

### Ubuntu · x86_64

This command starts PulsePad only if verification passes. For an app icon and launcher entry, see [Install from source](development.en.md#ubuntu).

```sh
grep '  pulse_pad-linux-x86_64$' SHA256SUMS.txt | sha256sum -c - &&
  chmod +x ./pulse_pad-linux-x86_64 &&
  ./pulse_pad-linux-x86_64
```

### Windows 10 / 11 · x64

Download **`pulse_pad-windows-x86_64.exe`** and the matching checksum file. Run the following in PowerShell from the download folder. After verification, double-click the executable. No installer or Rust toolchain is required. Keep it in a folder your account can write to for in-app updates.

```powershell
$file = 'pulse_pad-windows-x86_64.exe'
$hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash
if ((Get-Content -LiteralPath SHA256SUMS.txt) -notcontains "$hash  $file") { throw 'SHA-256 mismatch' }
'SHA-256 OK'
```

The executable is unsigned. Verify the source and checksum and follow Windows security guidance. Data lives in `%LOCALAPPDATA%\PulsePad`. Windows shows live network speeds, machine totals and seven days of traffic. Per-app traffic rankings are available on Ubuntu and macOS only.

### macOS · Apple Silicon

For a first installation, verify the `PulsePad-macos-arm64.tar.gz` archive.

```sh
grep '  PulsePad-macos-arm64[.]tar[.]gz$' SHA256SUMS.txt | shasum -a 256 -c -
```

After you see `OK`, unpack the archive, drag **PulsePad.app** to Applications and open it. The app has an ad hoc signature and has not been notarized by Apple. If macOS blocks the first launch, confirm that you trust the download before selecting **System Settings → Privacy & Security → Open Anyway**.

On all three platforms, use the gear icon → **Version & updates** to check for updates. Launching PulsePad a second time shows or hides the existing window.

## Shortcuts

With PulsePad focused, use `Ctrl+1`, `Ctrl+2` and `Ctrl+3` for Monitor, Memo and VPS. On Mac, you can also use `⌘` in place of `Ctrl` for the shortcuts below.

- `Ctrl+T` adds a task, `Ctrl+N` opens a new note and `Ctrl+F` searches tasks, notes and clipboard history together.
- `Ctrl+Shift+P` toggles the privacy mask for screen sharing. It hides memo content, host details and process names and pauses clipboard recording.

## Data and privacy

- **On your device.** Settings, tasks, notes and favorites are local, unencrypted files. Clipboard history holds up to 25 text entries. Temporary clips disappear on exit. Click **Pause 10 min** before copying sensitive text.
- **Network access.** You can disable the default startup check for updates on GitHub. VPS monitoring and network probes are optional. For latency alone, use an existing service port on your own host. Keep the resource agent on an encrypted private network such as Tailscale. Never expose its port or share its token.

## Resource use

PulsePad uses Rust, Slint software rendering and native system counters. Each cell shows **average CPU on one core / peak process memory** from [Desktop CI for v1.9.0](development.en.md#reading-the-benchmarks).

| Mode | Ubuntu · Xvfb | macOS · Retina 2× |
| --- | ---: | ---: |
| Dark dashboard | 0.197% / 22.01 MB | 1.106% / 24.73 MB |
| Mini | 0.115% / 21.99 MB | 0.378% / 19.07 MB |
| Hidden | 0.033% / 22.38 MB | 0.133% / 24.68 MB |

Each run had a 10-second warm-up and at least 61 seconds of measurement. Linux reports VmHWM and macOS reports peak physical footprint. Results depend on hardware, OS and workload.

## Learn more

[Desktop guide](guide.en.md) · [VPS setup and troubleshooting](vps.en.md) · [Build and benchmark](development.en.md) · [Report an issue](https://github.com/1137725141/pulse_pad/issues)

Include your app version, OS and steps to reproduce. Redact screenshots and keep configuration files and notes private.

## License

PulsePad is licensed under the GNU General Public License v3.0 only (GPL-3.0-only). Third-party components and assets remain subject to their respective licenses.

[Full license](../LICENSE) · [Third-party notices](../THIRD_PARTY_NOTICES.md) · [Licensing and corresponding source](licensing.md)
