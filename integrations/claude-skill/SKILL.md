---
name: gemini-dock
description: Companion skill for Claude Code to invoke `gemini-dock ask` (second-opinion queries with Secret Guard & automatic 429 fallback) and `gemini-dock search` (fast local FTS5 history and workspace search).
---

# gemini-dock Companion Skill for Claude Code

Use this drop-in skill to call the local `gemini-dock` binary directly from Claude Code for fast second opinions (via Official Gemini API, Gemini CLI, or a local AI model) and instant search across local `gemini-dock` chat history and project files.

> **TOS & Privacy Safe**: `gemini-dock` is an unofficial, independent open-source tool (not affiliated with Google LLC or Anthropic). It only invokes Google's official Gemini API (`GEMINI_API_KEY`), the user's officially installed CLI (`gemini` / `agy`), or a local OpenAI-compatible server and reads its own local SQLite database — zero unofficial token extraction, private API hooking, or telemetry.

## Installation

Copy this directory (`integrations/claude-skill`) into one of Claude Code's skill roots:

- **Global (Linux / macOS)**: `~/.claude/skills/gemini-dock/SKILL.md`
- **Global (Windows)**: `%USERPROFILE%\.claude\skills\gemini-dock\SKILL.md`
- **Project-local (all OS)**: `<workspace>/.claude/skills/gemini-dock/SKILL.md`

Ensure `gemini-dock` is installed (prebuilt binaries & 1-line installers: <https://github.com/nohalf-lab/gemini-dock/releases/latest> — note the `v0.1.0` release is currently an unpublished draft, so build from source or grab the CI artifact until it is published).

## Locating the `gemini-dock` Binary

An already-open terminal session may not yet include the installer directory on `PATH`. Probe in this order before concluding it is missing:

- **Windows (PowerShell)**:
  1. `Get-Command gemini-dock -ErrorAction SilentlyContinue`
  2. Fallback install path: `$env:LOCALAPPDATA\gemini-dock\gemini-dock.exe` (i.e. `%LOCALAPPDATA%\gemini-dock\gemini-dock.exe`)
  3. Any custom portable executable path provided by the user
- **Linux / macOS**:
  1. `command -v gemini-dock`
  2. Fallback install path: `~/.local/bin/gemini-dock`
  3. Any custom portable executable path provided by the user

## Available Commands

### 1. Ask a Second Opinion (`gemini-dock ask`)

Dispatches a prompt through `gemini-dock`'s built-in Secret Guard (masks accidental API keys/tokens before sending) and automatic rate-limit fallback (`Gemini Pro` → `Gemini Flash` → `Antigravity CLI` → local Ollama / LM Studio server when configured):

```bash
gemini-dock ask "Check this Rust async shutdown flow for potential deadlocks"
```

Optional flags:

- `--model <id>`: Target a specific model.
- `--no-fallback`: Disable automatic fallback if the selected backend is unavailable or rate-limited.

```bash
gemini-dock ask "Suggest edge-case unit tests for our parser" --model gemini-2.5-pro
gemini-dock ask "Explain this compiler diagnostic briefly" --no-fallback
```

### 2. Search Local History & Project Code (`gemini-dock search`)

Queries `gemini-dock`'s embedded full-text search index across saved conversations and workspace files:

```bash
gemini-dock search "checkpoint undo"
```

## When to Use This Skill

- **Independent Review**: Ask Gemini (or a local model) for a quick second opinion on a tricky diff, architecture trade-off, or bug diagnosis while staying inside Claude Code.
- **Fallback Resilience**: Offload routine lookups to `gemini-dock ask` with automatic fallback across configured backends.
- **Shared Local Context**: Retrieve decisions or troubleshooting notes previously captured in the `gemini-dock` sidebar via `gemini-dock search`.

## Guidelines for Claude Code

1. Probe for `gemini-dock` on `PATH` (`Get-Command gemini-dock` on Windows, `command -v gemini-dock` on Unix) and check the default install locations (`%LOCALAPPDATA%\gemini-dock\gemini-dock.exe` on Windows, `~/.local/bin/gemini-dock` on Unix) before running commands; if not found, tell the user to download or install it from <https://github.com/nohalf-lab/gemini-dock/releases/latest>.
2. Keep prompts concise and avoid passing sensitive credentials even though Secret Guard redacts common key patterns automatically.
3. Combine `gemini-dock` outputs with your own verification before modifying repository files.
