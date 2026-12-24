## Summary

What does this PR improve or fix?

## Safety & Quality Checklist

- [ ] Does not modify `System32` / `SysWOW64` or weaken anti-cheat protection
- [ ] `cargo fmt --all -- --check` passes
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` passes
- [ ] `cargo test --workspace` passes (with regression test for bug fixes)
- [ ] `THIRD_PARTY.md` updated if a new dependency or runtime was added
