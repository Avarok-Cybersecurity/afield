# 02 Architecture

```
cargo afield test                         the front
  ├─ cargo-afield --host                  the host: one connection per device, until cargo ends
  └─ cargo test                           unchanged cargo; CARGO_TARGET_<T>_RUNNER names us
       └─ cargo-afield runner <program>   one per program, a thin client
             │  local socket: request, standard input →  ← output, status
             ▼
          the host ──adb server or SSH──▶ device: sh, tar, the program
```

1. The front starts the host, which connects to the devices and asks each for its CPU. That gives the Rust target.
2. The front starts cargo with `CARGO_BUILD_TARGET`, the runner, and for Android the linker and C compiler
   of the NDK. Variables that are set already stay as they are.
3. Cargo builds, and starts a runner for each program. The runner sends its arguments, directory and
   the relevant variables to the host, then passes bytes until the exit status arrives.
4. For the first program of a package, the host compares the package's files with the device and
   sends one tar stream with what is missing. Later programs only add themselves.
5. The program runs in a process group of its own. Its first line of output is its process number,
   by which it is stopped when the runner goes away.
6. Coverage files and the paths of `--pull` come back after each run.

## Ctrl-C

The terminal sends Ctrl-C to every process of the command. Cargo, the runners and the front end at once.
The host was started with that signal ignored. It sees the end of a pipe that the front held, stops on
the device what still runs, removes what has to go, and ends. The same happens when the front is
killed in any other way. If a device does not answer, the host gives up after 20 seconds.

`runner` also works alone, for a `runner =` line in `.cargo/config.toml`. It then starts a
host of its own each time.

## Modules

Decisions are pure functions over data and are tested without a device; what touches the outside
is kept at the edge.

| pure | does |
|---|---|
| `cli`, `config`, `select` | arguments, configuration files, what a device name means |
| `plan` | which files to send and to remove |
| `script`, `quote` | the shell text that starts a program |
| `tar`, `elf`, `toml`, `session/wire` | formats: archives, needed libraries, configuration, the local protocol |
| `target`, `toolchain`, `ndk` | Rust targets and the build's variables |

| edge | does |
|---|---|
| `device/adb` | the adb server |
| `device/direct` | USB and TCP without one, through the [rsadb](https://crates.io/crates/rsadb) crate; feature `direct` |
| `device/ssh` | the system's `ssh`, with one shared connection (ControlMaster) |
| `device/simulator` | `xcrun simctl`, and a launcher that sets the current directory |
| `front` | the two processes |
| `session/*` | the socket, the runners, one engine per device |

## On the device

`/data/local/tmp/afield` on Android. On an SSH host `/tmp/afield-<uid>`, which must belong to the user,
or `<path>/afield` when the configuration names a path. Below it one directory per package, named
after the package and a hash of its place on this computer.

## Who can reach a session

The socket is in a new directory only its owner can open. On Windows it is a TCP port on the loopback
address. Runners show a random token in both cases.
