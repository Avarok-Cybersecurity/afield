# Dependencies

The program as `cargo install --locked cargo-afield@=0.1.0` builds it has **no dependencies**: no other package, no
build script, no procedural macro, and no `unsafe` code. What ends up on your computer is this
repository and Rust's standard library.

## What is written here instead

| job | usual packages | here |
|---|---|---|
| many runners at once | an async runtime | one thread per runner (`src/session/`) |
| surviving Ctrl-C to clean up | a signal crate with `unsafe` | a second process that the shell starts with the signal ignored (`src/front.rs`) |
| the adb server's protocol | an adb crate | 240 lines: short texts and frames over a local socket (`src/device/adb.rs`) |
| configuration files | a TOML crate | a reader of 380 lines (`src/toml/`), compared with the `toml` crate on random documents |
| archives for the device | a tar crate | the one header that is needed (`src/tar.rs`), read back by the system's `tar` in a test |
| needed shared libraries | an ELF crate | one table of the format (`src/elf.rs`), tested with random bytes |
| command line, errors, messages | several | `src/cli.rs`, `src/error.rs` |

Nothing in this list is cryptography. Keys and signatures are the work of the `adb` and `ssh` programs
that are installed already.

Fewer packages do not make code right by themselves. Every format above has a test with random input,
and every behaviour a test on a device: [design/04-proof.md](design/04-proof.md).

## Programs it starts

`cargo`, `git` (to list a package's files), `sh`; `adb` only when its server does not run yet; `ssh` for
SSH hosts; `xcrun` and `rustc` for the Simulator; the NDK's compiler, through cargo.

## The feature `direct`, off by default

`cargo install --locked --features direct cargo-afield@=0.1.0` reaches Android devices over USB or TCP on a computer
without `adb`. That needs RSA signatures and USB, which are not rewritten here:

| package | what it does | who publishes it |
|---|---|---|
| `rsadb` =0.1.1 | the device side of the ADB protocol, USB, and signing with your adb key | the author of afield |
| `tokio` =1.55.1 | the runtime that `rsadb` needs | the Tokio project |
| `bytes` =1.12.2 | the buffers that `rsadb` passes | the Tokio project |

They bring further packages with them, some with `unsafe` code and build scripts; 70 in all on 64-bit
Linux; `cargo tree --features direct` lists them. One known advisory concerns them: [SECURITY.md](../SECURITY.md).

## For development only

`proptest` makes random input, and `toml` is what our reader is compared with. Neither is part of an
installed program.

## How it is counted

All levels, run time and build time, default features, 64-bit Linux, the package itself not included:

```sh
cargo tree -e normal,build --prefix none --target x86_64-unknown-linux-gnu | sed 's/ (.*//' | sort -u
```

CI fails when this is not empty. cargo-dinghy 0.8.6, counted the same way on 31 December 2026 with the
newest versions it accepts, brings 96 packages.

Versions are exact in `Cargo.toml`, and `Cargo.lock` is published with the crate; `--locked` uses it.
