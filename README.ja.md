<div align="center">

<img src="docs/assets/logo.png" alt="gemini-dock ロゴ" width="84" />

# gemini-dock

**エディタに依存しない純粋 Rust 製ネイティブ AI サイドバー（約 12 MB・Electron ゼロ）— Windows ではログイン維持＆1 クリック スキル・ルール・`@file` 直接入力対応の単一ウィンドウ内蔵 Gemini Web、Linux では軽快な `--app` 連携モード、さらにダイレクト実行（API・ローカル AI・CLI）へいつでも切替可能。**

**[English](README.md) · [한국어](README.ko.md) · [日本語](README.ja.md) · [简体中文](README.zh-CN.md) · [Español](README.es.md)**

[![CI](https://github.com/nohalf-lab/gemini-dock/actions/workflows/ci.yml/badge.svg)](https://github.com/nohalf-lab/gemini-dock/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/nohalf-lab/gemini-dock?display_name=tag)](https://github.com/nohalf-lab/gemini-dock/releases/latest)
[![Pure Rust](https://img.shields.io/badge/Built%20with-Pure%20Rust-orange.svg)](#ソースからビルド)
[![License: GPL-3.0-only](https://img.shields.io/badge/License-GPL--3.0--only-blue.svg)](LICENSE)
[![Zero Telemetry](https://img.shields.io/badge/Telemetry-Zero-brightgreen.svg)](#プライバシーgoogle-利用規約および商標に関する免責事項)

</div>

---

> **リリース状況（正直な注記）：** GitHub リリース `v0.1.0` は現在 **下書き（draft）** のまま非公開のため、`/releases/latest` とリリースの直接ダウンロード URL は **404** を返します。当面は [ソースからビルド](#ソースからビルド) か Windows CI アーティファクト（**Actions → CI → `gemini-dock-windows-x86_64`**）をご利用ください。1 行インストーラーはリリース公開後に動作します。[制限と既知の注意点](#制限と既知の注意点) もご覧ください。

## 動作プレビュー

<div align="center">
  <img src="docs/screenshots/demo.gif" alt="gemini-dock デモ" width="880" />
</div>

<details open>
<summary><strong>標準搭載の 5 言語プレビュー</strong></summary>

| 日本語 | English | 한국어 | 简体中文 | Español |
| :---: | :---: | :---: | :---: | :---: |
| [日本語を見る](docs/screenshots/preview-ja.png) | [English を見る](docs/screenshots/preview-en.png) | [한국어 を見る](docs/screenshots/preview-ko.png) | [简体中文 を見る](docs/screenshots/preview-zh-CN.png) | [Español を見る](docs/screenshots/preview-es.png) |

![gemini-dock 日本語ワークスペース](docs/screenshots/preview-ja.png)

</details>

<details>
<summary><strong>ライトテーマ・コンパクトサイドバー・2カラム設定・接続とサインイン画面を見る</strong></summary>

| ライトテーマ | コンパクト右サイドバー |
| :---: | :---: |
| <img src="docs/screenshots/preview-light.png" alt="ライトテーマ" width="440" /> | <img src="docs/screenshots/preview-sidebar.png" alt="コンパクト右サイドバー" width="260" /> |

| 2 カラム設定ダイアログ | 接続とサインイン設定 |
| :---: | :---: |
| <img src="docs/screenshots/preview-settings.png" alt="2カラム設定ダイアログ" width="440" /> | <img src="docs/screenshots/preview-login.png" alt="接続とサインイン設定" width="440" /> |

</details>

---

## なぜ単なる Gemini デスクトップラッパーより `gemini-dock` なのか？

一般的な Gemini デスクトップラッパーは、ローカル開発との連携が何もない Web タブを表示するためだけに約 300 MB の重い Electron バンドルを同梱したり、特定の IDE に固定されたりします。**`gemini-dock`** は約 12 MB の単一ポータブル純粋 Rust 実行ファイルで、**単一ウィンドウ Gemini Web** とローカルのスキル・ルール・複数ドライブの `@file` コード・`git diff`・シークレットガード・ダイレクトモードをひとつに統合し、**あらゆるエディタやターミナルの横**に軽快にドッキングします。

| 比較項目 | `gemini-dock` | 単なる Gemini ラッパー（Electron） | ブラウザ版 Gemini | 通常のターミナル CLI |
| :--- | :--- | :--- | :--- | :--- |
| **単一ウィンドウ Gemini Web** | **Windows 標準 Edge WebView2 内蔵**（Google ログイン維持＋1 クリック外部ウィンドウ切替）＆ **Linux 軽快な `--app` 連携モード** | 単なる Web タブラッパーのみ（ダイレクトモードなし） | 別ブラウザタブ | Gemini Web UI なし |
| **サイズと起動速度** | **約 12 MB 純粋 Rust** 単一バイナリ（Electron ゼロ・Linux の GTK/WebKitGTK 依存ゼロ） | 約 300 MB の Electron バンドル＆高いメモリ消費 | ブラウザタブの負荷あり | 軽量だがターミナル限定 |
| **ローカル スキル・ルール・`@file`** | `AGENTS.md`、`SKILL.md` フォルダ、7 種ワークフロー（`/goal`..`/fix`）、複数ドライブの `@file`＆`git diff` を **1 クリックで Gemini 入力欄へ直接挿入**（Windows・Linux は 1 ペースト連携） | なし — 毎回ファイルや指示を手動コピペ | なし — 手動コピペ＆アップロード | 視覚的な Gemini Web・スキル管理なし |
| **ダイレクトモード＆レート制限対策** | いつでも **ダイレクトモード**（`GEMINI_API_KEY`、Ollama/LM Studio、Antigravity `agy`、Gemini CLI）へ切替＋自動フォールバック | Web 枠のみに固定 | 手動モデル切替 | API キーまたは企業ログイン＆Node.js が必要 |
| **対応エディタ** | JetBrains、Neovim、VS Code、Unity、ターミナルなど自由 — 単一 IDE に縛られない | 単独ウィンドウ（エディタ連携ドックなし） | 別ブラウザへ頻繁に切替 | ターミナルのみ |
| **画像＆エラースナップ** | `Ctrl+V` スクショ貼付＆`Ctrl+Shift+E` 1 秒エラー＋`git diff` 添付 | 手動アップロードのみ | 手動アップロード＆コピペ | テキスト中心 |
| **コードカード・引き継ぎ・Gem** | シンタックス色分けカード、1 クリック Copy、**Copy Handoff**＆**Gem 指示としてコピー** | Web UI そのまま | ワークスペース文脈なし | 素のテキスト出力 |
| **安全性＆取り消し** | 送信前 **シークレットガード** マスク＋差分表示＋**ワンクリック Undo** | キー誤送信リスク・Undo なし | キー誤送信リスク・Undo なし | 手動確認 |
| **プライバシー＆Google 規約準拠** | OS 標準 WebView2 / 正規ブラウザ `--app`、100% ローカル SQLite 検索（`Ctrl+K`）、常に人が確認して送信、テレメトリ完全ゼロ | クラウド履歴のみ | クラウド履歴のみ | 設定次第 |

---

## 主な特長

- **単一ウィンドウ内蔵 Gemini Web モード（標準・API キー不要・CLI 不要・Node.js 不要）**:
  - **Windows**: OS 標準の **Edge WebView2** により `gemini.google.com` を `gemini-dock` の単一ウィンドウ内へ直接統合し、**Google サインインプロファイルを永続保持**します（約 12 MB 純粋 Rust — 300 MB の Electron バンドルではありません！）。別ウィンドウで使いたいときのための **1 クリック外部ウィンドウ** フォールバック（正規 Chrome/Edge/Brave `--app` モード）もいつでも利用できます。
  - **1 クリック直接プロンプト挿入（Windows で手動コピペ不要）**: `AGENTS.md` / `GEMINI.md` / `CLAUDE.md` ルール、`SKILL.md` フォルダ、組み合わせ可能な 7 種ワークフロー（`/goal`..`/fix`）、複数ドライブをまたぐ `@file` ローカルコード、`git diff`、そして **シークレットガード** マスクをまとめ、1 クリックで安全なプロンプトを Gemini の入力欄へ直接挿入します。あとは内容を確認して **Enter** を押すだけです！
  - **Linux**: 正規の **Chrome / Edge / Brave / Chromium** をフレームレスの `--app=https://gemini.google.com/app` 連携モードで起動して並べて整列します。**GTK / WebKitGTK の肥大化ゼロ**（`glibc >= 2.35`）で、軽量かつ高い移植性を保ちます。
  - **1 クリック Gem 指示コピー**やクリップボードからのワンクリック回答保存付き **ローカル検索可能な履歴（`Ctrl+K`）** など、すべての機能が Gemini Web とシームレスに連携します。
- **ダイレクトモード（パワーユーザー向け）＆ワンクリック 2 モード切替**: Windows・Linux 両方で入力欄からいつでも **Gemini Web** と **ダイレクトモード** を切り替え可能。**公式 `GEMINI_API_KEY`**（[Google AI Studio](https://aistudio.google.com/apikey) 無料枠・端末／Node.js 不要）、完全オフラインの **ローカル AI**（Ollama、LM Studio、llama.cpp）、**[Antigravity CLI（`agy`）](https://antigravity.google)**、さらに **公式 Gemini CLI**（Vertex AI／エンタープライズ向け・Google は個人向け Gemini Code Assist の Google OAuth を終了）と自動フォールバックに対応します。
- **2 カラム設定・フォルダ別セッション整理＆落ち着いたライト／ダークテーマ**: 整理された **2 カラム設定ダイアログ** で言語、ライト／ダークテーマ、グローバルショートカット（変更・オン／オフ切替）、複数ドライブの許可フォルダ、Gemini Web ログインプロファイルフォルダの参照、モード切替や接続テストを一括管理。**フォルダ別に整理されたサイドバーセッション**、シンタックス色分けコードカード、ワンクリック **Copy** を備えています。
- **タブ式 スキル／ルール／ワークフロー、Gem 指示コピー＆ネイティブフォルダ選択**: 専用 **スキル／ルール／ワークフロー** パネルでインライン作成（**キャンセル**対応）、専用ユーザー項目の安全 **削除**、**すべて解除**、ワンクリック **Gem 指示としてコピー**、ワンクリック **フォルダを開く** ができ、ワークスペースの `AGENTS.md` / `GEMINI.md` / `CLAUDE.md` 自動検出と OS 標準フォルダ選択も備えています。
- **組み合わせ可能な 7 種のスラッシュワークフロー＆コマンド**: Gemini Web・ダイレクトモードの両方で `/` チップを重ねて実行できます — `/goal`（ゴール完遂モード）、`/swarm`（並列サブタスク分割または多角的な専門家分析）、`/boost`（深層思考モード）、`/plan`（段階的な設計計画）、`/grill-me`（対話型デザインインタビュー）、`/review`（自動差分レビュー）、`/fix`（エラー＋差分診断）に加え、`/compact`、`/find`、`/undo`、`/model`、`/lang`、`/clear` も搭載。
- **オプトイン型エージェント自動編集（Auto-Edit）＆シークレットガード**: 既定は安全な **読み取り／提案** モード。ダイレクトモードで **Auto-Edit** をオンにすると、自動 Git チェックポイント＋差分プレビュー＋**ワンクリック Undo** 付きで公式 Gemini CLI にローカルファイルを直接編集させられます。送信前シークレットガードは両モードで本文や添付テキストファイル内の API キーを検出し、Gemini に届く前に 1 クリックでマスクできます。
- **スマートな `@` 文脈、`Ctrl+V` スクショ＆タブ式 `Ctrl+K` ローカル検索**: `@` で複数ドライブのファイル・スキル・`@clipboard`・`@git_diff`・`@recent_errors` を添付、`Ctrl+V` でスクリーンショット貼り付け、`Ctrl+Shift+E` で 1 秒エラースナップ。タブ式 `Ctrl+K`（**`チャット`**／**`ファイル名`**／**`ファイル内容`**）でローカル横断検索できます。
- **作業・ゲームを妨げない設計＋5 言語対応**: バックグラウンド実行がフォーカスを奪わず、フルスクリーンゲームや動画再生時は「常に最前面」が自動で譲ります。**日本語・English・한국어・简体中文・Español** に標準対応しています。

---

## Antigravity・Claude Code との連携

**Antigravity** や **Claude Code** をすでにお使いなら、二重設定なしでそのまま組み合わせて活用できます：

1. **プロジェクトルール（`AGENTS.md` / `GEMINI.md` / `CLAUDE.md`）・スキル＆専用フォルダ**: プロジェクト指示ファイル（`AGENTS.md`、`GEMINI.md`、`CLAUDE.md`）、既存の Gemini / Antigravity / Claude Code スキル（`SKILL.md`）、およびワンクリックで **フォルダを開く** ことができる `gemini-dock` 専用スキル／ルールフォルダを自動検出し、`@` や `/` 補完にソースバッジ付きで表示します。
2. **ワンクリック構造化ハンドオフ（`Copy Handoff`）**: すべての回答と差分に **Copy Handoff** ボタンを用意。**Antigravity、Claude Code、Cursor、GitHub PR** にそのまま貼り付けられる整理済み Markdown コンテキストを 1 クリックでコピーできます。
3. **ヘッドレス CLI＆ドロップイン連携スキル**: Antigravity や Claude Code から `gemini-dock` を直接呼び出し、シークレットガード＋自動フォールバック付きのセカンドオピニオンやローカル履歴検索を行えます：
   ```bash
   gemini-dock ask "この Rust のエラー処理にエッジケースがないか確認して"
   gemini-dock search "rate limit fallback"
   ```
   規約準拠のドロップインスキルをエージェントのスキルフォルダにコピーしてご利用ください：
   - **Antigravity 用**: [`integrations/antigravity-skill/SKILL.md`](integrations/antigravity-skill/SKILL.md)
   - **Claude Code 用**: [`integrations/claude-skill/SKILL.md`](integrations/claude-skill/SKILL.md)

---

## クイックスタート（3 ステップ）

1. **インストール（SHA256 自動検証 1 行コマンドまたはポータブル版）**:
   - **Windows x86_64（PowerShell・管理者権限不要 — スタートメニュー＆デスクトップショートカットを自動作成）**:
     ```powershell
     irm https://raw.githubusercontent.com/nohalf-lab/gemini-dock/main/scripts/install.ps1 | iex
     ```
     *（Windows 11 および最新の Windows 10 に標準搭載されている Microsoft Edge WebView2 ランタイムを使用し、未導入環境では正規 Chrome/Edge/Brave `--app` モードへ自動フォールバックします。任意：デスクトップショートカットを省くには事前に `$env:GEMINI_DOCK_NO_DESKTOP_SHORTCUT = "1"` を設定してください。古い Windows 10 PowerShell 5.1 で TLS 1.2 が無効な場合は先頭に `[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12;` を付けて実行してください。インストーラーは `SHA256SUMS.txt` を検証し、欠落や不一致時は安全に停止します。）*
     > **Windows SmartScreen に関するご案内**: リリース版実行ファイルは GitHub Actions 上で直接ビルドされた未署名のオープンソースバイナリのため、初回起動時に SmartScreen の警告が表示されることがあります。`SHA256SUMS.txt` でハッシュを検証したうえで **詳細情報 → 実行** をクリックしてください。
   - **Linux x86_64（`glibc >= 2.35`、Ubuntu 22.04+ / Debian 12+ — GTK/WebKitGTK 依存ゼロ、`.desktop` ランチャーを自動作成）**:
     ```bash
     curl -fsSL https://raw.githubusercontent.com/nohalf-lab/gemini-dock/main/scripts/install.sh | sh
     # または標準搭載の wget を使用（Ubuntu / Debian 標準）:
     wget -qO- https://raw.githubusercontent.com/nohalf-lab/gemini-dock/main/scripts/install.sh | sh
     ```
     *（`~/.local/bin` が `$PATH` に含まれていることを確認するか、`~/.local/bin/gemini-dock` で直接起動してください。ビルド済みバイナリは Windows x86_64 および Linux x86_64（`glibc >= 2.35`）に対応しています。macOS やその他アーキテクチャは [ソースからビルド](#ソースからビルド) をご覧ください。）*
   - **またはポータブル版ダウンロード**: [最新リリース](https://github.com/nohalf-lab/gemini-dock/releases/latest)から **`gemini-dock-windows-x86_64.exe`** または **`gemini-dock-linux-x86_64`**（`SHA256SUMS.txt` 付き）を入手します。*（`v0.1.0` がまだ下書きの間は 404 になります — 上記のリリース状況の注記を参照。）*
2. **起動＆モード選択**: スタートメニュー／デスクトップ（または端末から `gemini-dock`）で起動します：
   - **モード 1 — Gemini Web（標準・API キー不要・CLI 不要・Node.js 不要）**:
     - **Windows（単一ウィンドウ内蔵）**: **Gemini Web をすぐ開始** をクリックすると、`gemini-dock` の単一ウィンドウ内でそのまま `gemini.google.com` にサインインでき、ログイン状態が保持されます。**スキル（`SKILL.md`）**、**ルール（`AGENTS.md`）**、**7 種の組み合わせワークフロー（`/goal`..`/fix`）**、**複数ドライブの `@file` ローカルコード**、**`git diff`** を添付して送ると **シークレットガード** が検査したうえで **Gemini の入力欄へ 1 クリックで直接挿入**（コピペ不要 — 確認して **Enter** を押すだけ！）。別ウィンドウで使いたいときはツールバーの **外部ウィンドウ** ボタンで正規 Chrome/Edge/Brave `--app` モードを 1 クリックで開けます。**内蔵 WebView2 で Google がサインインをブロックする場合は、そのボタンで通常のブラウザログイン（アカウント停止リスク 0%）を使うか Direct モードに切り替えてください。**
     - **Linux（正規ブラウザ `--app` 連携モード）**: **Gemini Web を開いて開始** をクリックすると、正規の **Chrome / Edge / Brave** がフレームレスの `--app=https://gemini.google.com/app` モードで起動して左右に並び（GTK/WebKitGTK 依存ゼロ）、安全に整形したプロンプトをクリップボードに用意してフォーカスを移すので `Ctrl+V` で確認して送信できます。
     - 両 OS で **1 クリック Gem 指示コピー** や、回答を **検索可能なローカル履歴（`Ctrl+K`）** に保存する機能も使えます。
   - **モード 2 — ダイレクトモード（パワーユーザー向け）**:
     Windows・Linux 両方で入力欄から **ダイレクト** に切り替える（または **設定 → 接続とサインイン** を開く）と、`gemini-dock` 内で直接ストリーミング応答を受け取れます：
     - **公式 `GEMINI_API_KEY`（Google AI Studio — 無料枠・端末／Node.js 不要）**: [Google AI Studio](https://aistudio.google.com/apikey) で無料 API キーを取得して貼り付け、**接続して保存** を押します。
     - **ローカル AI（Ollama / LM Studio / llama.cpp — 完全オフライン・Node.js 不要）**: ローカルサーバー URL（例：Ollama `http://127.0.0.1:11434/v1`、LM Studio `http://127.0.0.1:1234/v1`）を入力して **接続テスト** を押します。
     - **Antigravity CLI（`agy`）**: [Antigravity](https://antigravity.google)（`agy`）を導入すると、`gemini-dock` がチャットおよびレート制限フォールバック用に自動検出します。
     - **公式 Gemini CLI（`@google/gemini-cli` — Vertex AI／エンタープライズ）**: Vertex AI・エンタープライズアカウントまたはご自身の `GEMINI_API_KEY` で利用可能です（Node.js / `npm` が必要）。*注：Google は個人向け Gemini Code Assist の Google OAuth サインインを終了しました。個人ユーザーは上記の **Gemini Web モード**、**公式 `GEMINI_API_KEY`**、**Antigravity（`agy`）**、または **ローカル AI** をご利用ください。*
3. **いつでも呼び出し**: **`Alt + Shift + Space`** を押すだけで、作業中の画面の横にいつでも表示／非表示を切り替えられます *（設定で変更およびオン／オフ可能）*。
   > *Linux Wayland についての注記*: グローバルショートカットはコンポジタの対応状況に依存します。Wayland 環境で制限される場合は、デスクトップ環境のショートカットから `gemini-dock` を起動・フォーカスするよう割り当ててください。

### ソースからビルド

安定版の [Rust ツールチェーン](https://rustup.rs/)が必要です：

```bash
git clone https://github.com/nohalf-lab/gemini-dock.git
cd gemini-dock
cargo build --release --bin gemini-dock
```

Linux では事前に Wayland/X11 開発パッケージをインストールしてください（正確な `apt` パッケージ一覧は [`.github/workflows/ci.yml`](.github/workflows/ci.yml) を参照 — GTK や WebKitGTK パッケージは不要です）。

### アンインストール

> **データ保護に関するご注意（Windows）**: `%LOCALAPPDATA%\gemini-dock` には `gemini-dock.exe` に加えて保存済みのチャット履歴（`sessions.db`）、設定（`settings.conf`）、および内蔵 Gemini Web の永続ログインプロファイルが含まれます。データを残す場合は実行ファイルとショートカットのみ削除し、すべて消去する場合のみフォルダ全体を削除してください。

- **Windows（PowerShell）** *（先に `gemini-dock` を終了してください）*:
  ```powershell
  # 1. 実行ファイルとショートカットのみ削除（会話履歴・設定・ログインプロファイルを保持）:
  $dir = Join-Path $env:LOCALAPPDATA "gemini-dock"
  Remove-Item (Join-Path $dir "gemini-dock.exe") -Force -ErrorAction SilentlyContinue
  Remove-Item (Join-Path ([Environment]::GetFolderPath("Programs")) "gemini-dock.lnk") -Force -ErrorAction SilentlyContinue
  Remove-Item (Join-Path ([Environment]::GetFolderPath("Desktop")) "gemini-dock.lnk") -Force -ErrorAction SilentlyContinue

  # 任意 — 完全削除（%LOCALAPPDATA%\gemini-dock 内の会話履歴・設定・ログインプロファイルもすべて削除）:
  # Remove-Item $dir -Recurse -Force -ErrorAction SilentlyContinue

  # 他の %VAR% エントリを壊さずにユーザー PATH から安全に削除:
  $k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("Environment", $true)
  $raw = $k.GetValue("Path", "", [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
  $kept = $raw -split ';' | Where-Object { $_ -and [Environment]::ExpandEnvironmentVariables($_.Trim()).TrimEnd('\').ToLowerInvariant() -ne $dir.TrimEnd('\').ToLowerInvariant() }
  $k.SetValue("Path", ($kept -join ';'), [Microsoft.Win32.RegistryValueKind]::ExpandString)
  $k.Dispose()
  ```
- **Linux**:
  ```bash
  # バイナリとデスクトップランチャーのみ削除（会話履歴と設定を保持）:
  rm -f ~/.local/bin/gemini-dock ~/.local/share/applications/gemini-dock.desktop ~/.local/share/icons/hicolor/256x256/apps/gemini-dock.png

  # 完全削除（会話履歴と設定も削除）:
  rm -rf ~/.local/bin/gemini-dock ~/.local/share/applications/gemini-dock.desktop ~/.local/share/icons/hicolor/256x256/apps/gemini-dock.png ~/.config/gemini-dock ~/.local/share/gemini-dock
  ```

---

## 便利なショートカット

| ショートカット | 動作 |
| :--- | :--- |
| **`Alt + Shift + Space`** | どこからでも `gemini-dock` を表示／非表示 *（設定で変更・オン／オフ可能・Linux Wayland ではコンポジタ依存）* |
| **`@`** | 複数ドライブのプロジェクトファイル、スキル、`@clipboard`、`@git_diff`、`@recent_errors` を添付 |
| **`/`** | 組み合わせ可能なワークフロー（`/goal`、`/swarm`、`/boost`、`/plan`、`/grill-me`、`/review`、`/fix`）、コマンド（`/compact`、`/find`、`/undo`、`/model`、`/lang`、`/clear`）＆スキル実行 |
| **`Ctrl + K`** | **`チャット`**・**`ファイル名`**・**`ファイル内容`** タブでローカル横断検索 |
| **`Ctrl + V`** | クリップボードのスクリーンショットを直接貼り付け |
| **`Ctrl + Shift + E`** | 1 秒エラースナップ（クリップボードのエラー＋現在の `git diff` を添付） |
| **`Esc`** | 実行中のタスクを即座に停止、または開いているパネルを閉じる |

---

## 制限と既知の注意点

- **Windows 内蔵 WebView2 での Google サインイン**は標準の Microsoft Edge WebView2 ランタイムを使います。Google は埋め込み WebView でのサインインを拒否することがあり、`gemini-dock` はアカウント保護のため User-Agent の偽装・自動化フラグの無効化・非公式エンドポイントのフックを意図的に**行いません**。サインインがブロックされたら **公式ブラウザの分割ウィンドウを開く**（正規 Chrome/Edge/Brave `--app` モード — 普段のブラウザと同じログイン）か **Direct モード** に切り替えてください。
- **内蔵 Gemini Web は Windows 専用**です。Linux・macOS はインストール済みの Chromium ブラウザを `--app` モードで並べて使います。Gemini 入力欄への 1 クリック挿入も Windows 専用で、それ以外の OS ではプロンプトをクリップボードにコピーして `Ctrl+V` で貼り付けます。
- **Direct モードはまだ自律的なツール実行ループを回しません。** 回答のストリーミングに加え `@file`・ルール・スキル・ワークフロー・`git diff`・エラースナップを文脈として添付します。モデルが自らファイル編集やシェル実行を行うループはまだ配線されておらず、Gemini CLI の自動編集は公式 CLI が行う任意機能です。
- **OpenAI 互換バックエンドとフォールバック。** キー不要のローカルサーバーはそのまま動作します（Ollama `http://127.0.0.1:11434/v1`、LM Studio `http://127.0.0.1:1234/v1`、llama.cpp、`http://127.0.0.1:8090/v1` など）。API キーが必要な外部の OpenAI 互換エンドポイントは `settings.conf`・`GEMINI_DOCK_LOCAL_API_KEY`・`OPENAI_API_KEY` の順に、公式 Gemini API は `GEMINI_API_KEY` / `GOOGLE_API_KEY` を参照します。環境変数のキーは `settings.conf` へ書き戻しません。401/403 はキー確認のヒント付き認証エラー（キー値は伏字）として表示し、**別のプロバイダへ黙って切り替えません**。429 やタイムアウトはフォールバック連鎖（Gemini Pro → Flash → Antigravity → ローカル）を実行し `[fallback]` バナーを表示します。これらの経路はプロセス内モック OpenAI 互換 HTTP サーバー（ループバック限定）で自動テストしています。
- **検証範囲。** CI は `ubuntu-latest` で `cargo fmt --check`・`cargo clippy -D warnings`・全テストを実行し、`windows-latest` で Windows リリースバイナリをビルドします。Windows 専用の動作（DWM クローム、WebView2 サインイン、グローバルホットキー、`--app` ウィンドウ整列）はコンパイル確認のみで、CI が画面で対話的に検証しているわけではありません。リリースバイナリは未署名なので `SHA256SUMS.txt` で検証してください。
- **性能ベンチマーク表やテレメトリーはありません。** `gemini-dock` は何も収集せず、会話・設定・WebView2 プロファイルはすべてローカルに残ります。

---

## プライバシー、Google 利用規約および商標に関する免責事項

- **非公式プロジェクトおよび商標表記**: **本プロジェクトは非公式のオープンソースプロジェクトであり、Google LLC との提携、推奨、またはスポンサー関係はありません。Gemini は Google LLC の商標です。**（Unofficial open-source project; not affiliated with, endorsed by, or sponsored by Google LLC. Gemini is a trademark of Google LLC.）その他の製品名・ブランド名は各権利所有者に帰属し、相互運用性の説明目的のみで記載しています。
- **100% ローカル＆テレメトリゼロ**: `gemini-dock` は利用状況の追跡や外部送信を一切行わず、すべての会話履歴・検索インデックス・永続ログインプロファイルをローカル端末内に保存します。
- **100% Google 利用規約準拠の OS 標準 WebView2 / 正規ブラウザ `--app`＆公式 API・CLI のみ使用**: **Gemini Web モード**では、OS 標準の **Edge WebView2**（Windows、隔離されたローカルプロファイル）またはユーザー自身の正規インストール済みブラウザの `--app` モード（Linux および Windows 外部ウィンドウフォールバック）のみを使って `https://gemini.google.com/app` を表示します。Windows の 1 クリック入力挿入は、ユーザーが選びシークレットガードで確認済みのテキストを表示中の Gemini 入力欄へ流し込む補助機能（クリップボード控え付き）であり、**常にユーザー自身が内容を確認して送信（Enter）します** — Cookie・OAuth・セッショントークンの抽出は**一切なし**、非公開 API のリバースエンジニアリングは**一切なし**、自動ボット送信は**一切なし**、リモートデバッグフラグもテレメトリも**一切なし**。**ダイレクトモード**でも Google 公式 Gemini API、ユーザー指定のローカル AI エンドポイント、またはユーザー導入済みの公式 [`@google/gemini-cli`](https://github.com/google-gemini/gemini-cli)（Vertex AI／エンタープライズ）／[Antigravity](https://antigravity.google)（`agy`）CLI のみを使用し、IDE フッキングはありません。入力した `GEMINI_API_KEY`（またはローカル AI キー）はユーザー専用のローカル `settings.conf`（Unix は `0600`）にのみ保存されます。
  > *注記: 2026年12月8日時点の Google 利用規約に準拠するよう設計されています。第三者の規約は予告なく変更される可能性があるため、恒久的な準拠は保証できず、最新規約の確認はユーザーご自身の責任となります。*

---

## ライセンス

**GNU General Public License v3.0 (GPL-3.0-only)** で公開されています。詳細は [LICENSE](LICENSE) およびサードパーティ表記（[NOTICE](NOTICE)）をご覧ください。

<div align="center">

### ⭐ 軽快で洗練されたネイティブ AI サイドバーを気に入ったら、ぜひ Star をお願いします！

</div>
