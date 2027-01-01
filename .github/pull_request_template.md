## What this changes

<!-- One or two sentences. Link the issue if there is one. -->

## Checklist

- [ ] `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` pass
- [ ] Ran on a device: the `on_device` tests pass on Android, an SSH host or the Simulator (say which)
- [ ] `bash scripts/guards.sh` passes: 250 lines per file, no `unsafe`
- [ ] New behaviour has a test that was seen to fail without the change
- [ ] `CHANGELOG.md` updated under `[Unreleased]` if this changes observable behaviour
- [ ] Title follows conventional commit style, e.g. `fix(ssh): keep the port of the configuration file`

## Notes for the reviewer

<!-- Anything non-obvious: a source, a tradeoff. -->
