---
name: gemini-dock
description: Companion skill for invoking `gemini-dock` headless CLI commands (`ask` with automatic Secret Guard & rate-limit fallback, and `search` over local FTS5 chat history and workspace files).
---

# gemini-dock Companion Skill for Antigravity

Use this lightweight skill when you want to delegate a focused query to the local `gemini-dock` binary or search past local conversations and workspace files without leaving your Antigravity workflow.

> **TOS & Privacy Safe**: `gemini-dock` is an unofficial, independent open-source tool (not affiliated with Google LLC). It uses only Google's official Gemini API (`GEMINI_API_KEY`), the user's installed official CLI (`gemini` / `agy`), or a local OpenAI-compatible AI server and local SQLite storage — zero unofficial OAuth extraction, private API hooking, or telemetry.

## Installation

Copy this directory (`integrations/antigravity-skill`) into one of Antigravity's skill roots:

- **Global (Linux / macOS)**: `~/.gemini/antigravity/skills/gemini-dock/SKILL.md`
- **Global (Windows)**: `%USERPROFILE%\.gemini\antigravity\skills\gemini-dock\SKILL.md`
- **Project-local (all OS)**: `<workspace>/.gemini/skills/gemini-dock/SKILL.md`

Ensure `gemini-dock` is installed (prebuilt binaries & 1-line installers: <https://github.com/nohalf-lab/gemini-dock/releases/latest> — note the `v0.1.0` release is currently an unpublished draft, so build from source or grab the CI artifact until it is published).

## Locating the `gemini-dock` Binary

An already-open shell may not yet have the installer directory on `PATH`. Probe in this order before concluding it is missing:

- **Windows (PowerShell)**:
  1. `Get-Command gemini-dock -ErrorAction SilentlyContinue`
  2. Fallback install path: `$env:LOCALAPPDATA\gemini-dock\gemini-dock.exe` (i.e. `%LOCALAPPDATA%\gemini-dock\gemini-dock.exe`)
  3. Any custom portable executable path provided by the user
- **Linux / macOS**:
  1. `command -v gemini-dock`
  2. Fallback install path: `~/.local/bin/gemini-dock`
  3. Any custom portable executable path provided by the user

## Available Commands

### 1. Ask with Secret Guard & Automatic Rate-Limit Fallback

Run a one-shot prompt through `gemini-dock`'s Secret Guard (which scrubs accidentally pasted API keys/tokens before sending) and automatic backend fallback chain (`Gemini Pro` → `Gemini Flash` → `Antigravity CLI` → local AI server when configured):

```bash
gemini-dock ask "Summarize the error handling pattern in src/auth.rs"
```

Optional flags:

- `--model <id>`: Pin a specific model identifier.
- `--no-fallback`: Disable automatic fallback to secondary backends/models.

```bash
gemini-dock ask "Review this SQL migration for locking risks" --model gemini-2.5-pro
gemini-dock ask "Draft a concise commit message for the staged diff" --no-fallback
```

### 2. Search Local Chat History & Workspace Files

Query `gemini-dock`'s local full-text search index (past chats stored in local SQLite plus gitignore-aware workspace file matches):

```bash
gemini-dock search "rate limit fallback"
```

## When to Use This Skill

- **Quota Resilience**: You hit a temporary rate limit on one model and want `gemini-dock ask` to seamlessly route through the user's configured fallback chain (including a local Ollama / LM Studio server).
- **Pre-Send Secret Scrubbing**: You want a quick second opinion on logs or config snippets with automatic secret redaction before dispatch.
- **Cross-Tool Memory**: You previously discussed a bug or architecture trade-off in the `gemini-dock` sidebar and want to pull that local context into Antigravity via `gemini-dock search`.

## Guidelines for Agents

1. Probe for `gemini-dock` on `PATH` (`Get-Command gemini-dock` on Windows, `command -v gemini-dock` on Unix) and check the default install locations (`%LOCALAPPDATA%\gemini-dock\gemini-dock.exe` on Windows, `~/.local/bin/gemini-dock` on Unix) before invoking it; if missing, direct the user to download or install it from <https://github.com/nohalf-lab/gemini-dock/releases/latest>.
2. Keep prompts passed to `gemini-dock ask` focused and self-contained; avoid passing raw secrets even though Secret Guard is active.
3. Treat `gemini-dock search` output as read-only local context from the user's machine.
