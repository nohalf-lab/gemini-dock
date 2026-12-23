# Screenshot & Demo Capture Guide (`docs/DEMO_GUIDE.md`)

`gemini-dock` includes a built-in offscreen framebuffer capture mode so contributors can regenerate clean, consistent documentation screenshots and demo frames without capturing any part of their personal desktop.

## 1. Build the Release Binary

```bash
cargo build --release --bin gemini-dock
```

## 2. Capture Localized Preview Screenshots

Run `--screenshot-lang` with `--screenshot-out` (and optional `--screenshot-theme dark|light`) for each supported language (`en`, `ko`, `ja`, `zh-CN`, `es`):

```bash
# Flagship chat previews for all 5 languages (Dark theme, default)
./target/release/gemini-dock --screenshot-lang en    --screenshot-state chat --screenshot-out docs/screenshots/preview-en.png
./target/release/gemini-dock --screenshot-lang ko    --screenshot-state chat --screenshot-out docs/screenshots/preview-ko.png
./target/release/gemini-dock --screenshot-lang ja    --screenshot-state chat --screenshot-out docs/screenshots/preview-ja.png
./target/release/gemini-dock --screenshot-lang zh-CN --screenshot-state chat --screenshot-out docs/screenshots/preview-zh-CN.png
./target/release/gemini-dock --screenshot-lang es    --screenshot-state chat --screenshot-out docs/screenshots/preview-es.png

# Compact right-docked sidebar & Light theme previews
./target/release/gemini-dock --screenshot-lang en --screenshot-state sidebar --screenshot-out docs/screenshots/preview-sidebar.png
./target/release/gemini-dock --screenshot-lang en --screenshot-state chat --screenshot-theme light --screenshot-out docs/screenshots/preview-light.png
```

Additional supported states for QA and documentation: `settings` (2-column Settings dialog — General, Language, Theme, and multi-drive Allowed Folders), `login` (Settings → Account & Backends with silent in-app CLI install, official OAuth sign-in, optional `GEMINI_API_KEY`, and Local AI test), and `onboarding` (first-run setup view).

## 3. Capture Scenes for `docs/screenshots/demo.gif`

Capture the 5 storyboard scenes into a temporary directory outside the repository and stitch them into `docs/screenshots/demo.gif`:

| Scene | `--screenshot-state` | What It Highlights |
| :--- | :--- | :--- |
| 1 | `welcome` | Clean welcome view, quick-start cards, and shortcut hints |
| 2 | `skills` | Unified `/` skills autocomplete (`Gemini` / `Antigravity` / `Claude`) and attached image chip |
| 3 | `chat` | Streaming Markdown reply, syntax-tinted code card with `Copy` & `Copy Handoff` |
| 4 | `diff` | Visual Diff Inspector with 1-click Undo |
| 5 | `search` | Instant `Ctrl + K` local history and workspace search palette |

## 4. Visual Quality Checklist

Before committing updated assets under `docs/screenshots/`:

- Confirm every PNG renders an opaque dark or light surface with zero transparency bleed.
- Confirm all CJK and Latin text renders crisply with zero missing-glyph boxes (`□`).
- Confirm zero layout clipping or overlapping controls in both wide and compact sidebar modes.
- Keep `docs/screenshots/demo.gif` lightweight (under 5 MB) for fast README loading.
