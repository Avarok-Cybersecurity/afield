# Design

`cargo afield test` has to answer one question quickly: does this code work on that device? The
answer is worth more the sooner it comes, so this program's own share of the time is what the design
is about. Building and testing are cargo's and the device's work.

| chapter | what it says |
|---|---|
| [01 Interface](design/01-interface.md) | commands, options, configuration file, what a program finds on the device |
| [02 Architecture](design/02-architecture.md) | processes, connections, which module does what |
| [03 Speed](design/03-speed.md) | where the time goes, and what removes it |
| [04 Proof](design/04-proof.md) | the tests, and what each one was seen to catch |
| [05 Benchmark](design/05-bench.md) | the method behind every number in the README |

Differences from cargo-dinghy, feature by feature: [COMPAT.md](COMPAT.md).

## Decisions

- **cargo stays in charge.** afield sets cargo's own `runner` setting and starts cargo. So every
  subcommand that runs programs works, and nothing has to be parsed or imitated.
- **One process holds the connection.** cargo starts a runner per program. Each runner is a thin
  client of that process; it connects to nothing but a local socket.
- **A file is sent when it changed, and only then.** That is decided with two listings: what we sent
  the last time, and what the device has now. Both must agree.
- **The device needs nothing installed.** A shell, `tar`, `find` and `stat` do the work. They are part
  of Android since version 7 and of every ordinary Linux.
- **No dependencies.** What the program needs is small enough to write and test here. The one part
  that is not, ADB without an adb server, is an optional feature: [DEPENDENCIES.md](DEPENDENCIES.md).
- **Everything stays in one directory** on the device, and one command removes it.
- **What computes needs no operating system.** Archives, libraries, configuration files, commands, the
  local protocol and the choice of files are `no_std` code with `alloc`. CI runs them in WebAssembly. Files,
  processes and sockets are a layer above, the feature `std`, which the program needs.
- **No guessing about devices.** With two phones connected and none named, afield stops and lists them.
