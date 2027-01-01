# Moving between cargo-dinghy and afield

Both are cargo subcommands that run tests on a device, and both can be installed at once. afield reads
cargo-dinghy's configuration files and sets up the directories that the `dinghy-test` crate expects.
cargo-dinghy's own test workspace passes unmodified. This page compares afield 0.1 with cargo-dinghy
0.8.6, including what only cargo-dinghy can do.

## Commands and options

| cargo-dinghy | afield |
|---|---|
| `cargo dinghy -d X test`, `bench`, `run` | `cargo afield -d X test`, `bench`, `run` |
| no `-d`: runs natively | no `-d`: the only Android device connected |
| `-d` once | `-d` several times, or `--all`, and `--split` |
| `-p auto-android-aarch64[-api28]`, `-p <platform>` | the same, or a Rust target |
| `-p auto-ios-…` | not needed: the Simulator's target is known |
| `-e`, `-c`, `-s`, `-v`, `-q` | the same |
| `-o`, `--overlay` | not supported |
| `devices`, `all-devices` | `devices` |
| `all-platforms`, `all-dinghy-subcommands` | not supported |
| `runner -- <program>` | the same |
| `run-with` | not supported |
| build commands without a device | use cargo itself |
| | `--pull`, `clean`, coverage with cargo-llvm-cov |

## Configuration file

| key | afield |
|---|---|
| file names and places | the same, and `afield.toml`; what is nearest wins |
| `[ssh_devices]`: `hostname`, `username`, `port`, `path`, `target`, `platform`, `pre_run_commands`, `post_run_commands` | the same |
| `[test_data]`, `copy_git_ignored`, `skip_source_copy` | the same |
| `[platforms]`: `rustc_triple`, `toolchain`, `env` | the same |
| `[platforms]`: `overlays` | the shared libraries go to the device; pkg-config is not set up |
| `[platforms]`: `sysroot`, `deb_multiarch` | no effect; a message says so |
| `[script_devices]` | no effect; a message says so |
| `[package.metadata.dinghy]` in Cargo.toml | no effect; use cargo's `--exclude` |
| `.dinghyignore` | the same, and `.afieldignore` |

## What is installed

| | cargo-dinghy 0.8.6 | afield 0.1 |
|---|---:|---:|
| other packages, all levels, default features | 96 | 0 |

As `cargo install` resolves them on 64-bit Linux, counted on 31 December 2026:
[DEPENDENCIES.md](DEPENDENCIES.md#how-it-is-counted).

## On the device

| | cargo-dinghy | afield |
|---|---|---|
| current directory | a copy of the package | the same |
| `test_data/<name>` beside the program | yes | the same |
| `DINGHY=1` | yes | the same, and `AFIELD=1` |
| left after the run | the files, unless `-c` | the same |

## Devices

| | cargo-dinghy | afield |
|---|---|---|
| Android | through the `adb` program | through the adb server; with the feature `direct` also without one; Android 7 or newer |
| Android NDK | older ones too | r23 or newer |
| SSH hosts | through `ssh` and `rsync` or `scp` | through `ssh` and `tar` |
| iOS Simulator | yes | yes |
| iPhones and iPads | yes, with a signing identity | no, see below |
| tvOS, watchOS | yes | no |
| own scripts as devices | yes | no |

## Why there are no real iPhones

A program runs on an iPhone only inside an app that is signed with a certificate and a profile for
that device. Installing and starting it goes through Apple's `devicectl`, which needs Xcode, an
unlocked and paired phone in developer mode, and a new signature for every program. afield's gain,
one open connection and no repeated work, is hardly possible there, and the path could not be tested
without a device. cargo-dinghy supports it. In the Simulator, programs run as processes of the Mac, so
nothing has to be copied at all.
