<div align="center">

[English](../README.md) · [简体中文](README.zh-CN.md) · [繁體中文](README.zh-TW.md) · **日本語** · [한국어](README.ko.md) · [Español](README.es.md) · [Français](README.fr.md) · [Português (Brasil)](README.pt-BR.md)

<h1><img src="../assets/pulse_pad.svg" alt="" width="40" height="40" align="absmiddle"> PulsePad</h1>

[![Latest release](https://img.shields.io/github/v/release/1137725141/pulse_pad)](https://github.com/1137725141/pulse_pad/releases/latest) [![GPL-3.0-only](https://img.shields.io/badge/license-GPL--3.0--only-blue)](../LICENSE) [![GitHub Stars](https://img.shields.io/github/stars/1137725141/pulse_pad?style=flat)](https://github.com/1137725141/pulse_pad) [![Desktop CI](https://github.com/1137725141/pulse_pad/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/1137725141/pulse_pad/actions/workflows/ci.yml)

**CPU と GPU の負荷を確認し、タスクと 3 台の VPS をひとつのデスクトップパネルで管理。**

**PulsePad をダウンロード**

[**Windows 10/11 x64 (.exe)**](https://github.com/1137725141/pulse_pad/releases/latest/download/PulsePad-windows-x64-setup.exe) · [**Ubuntu x86_64 (.deb)**](https://github.com/1137725141/pulse_pad/releases/latest/download/PulsePad-linux-amd64.deb) · [**macOS Apple Silicon (.dmg)**](https://github.com/1137725141/pulse_pad/releases/latest/download/PulsePad-macos-arm64.dmg)

![PulsePad の CPU、メモリ、GPU、ストレージ、ネットワーク、タスク一覧、VPS 3 台と Mini モード](images/overview-ja.png)

<sub>ローカルの測定値と、タスクおよび VPS 3 台のサンプルデータを表示しています。下部はダークテーマの Mini モードです。</sub>

⭐ PulsePad が役に立ったら、[GitHub でスター](https://github.com/1137725141/pulse_pad)を付けていただけるとうれしいです。

初回起動時の表示は英語です。**Settings → Language**（設定 → 言語）で 8 言語をすぐに切り替えられます。次回も選んだ言語で起動します。

</div>

## まず試してみる

- **[PC が重くなったら](guide.en.md#compare-the-last-minute)**　**モニター** のグラフにポインターを合わせると、過去 **60 秒** の同じ時点の CPU、メモリ、通信速度を比較できます。CPU またはメモリを開くと上位 10 件が表示されます。名前をクリックして「+ 固定」を選ぶと、最大 3 件まで固定できます。

- **GPU を使っているプロセスを調べる**　Ubuntu または Windows で専用 GPU が検出されたら、**設定 → モニターと測定 → 専用 GPU** をオンにします。カードには GPU 使用率、VRAM 使用量、温度、消費電力が表示されます。クリックすると、VRAM 使用量の多い順にプロセスを確認できます。

- **[ディスクと通信量を調べる](guide.en.md#follow-disk-usage)**　**ストレージ** で各階層の大きなフォルダを上位 5 件ずつたどれます。[ネットワーク](guide.en.md#network-and-traffic) では現在の通信速度の上位 5 アプリと、今日・今月の送信量と受信量のランキングを確認できます。

- **[コピーした文をタスクにする](guide.en.md#clipboard-and-privacy)**　**メモ → クリップ** で、コピーした文の横にある「タスク」か「ノート」を選びます。タスクの時計をクリックすると、繰り返しのリマインダーを設定したり、集中タイマーを開始したりできます。

- **[1 行にまとめる](guide.en.md#mini-pill)**　歯車の右にある **−** をクリックするか、タイトルバーの空白をダブルクリックすると、1 行の **Mini** に切り替わります。CPU、メモリ、通信速度の値をクリックすると詳細が開きます。もう一度ダブルクリックすると元の表示に戻ります。

- **[VPS の状態を見る](vps.en.md)**　**VPS** で最大 3 台を同時に監視できます。遅延の値をクリックすると直近 5 分間の推移が表示されます。読み取り専用エージェントを導入すると、24 時間のリソース推移、上位プロセス、通信量の上限も確認できます。

幅は標準で 320 論理ピクセル、コンパクト表示で 272 です。太陽と月のボタンで外観を切り替えるほか、システム設定にも合わせられます。透明度はテーマごとに保存されます。

## ダウンロードと起動

- **Windows** EXE を実行し、インストール後にスタートメニューから起動します。
- **Ubuntu** DEB をダブルクリックしてインストールし、アプリ一覧から起動します。
- **macOS** DMG を開き、PulsePad を「アプリケーション」にドラッグして起動します。

v1.12.0 以前の方は旧アプリを終了し、一度手動でインストールしてください。設定とメモは引き継がれます。以降は設定から更新できます。アンインストールしてもデータは残ります。

Windows インストーラーは未署名です。Mac 版はアドホック署名で、未公証です。配布元を確認し、システムの案内に従ってください。 [SHA-256 の確認とショートカットの移行](install.md) · [SHA256SUMS.txt](https://github.com/1137725141/pulse_pad/releases/latest/download/SHA256SUMS.txt)

## ショートカット

ウィンドウにフォーカスがある状態で `Ctrl+1`、`Ctrl+2`、`Ctrl+3` を押すと、モニター、メモ、VPS に切り替わります。次の操作では Mac の `⌘` も `Ctrl` の代わりに使えます。

- `Ctrl+T` でタスクを追加、`Ctrl+N` でノートを作成、`Ctrl+F` でタスク、ノート、クリップボードをまとめて検索します。
- `Ctrl+Shift+P` でプライバシーマスクを切り替えます。画面共有時にメモ、ホスト情報、プロセス名を隠し、クリップボードの記録も一時停止します。

## データとプライバシー

- **端末内のデータ**　設定、タスク、ノート、お気に入りは端末内に暗号化せず保存されます。クリップボード履歴はプレーンテキストを最大 25 件保持し、一時的な履歴は終了時に消去します。機密情報をコピーする前に「10 分停止」で記録を停止できます。
- **ネットワーク接続**　起動時の GitHub への更新確認は設定で無効にできます。VPS 監視とネットワークチェックは任意です。遅延の測定には自分のサーバーの既存のサービスポートを使えます。リソースの取得には Tailscale などの暗号化されたプライベートネットワークを使い、エージェントのポートやトークンは公開しないでください。

## 常駐時の負荷

PulsePad は Rust と Slint のソフトウェアレンダリングを使い、OS から直接データを取得します。[v1.9.0 の Desktop CI](development.en.md#reading-the-benchmarks) で計測した**単一コア換算の平均 CPU 使用率 / プロセスのメモリ使用量のピーク**です。

| 表示 | Ubuntu · Xvfb | macOS · Retina 2× |
| --- | ---: | ---: |
| ダークモード | 0.197% / 22.01 MB | 1.106% / 24.73 MB |
| Mini | 0.115% / 21.99 MB | 0.378% / 19.07 MB |
| 非表示 | 0.033% / 22.38 MB | 0.133% / 24.68 MB |

各条件で 10 秒間のウォームアップ後、61 秒以上計測しました。Linux では VmHWM、macOS では物理メモリのフットプリントの最大値を使用しています。結果はハードウェア、OS、負荷により異なります。

## 詳しく見る

[デスクトップ操作](guide.en.md) · [VPS の設定とトラブルシューティング](vps.en.md) · [ビルドと性能測定](development.en.md)（各ガイドは英語） · [問題を報告](https://github.com/1137725141/pulse_pad/issues)

報告にはバージョン、OS、再現手順を添えてください。スクリーンショットの個人情報は隠し、設定ファイルやメモは添付しないでください。

## ライセンス

PulsePad は GNU General Public License 第 3 版のみ（GPL-3.0-only）で提供されます。 第三者のコンポーネントと素材には、それぞれのライセンスが適用されます。

[ライセンス全文](../LICENSE) · [第三者のライセンス表記](../THIRD_PARTY_NOTICES.md) · [ライセンスと対応するソースコード](licensing.md)
