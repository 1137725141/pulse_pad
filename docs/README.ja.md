<div align="center">

[简体中文](../README.md) · [English](README.en.md) · [繁體中文](README.zh-TW.md) · **日本語** · [한국어](README.ko.md) · [Español](README.es.md) · [Français](README.fr.md) · [Português (Brasil)](README.pt-BR.md)

<h1><img src="../assets/pulse_pad.svg" alt="" width="40" height="40" align="absmiddle"> PulsePad</h1>

**デスクトップの片隅で、PC の負荷を確認し、メモを取り、サーバーの様子をチェック。**

[インストール手順](#ダウンロードと起動) · [Ubuntu x86_64](https://github.com/1137725141/pulse_pad/releases/latest/download/pulse_pad-linux-x86_64) · [macOS Apple Silicon](https://github.com/1137725141/pulse_pad/releases/latest/download/PulsePad-macos-arm64.tar.gz) · [Windows x64](https://github.com/1137725141/pulse_pad/releases/latest/download/pulse_pad-windows-x86_64.exe) · [SHA256](https://github.com/1137725141/pulse_pad/releases/latest/download/SHA256SUMS.txt)

![PulsePad の監視パネル、1 行の Mini、ライトテーマのタスク一覧、3 台の VPS](images/overview.png)

<sub>同じウィンドウを 4 通りの表示で紹介しています。データはサンプルです。アプリの表示言語は主に簡体字中国語です。</sub>

</div>

## まず試してみる

- **[PC が重くなったら](guide.en.md#compare-the-last-minute)**　**监控** のグラフにポインターを合わせると、過去 **60 秒** の同じ時点の CPU、メモリ、通信速度を比較できます。CPU または Memory を開くと上位 10 件が表示されます。名前をクリックして「+ 关注」を選ぶと、最大 3 件まで固定できます。

- **[ディスクと通信量を調べる](guide.en.md#follow-disk-usage)**　**Storage** で各階層の大きなフォルダを上位 5 件ずつたどれます。[Network](guide.en.md#network-and-traffic) では現在の通信速度の上位 5 アプリと、今日・今月の送信量と受信量のランキングを確認できます。

- **[コピーした文をタスクにする](guide.en.md#clipboard-and-privacy)**　**备忘 → 剪贴板** で、コピーした文の横にある「转待办」（タスク）か「转笔记」（ノート）を選びます。タスクの時計をクリックすると、繰り返しのリマインダーを設定したり、集中タイマーを開始したりできます。

- **[1 行にまとめる](guide.en.md#mini-pill)**　タイトルバーの空白をダブルクリックすると 1 行の **Mini** に切り替わります。CPU、メモリ、通信速度の値をクリックすると詳細が開きます。もう一度ダブルクリックすると元の表示に戻ります。

- **[VPS の状態を見る](vps.en.md)**　**VPS** で最大 3 台を同時に監視できます。遅延の値をクリックすると直近 5 分間の推移が表示されます。読み取り専用エージェントを導入すると、24 時間のリソース推移、上位プロセス、通信量の上限も確認できます。

幅は標準で 320 論理ピクセル、コンパクト表示で 272 です。太陽と月のボタンで外観を切り替えるほか、システム設定にも合わせられます。透明度はテーマごとに保存されます。

## ダウンロードと起動

上のリンクからお使いの環境に合うファイルと、同じ[リリース](https://github.com/1137725141/pulse_pad/releases/latest)の **SHA256SUMS.txt** をダウンロードし、保存先でターミナルを開きます。ローカルの監視とメモにはアカウントやサーバーは不要です。

### Ubuntu · x86_64

次のコマンドは検証に成功した場合だけアプリを起動します。アプリ一覧にアイコンを追加する場合は[ソースからのインストール](development.en.md#ubuntu)をご覧ください。

```sh
grep '  pulse_pad-linux-x86_64$' SHA256SUMS.txt | sha256sum -c - &&
  chmod +x ./pulse_pad-linux-x86_64 &&
  ./pulse_pad-linux-x86_64
```

### Windows 10 / 11 · x64

**`pulse_pad-windows-x86_64.exe`** と同じリリースのチェックサム一覧をダウンロードします。ダウンロード先で PowerShell を開き、次のコマンドで確認後、実行ファイルをダブルクリックします。Rust のインストールは不要です。アプリ内更新のため、書き込み可能なフォルダーに置いてください。

```powershell
$file = 'pulse_pad-windows-x86_64.exe'
$hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash
if ((Get-Content -LiteralPath SHA256SUMS.txt) -notcontains "$hash  $file") { throw 'SHA-256 mismatch' }
'SHA-256 OK'
```

実行ファイルは未署名です。配布元とチェックサムを確認し、Windows のセキュリティ案内に従ってください。保存先は `%LOCALAPPDATA%\PulsePad` です。Windows では現在の通信速度、端末全体の通信量と直近 7 日間の統計を表示します。アプリ別の通信量ランキングは Ubuntu と macOS で利用できます。

### macOS · Apple Silicon

初回は `PulsePad-macos-arm64.tar.gz` をダウンロードして検証します。

```sh
grep '  PulsePad-macos-arm64[.]tar[.]gz$' SHA256SUMS.txt | shasum -a 256 -c -
```

`OK` と表示されたら展開し、**PulsePad.app** を「アプリケーション」にドラッグして開きます。アプリはアドホック署名済みで、Apple の公証は受けていません。初回起動がブロックされた場合は、配布元を信頼できることを確認してから「システム設定 → プライバシーとセキュリティ → このまま開く」を選択してください。

どの環境でも歯車 → **版本与更新** で更新を確認できます。再度起動すると、既存のウィンドウの表示と非表示が切り替わります。

## ショートカット

ウィンドウにフォーカスがある状態で `Ctrl+1`、`Ctrl+2`、`Ctrl+3` を押すと、監視、メモ、VPS に切り替わります。次の操作では Mac の `⌘` も `Ctrl` の代わりに使えます。

- `Ctrl+T` でタスクを追加、`Ctrl+N` でノートを作成、`Ctrl+F` でタスク、ノート、クリップボードをまとめて検索します。
- `Ctrl+Shift+P` でプライバシーマスクを切り替えます。画面共有時にメモ、ホスト情報、プロセス名を隠し、クリップボードの記録も一時停止します。

## データとプライバシー

- **端末内のデータ**　設定、タスク、ノート、お気に入りは端末内に暗号化せず保存されます。クリップボード履歴はプレーンテキストを最大 25 件保持し、一時的な履歴は終了時に消去します。機密情報をコピーする前に「暂停记录 10m」で記録を停止できます。
- **ネットワーク接続**　起動時の GitHub への更新確認は設定で無効にできます。VPS 監視とネットワークチェックは任意です。遅延の測定には自分のサーバーの既存のサービスポートを使えます。リソースの取得には Tailscale などの暗号化されたプライベートネットワークを使い、エージェントのポートやトークンは公開しないでください。

## 常駐時の負荷

PulsePad は Rust と Slint のソフトウェアレンダリングを使い、OS から直接データを取得します。[v1.9.0 の Desktop CI](https://github.com/1137725141/pulse_pad/actions/runs/50861140894) で計測した**単一コア換算の平均 CPU 使用率 / プロセスのメモリ使用量のピーク**です。

| 表示 | Ubuntu · Xvfb | macOS · Retina 2× |
| --- | ---: | ---: |
| ダークモード | 0.197% / 22.01 MB | 1.106% / 24.73 MB |
| Mini | 0.115% / 21.99 MB | 0.378% / 19.07 MB |
| 非表示 | 0.033% / 22.38 MB | 0.133% / 24.68 MB |

各条件で 10 秒間のウォームアップ後、61 秒以上計測しました。Linux では VmHWM、macOS では物理メモリのフットプリントの最大値を使用しています。結果はハードウェア、OS、負荷により異なります。

## 詳しく見る

[デスクトップ操作](guide.en.md) · [VPS の設定とトラブルシューティング](vps.en.md) · [ビルドと性能測定](development.en.md)（各ガイドは英語） · [問題を報告](https://github.com/1137725141/pulse_pad/issues)

報告にはバージョン、OS、再現手順を添えてください。スクリーンショットの個人情報は隠し、設定ファイルやメモは添付しないでください。
