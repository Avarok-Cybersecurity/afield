# 05 Benchmark

`bench/run.mjs` times whole commands, from start to exit, as a person waits for them. It runs
`cargo afield` and `cargo dinghy` in turn, on the same project with the same device, each with a build
directory of its own.

## Projects

Four published crates with their own tests, fetched at fixed commits ([`bench/projects.mjs`](../../bench/projects.mjs)):
`semver` 1.0.27, `byteorder` 1.5.0, `bytes` 1.11.0 and `regex` 1.12.2. They were chosen for being widely
used and for running on a device without changes, before any time was compared.

One generated project, **large**, shows what these do not: eight test programs with debug information,
`regex` and `serde_json` as dependencies, and 100 data files. Its tests take a few milliseconds.

## Workloads

| name | what happens before each timed run |
|---|---|
| again | nothing: the same command a second time |
| after an edit | one test file is changed, so one program is compiled, linked and sent |
| first run | the device is emptied |
| cargo-nextest | nothing; `nextest run`, which starts a program per test |
| cargo alone | nothing; `test --no-run`, cargo's own part of every row |

Each workload has one untimed run first. The timed runs alternate between the programs, and the
table shows the median. A command that ends with an error is shown as an error, not as a time.

## The same result

Every run also records how many tests reported a result, and a checksum of the sorted lines
`test <name> ... <result>`. The benchmark stops if the two programs differ, and the script that makes the
table refuses results that do.

## Devices

An Android emulator, and an SSH server on the same machine. Both are a best case for the connection: a
phone on a cable or a board on a wireless network has a slower one. What afield avoids, separate
connections and repeated transfers, costs more there, but that was not measured.

## Repeat it

The workflow `Benchmarks` runs on a GitHub-hosted runner; start it in a fork. On your own machine:

```sh
cargo install --locked cargo-dinghy@=0.8.6 cargo-nextest@=0.9.143 cargo-afield@=0.1.0
scripts/emulator.sh node bench/run.mjs --suite android --device emulator-5554 --out android.jsonl
scripts/test-sshd.sh node bench/run.mjs --suite ssh --device board --out ssh.jsonl
```

`scripts/bench-charts.mjs --write` makes the charts and the README's table from the files that
`bench/charts.json` names; CI checks that they are current.
