# Installing, updating and migrating PulsePad

[Downloads](../README.md#download-and-run) · [中文下载](README.zh-CN.md#下载与启动)

## Move from v1.12.0 or earlier

Quit PulsePad fully, including its tray icon. Back up the existing data folder. Install the matching package once and launch it from its new location. The old updater expects an executable and cannot install these packages. Keep the same account, XDG configuration and any absolute `PULSE_PAD_CONFIG_DIR` override.

- **Ubuntu** The DEB installs `/usr/bin/pulse_pad`. Check the Exec line in `~/.local/share/applications/pulse_pad.desktop` and `~/.config/autostart/pulse_pad.desktop` (respect XDG overrides). A user launcher takes priority. If you recognize your own old launcher pointing to `~/.local/bin/pulse_pad`, move that launcher to a backup folder and re-pin the system launcher. If you used login startup, turn it off in the old app and back on in the installed app. Check any shell aliases before archiving your old binary.
- **Windows** Setup installs `PulsePad.exe` under `%LOCALAPPDATA%\Programs\PulsePad`. Launch it from Start, check your notes and settings, then retire the old portable copy you recognize. If enabled, recreate the PulsePad login shortcut via Settings and check the target of `PulsePad.lnk` in `shell:startup`. Data stays in `%LOCALAPPDATA%\PulsePad`.
- **macOS** Open the disk image and drag PulsePad into Applications. Replace only a previous copy you recognize. For a personal installation use `~/Applications`. Eject the disk image and open the installed app. If you moved the app, renew the login item via Settings. Check the path in `~/Library/LaunchAgents/com.pulsepad.app.plist`.

## Verify downloads

Download the installer and `SHA256SUMS.txt` from the **same** [release](https://github.com/1137725141/pulse_pad/releases). In the download folder run the appropriate check and proceed only on success.

### Ubuntu

```sh
grep '  PulsePad-linux-amd64[.]deb$' SHA256SUMS.txt | sha256sum --check --strict - &&
  sudo apt install ./PulsePad-linux-amd64.deb
```

### Windows PowerShell

```powershell
$file = 'PulsePad-windows-x64-setup.exe'
$hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash
if ((Get-Content -LiteralPath SHA256SUMS.txt) -notcontains "$hash  $file") { throw 'SHA-256 mismatch' }
'SHA-256 OK'
```

### macOS

```sh
grep '  PulsePad-macos-arm64[.]dmg$' SHA256SUMS.txt | shasum -a 256 -c -
```

SHA-256 checks download integrity. For publisher verification, installed PulsePad checks the Ed25519 signature on `update.json` using its embedded public key. Windows Setup currently lacks Authenticode signing. The Mac build uses ad hoc signing and has no Apple notarization. Follow your operating system’s security guidance.

## Updates and removal

Settings → Version & updates checks at launch by default. Background downloading is optional and keeps a verified package for this session. Choose **Update & restart** to install. Ubuntu requests authorization through polkit for dpkg. If authorization is unavailable, open the verified DEB or download it manually. On a read-only Mac volume, drag the new app into Applications. A download or signature failure leaves the running app available for retry.

Turn off launch at login and quit before uninstalling. Use Ubuntu Software or `sudo apt remove pulsepad`, Windows Settings → Apps, or move the Mac app to Trash. Your data stays in its existing location. [Build from source](development.en.md).

## 中文迁移与卸载

从 v1.12.0 或更早版本升级时，请先退出旧版和托盘，备份数据目录，手动安装一次。保留原账号、XDG 和自定义数据目录设置。上方按平台提供 SHA-256 校验命令，校验文件与安装包须来自同一版本。

- **Ubuntu**　检查上面列出的用户级桌面入口和自启文件，确认指向本人安装的旧程序后，将旧桌面入口移到备份目录，再固定系统菜单中的新版。需要自启时在旧版关闭，在新版重新开启。卸载使用系统软件管理器。
- **Windows**　从开始菜单启动，确认数据完整后再自行处理已识别的便携版。检查登录快捷方式是否指向新目录，按需重新开启自启。从系统设置的应用列表中卸载。
- **macOS**　确认旧应用身份后拖动替换，推出磁盘映像，从应用程序文件夹启动。移动位置后重新设置登录项。卸载时将应用移入废纸篓。

以后在“版本与更新”中点击更新并重启。可选后台下载仅暂存到本次会话。卸载前关闭自启并退出，卸载后保留数据。
