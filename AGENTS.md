# AGENTS.md — working on `gemini-dock`

Guidance for coding agents and contributors modifying this repository.

## What this project is

`gemini-dock` is a pure-Rust (egui 0.29 / eframe) native AI sidebar for Windows and Linux, GPL-3.0-only, published from `github.com/nohalf-lab/gemini-dock`. It has two modes:

- **Gemini Web** — Windows: embedded Edge WebView2 (`wry`) inside the app window; Linux/macOS: paired genuine Chromium browser in `--app=https://gemini.google.com/app` mode. Prompts (rules, skills, `@file`, workflows, `git diff`) are injected into Gemini's input box on Windows only; elsewhere they are copied to the clipboard.
- **Direct** — streaming inside the app via the official Gemini REST API (`GEMINI_API_KEY`), OpenAI-compatible endpoints (local keyless or external with API key), Antigravity CLI (`agy`), or official `@google/gemini-cli`.

## Hard rules (do not break)

1. **No Google-account-risking tricks.** Never add cookie extraction, OAuth/session-token theft, User-Agent spoofing, `--disable-blink-features=AutomationControlled`, remote-debugging flags, private endpoint hooking, or automated bot submission. Embedded WebView2 sign-in stays standard; if Google blocks it, the UX offers the official browser `--app` split window and Direct Mode instead.
2. **`v0.1.0` is published** (published 2026-12-25 KST). New tag-triggered releases are still created as drafts; publish one only when the maintainer explicitly asks, and keep docs/installers honest about the release status.
3. **No personal identifiers** (real name, personal handles, local paths) in code, docs, screenshots, or commits — use `nohalf-lab` only.
4. **Zero telemetry.** No analytics, no hidden network calls. Chat history stays in local SQLite.
5. **Secret Guard** must keep masking API keys in prompts/error text; never echo a configured key in UI errors or logs.

## Workspace layout

- `crates/dock-platform` — OS abstraction: WebView2 embedding (`embedded_web.rs`), Chromium `--app` bridge + window snapping (`web_bridge.rs`), Win32 DWM framing/resize/hotkeys (`window.rs`), process sandbox (`sandbox.rs`).
- `crates/dock-backend` — model backends and streaming: `gemini_api.rs` (official REST, OpenAI-compatible SSE), `gemini_cli.rs`, `antigravity_cli.rs`, `openai_compat.rs`, `fallback.rs` (quota fallback chain), `compaction.rs`.
- `crates/dock-core` — tools, security/Secret Guard, skills loader, SQLite FTS5 store, swarm, attachments.
- `crates/dock-ui` — egui app: `app.rs` (main UI, ~12k lines), `theme.rs` (dark/light token palettes), `i18n.rs` (5 languages: en, ko, ja, zh-CN, es), `fonts.rs`, `markdown.rs`, `icons.rs`, `main.rs` (CLI + window setup).

## Build, format, test

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release --bin gemini-dock
```

- On Linux, CI installs: `pkg-config libxkbcommon-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libwayland-dev libx11-dev` (no GTK/WebKitGTK).
- Windows-only code (`wry`, Win32/DWM, `windows-sys`) lives behind `#[cfg(target_os = "windows")]`; keep Linux builds compiling and test logic in pure functions where possible.
- Integration tests that need HTTP use in-process loopback mock servers (`crates/dock-backend/tests/mock_openai_fallback.rs`) — no real network calls.

## Conventions

- **i18n**: every user-visible string is a field on `Strings` in `crates/dock-ui/src/i18n.rs` with values in all five `static EN/KO/JA/ZH_CN/ES` tables. Add non-empty translations to all five and extend the validation list in the i18n test; avoid `->` and arrow glyphs.
- **Theme tokens**: use `Palette` tokens (`text_primary`, `text_secondary`, `text_muted`, `accent_text` for accent-coloured text on dark/light surfaces, `accent`/`on_accent` for primary button fills). `theme::tests::wcag_aa_contrast_for_text_surfaces_and_primary_buttons` enforces WCAG AA; check contrast before picking hard-coded colours.
- **OpenAI-compatible errors**: 401/403 → `BackendError::AuthFailed` (not fallback-eligible); 429/timeout → fallback-eligible with provider detail preserved; local primary never falls back upward to cloud.
- **API-key env fallbacks** (`AppSettings::apply_env_fallbacks_with`): `GEMINI_API_KEY` / `GOOGLE_API_KEY` fill the Gemini key when settings has none; `GEMINI_DOCK_LOCAL_API_KEY` / `OPENAI_API_KEY` fill the OpenAI-compatible key; `GEMINI_DOCK_LOCAL_BASE_URL` / `GEMINI_DOCK_LOCAL_MODEL` override the endpoint/model. Keys sourced from env must not be persisted into `settings.conf`.
- **Docs**: keep all five READMEs (`README.md`, `.ko.md`, `.ja.md`, `.zh-CN.md`, `.es.md`) in sync, and keep `llms.txt` and the `Limits & Known Limitations` sections accurate. Be honest about unverified Windows-only behaviour and about the release status.

## Where to look first

- Google login blocked / embedded WebView: `crates/dock-platform/src/embedded_web.rs` (popup allowlist) and the login notice in `crates/dock-ui/src/app.rs` (`draw_embedded_web_stage`, settings card, onboarding).
- Quota fallback / 429: `crates/dock-backend/src/fallback.rs`, `crates/dock-backend/src/openai_compat.rs`, `crates/dock-backend/src/lib.rs` (`BackendError`).
- Local AI connection test: `probe_local_openai` in `crates/dock-ui/src/app.rs`.
