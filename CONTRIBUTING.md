# Contributing to Support Anything

Thank you for helping make Windows gaming and creative tools more accessible on every PC!

## Rules & Ethics

1. **No piracy, DRM bypass, crack tools, or anti-cheat tampering.**
2. **Never overwrite `System32` / `SysWOW64` automatically.** Always use per-app isolated staging with `.sa-bak` backup and tracked rollback.
3. **Only link official open-source upstream releases** (with SHA-256 logging and transparent license attribution in [THIRD_PARTY.md](THIRD_PARTY.md)).
4. **Stay honest** about CPU software rendering performance vs. hardware GPUs.

## Development Checks

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release --bin support-anything
```

All contributions are licensed under **`GPL-3.0-or-later`** (see [LICENSE](LICENSE)). Every bug fix should include a regression test.
