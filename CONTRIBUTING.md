# Contributing to `gemini-dock`

Thank you for helping keep `gemini-dock` fast, lightweight, safe, and respectful of user privacy!

## Non-Negotiable Principles

1. **Pure Native Rust**: Keep `gemini-dock` a single portable native Rust binary — no Electron, Chromium, WebView, or Node runtime bundling.
2. **100% Google Terms & Trademark Compliance**:
   - Pull requests containing unofficial OAuth token extraction, private API reverse engineering, or IDE/browser hooking will be rejected immediately.
   - Maintain clear non-affiliation and trademark notices (*"Unofficial open-source project; not affiliated with, endorsed by, or sponsored by Google LLC. Gemini is a trademark of Google LLC."*).
3. **Zero Telemetry**: Never add analytics, usage tracking, crash reporters, or background phone-home network calls.
4. **Zero-Idle Overhead**: Do not introduce unconditional continuous repaint loops in `dock-ui`; wake repaints only on user input, active streaming, or bounded timers.
5. **User-Facing Documentation Clarity**: Keep all 5 `README*.md` files free of low-level pixel measurements, hex color codes, and internal OS API names.
6. **GPL-3.0 Licensing**: All contributions are licensed under **GPL-3.0-only** (see [LICENSE](LICENSE) and [NOTICE](NOTICE)).

## Local Development Workflow

Requires the [Rust toolchain](https://rustup.rs/) (stable with `rustfmt` and `clippy`):

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release --bin gemini-dock
```

On Ubuntu/Debian, install the Linux GUI development packages first:

```bash
sudo apt-get update
sudo apt-get install -y \
  pkg-config \
  libxkbcommon-dev \
  libxcb-render0-dev \
  libxcb-shape0-dev \
  libxcb-xfixes0-dev \
  libwayland-dev \
  libx11-dev
```

### Regenerating Screenshots

If your PR changes the UI, see [`docs/DEMO_GUIDE.md`](docs/DEMO_GUIDE.md) to regenerate clean offscreen screenshots using `--screenshot-lang` / `--screenshot-state` / `--screenshot-theme` (never commit personal desktop captures).

## Pull Request Checklist

- [ ] `cargo fmt --all -- --check` passes
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` passes with 0 warnings
- [ ] `cargo test --workspace` passes (including unit tests for security, skills, markdown, platform, or backend changes)
- [ ] Verified 100% Google ToS, trademark, and zero-telemetry compliance
- [ ] Verified no unconditional repaint loop was introduced in `dock-ui`
- [ ] Updated affected localized strings (`i18n.rs`) or documentation across all 5 languages when adding user-facing features
