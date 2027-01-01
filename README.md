<div align="center">

<picture>
<source media="(prefers-color-scheme: dark)" srcset="assets/mark-ondark.svg"> <img src="assets/mark.svg"
alt="afield" height="72">
</picture>

# afield

**`cargo test`, `bench` and `run` on an Android device, an SSH host or the iOS Simulator.**

Builds on your computer, sends what changed over one connection, runs it on the device and brings the result back.
Works with cargo-nextest and cargo-llvm-cov, and reads the configuration files of cargo-dinghy.
MIT OR Apache-2.0, no `unsafe`, no dependencies, Rust 1.88.

[![crates.io](https://img.shields.io/crates/v/cargo-afield?style=flat-square&color=2f6b4a)](https://crates.io/crates/cargo-afield)
[![CI](https://img.shields.io/github/actions/workflow/status/Avarok-Cybersecurity/afield/ci.yml?branch=main&label=CI&style=flat-square)](https://github.com/Avarok-Cybersecurity/afield/actions/workflows/ci.yml)
[![license](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue?style=flat-square)](#license)
[![MSRV](https://img.shields.io/badge/MSRV-1.88-9a3412?style=flat-square)](#compatibility)
[![dependencies](https://img.shields.io/badge/dependencies-0%20(cargo--dinghy%2096)-9a3412?style=flat-square)](docs/DEPENDENCIES.md)
[![workspace](https://img.shields.io/badge/cargo--dinghy's%20test%20workspace-suite%20passing-2f6b4a?style=flat-square)](docs/COMPAT.md)
[![speed](https://img.shields.io/badge/semver's%20tests%20on%20Android-4.4%C3%97%20faster%20than%20cargo--dinghy%200.8.6-9a3412?style=flat-square)](#benchmarks)

[Quick start](#quick-start) · [Coming from cargo-dinghy](#coming-from-cargo-dinghy) · [Benchmarks](#benchmarks) ·
[Limits](#what-this-does-not-prove) · [FAQ](#questions-people-ask) · Website: [afield.avarok.net](https://afield.avarok.net)

</div>

---

**What it is.** `cargo test` compiles for one machine and runs on the same one. For a phone or a small board, somebody
has to copy each test program to the device, with its libraries and data files, start it there and tell cargo how it
ended. `cargo afield test` does that. In front of any cargo command it sets the target, the linker and the runner, and
cargo does the rest as usual.

**What it asks you to trust.** Nothing but this repository and Rust's standard library: it has no dependencies, and no `unsafe`
code. It starts on the machine that holds your signing keys, so that matters here.
Cryptography is left to the `adb` and `ssh` you have already.

**How fast.** <!-- headline:start -->Running the tests of the `semver` crate again on an Android emulator: 0.22 s against 0.97 s, 4.4× faster. The weakest result in the tables: `cargo test --no-run` for an SSH host, which starts no test: 0.13 s against 0.06 s, 2.2× slower<!-- headline:end -->.
Every command that was measured is under [Benchmarks](#benchmarks).

## Quick start

```sh
rustup target add aarch64-linux-android
cargo install --locked cargo-afield@=0.1.0

cargo afield test
```

The pin is exact: no new version of ours reaches you before you choose it. Android needs `adb` and an NDK, r23 or newer,
both from Android's SDK. With one device connected, no option is needed. More examples:

```sh
cargo afield devices                              # what can be used
cargo afield -d emulator-5554 bench               # choose by serial number
cargo afield -d pi@board.local test               # any SSH host
cargo afield -d sim test                          # the iOS Simulator that runs
cargo afield --all nextest run                    # every Android device, with cargo-nextest
cargo afield --all --split test                   # each test program on one of them
cargo afield llvm-cov --lcov --output-path c.info # coverage from the device
cargo afield --pull 'results/*.json' run          # bring files back
cargo afield --cleanup test                       # leave nothing on the device
```

Everything after afield's own options belongs to cargo. `cargo afield --help` lists the options.

## Coming from cargo-dinghy

**The case for staying.** cargo-dinghy has run tests on devices since 2016. It is maintained, it knows more kinds of
devices, and it also reaches real iPhones. If it does what you need, nothing here is a reason to change.

**The case for trying afield.** It brings no other package where cargo-dinghy brings 96. It runs cargo-nextest, fetches
coverage and uses several devices. And whatever did not change is not sent again, so a second run is mostly your tests.

One word changes, and the same word goes back:

```diff
- cargo dinghy -d emulator-5554 test
+ cargo afield -d emulator-5554 test
```

Both can be installed at once. afield reads `.dinghy.toml`,
`dinghy.toml` and `.dinghyignore`, and the `dinghy-test` crate finds its data where it expects it.
cargo-dinghy's own test workspace passes unmodified; CI runs it on every change.

| | cargo-dinghy 0.8.6 | afield 0.1 |
|---|---|---|
| [dependencies](docs/DEPENDENCIES.md), all levels, default features | 96 | 0 |
| files that did not change | sent, or compared, for each program | not sent |
| cargo-nextest | often ends with an error | yes |
| coverage with cargo-llvm-cov | not tried | yes |
| devices in one run | one | one or more |
| real iPhones, tvOS, watchOS | yes | no |
| devices reached by your own scripts | yes | no |
| `--overlay`, `sysroot` for pkg-config | yes | no |

**Who should stay:** anyone who needs one of the last three rows. Every option and key has a row in
[docs/COMPAT.md](docs/COMPAT.md).

## Benchmarks

Whole commands, timed from start to exit as you wait for them. The first table runs the tests of four published crates.
"large" is a generated project: eight test programs with debug information, and 100 data files. In each row, both programs reported
the same result for every test. Method: [docs/design/05-bench.md](docs/design/05-bench.md). Reproduce: start the
workflow [`Benchmarks`](.github/workflows/bench.yml) in a fork.

<!-- bench:start (generated by scripts/bench-charts.mjs; do not edit) -->
Machine: INTEL(R) XEON(R) PLATINUM 8573C, 4 logical cores, 16 GB, linux x64, rustc 1.101.0. One-minute load average before the runs: 0.94 to 3.96. Each time is the median of 7 runs. Raw data: [`bench/results/android.jsonl`](bench/results/android.jsonl), [`bench/results/ssh.jsonl`](bench/results/ssh.jsonl).

### Published crates on Android

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/bench-real-dark.svg">
  <img src="assets/bench-real.svg" alt="Published crates on Android: seconds for each command, as in the table below" width="100%">
</picture>

| command | tests | afield 0.1.0 | cargo-dinghy 0.8.6 | faster |
|---|---:|---:|---:|---:|
| semver, again | 34 | 0.22 s | 0.97 s | 4.4× |
| semver, after an edit | 34 | 0.43 s | 1.16 s | 2.7× |
| semver, first run | 34 | 0.47 s | 1.23 s | 2.6× |
| byteorder, again | 680 | 0.29 s | 0.48 s | 1.7× |
| bytes, again | 996 | 2.32 s | 4.45 s | 1.9× |
| regex, again | 72 | 0.87 s | 1.24 s | 1.4× |

### A large generated project on Android

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/bench-large-dark.svg">
  <img src="assets/bench-large.svg" alt="A large generated project on Android: seconds for each command, as in the table below" width="100%">
</picture>

| command | tests | afield 0.1.0 | cargo-dinghy 0.8.6 | faster |
|---|---:|---:|---:|---:|
| again | 40 | 0.34 s | 1.80 s | 5.3× |
| after an edit | 40 | 0.60 s | 2.06 s | 3.4× |
| first run | 40 | 1.25 s | 2.88 s | 2.3× |
| cargo-nextest | – | 0.78 s | error | – |
| no test runs | – | 0.05 s | 0.10 s | 2.3× |

### Over SSH

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/bench-ssh-dark.svg">
  <img src="assets/bench-ssh.svg" alt="Over SSH: seconds for each command, as in the table below" width="100%">
</picture>

| command | tests | afield 0.1.0 | cargo-dinghy 0.8.6 | faster |
|---|---:|---:|---:|---:|
| semver, again | 34 | 0.25 s | 2.29 s | 9.2× |
| semver, after an edit | 34 | 0.49 s | 2.42 s | 5.0× |
| semver, first run | 34 | 0.57 s | 2.82 s | 5.0× |
| byteorder, again | 680 | 0.23 s | 0.57 s | 2.5× |
| bytes, again | 996 | 1.19 s | 6.84 s | 5.8× |
| regex, again | 72 | 0.51 s | 1.36 s | 2.7× |
| large, again | 40 | 0.32 s | 4.15 s | 13.1× |
| large, cargo-nextest | – | 0.55 s | error in 3 of 7 runs | – |
| large, no test runs | – | 0.13 s | 0.06 s | 0.5× |
<!-- bench:end -->

## What this does not prove

- **Your tests are not faster.** Everything around them is. A test suite that runs for a minute takes that minute
  with both tools, and the ratio goes towards 1. The `bytes` row shows it: most of that time is its tests.
- **One or two test programs gain least.** There is little to repeat: see the rows of `regex` and `byteorder`.
- **Without a test to run, afield can be slower.** It connects before cargo starts, which `--no-run` has no use for. Over SSH that
  shows in the last row.
- **An emulator is not a phone.** It runs on the same machine, so the connection is as fast as it gets. A phone on a cable
  has a slower one; that was not measured.
- **The SSH host is the same computer too.** On a real network every new connection costs more, which afield avoids. That was
  not measured either.
- **The first build is cargo's.** The compiler takes the same time with both.
- **Four crates are not every project.** They are widely used and run on a device without changes.
- **It is new.** Version 0.1 has no history in production. cargo-dinghy has been used for years, and on more kinds of devices.

## Compatibility

- Your computer: Linux, macOS or Windows, Rust 1.88 or newer. The Windows build is tested without a device.
- Android 7 or newer, through the adb server. To do without `adb`, build with `--features direct`, which reaches devices
  over USB or TCP and brings [70 packages](docs/DEPENDENCIES.md#the-feature-direct-off-by-default).
- SSH hosts with `sh`, `tar` and a target that you can build for. Any `ssh` configuration works.
- The iOS Simulator, on macOS with Xcode. Real iPhones are [left out](docs/COMPAT.md#why-there-are-no-real-iphones).

## How it works

- **One connection per device**, opened before cargo starts. The runner that cargo calls for each program only passes the request
  on, over a socket on your computer.
- **Only changes are sent.** One listing of the device's files is compared with the local ones by size and time. What
  differs goes into a single archive; `--strip` leaves the debug information at home.
- **Nothing keeps running.** After Ctrl-C, or if afield is killed, a second process stops the programs on the device.

- **What only computes is separate.** Formats, protocol and planning are `no_std` code that CI also runs in WebAssembly.

Design notes: [docs/DESIGN.md](docs/DESIGN.md).

## Questions people ask

**How do I run Rust tests on an Android phone?** Turn on USB debugging, connect it, accept the question on its screen, and
run `cargo afield test`. afield finds the phone's architecture and the NDK by itself.

**Does it need root?** No. Programs run as the same user as `adb shell`, in `/data/local/tmp/afield`.

**Can tests use Java or the Android framework?** No. They are plain programs, not apps. Code that calls Java through JNI needs
an app around it.

**Can I use it in CI?** Yes. Start an emulator on the runner, as [`scripts/emulator.sh`](scripts/emulator.sh) does here, and use
the same command. The exit status is cargo's.

**Why not contribute to cargo-dinghy instead?** A fix or a new option belongs there. This is neither:
keeping one connection for a whole run changes how every kind of device is reached, and going from 96 packages to none
replaces nearly every file. Its maintainers would have to review that for all their users, and declining it would be right.
Two tools do split attention; that is the price. Nobody is moved, and going back is one word.

**You pin an exact version. How do I get fixes?** By raising the pin. Dependabot and Renovate propose that as a normal pull request.

**No dependencies: did you write the risky parts yourselves?** The small ones: file formats and the protocol of the local adb
server, each tested with random input. Cryptography is left to `adb` and `ssh`. [docs/DEPENDENCIES.md](docs/DEPENDENCIES.md) has the list.

## Contributing and security

See [CONTRIBUTING.md](CONTRIBUTING.md), and [SECURITY.md](SECURITY.md) for private reports.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.
Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in afield by you, as
defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
[NOTICE](NOTICE) says what was consulted. [cargo-dinghy](https://github.com/sonos/dinghy), by Snips and Sonos, showed how
well this can work as a cargo command.

---
<!-- more-software:begin -->Enjoy superior, free, open-source, non-GPL licensed software? Consider following Thomas Braun
([GitHub](https://github.com/tbraun96) ◆ [thomaspbraun.com](https://thomaspbraun.com) ◆ [LinkedIn](https://linkedin.com/in/tpbraun) ◆ [Medium Blog](https://blog.thomaspbraun.com/)).
Here's a list of more software: [leafmark](https://leafmark.avarok.net) (PDF to Markdown) ◆ [scribal](https://scribal.avarok.net) (HTML to Markdown) ◆ [perennial](https://perennial.avarok.net) (persistent collections) ◆ [tinto](https://tinto.avarok.net) (terminal colours) ◆ [heic-rs](https://heic-rs.avarok.net) (HEIC codec) ◆ [heapdex](https://heapdex.avarok.net) (indexed priority queue) ◆ [glance](https://glance.avarok.net/) (accessibility checker) ◆ [swath](https://swath.avarok.net) (image processing) ◆ [contourist](https://contourist.avarok.net) (bitmap to SVG tracing) ◆ [figtrim](https://figtrim.avarok.net) (short float formatting) ◆ [hueline](https://hueline.avarok.net) (ANSI to HTML) ◆ [spanwise](https://spanwise.avarok.net) (intervals for Python) ◆ [vtgrid](https://vtgrid.avarok.net) (terminal screen for Python) ◆ [geocrumb](https://geocrumb.avarok.net) (geohashes for Python) ◆ [flintstack](https://flintstack.avarok.net) (flame graphs) ◆ [atlas](https://atlasinference.io) (LLM inference engine) ◆ [dgx-vllm](https://github.com/Avarok-Cybersecurity/dgx-vllm) (vLLM for DGX) ◆ [Citadel Workspace](https://work.avarok.net) (post-quantum workspace) ◆ [Citadel Protocol SDK](https://avarok.net) (post-quantum encryption SDK) ◆ [vortex](https://vortex.avarok.net) (worker pool) ◆ [zstd-rs](https://zstd-rs.avarok.net) (Zstandard codec) ◆ [rsadb](https://rsadb.avarok.net) (Android Debug Bridge client) ◆ [lattice-db](https://avarok-cybersecurity.github.io/lattice-db/) (graph and vector database) ◆ [rillz](https://github.com/Avarok-Cybersecurity/rillz) (small-frame lossless codec) ◆ [geoharness](https://geo.avarok.net) (site build and deploy) ◆ [ccox](https://github.com/Avarok-Cybersecurity/ccox) (code compliance checks) ◆ [atsgate](https://ats.express) (resume scorer)<!-- more-software:end -->
