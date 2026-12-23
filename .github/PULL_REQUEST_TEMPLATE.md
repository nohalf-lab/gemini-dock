## Summary

<!-- Briefly describe what this PR changes and why. -->

## Type of Change

- [ ] Bug fix
- [ ] New feature
- [ ] UI / UX improvement (verified in both Dark & Light themes)
- [ ] Documentation / Localization

## Verification Checklist

- [ ] `cargo fmt --all -- --check` passes
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` passes with 0 warnings
- [ ] `cargo test --workspace` passes
- [ ] Confirmed zero telemetry and 100% Google ToS & trademark compliance (official CLI / local AI only)
- [ ] Confirmed no unconditional `request_repaint()` loop added in `dock-ui`
- [ ] Confirmed no personal desktop captures or untracked binaries are committed
