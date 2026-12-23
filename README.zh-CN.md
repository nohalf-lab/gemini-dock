<div align="center">

<img src="docs/assets/logo.png" alt="gemini-dock 标志" width="84" />

# gemini-dock

**不绑定编辑器的纯 Rust 原生 AI 侧边栏（约 12 MB，零 Electron）— Windows 上内置单窗口 Gemini 网页（持久化 Google 登录 + 一键直注技能/规则/`@file`），Linux 上提供清爽的正版 `--app` 配对模式，并随时切换直连 API / 本地 AI / CLI。**

**[English](README.md) · [한국어](README.ko.md) · [日本語](README.ja.md) · [简体中文](README.zh-CN.md) · [Español](README.es.md)**

[![CI](https://github.com/nohalf-lab/gemini-dock/actions/workflows/ci.yml/badge.svg)](https://github.com/nohalf-lab/gemini-dock/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/nohalf-lab/gemini-dock?display_name=tag)](https://github.com/nohalf-lab/gemini-dock/releases/latest)
[![Pure Rust](https://img.shields.io/badge/Built%20with-Pure%20Rust-orange.svg)](#从源码构建)
[![License: GPL-3.0-only](https://img.shields.io/badge/License-GPL--3.0--only-blue.svg)](LICENSE)
[![Zero Telemetry](https://img.shields.io/badge/Telemetry-Zero-brightgreen.svg)](#隐私google-条款与商标声明)

</div>

---

> **发布状态（如实说明）：** GitHub Release `v0.1.0` 目前仍是 **草稿（draft）**、尚未公开，因此 `/releases/latest` 和发布资产直链现在会返回 **404**。在正式发布前，请使用[从源码构建](#从源码构建)或 Windows CI 构建产物（**Actions → CI → `gemini-dock-windows-x86_64`**）；发布公开后一行安装脚本即可使用。另请阅读[限制与已知问题](#限制与已知问题)。

## 效果演示

<div align="center">
  <img src="docs/screenshots/demo.gif" alt="gemini-dock 演示" width="880" />
</div>

<details open>
<summary><strong>内置 5 种语言界面预览</strong></summary>

| 简体中文 | English | 한국어 | 日本語 | Español |
| :---: | :---: | :---: | :---: | :---: |
| [查看简体中文](docs/screenshots/preview-zh-CN.png) | [查看 English](docs/screenshots/preview-en.png) | [查看 한국어](docs/screenshots/preview-ko.png) | [查看 日本語](docs/screenshots/preview-ja.png) | [查看 Español](docs/screenshots/preview-es.png) |

![gemini-dock 简体中文工作区](docs/screenshots/preview-zh-CN.png)

</details>

<details>
<summary><strong>查看浅色主题、紧凑侧边栏、双栏设置与连接登录界面</strong></summary>

| 浅色主题 | 紧凑右侧边栏 |
| :---: | :---: |
| <img src="docs/screenshots/preview-light.png" alt="浅色主题界面" width="440" /> | <img src="docs/screenshots/preview-sidebar.png" alt="紧凑右侧边栏" width="260" /> |

| 双栏设置窗口 | 连接与登录配置 |
| :---: | :---: |
| <img src="docs/screenshots/preview-settings.png" alt="双栏设置窗口" width="440" /> | <img src="docs/screenshots/preview-login.png" alt="连接与登录配置" width="440" /> |

</details>

---

## 为什么 `gemini-dock` 远胜纯壳 Gemini 桌面套壳应用？

市面上大多数 Gemini 桌面套壳应用仅仅为了展示一个普通网页标签，就打包了约 300 MB 臃肿的 Electron 内核，却没有任何本地项目集成，或者把你锁死在单一 IDE 中。**`gemini-dock`** 是约 12 MB 的单个便携纯 Rust 原生程序，将 **单窗口 Gemini 网页** 与本地技能、规则、跨盘符 `@file` 代码、`git diff`、密钥卫士和直连模式融为一体，轻盈停靠在**任意编辑器或终端**旁。

| 对比维度 | `gemini-dock` | 纯壳 Gemini 套壳应用（Electron） | 浏览器版 Gemini | 普通终端 CLI |
| :--- | :--- | :--- | :--- | :--- |
| **单窗口 Gemini 网页** | **Windows 内置 Edge WebView2**（持久化 Google 登录 + 一键外窗回退）与 **Linux 清爽 `--app` 配对模式** | 仅套壳网页标签，无直连模式回退 | 独立浏览器标签页 | 无 Gemini 网页界面 |
| **体积与启动速度** | **约 12 MB 纯 Rust** 单文件便携运行（零 Electron，Linux 零 GTK/WebKitGTK 依赖） | 约 300 MB Electron 打包体积与高内存占用 | 浏览器标签页占用高 | 轻量但仅限终端 |
| **本地技能、规则与 `@file`** | **一键直注** `AGENTS.md`、`SKILL.md` 文件夹、7 种工作流（`/goal`..`/fix`）、跨盘符 `@file` 与 `git diff` 到 Gemini 输入框（Windows 免手动复制粘贴；Linux 一键粘贴配对） | 无 — 每个文件和提示词都要手动复制粘贴 | 无 — 需手动复制粘贴与上传 | 无可视化 Gemini 网页与技能工作台 |
| **直连模式与限流容错** | 随时切换 **直连模式**（`GEMINI_API_KEY`、Ollama/LM Studio、Antigravity `agy`、Gemini CLI）并自动回退 | 只能局限于网页额度 | 需手动切换模型 | 需 API 密钥或企业登录及 Node.js |
| **编辑器兼容** | 停靠在 JetBrains、Neovim、VS Code、Unity、终端旁 — 绝不绑定单一 IDE | 独立窗口，无贴靠编辑流程 | 需频繁切换浏览器窗口 | 仅限终端窗口 |
| **截图与报错快拍** | `Ctrl+V` 粘贴截图 & `Ctrl+Shift+E` 1 秒附带报错 + `git diff` | 仅支持手动上传 | 手动上传与复制粘贴 | 仅文本交互 |
| **代码卡片、交接与 Gem** | 语法高亮代码卡片、一键复制、**一键交接摘要** & **一键复制为 Gem 指令** | 仅原始网页界面 | 缺乏工作区上下文 | 纯文本输出 |
| **安全与撤销** | 发送前 **密钥卫士** 脱敏 + 可视化 Diff + **一键撤销** | 易误发密钥，无本地撤销 | 易误发密钥，无本地撤销 | 需人工排查 |
| **隐私与 Google 条款安全** | 标准系统 WebView2 / 正版浏览器 `--app`，100% 本地 SQLite 检索（`Ctrl+K`），始终由人工确认发送，零遥测 | 仅云端历史 | 仅云端历史 | 视配置而定 |

---

## 核心亮点

- **单窗口内嵌 Gemini 网页模式（默认 · 免 API 密钥 · 免 CLI · 免 Node.js）**：
  - **Windows**：通过系统自带的 **Edge WebView2** 将 `gemini.google.com` 直接内嵌在 `gemini-dock` 单一窗口中，提供**持久化 Google 登录配置**（约 12 MB 纯 Rust — 绝非 300 MB 的 Electron 臃肿包！），同时保留**一键外部窗口**后备入口（正版 Chrome/Edge/Brave `--app` 模式），随时按需弹出独立浏览器窗口。
  - **一键直注输入框（Windows 免手动复制粘贴）**：自由组合 `AGENTS.md` / `GEMINI.md` / `CLAUDE.md` 规则、`SKILL.md` 文件夹、7 种可组合工作流（`/goal`..`/fix`）、跨盘符 `@file` 本地代码、`git diff` 与 **密钥卫士** 脱敏，一键将安全处理后的提示词直接填入 Gemini 输入框（同时静默备份至剪贴板），你只需检查内容并按下 **Enter**！
  - **Linux**：调用本机正版 **Chrome、Edge、Brave 或 Chromium** 以简洁无边框的 `--app=https://gemini.google.com/app` 配对模式并排运行，**零 GTK / WebKitGTK 依赖负担**（`glibc >= 2.35`），保持小巧与跨发行版便携。
  - 全套工作台能力无缝配合 Gemini 网页，包括 **一键复制为 Gem 指令** 与支持剪贴板一键归档回复的 **可检索本地历史（`Ctrl+K`）**。
- **直连模式（进阶用户）与双模式即时切换**：在 Windows 与 Linux 上均可随时切换 **Gemini 网页** 与 **直连模式**，使用 **官方 `GEMINI_API_KEY`**（[Google AI Studio](https://aistudio.google.com/apikey) 免费额度，免终端、免 Node.js）、100% 离线的 **本地 AI**（Ollama、LM Studio、llama.cpp）、**[Antigravity CLI（`agy`）](https://antigravity.google)** 或 **官方 Gemini CLI**（支持 Vertex AI / 企业账号；Google 已终止个人版 Gemini Code Assist 的 Google OAuth 登录）进行直连流式对话与限流自动回退。
- **双栏设置窗口、按文件夹分组会话与清爽浅/深色主题**：在清晰的**双栏设置窗口**中一站式管理语言、浅色/深色主题、全局快捷键（可自定义或开关）、跨盘符允许文件夹、打开持久化 Gemini 网页登录配置文件夹以及模式切换与后端测试；侧边栏支持**按文件夹分组的会话列表**，并内置高可读性语法高亮代码卡片与一键**复制**按钮。
- **标签式 技能 / 规则 / 工作流 面板、Gem 指令导出与原生文件夹选择器**：在专属的 **技能 / 规则 / 工作流** 面板中支持内联新建技能或规则（可随时**取消**）、安全**删除**个人专属条目、**取消全选**、一键**复制为 Gem 指令**及一键**打开文件夹**，同时自动发现工作区 `AGENTS.md` / `GEMINI.md` / `CLAUDE.md`，并通过系统原生文件夹选择器管理工作区与跨盘符允许文件夹。
- **7 种可叠加组合的斜杠工作流与快捷命令**：在 Gemini 网页与直连模式下均可输入 `/` 自由组合工作流标签 —— `/goal`（端到端目标推进）、`/swarm`（并行子任务拆分或结构化多视角专家分析）、`/boost`（深度思考模式）、`/plan`（分步方案规划）、`/grill-me`（交互式设计访谈）、`/review`（自动附带差异评审）、`/fix`（报错与差异定位修复）—— 以及实用命令 `/compact`、`/find`、`/undo`、`/model`、`/lang`、`/clear`。
- **可选代理自动编辑（Auto-Edit）与密钥卫士**：默认处于安全的**只读 / 建议**模式；在直连模式下按需开启 **Auto-Edit** 即可让官方 Gemini CLI 直接编辑本地文件，并自动创建 Git 检查点、展示可视化 Diff 及**一键撤销（Undo）**。发送前密钥卫士在两种模式下均会扫描正文与附加的文本文件，在内容发送给 Gemini 前一键脱敏误贴的 API 密钥或令牌。
- **智能 `@` 上下文、`Ctrl+V` 截图与标签式 `Ctrl+K` 本地检索**：输入 `@` 附加跨盘符项目文件、技能、`@clipboard`、`@git_diff` 或 `@recent_errors`；`Ctrl+V` 直接粘贴截图、`Ctrl+Shift+E` 1 秒附加报错与代码差异；使用标签式 `Ctrl+K`（**`对话`** / **`文件名`** / **`文件内容`**）毫秒级检索本地记录与代码。
- **不抢焦点、兼容全屏 + 5 国语言**：后台命令不抢占窗口焦点，运行全屏游戏或视频时“窗口置顶”自动退让；内置 **简体中文、English、한국어、日本語、Español**。

---

## 与 Antigravity 和 Claude Code 无缝配合

如果你已经在使用 **Antigravity** 或 **Claude Code**，`gemini-dock` 可直接融入现有工作流，无需重复配置：

1. **零配置自动发现项目规范（`AGENTS.md` / `GEMINI.md` / `CLAUDE.md`）、技能与专属文件夹**：自动读取工作区规范文件（`AGENTS.md`、`GEMINI.md`、`CLAUDE.md`）、现有 Gemini/Antigravity/Claude Code 技能（`SKILL.md`）以及支持一键**打开文件夹**的 `gemini-dock` 专属技能/规则目录，并在 `@` 和 `/` 补全中带来源标签呈现。
2. **一键结构化交接（`Copy Handoff`）**：每条回复和 Diff 都配有 **Copy Handoff** 按钮，一键复制整洁的 Markdown 上下文块，直接粘贴到 **Antigravity、Claude Code、Cursor 或 GitHub PR**。
3. **无头伴侣 CLI 与即用型代理技能**：让 Antigravity 或 Claude Code 在终端直接调用 `gemini-dock` 获取第二意见（自带密钥卫士和限流自动回退）或检索本地历史：
   ```bash
   gemini-dock ask "检查这段 Rust 错误处理是否存在边界漏洞"
   gemini-dock search "rate limit fallback"
   ```
   将合规即用技能复制到对应代理的技能目录即可：
   - **Antigravity**：[`integrations/antigravity-skill/SKILL.md`](integrations/antigravity-skill/SKILL.md)
   - **Claude Code**：[`integrations/claude-skill/SKILL.md`](integrations/claude-skill/SKILL.md)

---

## 3 步快速上手

1. **安装（SHA256 严格校验一行命令或便携版下载）**：
   - **Windows x86_64（PowerShell，无需管理员权限 — 自动创建开始菜单与桌面快捷方式）**：
     ```powershell
     irm https://raw.githubusercontent.com/nohalf-lab/gemini-dock/main/scripts/install.ps1 | iex
     ```
     *（使用 Windows 11 与现代 Windows 10 预装的 Microsoft Edge WebView2 运行时；若系统未安装 WebView2，将自动回退至正版 Chrome/Edge/Brave `--app` 模式。可选：若不想创建桌面快捷方式，提前设置 `$env:GEMINI_DOCK_NO_DESKTOP_SHORTCUT = "1"`。较旧的 Windows 10 PowerShell 5.1 若未默认启用 TLS 1.2，请在命令前加上 `[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12;`。安装脚本会自动校验 `SHA256SUMS.txt`，校验文件缺失或不匹配时将安全中止安装。）*
     > **Windows SmartScreen 提示**：发布版可执行文件是由 GitHub Actions 直接构建的未签名开源二进制，首次运行时 Windows SmartScreen 可能会弹出提示。请使用 `SHA256SUMS.txt` 核对哈希后，点击 **更多信息 → 仍要运行**。
   - **Linux x86_64（`glibc >= 2.35`，Ubuntu 22.04+ / Debian 12+ — 零 GTK/WebKitGTK 依赖，自动创建 `.desktop` 启动入口）**：
     ```bash
     curl -fsSL https://raw.githubusercontent.com/nohalf-lab/gemini-dock/main/scripts/install.sh | sh
     # 或使用系统自带的 wget（Ubuntu/Debian 默认预装）：
     wget -qO- https://raw.githubusercontent.com/nohalf-lab/gemini-dock/main/scripts/install.sh | sh
     ```
     *（请确保 `~/.local/bin` 已加入 `$PATH`，或直接运行 `~/.local/bin/gemini-dock`。预编译二进制覆盖 Windows x86_64 与 Linux x86_64（`glibc >= 2.35`）；macOS 或其他架构请参阅[从源码构建](#从源码构建)。）*
   - **或下载便携单文件**：从 [最新发布页](https://github.com/nohalf-lab/gemini-dock/releases/latest)获取 **`gemini-dock-windows-x86_64.exe`** 或 **`gemini-dock-linux-x86_64`**（附带 `SHA256SUMS.txt` 校验文件）。*（`v0.1.0` 仍是未公开草稿，目前会 404 —— 见上方发布状态说明。）*
2. **启动并选择模式**：通过开始菜单/桌面快捷方式（或终端运行 `gemini-dock`）启动：
   - **模式 1 — Gemini 网页模式（默认 · 免 API 密钥 · 免 CLI · 免 Node.js）**：
     - **Windows（单窗口内嵌）**：点击**立即开启 Gemini 网页**，直接在 `gemini-dock` 单窗口内登录 `gemini.google.com` 并持久化保持登录状态。搭配 **技能（`SKILL.md`）**、**规则（`AGENTS.md`）**、**7 种可组合工作流（`/goal`..`/fix`）**、**跨盘符 `@file` 本地代码** 与 **`git diff`** 发送 —— **密钥卫士**检查脱敏后，**一键直接填入 Gemini 输入框**（无需复制粘贴，检查后按 **Enter** 即可发送！）。工具栏还随时提供**外部窗口**按钮，可一键打开正版 Chrome/Edge/Brave `--app` 窗口。**如果 Google 在内置 WebView2 中阻止登录，请用该按钮走正常浏览器登录（账号封禁风险为零），或切换到 Direct 模式。**
     - **Linux（正版浏览器 `--app` 配对模式）**：点击**打开 Gemini 网页并开始**，用本机正版 **Chrome / Edge / Brave** 以无边框 `--app=https://gemini.google.com/app` 模式与 `gemini-dock` 并排联动（零 GTK/WebKitGTK 依赖），发送时安全准备提示词到剪贴板并聚焦 Gemini 网页，按 `Ctrl+V` 检查后发送即可。
     - 双系统均支持**一键复制为 Gem 指令**以及一键将回复归档到**可检索本地历史（`Ctrl+K`）**。
   - **模式 2 — 直连模式（进阶用户）**：
     在 Windows 或 Linux 上随时切换至**直连模式**（或打开 **设置 → 连接与登录**），即可在 `gemini-dock` 内获得直连流式回复：
     - **官方 `GEMINI_API_KEY`（Google AI Studio — 免费额度 · 免终端 · 免 Node.js）**：前往 [Google AI Studio](https://aistudio.google.com/apikey) 获取免费 API 密钥，粘贴后点击**连接并保存**。
     - **本地 AI（Ollama / LM Studio / llama.cpp — 100% 离线 · 免 Node.js）**：填写本地服务地址（如 Ollama `http://127.0.0.1:11434/v1` 或 LM Studio `http://127.0.0.1:1234/v1`）并点击**测试连接**。
     - **Antigravity CLI（`agy`）**：安装 [Antigravity](https://antigravity.google)（`agy`）后，`gemini-dock` 会自动识别并用于对话及限流回退。
     - **官方 Gemini CLI（`@google/gemini-cli` — Vertex AI / 企业账号）**：支持 Vertex AI / 企业账号或搭配个人 `GEMINI_API_KEY` 使用（需要 Node.js / `npm`）。*提示：Google 已停止面向个人用户的 Gemini Code Assist Google OAuth 登录 —— 个人用户请直接使用上方的 **Gemini 网页模式**、**官方 `GEMINI_API_KEY`**、**Antigravity（`agy`）** 或 **本地 AI**。*
3. **随时呼出**：在任意窗口按 **`Alt + Shift + Space`** 即可呼出或收起 `gemini-dock` *（可在设置中自定义快捷键或关闭）*。
   > *Linux Wayland 说明*：全局快捷键取决于合成器支持；若 Wayland 合成器限制全局热键，可在桌面环境快捷键中绑定启动或聚焦 `gemini-dock`。

### 从源码构建

需要稳定版 [Rust 工具链](https://rustup.rs/)：

```bash
git clone https://github.com/nohalf-lab/gemini-dock.git
cd gemini-dock
cargo build --release --bin gemini-dock
```

Linux 用户请先安装 Wayland/X11 开发依赖（完整 `apt` 包列表见 [`.github/workflows/ci.yml`](.github/workflows/ci.yml) — 无需 GTK 或 WebKitGTK 包）。

### 卸载

> **数据安全提示（Windows）**：`%LOCALAPPDATA%\gemini-dock` 同时存放 `gemini-dock.exe` 与你的本地聊天记录（`sessions.db`）、设置（`settings.conf`）以及内嵌 Gemini 网页的持久化登录配置。若想保留数据与登录状态，请仅删除程序与快捷方式；若要彻底清除所有记录，再执行完整清理。

- **Windows（PowerShell）** *（请先关闭正在运行的 `gemini-dock`）*：
  ```powershell
  # 1. 仅删除可执行文件与快捷方式（保留已保存的聊天记录、设置与登录配置）：
  $dir = Join-Path $env:LOCALAPPDATA "gemini-dock"
  Remove-Item (Join-Path $dir "gemini-dock.exe") -Force -ErrorAction SilentlyContinue
  Remove-Item (Join-Path ([Environment]::GetFolderPath("Programs")) "gemini-dock.lnk") -Force -ErrorAction SilentlyContinue
  Remove-Item (Join-Path ([Environment]::GetFolderPath("Desktop")) "gemini-dock.lnk") -Force -ErrorAction SilentlyContinue

  # 可选 — 彻底清除（同时删除 %LOCALAPPDATA%\gemini-dock 中的聊天记录、设置与登录配置）：
  # Remove-Item $dir -Recurse -Force -ErrorAction SilentlyContinue

  # 安全清理用户 PATH（不破坏其他 %VAR% 环境变量）：
  $k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("Environment", $true)
  $raw = $k.GetValue("Path", "", [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
  $kept = $raw -split ';' | Where-Object { $_ -and [Environment]::ExpandEnvironmentVariables($_.Trim()).TrimEnd('\').ToLowerInvariant() -ne $dir.TrimEnd('\').ToLowerInvariant() }
  $k.SetValue("Path", ($kept -join ';'), [Microsoft.Win32.RegistryValueKind]::ExpandString)
  $k.Dispose()
  ```
- **Linux**：
  ```bash
  # 仅移除可执行文件与桌面启动项（保留聊天记录与设置）：
  rm -f ~/.local/bin/gemini-dock ~/.local/share/applications/gemini-dock.desktop ~/.local/share/icons/hicolor/256x256/apps/gemini-dock.png

  # 彻底清除（同时删除聊天记录与设置）：
  rm -rf ~/.local/bin/gemini-dock ~/.local/share/applications/gemini-dock.desktop ~/.local/share/icons/hicolor/256x256/apps/gemini-dock.png ~/.config/gemini-dock ~/.local/share/gemini-dock
  ```

---

## 常用快捷键

| 快捷键 | 功能说明 |
| :--- | :--- |
| **`Alt + Shift + Space`** | 全局呼出或隐藏 `gemini-dock` *（可在设置中自定义或开关；Linux Wayland 取决于合成器支持）* |
| **`@`** | 附加跨盘符工作区文件、技能、`@clipboard`、`@git_diff` 或 `@recent_errors` |
| **`/`** | 可组合工作流（`/goal`、`/swarm`、`/boost`、`/plan`、`/grill-me`、`/review`、`/fix`）、快捷命令（`/compact`、`/find`、`/undo`、`/model`、`/lang`、`/clear`）与已发现技能 |
| **`Ctrl + K`** | 标签式本地检索（**`对话`** / **`文件名`** / **`文件内容`**） |
| **`Ctrl + V`** | 直接粘贴剪贴板截图 |
| **`Ctrl + Shift + E`** | 1 秒报错快拍（自动附加剪贴板报错与当前 `git diff`） |
| **`Esc`** | 立即中止运行中的任务或关闭当前面板 |

---

## 限制与已知问题

- **Windows 内置 WebView2 中的 Google 登录**使用标准 Microsoft Edge WebView2 运行时。Google 可能拒绝在嵌入式网页视图中登录，`gemini-dock` 为了保护账号，故意**不**伪装 User-Agent、不关闭自动化检测标志、不钩挂非官方端点。若登录被阻止，请点击**打开官方浏览器分屏窗口**（正版 Chrome/Edge/Brave `--app` 模式——与日常浏览器相同的登录），或切换到 **Direct 模式**。
- **内置 Gemini 网页仅支持 Windows。** Linux 和 macOS 以 `--app` 模式与已安装的 Chromium 浏览器并排配对。向 Gemini 输入框一键注入提示词也仅限 Windows；其他系统会把提示词复制到剪贴板，由你按 `Ctrl+V` 粘贴。
- **Direct 模式目前还不会自动循环执行工具。** 它会流式返回答案，并附加 `@file`、规则、技能、工作流、`git diff` 和错误快照作为上下文。模型自主改文件或执行 shell 的循环尚未接入流式回路；Gemini CLI 自动编辑仍由官方 CLI 执行，属可选功能。
- **OpenAI 兼容后端与回退。** 无需密钥的本地服务开箱即用（Ollama `http://127.0.0.1:11434/v1`、LM Studio `http://127.0.0.1:1234/v1`、llama.cpp、`http://127.0.0.1:8090/v1` 等）。需要 API 密钥的外部 OpenAI 兼容端点依次读取 `settings.conf`、`GEMINI_DOCK_LOCAL_API_KEY`、`OPENAI_API_KEY`；官方 Gemini API 读取 `GEMINI_API_KEY` / `GOOGLE_API_KEY`。来自环境变量的密钥不会写回 `settings.conf`。401/403 会显示带密钥提示的认证错误（密钥值脱敏），**不会**悄悄切换到其他供应商；429/超时会触发回退链（Gemini Pro → Flash → Antigravity → 本地）并显示 `[fallback]` 提示条。这些路径均已通过进程内模拟 OpenAI 兼容 HTTP 服务器（仅回环）的自动测试。
- **验证范围。** CI 在 `ubuntu-latest` 上运行 `cargo fmt --check`、`cargo clippy -D warnings` 和完整测试，并在 `windows-latest` 上构建 Windows 发布版二进制。Windows 专属行为（DWM 窗口边框、WebView2 登录、全局热键、`--app` 窗口对齐）仅验证可编译，CI 不会进行界面交互验证。发布版二进制未签名，请用 `SHA256SUMS.txt` 核对。
- **没有性能基准表，也没有任何遥测。** `gemini-dock` 不收集任何数据；聊天记录、设置与 WebView2 配置都只保存在本机。

---

## 隐私、Google 条款与商标声明

- **非官方项目与商标声明**：**本项目为非官方开源项目，未与 Google LLC 存在任何关联、认可或赞助关系。Gemini 是 Google LLC 的商标。**（Unofficial open-source project; not affiliated with, endorsed by, or sponsored by Google LLC. Gemini is a trademark of Google LLC.）其余所有产品名称和商标均归各自所有者所有，仅用于说明互操作性。
- **100% 本地运行、零遥测**：`gemini-dock` 不追踪使用数据、不向外部回传任何信息，所有对话记录、搜索索引与持久化登录配置均仅保存在用户本机。
- **100% 遵守 Google 条款的标准系统 WebView2 / 正版浏览器 `--app` 与官方 API / CLI**：在 **Gemini 网页模式** 下，`gemini-dock` 仅通过系统标准 **Edge WebView2**（Windows，独立隔离的本地用户配置）或你本机已安装的正版浏览器 `--app` 模式（Linux 及 Windows 外部窗口回退）显示 `https://gemini.google.com/app`。Windows 上的一键提示词填入仅将你自行选择并经密钥卫士检查的文本放入可见的 Gemini 输入框（附剪贴板备份），**始终由用户本人审查并手动按 Enter 发送** —— **完全不含** Cookie 或 OAuth/会话令牌提取、私有 API 逆向工程、机器人自动提交、远程调试标记与任何遥测。在 **直连模式** 下仅调用 Google 官方 Gemini API、你自行配置的本地 AI 端点或官方 [`@google/gemini-cli`](https://github.com/google-gemini/gemini-cli)（Vertex AI / 企业版）/ [Antigravity](https://antigravity.google)（`agy`）CLI，零 IDE 注入；填入的 `GEMINI_API_KEY`（或本地 AI 密钥）仅保存在当前用户专属的本地 `settings.conf`（Unix 权限 `0600`）中。
  > *提示：本项目依据 2026 年 12 月 8 日审查的 Google 服务条款设计。由于第三方政策可能随时变动，无法保证永久适用，请用户自行关注并遵守最新条款。*

---

## 许可证

基于 **GNU General Public License v3.0 (GPL-3.0-only)** 发布 — 详情请参阅 [LICENSE](LICENSE) 及开源组件与商标声明 [NOTICE](NOTICE)。

<div align="center">

### ⭐ 喜欢这款轻快简洁的原生 AI 侧边栏？欢迎点亮 Star！

</div>
