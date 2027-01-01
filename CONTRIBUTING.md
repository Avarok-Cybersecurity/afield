# Contributing to afield

Thanks for helping. Reports from real devices, benchmark results from other machines and fixes are
all welcome.

## Ground rules

- **No `unsafe`.** The crate has `#![forbid(unsafe_code)]`; CI checks it.
- **Files stay at or under 250 lines.** Split along a real seam.
- **Tests first.** A bug fix starts with a failing test. A new check is shown to fail once (break the
  code, watch the test go red, restore) and the pull request says how.
- **Few dependencies, pinned exactly.** A new one needs a reason in the pull request.
- **A device is somebody's own.** Everything stays inside one directory on it, and `clean` removes it.

## Before you open a pull request

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
bash scripts/guards.sh
```

Most of the behaviour needs a device. Without one of your own:

```sh
# An SSH server of our own on this computer; needs no rights.
scripts/test-sshd.sh env AFIELD_TEST_DEVICE="$USER@board" \
  cargo test --test on_device -- --ignored --test-threads=1

# An Android emulator; downloads a system image into $ANDROID_HOME.
scripts/emulator.sh env AFIELD_TEST_DEVICE=emulator-5554 \
  cargo test --test on_device -- --ignored --test-threads=1
```

`docs/design/04-proof.md` lists the other checks. If you claim a speed-up, include the JSON lines of
`bench/run.mjs` from before and after, from the same idle machine.

## Licence

afield is licensed under either of MIT or Apache-2.0 at your option. Unless you explicitly state
otherwise, any contribution intentionally submitted for inclusion in afield by you, as defined in the
Apache-2.0 licence, shall be dual licensed as above, without any additional terms or conditions.
