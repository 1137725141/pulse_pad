<div align="center">

[简体中文](../README.md) · [English](README.en.md) · **繁體中文** · [日本語](README.ja.md) · [한국어](README.ko.md) · [Español](README.es.md) · [Français](README.fr.md) · [Português (Brasil)](README.pt-BR.md)

<h1><img src="../assets/pulse_pad.svg" alt="" width="40" height="40" align="absmiddle"> PulsePad</h1>

**在桌面一角查看系統負載、記下待辦、掌握 VPS 狀態。**

[安裝步驟](#下載與啟動) · [Ubuntu x86_64](https://github.com/1137725141/pulse_pad/releases/latest/download/pulse_pad-linux-x86_64) · [macOS Apple Silicon](https://github.com/1137725141/pulse_pad/releases/latest/download/PulsePad-macos-arm64.tar.gz) · [Windows x64](https://github.com/1137725141/pulse_pad/releases/latest/download/pulse_pad-windows-x86_64.exe) · [SHA256](https://github.com/1137725141/pulse_pad/releases/latest/download/SHA256SUMS.txt)

![PulsePad 的系統監控、單行 Mini、淺色待辦清單和三台 VPS 的狀態](images/overview.png)

<sub>同一視窗的四種畫面，使用範例資料。應用程式介面以簡體中文為主。</sub>

</div>

## 先試試這幾個功能

- **[找出卡頓原因](guide.md#回看最近一分钟)**　在 **监控** 將滑鼠移到曲線上，對照過去 **60 秒** 同一時間的 CPU、記憶體與網路用量。展開 CPU 或 Memory 查看前 10 名，點選名稱再選「+ 关注」，最多可固定追蹤 3 個項目。

- **[查看磁碟和流量](guide.md#磁盘空间去了哪里)**　點 **Storage** 逐層查看最大的 5 個子資料夾。[Network](guide.md#网络与流量) 列出即時網速前 5 名的應用程式，也能分別查看今日與本月的上傳、下載排行。

- **[將剪貼簿內容轉成待辦](guide.md#剪贴板与隐私)**　在 **备忘 → 剪贴板** 找到這段文字，點選「转待办」（待辦事項）或「转笔记」（筆記）。點待辦事項旁的時鐘設定重複提醒，或開始專注計時。

- **[只留一行資訊](guide.md#mini-胶囊)**　按兩下標題列空白處進入 **Mini**。點 CPU、記憶體或網速即可展開對應卡片，再按兩下空白處恢復完整面板。

- **[查看 VPS 狀態](vps.md)**　在 **VPS** 同時監測最多 3 台主機。點延遲數值回顧近 5 分鐘的連線狀況，安裝唯讀代理程式後還能查看 24 小時資源趨勢、程序排行與流量額度。

視窗預設寬 320 個邏輯像素，精簡模式為 272。點太陽或月亮切換外觀，也可跟隨系統。淺色與深色模式會各自記住透明度。

## 下載與啟動

從上方下載符合你電腦的檔案，以及同一[發行版本](https://github.com/1137725141/pulse_pad/releases/latest)的 **SHA256SUMS.txt**。在下載資料夾開啟終端機。本機監控與備忘功能無須註冊帳號或設定伺服器。

### Ubuntu · x86_64

這段指令會先驗證檔案，通過後才啟動程式。若要在應用程式選單加入圖示，請參閱[從原始碼安裝](development.md#ubuntu)。

```sh
grep '  pulse_pad-linux-x86_64$' SHA256SUMS.txt | sha256sum -c - &&
  chmod +x ./pulse_pad-linux-x86_64 &&
  ./pulse_pad-linux-x86_64
```

### Windows 10 / 11 · x64

下載 **`pulse_pad-windows-x86_64.exe`** 與同一版本的校驗清單。在下載目錄開啟 PowerShell，執行下列指令。驗證成功後按兩下執行檔即可，不必安裝 Rust。請將檔案放在帳號可寫入的固定資料夾，方便日後在應用程式內更新。

```powershell
$file = 'pulse_pad-windows-x86_64.exe'
$hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash
if ((Get-Content -LiteralPath SHA256SUMS.txt) -notcontains "$hash  $file") { throw 'SHA-256 mismatch' }
'SHA-256 OK'
```

執行檔尚未簽署。請確認下載來源與校驗結果，並遵循 Windows 安全提示。資料存放於 `%LOCALAPPDATA%\PulsePad`。Windows 版提供即時網速、整機流量和七日統計。應用程式流量排行目前僅支援 Ubuntu 和 macOS。

### macOS · Apple Silicon

首次安裝請先驗證 `PulsePad-macos-arm64.tar.gz` 壓縮檔。

```sh
grep '  PulsePad-macos-arm64[.]tar[.]gz$' SHA256SUMS.txt | shasum -a 256 -c -
```

看到 `OK` 後解壓縮，將 **PulsePad.app** 拖入「應用程式」並開啟。程式採用臨時簽章，未經 Apple 公證。若 macOS 阻擋首次啟動，確認來源可信後，在「系統設定 → 隱私權與安全性」選擇「強制打開」。

三個平台都可以點齒輪 → **版本与更新** 檢查更新。再次啟動 PulsePad 會顯示或隱藏現有視窗。

## 常用快速鍵

在視窗內按 `Ctrl+1`、`Ctrl+2`、`Ctrl+3` 切換監控、備忘與 VPS。以下快速鍵在 Mac 上也可用 `⌘` 取代 `Ctrl`。

- `Ctrl+T` 新增待辦事項，`Ctrl+N` 建立筆記，`Ctrl+F` 同時搜尋待辦事項、筆記及剪貼簿。
- `Ctrl+Shift+P` 切換隱私遮罩。分享畫面時隱藏備忘、主機資訊和程序名稱，同時暫停記錄剪貼簿。

## 資料與隱私

- **本機資料**　設定、待辦事項、筆記及收藏都以未加密的檔案儲存在本機。剪貼簿最多保留 25 筆純文字，暫存項目會在結束程式時清除。複製敏感內容前可點「暂停记录 10m」。
- **網路連線**　預設啟動時會向 GitHub 檢查更新，可在設定中關閉。VPS 與網路探測功能可自行選用。只看延遲時，填入自有主機的現有服務連接埠即可。收集資源用量請透過 Tailscale 等加密私有網路連線，切勿公開代理程式的連接埠或存取權杖。

## 常駐資源用量

PulsePad 採用 Rust 和 Slint 軟體繪圖，直接讀取系統指標。下表取自 [v1.9.0 的 Desktop CI](https://github.com/1137725141/pulse_pad/actions/runs/50861140894)，每格為**單核心平均 CPU 使用率 / 程序記憶體峰值**。

| 情境 | Ubuntu · Xvfb | macOS · Retina 2× |
| --- | ---: | ---: |
| 深色監控 | 0.197% / 22.01 MB | 1.106% / 24.73 MB |
| Mini | 0.115% / 21.99 MB | 0.378% / 19.07 MB |
| 隱藏於背景 | 0.033% / 22.38 MB | 0.133% / 24.68 MB |

每組預熱 10 秒，測量至少 61 秒。Linux 採用 VmHWM，macOS 採用實體記憶體用量峰值。結果因硬體、系統與負載而異。

## 延伸閱讀

[桌面操作與設定](guide.md) · [VPS 設定與疑難排解](vps.md) · [建置與效能測試](development.md)（簡體中文） · [回報問題](https://github.com/1137725141/pulse_pad/issues)

回報時請附上版本、作業系統及重現步驟。請遮蔽截圖中的個人資訊，勿上傳設定檔或備忘內容。
