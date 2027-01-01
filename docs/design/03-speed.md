# 03 Speed

## Where a run's time goes

`cargo test` on a device is four things: cargo itself, getting the files there, the tests, and
everything around them. The last part can be made small, because nothing in it is necessary:

- **Connections.** An `adb` or `ssh` process per step costs its start and a new connection. Eight test
  programs with a few steps each make dozens of them.
- **Unchanged files.** The second run of a large project sends nothing new, if somebody remembers
  what was sent.
- **Preparation per program.** Cargo starts a runner per program. Whatever a runner prepares is
  prepared again for each: finding toolchains, asking the device what it is, copying the package.

## What removes it

| mechanism | effect |
|---|---|
| The host keeps one connection; a runner is a local socket client | a step costs a round trip |
| Target and toolchain are found once, before cargo starts | nothing per program |
| A package's files are compared once per run | one `find` with `stat` on the device, one walk here |
| A record of sent files: size and time in nanoseconds | no hashing and no reading of unchanged files |
| Everything that is missing goes in one tar stream | no round trip per file |
| Start and environment are one shell command | one round trip per program |

## When a file counts as unchanged

Both must hold: the record says that this very state (size, time to the nanosecond) was sent, and the
device still shows the size and time that we gave the file. The record alone would miss an emptied
phone; the device alone keeps whole seconds and would miss a quick second edit. A lost record costs
one full send and nothing else.

A tool that rewrites a file with the same size and the same time to the nanosecond would go
unnoticed. `cargo afield clean` starts from nothing.

## What is left

Cargo's own time, the tests, and the transfer of programs that changed. Debug programs are large:
`--strip` sends them without debug information. Over a slow link this matters more than all the above.
