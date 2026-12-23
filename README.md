<div align="center">

<img src="docs/assets/logo.png" alt="gemini-dock logo" width="84" />

# gemini-dock

**The editor-agnostic native AI sidebar in pure Rust (~12 MB, zero Electron) — single-window embedded Gemini Web with persistent login & 1-click Skills/Rules/`@file` injection on Windows, clean `--app` paired mode on Linux, plus Direct API / Local AI / CLI anytime.**

**[English](README.md) · [한국어](README.ko.md) · [日本語](README.ja.md) · [简体中文](README.zh-CN.md) · [Español](README.es.md)**

[![CI](https://github.com/nohalf-lab/gemini-dock/actions/workflows/ci.yml/badge.svg)](https://github.com/nohalf-lab/gemini-dock/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/nohalf-lab/gemini-dock?display_name=tag)](https://github.com/nohalf-lab/gemini-dock/releases/latest)
[![Pure Rust](https://img.shields.io/badge/Built%20with-Pure%20Rust-orange.svg)](#build-from-source)
[![License: GPL-3.0-only](https://img.shields.io/badge/License-GPL--3.0--only-blue.svg)](LICENSE)
[![Zero Telemetry](https://img.shields.io/badge/Telemetry-Zero-brightgreen.svg)](#privacy-google-terms--trademark-disclaimer)

</div>

---

> **Release status (honest note):** the GitHub Release `v0.1.0` is currently kept as a **draft** (not published), so `/releases/latest` and direct release-download URLs return **404** for now. Use [Build from Source](#build-from-source) or the Windows CI artifact (**Actions → CI → `gemini-dock-windows-x86_64`**) in the meantime; the one-line installers start working once the release is published. See [Limits & Known Limitations](#limits--known-limitations).

## See It in Action

<div align="center">
  <img src="docs/screenshots/demo.gif" alt="gemini-dock demo" width="880" />
</div>

<details open>
<summary><strong>Preview in all 5 built-in languages</strong></summary>

| English | 한국어 | 日本語 | 简体中文 | Español |
| :---: | :---: | :---: | :---: | :---: |
| [View English](docs/screenshots/preview-en.png) | [View 한국어](docs/screenshots/preview-ko.png) | [View 日本語](docs/screenshots/preview-ja.png) | [View 简体中文](docs/screenshots/preview-zh-CN.png) | [View Español](docs/screenshots/preview-es.png) |

![gemini-dock English workspace](docs/screenshots/preview-en.png)

</details>

<details>
<summary><strong>Explore Light Theme, Compact Sidebar, 2-Column Settings & Account Setup</strong></summary>

| Light Theme | Compact Right Sidebar |
| :---: | :---: |
| <img src="docs/screenshots/preview-light.png" alt="Light theme workspace" width="440" /> | <img src="docs/screenshots/preview-sidebar.png" alt="Compact docked sidebar" width="260" /> |

| 2-Column Settings Dialog | Account & Backends Setup |
| :---: | :---: |
| <img src="docs/screenshots/preview-settings.png" alt="2-Column Settings Dialog" width="440" /> | <img src="docs/screenshots/preview-login.png" alt="Account and Backends Setup" width="440" /> |

</details>

---

## Why `gemini-dock` Beats Bare Gemini Desktop Wrappers

Most Gemini desktop wrappers ship a bloated ~300 MB Electron bundle just to display a plain web tab with zero local project integration, or lock you into a single IDE. **`gemini-dock`** is a ~12 MB portable native Rust executable that brings **single-window Gemini Web** together with your local skills, rules, multi-drive `@file` context, `git diff`, Secret Guard, and Direct Mode — docked cleanly beside **any** editor or terminal.

| Capability | `gemini-dock` | Bare Gemini Wrappers (Electron) | Browser Gemini | Plain Terminal CLI |
| :--- | :--- | :--- | :--- | :--- |
| **Single-Window Gemini Web** | **Built-in Edge WebView2 on Windows** (persistent Google login + 1-click external fallback) & **clean `--app` paired mode on Linux** | Plain web tab wrapper only; no Direct Mode fallback | Separate browser tab | No Gemini Web UI |
| **Footprint & Startup** | **~12 MB pure Rust** single portable binary (zero Electron; zero GTK/WebKitGTK bloat on Linux) | ~300 MB Electron bundle & heavy RAM usage | Heavy browser tab overhead | Lightweight, terminal-only |
| **Local Skills, Rules & `@file`** | **1-click direct injection** of `AGENTS.md`, `SKILL.md` folders, 7 workflows (`/goal`..`/fix`), multi-drive `@file` & `git diff` straight into Gemini's input box (Windows; 1-paste paired flow on Linux) | None — manual copy-paste for every file and instruction | None — manual copy-paste & uploads | No visual Gemini Web or skill workbench |
| **Direct Mode & Rate-Limit Resilience** | Switch anytime to **Direct Mode** (`GEMINI_API_KEY`, Ollama/LM Studio, Antigravity `agy`, Gemini CLI) with auto-fallback | Web tier only | Manual model switch | Requires API key or enterprise login & Node.js |
| **Works With Any Editor** | Docks beside JetBrains, Neovim, VS Code, Unity, terminals — never locked to one IDE | Standalone window; no docked editor flow | Separate window (constant tab-switching) | Terminal window only |
| **Screenshots & Error Snap** | `Ctrl+V` image paste & `Ctrl+Shift+E` 1-sec error + `git diff` snap | Manual upload only | Manual upload & copy-paste | Text-only workflow |
| **Code Cards, Handoff & Gems** | Syntax-tinted code cards, 1-click Copy, **Copy Handoff** & **Copy as Gem Instructions** | Raw web UI only | Manual copy without workspace context | Plain terminal text |
| **Safety & Undo** | Pre-send **Secret Guard** masking + Visual Diff + **1-click Undo** | Easy to leak keys; no local diff undo | Easy to leak keys; no local diff undo | Manual checks |
| **Privacy & Google TOS Safety** | Standard OS WebView2 / browser `--app`, 100% local SQLite search (`Ctrl+K`), human always hits Send, zero telemetry | Cloud history only | Cloud history only | Depends on setup |

---

## Highlights

- **Single-Window Embedded Gemini Web (Default · Zero API Key · Zero CLI · Zero Node.js)**:
  - **Windows**: Embeds `gemini.google.com` directly inside `gemini-dock`'s single window using built-in OS **Edge WebView2** with a **persistent Google Sign-In profile** (~12 MB pure Rust — NOT a 300 MB Electron bundle!). A **1-click External Window** fallback (genuine Chrome/Edge/Brave `--app` mode) is always available whenever you want a separate browser window.
  - **1-Click Direct Prompt Injection (No Copy-Paste Needed on Windows)**: Combine `AGENTS.md` / `GEMINI.md` / `CLAUDE.md` rules, `SKILL.md` folders, 7 combinable workflows (`/goal`..`/fix`), `@file` local code across drives, `git diff`, and **Secret Guard** masking — one click injects your sanitized prompt straight into Gemini's input box so you simply review and press **Enter**!
  - **Linux**: Launches your genuine **Chrome, Edge, Brave, or Chromium** browser in clean frameless `--app=https://gemini.google.com/app` paired mode with **zero GTK / WebKitGTK bloat** (`glibc >= 2.35`), keeping the binary tiny and portable across distributions.
  - Every `gemini-dock` power feature works seamlessly with Gemini Web, including **1-click Copy as Gem Instructions** and **Searchable Local History (`Ctrl+K`)** with 1-click reply archiving from clipboard.
- **Direct Mode (Power Users) & Instant 2-Mode Switch**: Flip between **Gemini Web** and **Direct Mode** anytime on both Windows and Linux for direct streaming via **Official `GEMINI_API_KEY`** (free tier from [Google AI Studio](https://aistudio.google.com/apikey), zero terminal, zero Node.js), **Local AI** (Ollama, LM Studio, llama.cpp — 100% offline), **[Antigravity CLI (`agy`)](https://antigravity.google)**, or **Official Gemini CLI** (Vertex AI / enterprise accounts; Google ended individual Google OAuth for Gemini Code Assist), complete with automatic rate-limit fallback.
- **2-Column Settings, Folder-Grouped Sessions & Calm Dark/Light Themes**: Switch between crisp Light and matte Dark themes, organize conversations in **folder-grouped sidebar sessions**, customize or toggle global hotkeys, manage multi-drive Allowed Folders, open your persistent Gemini Web profile folder, and switch modes or test backends from one clean **2-column Settings dialog**, with readable syntax-tinted code cards and instant **Copy** buttons.
- **Tabbed Skills / Rules / Workflows, Gem Instructions & Native Folder Picker**: Open your dedicated **Skills / Rules / Workflows** panel to create skills or rules inline (with **Cancel**, safe **Delete** for dedicated user items, and **Deselect All**), export active rules and skills in 1 click via **Copy as Gem Instructions**, open the folder in 1 click, auto-discover workspace `AGENTS.md` / `GEMINI.md` / `CLAUDE.md`, and pick active workspaces or multi-drive Allowed Folders using your OS native folder picker.
- **7 Combinable Slash Workflows & Utility Commands**: Type `/` to stack session-driven workflow chips in both Gemini Web and Direct Mode — `/goal` (end-to-end goal execution), `/swarm` (splits complex tasks into parallel subtasks or structured multi-perspective analysis), `/boost` (deep-thinking mode), `/plan` (step-by-step planning), `/grill-me` (interactive design interview), `/review` (instant diff review), and `/fix` (error + diff diagnosis) — alongside utility commands like `/compact`, `/find`, `/undo`, `/model`, `/lang`, and `/clear`.
- **Opt-In Agent Auto-Edit + Secret Guard**: Runs in safe **Read / Suggest** mode by default, or toggle **Auto-Edit** in Direct Mode to let official Gemini CLI edit local files directly — backed by an automatic Git checkpoint, visual Diff preview, and **1-click Undo**. Pre-send Secret Guard scans prompt text and attached text files in both modes to catch and mask accidentally pasted API keys or tokens in one click before anything ever reaches Gemini.
- **Smart `@` Context, `Ctrl+V` Screenshots & Tabbed `Ctrl+K` Search**: Type `@` to attach workspace files across drives, skills, `@clipboard`, `@git_diff`, or `@recent_errors`; paste screenshots with `Ctrl+V`; press `Ctrl+Shift+E` for a 1-second error + diff snap; search locally in milliseconds with tabbed `Ctrl+K` (**`Chats`** / **`File names`** / **`File contents`**).
- **Focus & Fullscreen Friendly + 5 Languages**: Background tasks never steal window focus, "Always on top" steps aside automatically for fullscreen games or videos, and the interface adapts to **English, 한국어, 日本語, 简体中文, and Español**.

---

## Works Alongside Antigravity & Claude Code

Already using **Antigravity** or **Claude Code**? `gemini-dock` fits right into your existing setup with zero duplication:

1. **Zero-Config Rules (`AGENTS.md` / `GEMINI.md` / `CLAUDE.md`), Skills & Dedicated Folders**: Automatically detects your project instruction files (`AGENTS.md`, `GEMINI.md`, `CLAUDE.md`), existing Gemini/Antigravity/Claude Code skills (`SKILL.md`), and your dedicated `gemini-dock` Skills & Rules folders (with 1-click **Open Folder**), surfacing them right inside `@` and `/` autocomplete with clear source badges.
2. **1-Click Structured Handoff (`Copy Handoff`)**: Every reply and diff includes a **Copy Handoff** button that copies a clean, self-contained Markdown context block ready to paste into **Antigravity, Claude Code, Cursor, or a GitHub PR**.
3. **Headless Companion CLI & Drop-In Agent Skills**: Let Antigravity or Claude Code call `gemini-dock` directly from the terminal for quick second opinions (with Secret Guard + automatic rate-limit fallback) or local history lookup:
   ```bash
   gemini-dock ask "Review this Rust error path for edge cases"
   gemini-dock search "rate limit fallback"
   ```
   Copy our ready-to-use, TOS-safe companion skills straight into your agent's skill directory:
   - **Antigravity**: [`integrations/antigravity-skill/SKILL.md`](integrations/antigravity-skill/SKILL.md)
   - **Claude Code**: [`integrations/claude-skill/SKILL.md`](integrations/claude-skill/SKILL.md)

---

## Quick Start (3 Steps)

1. **Install (1-Line, SHA256-Verified or Portable)**:
   - **Windows x86_64 (PowerShell, no admin required — creates Start Menu & Desktop shortcuts)**:
     ```powershell
     irm https://raw.githubusercontent.com/nohalf-lab/gemini-dock/main/scripts/install.ps1 | iex
     ```
     *(Uses the Microsoft Edge WebView2 runtime preinstalled on Windows 11 and modern Windows 10, with automatic fallback to genuine Chrome/Edge/Brave `--app` mode if WebView2 is absent. Optional: set `$env:GEMINI_DOCK_NO_DESKTOP_SHORTCUT = "1"` beforehand to skip the Desktop shortcut. On older Windows 10 PowerShell 5.1 where TLS 1.2 isn't enabled by default, prefix with `[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12;`. The installer verifies `SHA256SUMS.txt` and fails closed if checksum metadata is missing or mismatched.)*
     > **Windows SmartScreen Note**: Release executables are unsigned open-source binaries built directly in GitHub Actions, so Windows SmartScreen may prompt on first run. Verify the file hash against `SHA256SUMS.txt`, then click **More info → Run anyway**.
   - **Linux x86_64 (`glibc >= 2.35`, Ubuntu 22.04+ / Debian 12+ — zero GTK/WebKitGTK bloat, creates `.desktop` launcher entry)**:
     ```bash
     curl -fsSL https://raw.githubusercontent.com/nohalf-lab/gemini-dock/main/scripts/install.sh | sh
     # Or with wget (preinstalled on stock Ubuntu/Debian):
     wget -qO- https://raw.githubusercontent.com/nohalf-lab/gemini-dock/main/scripts/install.sh | sh
     ```
     *(Make sure `~/.local/bin` is in your `$PATH`, or run `~/.local/bin/gemini-dock` directly. Prebuilt binaries cover Windows x86_64 and Linux x86_64 with `glibc >= 2.35`; on macOS or other architectures, see [Build from Source](#build-from-source).)*
   - **Or Portable Download**: Grab **`gemini-dock-windows-x86_64.exe`** or **`gemini-dock-linux-x86_64`** (with `SHA256SUMS.txt`) from the [Latest Release](https://github.com/nohalf-lab/gemini-dock/releases/latest) *(currently 404 while `v0.1.0` is an unpublished draft — see the release status note above)*.
2. **Launch & Choose Your Mode**: Open `gemini-dock` from Start Menu / Desktop (or run `gemini-dock`):
   - **Mode 1 — Gemini Web (Default · Zero API Key · Zero CLI · Zero Node.js)**:
     - **Windows (Single-Window Embedded)**: Click **Start Gemini Web** to sign in to `gemini.google.com` directly inside `gemini-dock`'s single window with a persistent Google login profile. Attach **Skills (`SKILL.md`)**, **Rules (`AGENTS.md`)**, **7 combinable Workflows (`/goal`..`/fix`)**, **multi-drive `@file` local code**, and `git diff` — **Secret Guard** checks and masks sensitive tokens, and 1 click **injects your prompt straight into Gemini's input box** (no copy-paste needed; just review and hit **Enter**!). A **1-click External Window** button is right in the toolbar whenever you prefer a separate Chrome/Edge/Brave `--app` window. **If Google blocks sign-in inside the embedded WebView2, use that button** (normal browser login, zero account-ban risk) or switch to Direct Mode.
     - **Linux (Genuine Browser `--app` Paired Mode)**: Click **Open Gemini Web & Start** to launch your genuine **Chrome, Edge, or Brave** browser in clean frameless `--app=https://gemini.google.com/app` mode paired side-by-side with `gemini-dock` (zero GTK/WebKitGTK bloat) — sending safely prepares your prompt on the clipboard and focuses Gemini Web so you press `Ctrl+V` and review before sending.
     - On both OSes, use **1-click Copy as Gem Instructions** for Gemini Gems and archive replies into **Searchable Local History (`Ctrl+K`)** in one click.
   - **Mode 2 — Direct Mode (Power Users)**:
     Switch to **Direct** in the composer (or open **Settings → Account & Backends**) anytime on Windows or Linux for direct streaming inside `gemini-dock`:
     - **Official `GEMINI_API_KEY` (Google AI Studio — Free Tier, Zero Terminal, Zero Node.js)**: Grab a free API key from [Google AI Studio](https://aistudio.google.com/apikey), paste it in, and click **Connect & Save**.
     - **Local AI (Ollama / LM Studio / llama.cpp — 100% Offline, Zero Node.js)**: Enter your local server URL (e.g. `http://127.0.0.1:11434/v1` for Ollama or `http://127.0.0.1:1234/v1` for LM Studio) and click **Test Connection**.
     - **Antigravity CLI (`agy`)**: Install [Antigravity](https://antigravity.google) (`agy`) — `gemini-dock` detects it automatically for chat and rate-limit fallback.
     - **Official Gemini CLI (`@google/gemini-cli` — Vertex AI / Enterprise)**: Supported for Vertex AI / enterprise accounts or with your own `GEMINI_API_KEY` (requires Node.js / `npm`). *Note: Google ended individual Google OAuth ("Sign in with Google") for Gemini Code Assist — individual users can use **Gemini Web Mode**, **Official `GEMINI_API_KEY`**, **Antigravity (`agy`)**, or **Local AI** above.*
3. **Summon Anywhere**: Press **`Alt + Shift + Space`** anytime to show or hide `gemini-dock` beside your active window *(configurable or toggleable on/off in Settings)*.
   > *Linux Wayland note*: Global shortcuts depend on compositor support; if your Wayland compositor restricts global hotkeys, bind a desktop shortcut to launch or focus `gemini-dock`.

### Build from Source

Requires the [Rust toolchain](https://rustup.rs/) (stable):

```bash
git clone https://github.com/nohalf-lab/gemini-dock.git
cd gemini-dock
cargo build --release --bin gemini-dock
```

On Linux, install Wayland/X11 development packages first (see [`.github/workflows/ci.yml`](.github/workflows/ci.yml) for the exact `apt` list — no GTK or WebKitGTK packages required).

### Uninstall

> **Data Safety Note (Windows)**: `%LOCALAPPDATA%\gemini-dock` stores `gemini-dock.exe` alongside your saved chat history (`sessions.db`), settings (`settings.conf`), and persistent embedded Gemini Web login profile. Remove only the executable and shortcuts to keep your data, or purge the whole folder to delete everything.

- **Windows (PowerShell)** *(close `gemini-dock` first)*:
  ```powershell
  # 1. Remove binary & shortcuts only (keeps your saved chats, settings & login profile):
  $dir = Join-Path $env:LOCALAPPDATA "gemini-dock"
  Remove-Item (Join-Path $dir "gemini-dock.exe") -Force -ErrorAction SilentlyContinue
  Remove-Item (Join-Path ([Environment]::GetFolderPath("Programs")) "gemini-dock.lnk") -Force -ErrorAction SilentlyContinue
  Remove-Item (Join-Path ([Environment]::GetFolderPath("Desktop")) "gemini-dock.lnk") -Force -ErrorAction SilentlyContinue

  # Optional — Full Purge (ALSO deletes saved chats, settings & login profile in %LOCALAPPDATA%\gemini-dock):
  # Remove-Item $dir -Recurse -Force -ErrorAction SilentlyContinue

  # Clean User PATH safely without expanding other %VAR% entries:
  $k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("Environment", $true)
  $raw = $k.GetValue("Path", "", [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
  $kept = $raw -split ';' | Where-Object { $_ -and [Environment]::ExpandEnvironmentVariables($_.Trim()).TrimEnd('\').ToLowerInvariant() -ne $dir.TrimEnd('\').ToLowerInvariant() }
  $k.SetValue("Path", ($kept -join ';'), [Microsoft.Win32.RegistryValueKind]::ExpandString)
  $k.Dispose()
  ```
- **Linux**:
  ```bash
  # Binary & desktop launcher only (keeps your saved chats & settings):
  rm -f ~/.local/bin/gemini-dock ~/.local/share/applications/gemini-dock.desktop ~/.local/share/icons/hicolor/256x256/apps/gemini-dock.png

  # Full Purge (also deletes saved chats & settings):
  rm -rf ~/.local/bin/gemini-dock ~/.local/share/applications/gemini-dock.desktop ~/.local/share/icons/hicolor/256x256/apps/gemini-dock.png ~/.config/gemini-dock ~/.local/share/gemini-dock
  ```

---

## Handy Shortcuts

| Shortcut | What It Does |
| :--- | :--- |
| **`Alt + Shift + Space`** | Show or hide `gemini-dock` from anywhere *(customizable or toggleable in Settings; compositor-dependent on Linux Wayland)* |
| **`@`** | Attach workspace files across drives, skills, `@clipboard`, `@git_diff`, or `@recent_errors` |
| **`/`** | Combinable workflows (`/goal`, `/swarm`, `/boost`, `/plan`, `/grill-me`, `/review`, `/fix`), commands (`/compact`, `/find`, `/undo`, `/model`, `/lang`, `/clear`) & discovered skills |
| **`Ctrl + K`** | Tabbed local search across **`Chats`**, **`File names`**, and **`File contents`** |
| **`Ctrl + V`** | Paste a screenshot directly from your clipboard |
| **`Ctrl + Shift + E`** | 1-second Error Snap (attaches clipboard error + current `git diff`) |
| **`Esc`** | Immediately stop a running task or close an open panel |

---

## Limits & Known Limitations

- **Google Sign-In inside the embedded WebView2 (Windows)** uses the standard Microsoft Edge WebView2 runtime. Google may refuse sign-in inside embedded webviews, and `gemini-dock` deliberately does **not** spoof a User-Agent, disable automation flags, or hook private endpoints (to keep your Google account safe). If sign-in is blocked, click **Open official browser split window** (genuine Chrome/Edge/Brave `--app` mode, the same login as your normal browser) or switch to **Direct Mode**.
- **Embedded Gemini Web is Windows-only.** Linux and macOS pair with your installed Chromium browser in `--app` mode. One-click prompt injection into Gemini's input box is Windows-only; elsewhere prompts are copied to the clipboard for `Ctrl+V`.
- **Direct Mode does not yet run autonomous tool loops.** It streams answers and attaches `@file`, Rules, Skills, workflows, `git diff` and Error Snap bundles as context. Model-driven file edits/shell execution are not wired into the streaming loop yet; Gemini CLI Auto-Edit remains opt-in and is executed by the official CLI.
- **OpenAI-compatible backend & fallback.** Keyless local servers work out of the box (`http://127.0.0.1:11434/v1` Ollama, `http://127.0.0.1:1234/v1` LM Studio, llama.cpp, `http://127.0.0.1:8090/v1`, …). API-key-protected external OpenAI-compatible endpoints read the key from `settings.conf`, `GEMINI_DOCK_LOCAL_API_KEY`, or `OPENAI_API_KEY`; the official Gemini API reads `GEMINI_API_KEY` / `GOOGLE_API_KEY`. Keys supplied by environment variables are not written back to `settings.conf`. A 401/403 is shown as an actionable auth error (with a key hint, key value redacted) and does **not** silently switch providers; 429/timeout triggers the fallback chain (Gemini Pro → Flash → Antigravity → Local) with a `[fallback]` banner. These paths are covered by automated tests against an in-process mock OpenAI-compatible HTTP server (loopback only).
- **Verification scope.** CI runs `cargo fmt --check`, `cargo clippy -D warnings`, and the full test suite on `ubuntu-latest`, and builds the Windows release binary on `windows-latest`. Windows-only behaviour (DWM chrome, WebView2 sign-in, global hotkeys, `--app` window snapping) is compiled but not interactively verified by CI. Release binaries are unsigned; verify `SHA256SUMS.txt`.
- **No performance benchmark table and no telemetry.** `gemini-dock` collects nothing; chats, settings and the WebView2 profile stay on your machine.

---

## Privacy, Google Terms & Trademark Disclaimer

- **Non-Affiliation & Trademark Notice**: **Unofficial open-source project; not affiliated with, endorsed by, or sponsored by Google LLC. Gemini is a trademark of Google LLC.** All other product names (including Antigravity, Claude, JetBrains, VS Code, Neovim, Unity) are the property of their respective owners and are mentioned solely to describe interoperability.
- **100% Local & Zero Telemetry**: `gemini-dock` never tracks usage, never phones home, and keeps all conversation history, search indexes, and persistent login profiles locally on your device.
- **100% Google TOS-Safe Standard OS WebView2 / Browser `--app` & Official API/CLI Only**: In **Gemini Web Mode**, `gemini-dock` displays `https://gemini.google.com/app` using only the standard OS **Edge WebView2** runtime (Windows, with an isolated local user profile) or your own genuine installed browser in `--app` mode (Linux & Windows external fallback). On Windows, 1-click prompt insertion simply places your chosen, Secret-Guard-checked text into Gemini's visible input box (with clipboard backup) so **you always review the message and hit Send yourself** — with **zero** cookie or OAuth/session-token extraction, **zero** private API reverse engineering, **zero** automated bot submission, **zero** remote-debugging flags, and **zero** telemetry. In **Direct Mode**, `gemini-dock` uses only Google's official Gemini API, your configured local AI endpoint, or user-installed official [`@google/gemini-cli`](https://github.com/google-gemini/gemini-cli) (Vertex AI / enterprise) / [Antigravity](https://antigravity.google) (`agy`) CLIs, with zero IDE hooking; any user-entered `GEMINI_API_KEY` (or local AI key) stays locally in user-only `settings.conf` (`0600` on Unix).
  > *Note: Designed to comply with Google's Terms of Service as reviewed on December 8, 2026. Because third-party policies may change without notice, ongoing compliance cannot be guaranteed and users are responsible for reviewing the latest applicable terms.*

---

## License

Released under the **GNU General Public License v3.0 (GPL-3.0-only)** — see [LICENSE](LICENSE) and [NOTICE](NOTICE) for open-source attributions and trademark notices.

<div align="center">

### ⭐ Enjoying a fast, clean AI sidebar? Give `gemini-dock` a Star!

</div>
