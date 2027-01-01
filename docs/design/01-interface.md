# 01 Interface

```
cargo afield [OPTIONS] <CARGO SUBCOMMAND> [ARGS...]
```

Options come before the subcommand and are afield's; everything after it is cargo's. `cargo afield
--help` prints the list.

## Names of devices

| `-d` | device |
|---|---|
| *(none)* | the only Android device that is connected; an error when there are several |
| `emulator-5554`, `R58N…` | an Android device by its serial number, or the start of it |
| `10.0.0.9:5555` | an Android device by network address |
| `raspi` | `[ssh_devices.raspi]` of the configuration file |
| `pi@raspi.local` | any SSH host, as `ssh` itself understands it |
| `sim`, `sim:iPhone 17` | the booted iOS Simulator, or the one with that name |

`-d` can be repeated, and `--all` takes every Android device. Each device then runs everything and
its output is printed in one block. `--split` shares the programs instead. That is useful with
cargo-nextest, which starts a program per test. `--list`, by which nextest asks for the tests, goes to
the first device only.

## Configuration file

`afield.toml`, `.afield.toml`, `dinghy.toml` or `.dinghy.toml` in the package, any directory above it, or the home
directory. What is nearest wins, key by key. Paths are relative to the file.

```toml
pull = ["target/criterion"]        # bring back after each run
skip_source_copy = false           # true: do not send the package's files

[platforms.raspbian]
rustc_triple = "armv7-unknown-linux-gnueabihf"
toolchain = "/opt/cross/arm"       # its bin/*-gcc links and compiles C
env = { PKG_CONFIG_ALLOW_CROSS = "1" }

[ssh_devices.raspi]
hostname = "raspi.local"
username = "pi"
platform = "raspbian"              # or: target = "aarch64-unknown-linux-gnu"
pre_run_commands = ["ulimit -c 0"]

[test_data]
model = "../models/tiny.bin"       # becomes test_data/model
```

## What a program finds

- Its current directory is a copy of the package: the files that git does not ignore. `.afieldignore`
  leaves out more. Files it writes there stay until `clean`.
- `test_data/<name>` holds each entry of `[test_data]`.
- `AFIELD=1`, `DINGHY=1`, and the variables of `--env`. Cargo's own variables of the build, such as
  `CARGO_BIN_EXE_<name>`, name paths on this computer.
- Shared libraries that it needs and that the toolchain has, such as `libc++_shared.so`.
- Standard input, output and error, separately. The exit status comes back, and a signal counts as
  failure. Ctrl-C here stops the program there.
- Arguments that name a file on this computer are sent along and replaced.
