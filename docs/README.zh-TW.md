<div align="center">

[English](../README.md) · [简体中文](README.zh-CN.md) · **繁體中文** · [日本語](README.ja.md) · [한국어](README.ko.md) · [Español](README.es.md) · [Français](README.fr.md) · [Português (Brasil)](README.pt-BR.md)

<h1><img src="../assets/pulse_pad.svg" alt="" width="40" height="40" align="absmiddle"> PulsePad</h1>

[![Latest release](https://img.shields.io/github/v/release/1137725141/pulse_pad)](https://github.com/1137725141/pulse_pad/releases/latest) [![GPL-3.0-only](https://img.shields.io/badge/license-GPL--3.0--only-blue)](../LICENSE) [![GitHub Stars](https://img.shields.io/github/stars/1137725141/pulse_pad?style=flat)](https://github.com/1137725141/pulse_pad) [![Desktop CI](https://github.com/1137725141/pulse_pad/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/1137725141/pulse_pad/actions/workflows/ci.yml)

**在同一個桌面面板查看 CPU 和 GPU 負載、安排待辦事項，並監控三台 VPS。**

**下載 PulsePad**

[**Windows 10/11 x64 (.exe)**](https://github.com/1137725141/pulse_pad/releases/latest/download/PulsePad-windows-x64-setup.exe) · [**Ubuntu x86_64 (.deb)**](https://github.com/1137725141/pulse_pad/releases/latest/download/PulsePad-linux-amd64.deb) · [**macOS Apple Silicon (.dmg)**](https://github.com/1137725141/pulse_pad/releases/latest/download/PulsePad-macos-arm64.dmg)

![PulsePad 顯示 CPU、記憶體、獨立顯示卡、儲存空間、網路、待辦事項、三台 VPS 與 Mini 模式](images/overview-zh-TW.png)

<sub>本機監控顯示實際讀數，待辦事項和三台 VPS 採用範例資料。下方為深色 Mini 模式。</sub>

⭐ 如果 PulsePad 對你有幫助，歡迎在 [GitHub 給顆星](https://github.com/1137725141/pulse_pad)，讓更多人認識它。

首次啟動時預設為英文。前往 **Settings → Language**（設定 → 語言），即可在 8 種語言之間即時切換。系統會記住你的選擇。

</div>

## 先試試這幾個功能

- **[找出卡頓原因](guide.md#回看最近一分钟)**　在 **監控** 將滑鼠移到曲線上，對照過去 **60 秒** 同一時間的 CPU、記憶體與網路用量。展開 CPU 或記憶體查看前 10 名，點選名稱再選「+ 關注」，最多可固定追蹤 3 個項目。

- **查看哪些程序占用顯示記憶體**　在 Ubuntu 或 Windows 偵測到獨立顯示卡後，開啟 **設定 → 監控與取樣 → 獨立顯示卡**。卡片會顯示 GPU 使用率、顯示記憶體用量、溫度和功耗，點選即可依顯示記憶體用量查看程序排名。

- **[查看磁碟和流量](guide.md#磁盘空间去了哪里)**　點 **儲存空間** 逐層查看最大的 5 個子資料夾。[網路](guide.md#网络与流量) 列出即時網速前 5 名的應用程式，也能分別查看今日與本月的上傳、下載排行。

- **[將剪貼簿內容轉成待辦](guide.md#剪贴板与隐私)**　在 **備忘 → 剪貼簿** 找到這段文字，點選「轉待辦」或「轉筆記」。點待辦事項旁的時鐘設定重複提醒，或開始專注計時。

- **[只留一行資訊](guide.md#mini-胶囊)**　按一下齒輪右側的 **−**，或按兩下標題列空白處，即可切換至 **Mini**。點 CPU、記憶體或網速即可展開對應卡片，再按兩下空白處恢復完整面板。

- **[查看 VPS 狀態](vps.md)**　在 **VPS** 同時監測最多 3 台主機。點延遲數值回顧近 5 分鐘的連線狀況，安裝唯讀代理程式後還能查看 24 小時資源趨勢、程序排行與流量額度。

視窗預設寬 320 個邏輯像素，精簡模式為 272。點太陽或月亮切換外觀，也可跟隨系統。淺色與深色模式會各自記住透明度。

## 下載與啟動

- **Windows** 按兩下 EXE 安裝程式，完成後從開始功能表開啟。
- **Ubuntu** 按兩下 DEB，選擇安裝，再從應用程式選單啟動。
- **macOS** 開啟 DMG，將 PulsePad 拖到「應用程式」後啟動。

使用 v1.12.0 或更早版本時，請先結束舊程式並手動安裝一次，沿用原設定和備忘。日後可在設定中更新。解除安裝時會保留資料。

Windows 安裝程式尚未簽署。Mac 應用程式採用臨時簽章，尚未公證。請確認來源並遵循系統安全提示。 [SHA-256 驗證與捷徑移轉](install.md) · [SHA256SUMS.txt](https://github.com/1137725141/pulse_pad/releases/latest/download/SHA256SUMS.txt)

## 常用快速鍵

在視窗內按 `Ctrl+1`、`Ctrl+2`、`Ctrl+3` 切換監控、備忘與 VPS。以下快速鍵在 Mac 上也可用 `⌘` 取代 `Ctrl`。

- `Ctrl+T` 新增待辦事項，`Ctrl+N` 建立筆記，`Ctrl+F` 同時搜尋待辦事項、筆記及剪貼簿。
- `Ctrl+Shift+P` 切換隱私遮罩。分享畫面時隱藏備忘、主機資訊和程序名稱，同時暫停記錄剪貼簿。

## 資料與隱私

- **本機資料**　設定、待辦事項、筆記及收藏都以未加密的檔案儲存在本機。剪貼簿最多保留 25 筆純文字，暫存項目會在結束程式時清除。複製敏感內容前可點「暫停記錄 10m」。
- **網路連線**　預設啟動時會向 GitHub 檢查更新，可在設定中關閉。VPS 與網路探測功能可自行選用。只看延遲時，填入自有主機的現有服務連接埠即可。收集資源用量請透過 Tailscale 等加密私有網路連線，切勿公開代理程式的連接埠或存取權杖。

## 常駐資源用量

PulsePad 採用 Rust 和 Slint 軟體繪圖，直接讀取系統指標。下表取自 [v1.9.0 的 Desktop CI](development.en.md#reading-the-benchmarks)，每格為**單核心平均 CPU 使用率 / 程序記憶體峰值**。

| 情境 | Ubuntu · Xvfb | macOS · Retina 2× |
| --- | ---: | ---: |
| 深色監控 | 0.197% / 22.01 MB | 1.106% / 24.73 MB |
| Mini | 0.115% / 21.99 MB | 0.378% / 19.07 MB |
| 隱藏於背景 | 0.033% / 22.38 MB | 0.133% / 24.68 MB |

每組預熱 10 秒，測量至少 61 秒。Linux 採用 VmHWM，macOS 採用實體記憶體用量峰值。結果因硬體、系統與負載而異。

## 延伸閱讀

[桌面操作與設定](guide.md) · [VPS 設定與疑難排解](vps.md) · [建置與效能測試](development.md)（簡體中文） · [回報問題](https://github.com/1137725141/pulse_pad/issues)

回報時請附上版本、作業系統及重現步驟。請遮蔽截圖中的個人資訊，勿上傳設定檔或備忘內容。

## 授權條款

PulsePad 採用 GNU 通用公共授權條款第 3 版（僅此版本，GPL-3.0-only）。第三方元件和素材仍適用各自的授權條款。

[授權條款全文](../LICENSE) · [第三方授權聲明](../THIRD_PARTY_NOTICES.md) · [授權與對應原始碼](licensing.md)
