# Announcing afield 0.1.0

afield runs the tests, benches and programs of a Rust project on another device: an Android phone or
emulator, any SSH host, or the iOS Simulator. `cargo afield test` builds on your computer, sends what
changed over one connection, and cargo prints the result as if the tests had run here. It works with
cargo-nextest and cargo-llvm-cov and can use several devices at once. It is licensed MIT OR Apache-2.0,
has no dependencies and contains no `unsafe` code.

By [Thomas Braun](https://thomaspbraun.com), founder of Avarok Cybersecurity and creator of the
Citadel Protocol. Published 1 January 2027.

## How do I run Rust tests on an Android device?

```sh
rustup target add aarch64-linux-android
cargo install --locked cargo-afield@=0.1.0
cargo afield test
```

The second line is an exact pin: no new version reaches you before you choose it. You also need `adb`
and an NDK from Android's SDK. afield finds both, asks the device for its architecture, and starts
cargo with the right target and linker.

## What can it do besides `test`?

Everything that cargo starts through a runner:

- `cargo afield bench` and `cargo afield run`.
- `cargo afield nextest run`, which starts one process per test.
- `cargo afield llvm-cov` for coverage measured on the device. The coverage files come back by themselves.
- `cargo afield --all test` on every connected device, or `--all --split` to share the work among them.
- `cargo afield --pull 'results/*.json' run` to fetch files that a program wrote.

## Why is a second run short?

A test program on a device needs its data files, its shared libraries and a place to run. afield opens
one connection before cargo starts and keeps it. It lists what is on the device once, compares that with
your files by size and time, and sends the difference in one archive. The next run sends nothing that
did not change.

On a GitHub-hosted runner with an Android emulator, as medians of 7 whole commands:

| the second run of | afield 0.1.0 | cargo-dinghy 0.8.6 | faster |
|---|---:|---:|---:|
| `semver`, 34 tests | 0.22 s | 0.97 s | 4.4× |
| `bytes`, 996 tests | 2.32 s | 4.45 s | 1.9× |
| `regex`, 72 tests | 0.87 s | 1.24 s | 1.4× |
| `byteorder`, 680 tests | 0.29 s | 0.48 s | 1.7× |
| a generated project with eight test programs | 0.34 s | 1.80 s | 5.3× |

`cargo dinghy` is the established tool for this job, and the two reported the same result for every test.
The weakest result is `--no-run` over SSH, where no test starts: 0.13 s against 0.06 s.

The tests themselves take as long as before, so a suite that runs for a minute gains little. The
[benchmark notes](design/05-bench.md) say how it is measured, and the README has every row.

## Who should use cargo-dinghy instead?

Anyone who tests on real iPhones, on tvOS or watchOS, or on devices that only an own script can reach.
afield does none of these. cargo-dinghy has done this work for years, and afield reads its configuration
files, so a project can use both. Thanks go to Mathieu Poumeyrol, Sonos and its contributors.

## Why no dependencies?

Every package in a build is a place where somebody else's mistake or stolen account can reach you. This
program starts on the machine where you keep your signing keys. So it needs only Rust's standard library:
the formats it reads are small enough to write and test here, with random input against other
implementations. Cryptography stays where it is, in `adb` and `ssh`. Fewer packages lower the risk; they
do not remove it. [DEPENDENCIES.md](DEPENDENCIES.md) has the details.

## What is not proven yet?

It was tested on Android emulators, on SSH servers and in the iOS Simulator, on every change. Emulators
are not phones: how much time a real phone on a cable saves was not measured. Version 0.1 is new and has
no history in production.

## Links

- Source: <https://github.com/Avarok-Cybersecurity/afield>
- Package: <https://crates.io/crates/cargo-afield>
- Website: <https://afield.avarok.net>
- Options and files, compared with cargo-dinghy: [COMPAT.md](COMPAT.md)
